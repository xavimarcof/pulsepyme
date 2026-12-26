#!/usr/bin/env python3
"""Simulador de proveedores de correo para el cliente de correo del CRM.

Sustituye al operario de buzones (`buzones.sock`) y al conector de Google (`google.sock`)
con buzones ficticios en español. Habla el protocolo de `docs/interno/correo.md`: una
petición JSON por conexión y una respuesta JSON. NUNCA envía correo ni abre conexiones de
red: solo escucha en sockets Unix. Los «envíos» se anotan en `DIR/enviados.jsonl`.

    python3 simulador.py --run DIR --google DIR2 --buzones DIR3 [--detras SOCKET] [--config cfg.json]
                         [--state estado.json] [--seed N] [--sent-delay 2] [--page-bytes 4194304]

Sockets (modo 0666): DIR3/buzones.sock (proveedor «imap»), DIR2/google.sock (proveedor
«google») y DIR/sim-control.sock (control de pruebas). Con `--detras`, lo que no es de una
cuenta simulada (altas y buzones conectados con el asistente) lo atiende el operario de
verdad que escucha en ese otro socket. Imprime «listo» cuando escucha y termina limpio con SIGTERM.

Operaciones de control (mismo formato, sin `v`): fail, deliver, flag, move, delete, expire,
revoke, stats, sent, scale, reset, list, flush, accounts, ping. Véase `LEEME` en `control()`.
"""
import argparse, base64, bisect, collections, hashlib, heapq, html, json, os, pathlib, re, secrets, signal, socket, socketserver, sys, threading, time, zlib
import email.policy, email.utils
from email.headerregistry import Address
from email.message import EmailMessage

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import adjuntos  # noqa: E402
import datos  # noqa: E402
import proveedor  # noqa: E402

KB = 1024
TOPE_TEXTO_SYNC, TOPE_HTML_SYNC = 256 * KB, 512 * KB          # cuerpos dentro de `sync`
TOPE_TEXTO, TOPE_HTML = 1024 * KB, 2048 * KB                  # cuerpos en `body`
MAX_PETICION = 64 * KB * KB
MAX_ADJUNTOS_ENVIO = 25 * KB * KB
RUTAS = {"inbox": "INBOX", "sent": "INBOX.Sent", "drafts": "INBOX.Drafts", "trash": "INBOX.Trash", "spam": "INBOX.Junk", "archive": "INBOX.Archive"}
CARPETAS = {v: k for k, v in RUTAS.items()}
OPS = ("sync", "body", "attachment", "raw", "send", "modify", "check")
IMAP, GOOGLE = datos.IMAP, datos.GOOGLE
FORMA_APP = {GOOGLE: r"[A-Za-z0-9_-]{6,120}\.apps\.googleusercontent\.com", "microsoft": r"[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}"}
MODOS = ("network", "auth", "limit", "slow", "busy", "send_unknown", "send_lost", "send_no")
DIRECCION = re.compile(r"[A-Za-z0-9_+.\-]+@[A-Za-z0-9.\-]+\.[A-Za-z0-9\-]+")
UID_SINT = 10_000_000          # IMAP: UID de los mensajes sintéticos = UID_SINT - índice
PRE_SINT = "ffff"              # Google: pid de los sintéticos = «ffff» + índice en hexadecimal


class Fallo(Exception):
    def __init__(self, codigo, **extra):
        super().__init__(codigo)
        self.codigo, self.extra = codigo, extra


def corto(alcance):
    return alcance.rsplit("/", 1)[-1]


def h16(*partes):
    h = hashlib.sha1("|".join(partes).encode()).hexdigest()[:16]
    return ("0" + h[1:]) if h.startswith(PRE_SINT[:1] * 4) else h


def carpeta_de_etiquetas(et):
    """Regla del protocolo para Gmail: TRASH, SPAM, DRAFT, INBOX, SENT sin INBOX, resto → archive."""
    for etiqueta, carpeta in (("TRASH", "trash"), ("SPAM", "spam"), ("DRAFT", "drafts"), ("INBOX", "inbox"), ("SENT", "sent")):
        if etiqueta in et:
            return carpeta
    return "archive"


def masivo(cabeceras):
    """Correo masivo o automático, como lo dicen los operarios de verdad."""
    c = {k.lower(): v for k, v in cabeceras.items()}
    if c.get("auto-submitted", "no").split(";")[0].strip().lower() != "no":
        return True
    if not c.get("list-post", "NO").upper().startswith("NO"):
        return False
    return bool(c.get("list-unsubscribe")) or c.get("precedence", "").lower() in ("bulk", "junk")


def extracto(m):
    t = m["text"]
    if not t and m["html"]:
        t = re.sub(r"(?is)<(style|script|head)\b.*?</\1>", " ", m["html"][:60000])
        t = html.unescape(re.sub(r"(?s)<[^>]*>", " ", t)).replace("\u200c", "").replace("\xa0", " ")
    return re.sub(r"\s+", " ", t[:2000]).strip()[:200]


def recorta(s, tope):
    b = s.encode("utf-8")
    return s if len(b) <= tope else b[:tope].decode("utf-8", "ignore")


def dir_ok(a):
    return isinstance(a, str) and bool(DIRECCION.fullmatch(a)) and len(a) <= 254


def de_crudo(b64):
    """Campos de un mensaje entregado tal cual (`raw`), como los daría el operario: las partes que no son texto, de adjuntos."""
    e = email.message_from_bytes(base64.b64decode(b64), policy=email.policy.default)
    ids = lambda k: re.findall(r"<([^<>\s]+)>", str(e.get(k) or ""))
    n, a = email.utils.parseaddr(str(e.get("From") or ""))
    x = {"from": {"n": n, "a": a if "@" in a else ""}, "subject": str(e.get("Subject") or ""), "irt": (ids("In-Reply-To") + [""])[0], "refs": ids("References"), "text": "", "html": "", "atts": []}
    if ids("Message-ID"):
        x["mid"] = ids("Message-ID")[0]
    pila = [e]
    while pila:
        p = pila.pop(0)
        tipo = p.get_content_type()
        if p.get_content_maintype() == "multipart":
            pila[:0] = p.get_payload() if p.is_multipart() else []
        elif tipo in ("text/plain", "text/html"):
            x["text" if tipo == "text/plain" else "html"] += p.get_content()
        else:
            dato = b"".join(h.as_bytes() for h in p.get_payload()) if p.is_multipart() else p.get_payload(decode=True) or b""
            x["atts"].append({"name": p.get_filename() or "parte", "mime": tipo, "data": base64.b64encode(dato).decode()})
    return x


def como_dirs(v):
    """Acepta [{n,a}], ["Nombre <a>"], "a, b" o un único objeto."""
    if not v:
        return []
    if isinstance(v, (str, dict)):
        v = [x.strip() for x in v.split(",")] if isinstance(v, str) else [v]
    out = []
    for x in v:
        if isinstance(x, dict):
            out.append({"n": str(x.get("n") or ""), "a": str(x.get("a") or "").strip()})
        else:
            n, a = email.utils.parseaddr(str(x))
            out.append({"n": n, "a": a})
    return out


class Cuenta:
    def __init__(self, conf, mensajes, epoca):
        self.address = conf["address"]
        self.provider = conf["provider"]
        self.name = conf.get("name", "")
        self.scopes = list(conf.get("scopes", []))
        self.folders = list(conf.get("folders", datos.CARPETAS)) if self.provider == IMAP else []
        self.state = "ok"
        self.msgs, self.por_mid, self.hilos = {}, {}, collections.Counter()
        self.log, self.seq, self.suelo, self.epoch = [], 0, 0, epoca
        self.uidnext = collections.Counter()
        self.pend = []                       # copias de enviados que aún no han «llegado» (IMAP)
        self.sint_n, self.sint_base, self.sint_fuera = 0, 0, set()
        self.diario = {}                     # clave de idempotencia → {estado, res}
        self.fallos = []
        self.stats = collections.Counter()
        self._orden = None
        for m in mensajes:
            self.alta(m, registra=False)

    # ----------------------------------------------------------- utilidades
    def google(self):
        return self.provider == "google"

    def puede(self, alcance):
        return any(corto(s) == alcance for s in self.scopes)

    def ruta(self, carpeta, estricto=False):
        """Carpeta del servidor IMAP para una carpeta lógica."""
        r = RUTAS[carpeta]
        if r in self.folders:
            return r
        if estricto:
            raise Fallo("unsupported")
        return "INBOX"

    def caps(self):
        if self.google():
            mod = self.puede("gmail.modify")
            nota = "" if mod else "Esta cuenta se conectó solo con permiso de lectura y envío (gmail.readonly, gmail.send). Marcar como leído, destacar, archivar y mover a la papelera o a spam se guardan únicamente en el CRM hasta que se amplíe el permiso a gmail.modify."
            return {"flags": mod, "moves": mod, "trash": mod, "spam": mod, "archive": mod, "raw": True, "attachments": True, "html": True, "send_attachments": True, "receipt": True, "note": nota, "scopes": list(self.scopes)}
        nota = [] if "INBOX.Junk" in self.folders else ["El buzón no tiene carpeta de correo no deseado en el proveedor."]
        if "INBOX.Archive" not in self.folders:
            nota.append("El buzón no tiene carpeta de archivo en el proveedor: archivar se guarda solo en el CRM.")
        return {"flags": True, "moves": True, "trash": True, "spam": "INBOX.Junk" in self.folders, "archive": "INBOX.Archive" in self.folders, "raw": True, "attachments": True, "html": True, "send_attachments": True, "receipt": False, "note": " ".join(nota), "scopes": []}

    def etiquetas(self, m):
        base = {"inbox": ["INBOX"], "sent": ["SENT"], "drafts": ["DRAFT"], "trash": ["TRASH"], "spam": ["SPAM"], "archive": []}[m["folder"]]
        et = list(base)
        if m.get("propio") and m["folder"] in ("inbox", "trash") and "SENT" not in et:
            et.append("SENT")
        if m["unread"]:
            et.append("UNREAD")
        if m["starred"]:
            et.append("STARRED")
        if m.get("categoria") and m["folder"] in ("inbox", "archive"):
            et.append(m["categoria"])
        return et

    def camino(self, m):
        return ",".join(self.etiquetas(m)) if self.google() else m["ruta"]

    def anota(self, tipo, pid, otro=""):
        self.seq += 1
        self.log.append((self.seq, tipo, pid, otro))
        return self.seq

    def orden(self):
        if self._orden is None:
            self._orden = sorted((m["date"], p) for p, m in self.msgs.items())
        return self._orden

    def total(self):
        return len(self.msgs) + self.sint_n - len(self.sint_fuera)

    # --------------------------------------------------------- alta y cambios
    def _pid_nuevo(self, m):
        if self.google():
            pid, n = h16(self.address, m["mid"]), 0
            while pid in self.msgs:
                n += 1
                pid = h16(self.address, m["mid"], str(n))
            return pid
        self.uidnext[m["ruta"]] += 1
        return f"{m['ruta']}:{self.uidnext[m['ruta']]}"

    def alta(self, m, registra=True):
        """Incorpora un mensaje al buzón. Devuelve su pid."""
        m.setdefault("propio", False)
        if self.google():
            if not m.get("thread"):
                m["thread"] = h16(self.address, m.get("hilo") or m["mid"])
        else:
            m["thread"] = ""
            m["ruta"] = m.get("ruta") or self.ruta(m["folder"])
            m["folder"] = CARPETAS[m["ruta"]]
        m["pid"] = self._pid_nuevo(m)
        self.msgs[m["pid"]] = m
        self.por_mid[m["mid"]] = m["pid"]
        self.hilos[m["thread"]] += 1
        self._orden = None
        m["alta"] = self.anota("new", m["pid"]) if registra else 0
        return m["pid"]

    def baja(self, pid):
        m = self.msgs.pop(pid)
        if self.por_mid.get(m["mid"]) == pid:
            del self.por_mid[m["mid"]]
        self.hilos[m["thread"]] -= 1
        self._orden = None
        return m

    # ------------------------------------------------------------ sintéticos
    def sint_indice(self, pid):
        """Índice del mensaje sintético con ese pid, o None."""
        try:
            if self.google():
                if not pid.startswith(PRE_SINT) or len(pid) != 16:
                    return None
                i = int(pid[4:], 16)
            else:
                ruta, _, uid = pid.rpartition(":")
                i = UID_SINT - int(uid)
        except ValueError:
            return None
        if not 0 <= i < self.sint_n or i in self.sint_fuera:
            return None
        return i if self.sint_pid(i) == pid else None

    def sint_pid(self, i):
        if self.google():
            return f"{PRE_SINT}{i:012x}"
        return f"{self.ruta(datos.carpeta_sintetica(i))}:{UID_SINT - i}"

    def sint(self, i):
        m = datos.sintetico(self.address, i, self.sint_base, self.name)
        if self.google():
            m["thread"] = h16(self.address, m["hilo"])
        else:
            m["thread"] = ""
            m["ruta"] = self.ruta(m["folder"])
            m["folder"] = CARPETAS[m["ruta"]]
        m["pid"], m["alta"] = self.sint_pid(i), 0
        return m

    def busca(self, pid, fijar=False):
        """Mensaje por pid. Con `fijar`, un sintético pasa a guardarse (para poder modificarlo)."""
        m = self.msgs.get(pid)
        if m is not None or not isinstance(pid, str):
            return m
        i = self.sint_indice(pid)
        if i is None:
            return None
        m = self.sint(i)
        if fijar:
            self.sint_fuera.add(i)
            self.msgs[pid] = m
            self.por_mid[m["mid"]] = pid
            self.hilos[m["thread"]] += 1
            if not self.google():
                self.uidnext[m["ruta"]] = max(self.uidnext[m["ruta"]], UID_SINT)
            self._orden = None
        return m

    # ---------------------------------------------------------- persistencia
    def exporta(self):
        def msg(m):
            r = {k: v for k, v in m.items() if not k.startswith("_") and k != "atts"}
            r["atts"] = [dict({k: v for k, v in a.items() if k != "data"}, **({"b64": base64.b64encode(a["data"]).decode()} if "data" in a else {})) for a in m["atts"]]
            return r
        return {"conf": {"address": self.address, "provider": self.provider, "name": self.name, "scopes": self.scopes, "folders": self.folders}, "state": self.state,
                "msgs": [msg(m) for m in self.msgs.values()], "log": self.log, "seq": self.seq, "suelo": self.suelo, "epoch": self.epoch, "uidnext": dict(self.uidnext),
                "pend": [[t, msg(m)] for t, m in self.pend], "sint": [self.sint_n, self.sint_base, sorted(self.sint_fuera)], "diario": self.diario}

    @classmethod
    def importa(cls, d):
        def msg(r):
            for a in r["atts"]:
                if "b64" in a:
                    a["data"] = base64.b64decode(a.pop("b64"))
                if "gen" in a:
                    a["gen"] = tuple(a["gen"])
            return r
        c = cls(d["conf"], [], d["epoch"])
        c.state = d["state"]
        for r in d["msgs"]:
            m = msg(r)
            c.msgs[m["pid"]] = m
            c.por_mid[m["mid"]] = m["pid"]
            c.hilos[m["thread"]] += 1
        c.log = [tuple(x) for x in d["log"]]
        c.seq, c.suelo = d["seq"], d["suelo"]
        c.uidnext = collections.Counter(d["uidnext"])
        c.pend = [(t, msg(r)) for t, r in d["pend"]]
        c.sint_n, c.sint_base, fuera = d["sint"]
        c.sint_fuera = set(fuera)
        c.diario = d["diario"]
        return c


class Simulador:
    def __init__(self, args):
        self.args = args
        self.run, self.gdir, self.bdir = (pathlib.Path(x) for x in (args.run, args.google, args.buzones))
        self.apps = {}                       # las aplicaciones de Google y de Microsoft guardadas con `client_set`
        if args.app_google:
            self.apps[GOOGLE] = {"id": "ficticia-0001.apps.googleusercontent.com", "secret": "secreto-ficticio", "modify": args.app_google == "modificar", "tenant": ""}
        self.estado = pathlib.Path(args.state) if args.state else None
        self.origen = os.environ.get("CRM_ORIGIN", "https://prueba.example").rstrip("/")
        self.lock = threading.RLock()
        self.sucio = threading.Event()
        self.conf = list(datos.CUENTAS)
        self.retraso = args.sent_delay
        if args.config:
            cfg = json.loads(pathlib.Path(args.config).read_text(encoding="utf-8"))
            if isinstance(cfg, dict):
                self.retraso = float(cfg.get("sent_delay", self.retraso))
                cfg = cfg.get("cuentas", cfg.get("accounts"))
            self.conf = self.conf if cfg is None else cfg
            for c in self.conf:
                if c.get("provider") not in (IMAP, GOOGLE) or not dir_ok(c.get("address")):
                    raise SystemExit(f"--config: cuenta no válida: {c!r}")
                if c["provider"] == "google":
                    c["scopes"] = [corto(x) for x in c.get("scopes") or datos.LECTURA]
        self.enviados = self.run / "enviados.jsonl"
        self.pendientes, self.retiradas = {}, {}
        self.arranque = int(time.time())
        if self.estado and self.estado.exists():
            self.carga()
        else:
            self.monta()

    # ------------------------------------------------------------- montaje
    def monta(self):
        self.ahora0 = int(time.time())
        buzones = datos.generar(self.ahora0, self.args.seed, self.conf)
        self.cuentas = collections.OrderedDict()
        epoca = int(time.time() * 1000) % 10**9
        for i, c in enumerate(self.conf):
            self.cuentas[c["address"]] = Cuenta(c, buzones[c["address"]], epoca + i)
        self.pendientes, self.retiradas = {}, {}
        self.enviados.write_text("")
        self.sucio.set()

    def carga(self):
        d = json.loads(self.estado.read_text(encoding="utf-8"))
        self.ahora0 = d["ahora0"]
        self.cuentas = collections.OrderedDict((c["conf"]["address"], Cuenta.importa(c)) for c in d["cuentas"])
        self.retiradas = {c["conf"]["address"]: Cuenta.importa(c) for c in d.get("retiradas", [])}
        self.apps = d.get("apps", {})
        if not self.enviados.exists():
            self.enviados.write_text("")

    def guarda(self):
        if not self.estado:
            return
        with self.lock:
            self.sucio.clear()
            d = {"ahora0": self.ahora0, "cuentas": [c.exporta() for c in self.cuentas.values()], "retiradas": [c.exporta() for c in self.retiradas.values()], "apps": self.apps}
        tmp = self.estado.with_suffix(self.estado.suffix + ".tmp")
        tmp.write_text(json.dumps(d, ensure_ascii=False), encoding="utf-8")
        tmp.replace(self.estado)

    def de(self, proveedor):
        return [c for c in self.cuentas.values() if c.provider == proveedor]

    # --------------------------------------------------------- normalizado
    def att_id(self, c, m, k):
        return ("ANGjdJ" + hashlib.sha1(f"{m['pid']}|{k}".encode()).hexdigest() + f"-{k}") if c.google() else str(k + 1)

    def incoming(self, c, m, cuerpos=True, tope_t=TOPE_TEXTO, tope_h=TOPE_HTML, meta=False):
        if "_bt" not in m:
            m["_bt"], m["_bh"] = len(m["text"].encode("utf-8")), len(m["html"].encode("utf-8"))
            m["_ext"] = extracto(m)
            m["_tam"] = 900 + m["_bt"] + m["_bh"] + sum((a.get("size") or len(a["data"])) * 4 // 3 + 200 for a in m["atts"])
        texto, pagina, corte = "", "", False
        if meta:
            pass
        elif not cuerpos:
            corte = True
        else:
            texto, pagina = m["text"], m["html"]
            if m["_bt"] > tope_t:
                texto, corte = recorta(texto, tope_t), True
            if m["_bh"] > tope_h:
                pagina, corte = "", True
        camino = c.camino(m)
        return {
            "pid": m["pid"], "thread": m["thread"], "folder": carpeta_de_etiquetas(camino.split(",")) if c.google() else m["folder"], "path": camino, "unread": m["unread"], "starred": m["starred"], "answered": m["answered"],
            "date": m["date"], "from": m["from"], "to": m["to"], "cc": m["cc"], "bcc": m["bcc"], "subject": m["subject"], "mid": m["mid"], "irt": m["irt"], "refs": m["refs"],
            "text": texto, "html": pagina,
            "atts": [{"pid": self.att_id(c, m, k), "name": a["name"], "mime": a["mime"], "size": a.get("size") or len(a["data"]), "cid": a.get("cid", ""), "inline": bool(a.get("inline"))} for k, a in enumerate(m["atts"])],
            "size": m["_tam"], "cut": corte, "reply_to": m.get("reply_to", ""), "bulk": masivo(m.get("cabeceras") or {}), "meta": meta, "snippet": m["_ext"],
        }

    def vence(self, c):
        """Hace aparecer en enviados las copias cuyo retraso ya ha pasado (IMAP)."""
        if c.pend:
            ahora = time.time()
            listos = [m for t, m in c.pend if t <= ahora]
            if listos:
                c.pend = [(t, m) for t, m in c.pend if t > ahora]
                for m in listos:
                    c.alta(m)
                self.sucio.set()

    # ------------------------------------------------------------ cursores
    @staticmethod
    def cifra(d):
        return base64.urlsafe_b64encode(json.dumps(d, separators=(",", ":")).encode()).decode().rstrip("=")

    @staticmethod
    def descifra(s):
        try:
            d = json.loads(base64.urlsafe_b64decode(s + "=" * (-len(s) % 4)))
            return d if isinstance(d, dict) and d.get("k") in ("i", "c") else None
        except (ValueError, TypeError):
            return None

    def _sint_en_ventana(self, c, corte):
        if not c.sint_n:
            return 0
        if corte is None:
            return c.sint_n - len(c.sint_fuera)
        ultimo = min(c.sint_n - 1, (c.sint_base - 3600 - corte) // datos.PASO)
        return 0 if ultimo < 0 else ultimo + 1 - sum(1 for i in c.sint_fuera if i <= ultimo)

    def op_sync(self, c, r):
        limite = max(1, min(100, int(r.get("limit") or 50)))
        cuerpos = bool(r.get("bodies", True))
        ventana = max(0, int(r.get("window") or 0))
        bruto = r.get("cursor") or ""
        cur, reinicio = None, False
        if bruto:
            cur = self.descifra(str(bruto))
            if not cur or cur.get("e") != c.epoch or cur.get("s", 0) > c.seq or cur.get("s", 0) < c.suelo:
                cur, reinicio = None, True          # cursor caducado: nueva lectura acotada a la ventana
        if cur is None:
            ahora = int(time.time())
            corte = ahora - ventana * 86400 if ventana else None
            n = sum(1 for m in c.msgs.values() if corte is None or m["date"] >= corte) + self._sint_en_ventana(c, corte)
            cur = {"k": "i", "e": c.epoch, "s": c.seq, "w": ventana, "t": ahora, "n": n}
        res = self._inicial(c, cur, limite, cuerpos) if cur["k"] == "i" else self._incremental(c, cur, limite, cuerpos)
        res["reset"] = reinicio
        if self.args.quota_first and not bruto and res["more"]: res["quota_retry"]=60
        c.stats["servidos"] += len(res["messages"])
        return res

    def _inicial(self, c, cur, limite, cuerpos):
        corte = cur["t"] - cur["w"] * 86400 if cur["w"] else None
        clave = (cur["d"], cur["p"]) if "p" in cur else None
        reales = c.orden()
        desde = bisect.bisect_left(reales, clave) if clave else len(reales)

        def gen_reales():
            for x in range(desde - 1, -1, -1):
                d, p = reales[x]
                if corte is not None and d < corte:
                    return
                m = c.msgs[p]
                if m["alta"] <= cur["s"]:
                    yield d, p, m

        def gen_sint():
            i = 0 if clave is None else max(0, -((cur["d"] - (c.sint_base - 3600)) // datos.PASO))
            while i < c.sint_n:
                d = datos.fecha_sintetica(c.sint_base, i)
                if corte is not None and d < corte:
                    return
                if i not in c.sint_fuera:
                    p = c.sint_pid(i)
                    if clave is None or (d, p) < clave:
                        yield d, p, i
                i += 1

        mensajes, bytes_libres, mas, ultimo = [], self.args.page_bytes, False, None
        for d, p, m in heapq.merge(gen_reales(), gen_sint(), key=lambda x: (x[0], x[1]), reverse=True):
            if len(mensajes) >= limite or (mensajes and bytes_libres <= 0):
                mas = True
                break
            if isinstance(m, int):
                m = c.sint(m)
            inc = self.incoming(c, m, cuerpos, TOPE_TEXTO_SYNC, TOPE_HTML_SYNC)
            bytes_libres -= len(inc["text"]) + len(inc["html"])
            mensajes.append(inc)
            ultimo = (d, p)
        if mas:
            sig = dict(cur, d=ultimo[0], p=ultimo[1])
        else:
            sig = {"k": "c", "e": c.epoch, "s": cur["s"]}
        return {"messages": mensajes, "gone": [], "cursor": self.cifra(sig), "more": mas, "total": cur["n"]}

    def _incremental(self, c, cur, limite, cuerpos):
        x = bisect.bisect_right(c.log, (cur["s"], "\uffff", "", ""))
        pedidos, idos, hasta, libres = collections.OrderedDict(), [], cur["s"], self.args.page_bytes
        while x < len(c.log) and len(pedidos) < limite and libres > 0:
            seq, tipo, pid, otro = c.log[x]
            nuevo = None
            if tipo == "gone":
                pedidos.pop(pid, None)
                idos.append(pid)
            elif tipo == "mov":                        # IMAP: el mensaje cambia de carpeta y de UID
                pedidos.pop(pid, None)
                idos.append(pid)
                pedidos[otro] = "new"
                nuevo = c.msgs.get(otro)
            elif tipo == "new":
                pedidos[pid] = "new"
                nuevo = c.msgs.get(pid)
            else:
                pedidos.setdefault(pid, "meta")
            if nuevo is not None and cuerpos:
                libres -= min(len(nuevo["text"]), TOPE_TEXTO_SYNC) + (len(nuevo["html"]) if len(nuevo["html"]) <= TOPE_HTML_SYNC else 0)
            hasta, x = seq, x + 1
        mensajes = []
        for pid, tipo in pedidos.items():
            m = c.msgs.get(pid)
            if m is not None:
                mensajes.append(self.incoming(c, m, cuerpos, TOPE_TEXTO_SYNC, TOPE_HTML_SYNC, meta=tipo == "meta"))
        vistos = set()
        idos = [p for p in idos if p not in c.msgs and not (p in vistos or vistos.add(p))]
        return {"messages": mensajes, "gone": idos, "cursor": self.cifra({"k": "c", "e": c.epoch, "s": hasta}), "more": x < len(c.log), "total": c.total()}

    # ----------------------------------------------------- lectura de mensajes
    def op_body(self, c, r):
        m = c.busca(r.get("pid"))
        if m is None:
            raise Fallo("gone")
        c.stats["servidos"] += 1
        return {"message": self.incoming(c, m)}

    def op_attachment(self, c, r):
        m = c.busca(r.get("pid"))
        if m is None:
            raise Fallo("gone")
        k = next((k for k in range(len(m["atts"])) if self.att_id(c, m, k) == str(r.get("att"))), None)
        if k is None:
            raise Fallo("gone")
        a = m["atts"][k]
        tam, tope = a.get("size") or len(a["data"]), int(r.get("max") or 0)
        if tope and tam > tope:
            raise Fallo("large", size=tam)
        datos_att = a["data"] if "data" in a else adjuntos.generar(a["gen"])
        c.stats["bytes_adjuntos"] += len(datos_att)
        return {"data": base64.b64encode(datos_att).decode(), "size": len(datos_att), "name": a["name"], "mime": a["mime"]}

    def rfc822(self, m):
        """Mensaje original (RFC 822) reconstruido con `email.message`."""
        def direccion(p):
            try:
                usuario, dominio = p["a"].rsplit("@", 1)
                return Address(display_name=re.sub(r"[\r\n]+", " ", p.get("n", "")), username=usuario, domain=dominio)
            except Exception:
                return None
        # refold_source="none": las cabeceras que se escriben ya codificadas (nombres de adjunto hostiles) no se reinterpretan.
        e = EmailMessage(policy=email.policy.SMTP.clone(refold_source="none"))
        de = direccion(m["from"])
        if de:
            e["From"] = de
        for cab, campo in (("To", "to"), ("Cc", "cc"), ("Bcc", "bcc")):
            lista = [d for d in map(direccion, m[campo]) if d]
            if lista:
                e[cab] = lista
        e["Subject"] = re.sub(r"[\r\n]+", " ", m["subject"])
        e["Date"] = email.utils.formatdate(m["date"], localtime=True)
        e["Message-ID"] = f"<{m['mid']}>"
        if m["irt"]:
            e["In-Reply-To"] = f"<{m['irt']}>"
        if m["refs"]:
            e["References"] = " ".join(f"<{x}>" for x in m["refs"])
        if m.get("reply_to") and dir_ok(m["reply_to"]):
            e["Reply-To"] = m["reply_to"]
        for k, v in (m.get("cabeceras") or {}).items():
            try:
                e[k] = v
            except Exception:
                pass
        e["MIME-Version"] = "1.0"
        en_linea = [a for a in m["atts"] if a.get("inline") and a.get("cid") and m["html"]]
        resto = [a for a in m["atts"] if a not in en_linea]
        tipo = lambda a: (a["mime"].split("/", 1) + ["octet-stream"])[:2] if not a["mime"].startswith("message/") else ["text", "plain"]
        contenido = lambda a: a["data"] if "data" in a else adjuntos.generar(a["gen"])
        if m["text"] or not m["html"]:
            e.set_content(m["text"], cte="quoted-printable" if m["text"] else "7bit")
            if m["html"]:
                e.add_alternative(m["html"], subtype="html", cte="quoted-printable")
        else:
            e.set_content(m["html"], subtype="html", cte="quoted-printable")
        if en_linea:
            parte = e.get_payload()[1] if e.get_content_type() == "multipart/alternative" else e
            for a in en_linea:
                mt, st = tipo(a)
                parte.add_related(contenido(a), maintype=mt, subtype=st, cid=f"<{a['cid']}>", filename=a["name"], disposition="inline")
        for a in resto:
            mt, st = tipo(a)
            if re.search(r"[\x00-\x1f\x7f]", a["name"]):
                # Nombres con saltos de línea o caracteres de control: van codificados según RFC 2231, sin pasar por el plegado.
                e.add_attachment(contenido(a), maintype=mt, subtype=st)
                parte = e.get_payload()[-1]
                del parte["Content-Disposition"]
                parte._headers.append(("Content-Disposition", "attachment; filename*=utf-8''" + "".join(ch if ch.isascii() and (ch.isalnum() or ch in "._-") else "".join(f"%{b:02X}" for b in ch.encode("utf-8")) for ch in a["name"])))
            else:
                e.add_attachment(contenido(a), maintype=mt, subtype=st, filename=a["name"])
        return e.as_bytes()

    def op_raw(self, c, r):
        m = c.busca(r.get("pid"))
        if m is None:
            raise Fallo("gone")
        tope = int(r.get("max") or 0)
        if m.get("crudo"):
            bruto = base64.b64decode(m["crudo"])
            if tope and len(bruto) > tope:
                raise Fallo("large", size=len(bruto))
            return {"data": m["crudo"], "size": len(bruto)}
        adjuntos_tam = sum(a.get("size") or len(a["data"]) for a in m["atts"])
        if tope and adjuntos_tam > tope:                 # no hace falta generarlo para saber que no cabe
            raise Fallo("large", size=adjuntos_tam * 4 // 3 + len(m["text"]) + len(m["html"]))
        bruto = self.rfc822(m)
        if tope and len(bruto) > tope:
            raise Fallo("large", size=len(bruto))
        return {"data": base64.b64encode(bruto).decode(), "size": len(bruto)}

    def op_check(self, c, r):
        mid = str(r.get("mid") or "").strip().strip("<>")
        if not c.google():
            if not self.args.imap_check:
                raise Fallo("unsupported")
            pid = next((p for p, m in c.msgs.items() if m.get("mid_crm") == mid), "")
            return {"found": bool(pid), "id": pid}
        pid = c.por_mid.get(mid, "")
        if not pid:
            x = re.fullmatch(r"sint-(\d+)\.[0-9a-f]{8}@.*", mid)
            if x and int(x[1]) < c.sint_n and int(x[1]) not in c.sint_fuera and datos.mid_sintetico(c.address, int(x[1])) == mid:
                pid = c.sint_pid(int(x[1]))
        return {"found": bool(pid), "id": pid}

    # ----------------------------------------------------------------- modify
    def mueve(self, c, m, carpeta, estricto=True):
        """Cambia de carpeta. Devuelve (pid_anterior, pid_nuevo). Por IMAP el UID cambia."""
        viejo = m["pid"]
        if c.google():
            if carpeta == "archive" and m.get("propio") and m["folder"] == "sent":
                return viejo, viejo
            if m["folder"] == carpeta:
                return viejo, viejo
            m["folder"] = carpeta
            c.anota("meta", viejo)
            return viejo, viejo
        ruta = carpeta if carpeta in CARPETAS and carpeta in c.folders else c.ruta(carpeta, estricto) if carpeta in RUTAS else None
        if ruta is None:
            raise Fallo("unsupported" if carpeta in CARPETAS else "invalid")
        if ruta == m["ruta"]:
            return viejo, viejo
        c.baja(viejo)
        m["ruta"], m["folder"] = ruta, CARPETAS[ruta]
        c.uidnext[ruta] += 1
        m["pid"] = f"{ruta}:{c.uidnext[ruta]}"
        c.msgs[m["pid"]] = m
        c.por_mid[m["mid"]] = m["pid"]
        c.hilos[m["thread"]] += 1
        m["alta"] = c.anota("mov", viejo, m["pid"])
        return viejo, m["pid"]

    def marca(self, c, m, unread=None, starred=None):
        cambia = False
        for campo, valor in (("unread", unread), ("starred", starred)):
            if valor is not None and m[campo] != bool(valor):
                m[campo], cambia = bool(valor), True
        if cambia:
            c.anota("meta", m["pid"])
        return cambia

    def op_modify(self, c, r):
        if c.google() and not c.puede("gmail.modify"):
            raise Fallo("scope")
        destino = r.get("move")
        if destino is not None and destino not in ("inbox", "archive", "trash", "spam"):
            raise Fallo("invalid")
        if destino and not c.google():
            c.ruta(destino, estricto=True)           # `unsupported` si el buzón no tiene esa carpeta
        items = r.get("items")
        if not isinstance(items, list) or not items:
            raise Fallo("invalid")
        hechos, movidos, idos = 0, [], []
        for it in items:
            pid = it.get("pid") if isinstance(it, dict) else it
            m = c.busca(pid, fijar=True)
            if m is None:
                idos.append(pid)
                continue
            self.marca(c, m, r.get("unread"), r.get("starred"))
            if destino:
                viejo, nuevo = self.mueve(c, m, destino)
                movidos.append({"pid": viejo, "new_pid": nuevo, "path": c.camino(m)})
            hechos += 1
        self.sucio.set()
        return {"done": hechos, "moved": movidos, "gone": idos}

    # ------------------------------------------------------------------- send
    def duplicado(self, c, r):
        j = c.diario.get(str(r.get("key") or ""))
        if not j:
            return None
        c.stats["send_dup"] += 1
        if j["estado"] == "ok":
            return dict(j["res"], dup=True)
        raise Fallo("unconfirmed", sent="unknown", dup=True)

    def op_send(self, c, r, confirmado=True):
        no = lambda codigo, **x: Fallo(codigo, sent="no", **x)
        clave = str(r.get("key") or "")
        if not clave:
            raise no("invalid", detail="key")
        if c.google() and not c.puede("gmail.send"):
            raise no("scope")
        para, cc, cco = como_dirs(r.get("to")), como_dirs(r.get("cc")), como_dirs(r.get("bcc"))
        if not para + cc + cco or not all(dir_ok(p["a"]) for p in para + cc + cco):
            raise no("invalid", detail="to")
        for campo in ("subject", "text", "html"):
            if not isinstance(r.get(campo) or "", str):
                raise no("invalid", detail=campo)
        atts, total = [], 0
        for a in r.get("atts") or []:
            try:
                d = base64.b64decode(a.get("data") or "", validate=True)
            except (ValueError, TypeError, AttributeError):
                raise no("invalid", detail="atts") from None
            total += len(d)
            atts.append({"name": str(a.get("name") or "adjunto"), "mime": str(a.get("mime") or "application/octet-stream"), "data": d, "cid": str(a.get("cid") or ""), "inline": bool(a.get("inline"))})
        if total > MAX_ADJUNTOS_ENVIO:
            raise no("large", size=total)
        resp, reenv = r.get("reply") or None, r.get("forward") or None
        if reenv:
            orig = c.busca(reenv.get("pid"))
            if orig is None:
                raise no("gone")
            ya = {(a["name"], len(a["data"])) for a in atts}
            for a in orig["atts"]:
                if (a["name"], a.get("size") or len(a["data"])) not in ya:
                    atts.append(dict(a))
        ahora = int(time.time())
        dominio = c.address.split("@")[1]
        if str(r.get("mid") or "").strip("<> ") and not (self.args.gmail_mid if c.google() else self.args.imap_mid):
            mid = str(r["mid"]).strip("<> ")
        else:                                           # el servidor no respeta el identificador recibido y pone el suyo
            mid = hashlib.sha1(f"{c.address}|{clave}".encode()).hexdigest()[:32] + "@" + ("mail." if c.google() else "smtp.") + dominio
        irt, refs, hilo = "", [], ""
        if resp:
            irt = str(resp.get("mid") or "").strip("<> ")
            refs = [str(x).strip("<> ") for x in (resp.get("refs") or []) if x]
            if irt and irt not in refs:
                refs.append(irt)
            if c.google():
                hilo = str(resp.get("thread") or "")
                if not c.hilos.get(hilo):
                    origen = c.busca(resp.get("pid")) or c.busca(c.por_mid.get(irt))
                    hilo = origen["thread"] if origen else ""
        m = {"from": {"n": str(r.get("from_name") or c.name), "a": c.address}, "to": para, "cc": cc, "bcc": cco, "date": ahora, "subject": r.get("subject") or "",
             "text": r.get("text") or "", "html": r.get("html") or "", "atts": atts, "mid": mid, "irt": irt, "refs": refs, "reply_to": "", "categoria": "", "cabeceras": {},
             "hilo": mid, "folder": "sent", "unread": False, "starred": False, "answered": False, "propio": True}
        m["mid_crm"] = str(r.get("mid") or "").strip("<> ")
        if hilo:
            m["thread"] = hilo
        if c.google():
            c.alta(m)
            res = {"id": m["pid"], "thread": m["thread"], "confirmed": True}
        else:
            if r.get("keep") is not False:              # el CRM puede pedir que no se guarde copia en Enviados
                c.pend.append((time.time() + self.retraso, m))
            res = {"id": "", "thread": "", "confirmed": True}
        if resp:
            orig = c.busca(resp.get("pid"), fijar=True) if resp.get("pid") else None
            if orig is not None and not orig["answered"]:
                orig["answered"] = True
                c.anota("meta", orig["pid"])
        # Entrega local a otras cuentas simuladas (nunca sale nada del simulador).
        entregados = []
        for p in para + cc + cco:
            dest = self.cuentas.get(p["a"].lower())
            if dest is not None and p["a"].lower() not in entregados:
                copia = dict(m, atts=[dict(a) for a in atts], bcc=[], folder="inbox", unread=True, propio=dest is c, answered=False)
                for k in ("pid", "thread", "ruta", "alta", "_bt", "_bh", "_ext", "_tam"):
                    copia.pop(k, None)
                if dest.google():
                    previo = next((dest.msgs[dest.por_mid[x]] for x in reversed(refs) if x in dest.por_mid), None)
                    if previo:
                        copia["thread"] = previo["thread"]
                if dest is c and c.google():
                    continue                                 # Gmail no duplica lo que uno se envía a sí mismo
                dest.alta(copia)
                entregados.append(p["a"].lower())
        linea = {"ts": ahora, "account": c.address, "provider": c.provider, "key": clave, "from_name": m["from"]["n"], "to": para, "cc": cc, "bcc": cco, "subject": m["subject"],
                 "mid": mid, "irt": irt, "refs": refs, "text": m["text"], "html": m["html"], "atts": [{"name": a["name"], "mime": a["mime"], "size": a.get("size") or len(a["data"]), "sha256": hashlib.sha256(a["data"]).hexdigest() if "data" in a else "", "cid": a.get("cid", ""), "inline": bool(a.get("inline"))} for a in atts],
                 "reply": resp, "forward": reenv, "id": res["id"], "thread": res["thread"], "confirmed": confirmado, "delivered_local": entregados}
        with open(self.enviados, "a", encoding="utf-8") as f:
            f.write(json.dumps(linea, ensure_ascii=False) + "\n")
        c.diario[clave] = {"estado": "ok" if confirmado else "unknown", "res": res}
        c.stats["enviados"] += 1
        self.sucio.set()
        return res

    def falla(self, c, op, r, modo):
        """Aplica un fallo inyectado con `fail`."""
        envio = op == "send"
        nombre = modo["mode"]
        c.stats["fallos"] += 1
        if nombre in ("network", "send_lost"):
            if envio and r.get("key"):
                c.diario[str(r["key"])] = {"estado": "unknown", "res": None}
            raise Fallo("network", **({"sent": "unknown"} if envio else {}))
        if nombre == "send_unknown":
            self.op_send(c, r, confirmado=False)
            raise Fallo("network", sent="unknown")
        extra = {"sent": "no"} if envio else {}
        if nombre == "auth":
            raise Fallo("auth", **extra)
        if nombre == "limit":
            raise Fallo("limit", retry=int(modo.get("retry") or 30), **extra)
        if nombre == "busy":
            raise Fallo("busy", **extra)
        raise Fallo(str(modo.get("error") or "invalid"), **extra)       # send_no

    # ------------------------------------------------------------------ OAuth
    def oauth(self, r):
        op = r.get("op")
        ahora = time.monotonic()
        self.pendientes = {k: v for k, v in self.pendientes.items() if ahora - v[0] < 600}
        if op == "start":
            correo = str(r.get("email") or "").strip().lower()
            if not dir_ok(correo) or any(c.address == correo for c in self.de(IMAP)):
                raise Fallo("account")
            extra = [corto(str(s)) for s in (r.get("extra") or [])]
            if not self.apps.get(GOOGLE):
                raise Fallo("config")
            if any(s != "gmail.modify" or not self.apps[GOOGLE]["modify"] for s in extra):
                raise Fallo("scope")
            estado = secrets.token_urlsafe(32)                   # 43 caracteres seguros para URL
            if len(self.pendientes) >= 16:
                self.pendientes.pop(next(iter(self.pendientes)))
            self.pendientes[estado] = (ahora, str(r.get("session") or ""), correo, extra)
            return {"url": f"{self.origen}/crm/ajustes/correo/google/retorno?state={estado}&code=simulado"}
        if op == "finish":
            intento = self.pendientes.pop(str(r.get("state") or ""), None)
            if not intento or intento[1] != str(r.get("session") or "") or not r.get("code"):
                raise Fallo("state")
            if r.get("code") == "denegado":
                raise Fallo("auth")
            _, _, correo, extra = intento
            alcances = list(datos.LECTURA) + extra
            c = self.cuentas.get(correo) or self.retiradas.pop(correo, None)
            if c is None:
                conf = {"address": correo, "provider": "google", "name": correo.split("@")[0].replace(".", " ").title(), "scopes": alcances}
                c = Cuenta(conf, datos.buzon_pequeno(correo, conf["name"], time.time(), "google", self.args.seed), int(time.time() * 1000) % 10**9)
            c.state = "ok"
            c.scopes = sorted(set(c.scopes) | set(alcances), key=lambda s: (corto(s) != "gmail.readonly", corto(s) != "gmail.send", s))
            self.cuentas[correo] = c
            self.sucio.set()
            return {"address": correo, "scopes": c.scopes}
        if op == "disconnect":
            g = self.de("google")
            correo = str(r.get("account") or (g[0].address if g else "")).lower()
            c = self.cuentas.get(correo)
            if c is None or not c.google():
                raise Fallo("config" if not r.get("account") else "account")
            self.retiradas[correo] = self.cuentas.pop(correo)
            self.sucio.set()
            return {}
        raise Fallo("config")

    def aplicacion(self, canal, r):
        """La aplicación de Google o de Microsoft de la instalación: se guarda, se consulta y se quita. El secreto no vuelve."""
        marca = GOOGLE if canal == GOOGLE else "microsoft"
        app, suyas = self.apps.get(marca), self.de(GOOGLE) if marca == GOOGLE else []
        if r["op"] == "client_get":
            vuelta = "correo/google/retorno" if marca == GOOGLE else "integraciones/retorno"
            d = {"ready": bool(app), "id": app["id"] if app else "", "redirect": f"{self.origen}/crm/ajustes/{vuelta}", "accounts": len(suyas)}
            return dict(d, modify=bool(app and app["modify"])) if marca == GOOGLE else dict(d, tenant=app["tenant"] if app else "")
        otra = r["op"] == "client_drop"
        if not otra:
            ident, secreto = str(r.get("id") or "").strip(), str(r.get("secret") or "").strip()
            if not secreto and app and app["id"] == ident:
                secreto = app["secret"]
            if not re.fullmatch(FORMA_APP[marca], ident) or not re.fullmatch(r"[!-~]{8,200}", secreto):
                raise Fallo("invalid")
            otra = bool(app) and app["id"] != ident
            self.apps[marca] = {"id": ident, "secret": secreto, "modify": r.get("modify") is True, "tenant": str(r.get("tenant") or "") or "common"}
        else:
            self.apps.pop(marca, None)
        for c in suyas if otra else []:
            c.state = "reauth"                      # los permisos los dio Google a la otra aplicación
        self.sucio.set()
        return {}

    # ------------------------------------------- lo que atiende el operario de verdad
    def ajena(self, canal, r):
        """¿Es cosa del operario de buzones de verdad, si lo hay?"""
        if canal != IMAP or not self.args.detras or not isinstance(r, dict):
            return False
        return r.get("op") not in (*OPS, "remove") or str(r.get("account") or "").lower() not in {c.address for c in self.de(IMAP)}

    def detras(self, canal, r):
        res = proveedor.rpc(self.args.detras, r)
        if r.get("op") == "accounts" and res.get("ok"):
            res["accounts"] += self.atiende(canal, r)["accounts"]
        return res

    # ---------------------------------------------------------------- control
    def control(self, r):
        """Control de pruebas (`sim-control.sock`). LEEME:

        fail {account, mode, count=1, seconds=2, retry, error, ops?}  ·  deliver {account, message (o message.raw, base64 del original)}
        flag {account, pid, unread?, starred?}  ·  move {account, pid, folder}  ·  delete {account, pid}
        expire {account}  ·  revoke {account}  ·  scale {account, n}  ·  flush {account?}
        stats  ·  sent  ·  list {account, folder?, limit?}  ·  accounts  ·  reset  ·  ping
        """
        op = r.get("op")
        if op == "ping":
            return {"pid": os.getpid(), "since": self.arranque}
        if op == "reset":
            self.monta()
            return {}
        if op == "stats":
            return {"accounts": {c.address: dict(c.stats, messages=c.total(), synthetic=c.sint_n, unread=sum(m["unread"] for m in c.msgs.values()), seq=c.seq, pending=len(c.pend)) for c in self.cuentas.values()},
                    "rss_kb": rss_kb(), "uptime": int(time.time()) - self.arranque}
        if op == "sent":
            with open(self.enviados, encoding="utf-8") as f:
                filas = [json.loads(l) for l in f if l.strip()]
            cuenta = r.get("account")
            return {"sent": [x for x in filas if not cuenta or x["account"] == cuenta]}
        if op == "accounts":
            return {"accounts": [{"address": c.address, "provider": c.provider, "name": c.name, "state": c.state, "scopes": c.scopes, "folders": c.folders, "messages": c.total()} for c in self.cuentas.values()],
                    "disconnected": sorted(self.retiradas)}
        if op == "flush":
            for c in self.cuentas.values():
                if not r.get("account") or c.address == r["account"]:
                    c.pend = [(0, m) for _, m in c.pend]
                    self.vence(c)
            return {}
        c = self.cuentas.get(str(r.get("account") or "").lower())
        if c is None:
            raise Fallo("account")
        self.vence(c)
        self.sucio.set()
        if op == "fail":
            modo = r.get("mode")
            if modo not in MODOS:
                raise Fallo("invalid")
            if int(r.get("count", 1)) <= 0:
                c.fallos = []
                return {"queued": 0}
            c.fallos.append({"mode": modo, "count": int(r.get("count", 1)), "seconds": float(r.get("seconds", 2)), "retry": r.get("retry"), "error": r.get("error"), "ops": r.get("ops")})
            return {"queued": sum(f["count"] for f in c.fallos)}
        if op == "deliver":
            x = dict(r.get("message") or {})
            crudo = x.pop("raw", "")
            if crudo:
                x = dict(de_crudo(crudo), **x)
            ahora = int(time.time())
            de = (como_dirs(x.get("from")) or [{"n": "Remitente de prueba", "a": "remitente@pruebas.example"}])[0]
            atts = []
            for a in x.get("atts") or []:
                d = base64.b64decode(a["data"]) if a.get("data") else str(a.get("text", "")).encode("utf-8")
                atts.append({"name": str(a.get("name") or "adjunto.txt"), "mime": str(a.get("mime") or "text/plain"), "data": d, "cid": str(a.get("cid") or ""), "inline": bool(a.get("inline"))})
            mid = str(x.get("mid") or f"entrega-{secrets.token_hex(10)}@{de['a'].split('@')[-1]}").strip("<>")
            irt = str(x.get("irt") or "").strip("<>")
            refs = [str(v).strip("<>") for v in (x.get("refs") or ([irt] if irt else []))]
            carpeta = x.get("folder") or "inbox"
            if carpeta not in RUTAS:
                raise Fallo("invalid")
            if not c.google():
                c.ruta(carpeta, estricto=True)
            m = {"from": de, "to": como_dirs(x.get("to")) or [{"n": c.name, "a": c.address}], "cc": como_dirs(x.get("cc")), "bcc": [], "date": int(x.get("date") or ahora - int(x.get("hace") or 0)),
                 "subject": str(x.get("subject", "Mensaje de prueba")), "text": str(x.get("text", "Este es un mensaje de prueba inyectado en el simulador.")), "html": str(x.get("html") or ""), "atts": atts,
                 "mid": mid, "irt": irt, "refs": refs, "reply_to": str(x.get("reply_to") or ""), "categoria": str(x.get("categoria") or ""), "cabeceras": dict(x.get("cabeceras") or {}), "hilo": mid,
                 "crudo": crudo, "folder": carpeta, "unread": bool(x.get("unread", True)), "starred": bool(x.get("starred", False)), "answered": bool(x.get("answered", False)), "propio": de["a"].lower() == c.address}
            if c.google():
                previo = next((c.msgs[c.por_mid[v]] for v in reversed(refs) if v in c.por_mid), None)
                if x.get("thread"):
                    m["thread"] = str(x["thread"])
                elif previo:
                    m["thread"] = previo["thread"]
            pid = c.alta(m)
            return {"pid": pid, "thread": m["thread"], "mid": mid, "path": c.camino(m), "folder": m["folder"]}
        if op == "expire":
            c.epoch += 1
            c.suelo, c.log = c.seq, []
            return {"epoch": c.epoch}
        if op == "revoke":
            c.state = "reauth"
            return {}
        if op == "scale":
            n = max(0, int(r.get("n") or 0))
            c.sint_base = c.sint_base or self.ahora0
            c.sint_n += n
            c.epoch += 1                                    # los cursores anteriores caducan: la siguiente `sync` trae `reset`
            c.suelo, c.log = c.seq, []
            return {"synthetic": c.sint_n, "messages": c.total()}
        if op == "list":
            filas = [m for _, p in reversed(c.orden()) for m in [c.msgs[p]] if not r.get("folder") or m["folder"] == r["folder"]]
            filas = filas[: int(r.get("limit") or 100000)]
            return {"messages": [{"pid": m["pid"], "thread": m["thread"], "folder": m["folder"], "path": c.camino(m), "date": m["date"], "from": m["from"]["a"], "subject": m["subject"], "mid": m["mid"],
                                  "unread": m["unread"], "starred": m["starred"], "atts": [a["name"] for a in m["atts"]], "html": len(m["html"]), "text": len(m["text"])} for m in filas],
                    "total": c.total(), "synthetic": c.sint_n - len(c.sint_fuera)}
        m = c.busca(r.get("pid"), fijar=True)
        if m is None:
            raise Fallo("gone")
        if op == "flag":
            self.marca(c, m, r.get("unread"), r.get("starred"))
            return {"pid": m["pid"], "path": c.camino(m)}
        if op == "move":
            destino = r.get("folder")
            if destino not in RUTAS and destino not in CARPETAS:
                raise Fallo("invalid")
            if c.google():
                destino = CARPETAS.get(destino, destino)
            viejo, nuevo = self.mueve(c, m, destino)
            return {"pid": viejo, "new_pid": nuevo, "path": c.camino(m), "folder": m["folder"]}
        if op == "delete":
            c.baja(m["pid"])
            c.anota("gone", m["pid"])
            return {"pid": m["pid"]}
        raise Fallo("invalid")

    # ------------------------------------------------------------- despacho
    def atiende(self, canal, r):
        if not isinstance(r, dict) or not isinstance(r.get("op"), str):
            raise Fallo("invalid")
        if canal == "control":
            with self.lock:
                return self.control(r)
        op = r["op"]
        with self.lock:
            if r.get("v") != 2:
                raise Fallo("invalid")
            if op in ("client_get", "client_set", "client_drop"):
                return self.aplicacion(canal, r)
            if op == "accounts":
                return {"accounts": [{"address": c.address, "state": c.state, "scopes": list(c.scopes), "caps": dict(c.caps(), **({"send_attachments": False} if c.address in self.args.no_attach else {})), "name": c.name} for c in self.de(canal)]}
            if op in ("start", "finish", "disconnect"):
                if canal != GOOGLE:
                    raise Fallo("unsupported")
                return self.oauth(r)
            if op == "remove" and canal == IMAP:
                correo = str(r.get("account") or "").lower()
                if correo not in {c.address for c in self.de(IMAP)}:
                    raise Fallo("account")
                self.retiradas[correo] = self.cuentas.pop(correo)
                self.sucio.set()
                return {}
            if op not in OPS:
                raise Fallo("invalid")
            c = self.cuentas.get(str(r.get("account") or "").lower())
            if c is None or c.provider != canal:
                raise Fallo("account", **({"sent": "no"} if op == "send" else {}))
            c.stats[op] += 1
            self.vence(c)
            if op == "send":
                previo = self.duplicado(c, r)
                if previo:
                    return previo
            if c.state != "ok":
                raise Fallo("auth", **({"sent": "no"} if op == "send" else {}))
            modo = None
            for f in c.fallos:
                if (f["mode"].startswith("send_") and op != "send") or (f.get("ops") and op not in f["ops"]):
                    continue
                f["count"] -= 1
                modo = f
                break
            c.fallos = [f for f in c.fallos if f["count"] > 0]
        if modo and modo["mode"] == "slow":
            time.sleep(modo["seconds"])
            modo = None
        with self.lock:
            if modo:
                return self.falla(c, op, r, modo)
            return getattr(self, "op_" + op)(c, r)


def rss_kb():
    try:
        with open("/proc/self/status") as f:
            return {l.split(":")[0]: int(l.split()[1]) for l in f if l.startswith(("VmRSS", "VmHWM"))}
    except OSError:
        return {}


class Manejador(socketserver.BaseRequestHandler):
    def handle(self):
        s = self.request
        s.settimeout(30)
        trozos, total = [], 0
        try:
            while True:
                b = s.recv(1 << 16)
                if not b:
                    break
                trozos.append(b)
                total += len(b)
                if total > MAX_PETICION:
                    raise Fallo("large")
            try:
                r = json.loads(b"".join(trozos))
            except ValueError:
                raise Fallo("invalid") from None
            sim, canal = self.server.sim, self.server.canal
            res = sim.detras(canal, r) if sim.ajena(canal, r) else {"ok": True, **(sim.atiende(canal, r) or {})}
        except Fallo as e:
            res = {"ok": False, "error": e.codigo, **e.extra}
        except OSError:
            return
        except (ValueError, TypeError, AttributeError) as e:    # petición mal formada (tipos inesperados)
            res = {"ok": False, "error": "invalid", "simulator": f"{type(e).__name__}: {e}"}
        except Exception as e:                              # un error del simulador no debe parecer un error del CRM
            res = {"ok": False, "error": "network", "simulator": f"{type(e).__name__}: {e}"}
            sys.stderr.write(f"simulador: {type(e).__name__}: {e}\n")
        try:
            s.sendall(json.dumps(res, ensure_ascii=False).encode("utf-8"))
        except OSError:
            pass


class Servidor(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True
    request_queue_size = 64


def main():
    p = argparse.ArgumentParser(description="Simulador de proveedores de correo (IMAP y Gmail ficticios). No envía nada real.")
    p.add_argument("--run", required=True, help="directorio de sim-control.sock y enviados.jsonl")
    p.add_argument("--google", required=True, help="directorio de google.sock")
    p.add_argument("--buzones", required=True, help="directorio de buzones.sock")
    p.add_argument("--detras", default="", help="socket del operario de buzones de verdad, para lo que no es de una cuenta simulada")
    p.add_argument("--config", help="JSON con las cuentas: {\"cuentas\":[{address, provider, name, scopes|folders, buzon}]}")
    p.add_argument("--state", help="archivo JSON donde se conserva el estado entre arranques")
    p.add_argument("--seed", type=int, default=datos.SEMILLA)
    p.add_argument("--quota-first",action="store_true")
    p.add_argument("--app-google", choices=("lectura", "modificar"), default="", help="empezar con la aplicación de Google ya puesta, y con qué permisos")
    p.add_argument("--gmail-mid", action="store_true", help="Google cambia el Message-ID de lo que envía")
    p.add_argument("--no-attach", action="append", default=[], metavar="DIRECCIÓN", help="cuenta que solo envía texto, sin adjuntos")
    p.add_argument("--imap-mid", action="store_true", help="el servidor IMAP cambia el Message-ID de lo que envía")
    p.add_argument("--imap-check", action="store_true", help="los buzones «imap» saben decir si salió un envío; sin esto se portan como uno POP3")
    p.add_argument("--sent-delay", type=float, default=2.0, help="segundos que tarda en aparecer la copia en INBOX.Sent (IMAP)")
    p.add_argument("--page-bytes", type=int, default=4 * KB * KB, help="tope orientativo de cuerpos por página de sync")
    args = p.parse_args()
    for d in (args.run, args.google, args.buzones):
        os.makedirs(d, exist_ok=True)
    sim = Simulador(args)
    servidores, rutas = [], []
    for canal, ruta in ((IMAP, sim.bdir / "buzones.sock"), (GOOGLE, sim.gdir / "google.sock"), ("control", sim.run / "sim-control.sock")):
        ruta.unlink(missing_ok=True)
        srv = Servidor(str(ruta), Manejador)
        srv.sim, srv.canal = sim, canal
        os.chmod(ruta, 0o666)
        threading.Thread(target=srv.serve_forever, kwargs={"poll_interval": 0.1}, daemon=True).start()
        servidores.append(srv)
        rutas.append(ruta)
    fin = threading.Event()
    for senal in (signal.SIGTERM, signal.SIGINT):
        signal.signal(senal, lambda *_: fin.set())
    print("listo", flush=True)
    while not fin.wait(1.0):
        if sim.sucio.is_set():
            sim.guarda()
    for srv in servidores:
        srv.shutdown()
        srv.server_close()
    for ruta in rutas:
        ruta.unlink(missing_ok=True)
    sim.guarda()
    return 0


if __name__ == "__main__":
    sys.exit(main())
