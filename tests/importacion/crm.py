"""Banco de pruebas de la importación y exportación.

Levanta una instancia aislada del CRM en un directorio temporal, da de alta a los
usuarios de prueba con su segundo factor y ofrece un cliente HTTP mínimo sobre el
socket de la aplicación. Todos los datos son ficticios.
"""
import base64, hashlib, hmac, html, http.client, json, os, pathlib, re, shutil, socket, struct, subprocess, sys, tempfile, time, urllib.parse, uuid

RAIZ = pathlib.Path(__file__).resolve().parents[2]
sys.path.insert(0, str(RAIZ / "tests"))
import acceso  # noqa: E402

ARCHIVOS = pathlib.Path(__file__).resolve().parent / "archivos"
OWNER = "direccion@example.com"
REP = "lucia@example.com"
ORIGIN = "https://prueba.example"

# Las fechas de las pruebas, con el mismo horario que las instancias: si no, entre las once
# de la noche y la una (UTC) «hoy» no es el mismo día para la prueba y para el CRM.
os.environ["TZ"] = "Europe/Madrid"
time.tzset()


class _Conn(http.client.HTTPConnection):
    def __init__(self, path):
        super().__init__("localhost", timeout=120)
        self._path = path

    def connect(self):
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.settimeout(120)
        s.connect(self._path)
        self.sock = s


def otp(seed, offset=0):
    key = base64.b32decode(seed)
    mac = hmac.new(key, struct.pack(">Q", int(time.time() // 30) + offset), hashlib.sha1).digest()
    i = mac[-1] & 15
    return "%06d" % ((int.from_bytes(mac[i : i + 4], "big") & 0x7FFFFFFF) % 1000000)


class Respuesta:
    def __init__(self, status, headers, body):
        self.status, self.headers, self.raw = status, headers, body

    @property
    def text(self):
        return self.raw.decode("utf-8", "replace")

    @property
    def location(self):
        loc = self.headers.get("location", "")
        return loc[4:] if loc.startswith("/crm") else loc


class Crm:
    def __init__(self, exe=None, dir=None, env=None, memoria=None):
        self.memoria, self.unidad = memoria, None
        self.exe = str(exe or os.environ.get("BIN") or RAIZ / "target/release/pulsepyme")
        self.own = dir is None
        self.dir = dir or tempfile.mkdtemp(prefix="pul-import-")
        self.sock = self.dir + "/web.sock"
        self.extra = env or {}
        self.sessions, self.seeds = {}, {}
        # Con este enlace se estrena la instalación: lo gasta la primera persona que se da de alta.
        self.llave, self.setup = acceso.enlace()
        self.proc = None
        for name in ("pulsepyme-totp", "pulsepyme-agents"):
            p = pathlib.Path(self.dir, name)
            if not p.exists():
                p.write_bytes(os.urandom(32))

    # ── proceso ──
    def env(self):
        return dict(
            PATH="/usr/bin:/bin", HOME="/nonexistent", CRM_PUSH_PUBLIC="test", CRM_SIGNING="1", CRM_MCP_ORIGIN="https://mcp.example.org",
            TZ="Europe/Madrid", CREDENTIALS_DIRECTORY=self.dir, CRM_RUN=self.dir, CRM_GOOGLE_DIR=self.dir + "/google", CRM_BUZONES_DIR=self.dir + "/imap",
            CRM_ORIGIN=ORIGIN, CRM_SETUP=self.setup,
        ) | self.extra

    def start(self):
        sock = pathlib.Path(self.sock)
        # El de las copias se abre después que el de la web: quien pida una nada más arrancar
        # tiene que encontrarlo.
        listos = [sock, sock.with_name("admin.sock")]
        for p in listos:
            p.unlink(missing_ok=True)
        cmd = [self.exe, "serve"]
        if self.memoria:
            # Mismo tope de memoria que el servicio real, en un ámbito de systemd propio y efímero.
            self.unidad = f"pul-import-prueba-{os.getpid()}-{int(time.time() * 1000) % 100000}"
            cmd = ["systemd-run", "--scope", "--quiet", "--collect", "--unit", self.unidad, "-p", f"MemoryMax={self.memoria}", "-p", "MemorySwapMax=0"] + cmd
        self.log = open(pathlib.Path(self.dir, "salida.log"), "ab")
        self.proc = subprocess.Popen(cmd, cwd=self.dir, env=self.env(), stdout=self.log, stderr=self.log)
        for _ in range(100):
            if all(p.exists() for p in listos):
                break
            time.sleep(0.05)
        else:
            raise RuntimeError("la instancia de prueba no arranca")
        return self

    def registro(self):
        """Todo lo que la instancia ha escrito en su registro."""
        self.log.flush()
        return open(os.path.join(self.dir, "salida.log"), encoding="utf-8", errors="replace").read()

    def grupo(self, archivo):
        """Lee un contador del grupo de control de la instancia (memory.peak, memory.events…)."""
        try:
            return open(f"/sys/fs/cgroup/system.slice/{self.unidad}.scope/{archivo}").read().strip()
        except OSError:
            return ""

    def pid(self):
        """PID del binario (bajo unshare es el propio proceso tras exec)."""
        return self.proc.pid

    def stop(self):
        if self.proc:
            self.proc.terminate()
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()
            self.proc = None

    def close(self):
        self.stop()
        if self.own:
            shutil.rmtree(self.dir, ignore_errors=True)

    def __enter__(self):
        return self.start()

    def __exit__(self, *a):
        self.close()

    # ── HTTP ──
    def req(self, method, path, body=None, ctype=None, who=OWNER, origin=ORIGIN, cookie=None, headers=None):
        c = _Conn(self.sock)
        h = {"tailscale-user-login": who, "cookie": self.sessions.get(who, "") if cookie is None else cookie, "accept": "text/html"}
        if method == "POST":
            h["cookie"] = acceso.aparte(h["cookie"], self)
            if origin:
                h["origin"] = origin
            h["content-type"] = ctype or "application/x-www-form-urlencoded"
        h.update(headers or {})
        try:
            c.request(method, "/crm" + path, body=body, headers=h)
        except (BrokenPipeError, ConnectionResetError):
            # El servidor puede contestar (p. ej. con un 403) sin esperar al cuerpo y cerrar:
            # como hace un navegador, se lee la respuesta, que ya está en el socket.
            pass
        r = c.getresponse()
        data = r.read()
        c.close()
        return Respuesta(r.status, acceso.cabeceras(r.getheaders()), data)

    def get(self, path, **kw):
        return self.req("GET", path, **kw)

    def post(self, path, data=(), **kw):
        if isinstance(data, dict):
            data = list(data.items())
        return self.req("POST", path, urllib.parse.urlencode(data, doseq=True), **kw)

    def follow(self, path, limit=4000, **kw):
        """GET siguiendo redirecciones y páginas de progreso (cabecera Refresh)."""
        for _ in range(limit):
            r = self.get(path, **kw)
            if r.status in (302, 303) and r.location:
                path = r.location
                continue
            if "refresh" in r.headers:
                m = re.search(r"url=(\S+)", r.headers["refresh"])
                if m:
                    path = m.group(1)[4:] if m.group(1).startswith("/crm") else m.group(1)
                time.sleep(0.1)
                continue
            r.path = path
            return r
        raise RuntimeError("demasiadas redirecciones en " + path)

    def upload(self, kind, file, name=None, raw=None, **kw):
        b = uuid.uuid4().hex
        raw = pathlib.Path(file).read_bytes() if raw is None else raw
        name = name or os.path.basename(str(file))
        body = (f'--{b}\r\nContent-Disposition: form-data; name="archivo"; filename="{name}"\r\nContent-Type: application/octet-stream\r\n\r\n').encode() + raw + f"\r\n--{b}--\r\n".encode()
        r = self.req("POST", f"/datos/importar?tipo={kind}", body, f"multipart/form-data; boundary={b}", **kw)
        m = re.search(r"/datos/i/([0-9a-f]+)/", r.location)
        r.id = m.group(1) if m else None
        return r

    # ── acceso ──
    def puerta(self, who):
        """Las peticiones de quien todavía no ha entrado."""
        return lambda ruta, datos: self.get(ruta, who=who, cookie="") if datos is None else self.post(ruta, datos, who=who, cookie="")

    def enroll(self, who):
        puerta = self.puerta(who)
        if not self.seeds and puerta("/unirse/" + self.llave, None).status == 200:
            r, seed = acceso.estrenar(puerta, self.llave, who, otp, nombre="Dirección")
        else:
            r, seed = acceso.alta(puerta, otp)
        self.sessions[who] = acceso.sesion(r)
        assert seed and self.sessions[who], f"no se ha podido dar de alta a {who}: {r.status}"
        self.seeds[who] = seed
        return seed

    def comercial(self, who, sesion=True):
        """La propietaria da de alta a una persona con el perfil Comercial, que después entra."""
        r = self.post("/ajustes/equipo/usuarios", dict(op="crear", login=who, nombre=who.split("@")[0].capitalize(), rol="comercial", modo="activar"), who=OWNER)
        assert r.status == 303, f"no se ha podido crear a {who}: {r.status}"
        if sesion:
            self.enroll(who)

    def login(self, who):
        """Nueva sesión tras reiniciar: usa la ventana siguiente para no repetir código."""
        for offset in (1, 0, 2):
            cookie = acceso.sesion(acceso.entrar(self.puerta(who), who, lambda: otp(self.seeds[who], offset)))
            if cookie:
                self.sessions[who] = cookie
                return
        raise RuntimeError("no se pudo iniciar sesión de nuevo")

    def restart(self):
        self.stop()
        self.start()
        for who in list(self.seeds):
            self.login(who)

    # ── datos ficticios ──
    def seed(self, rich=True):
        o = self.post
        ok = lambda r: r.status == 303 or (_ for _ in ()).throw(AssertionError(f"siembra: {r.status} {r.text[:200]}"))
        self.enroll(OWNER)
        ok(o("/ajustes/empresa", dict(name="PulsePyme", legal="Estudio Demo S.L.", tax="12345678Z", address="Calle de la Prueba 1, 28001 Madrid", site="", sender="")))
        self.comercial(REP)
        for text, price in [("Página web corporativa", "1200"), ("Tienda online", "2400"), ("Mantenimiento mensual", "60")]:
            ok(o("/guardar", dict(op="producto", text=text, price=price, rate=21)))
        people = [
            ("Marta Ferrer", "Clínica Dental Sonrisa", "marta@clinicasonrisa.example", "600 111 222", "Cliente"),
            ("Jordi Puig", "Talleres Puig e Hijos", "jordi@tallerespuig.example", "600 222 333", "Cliente"),
            ("Lucía Navarro", "Navarro Abogados", "lucia@navarroabogados.example", "600 333 444", "Oportunidad"),
            ("Andrés Molina", "Restaurante La Brasa", "andres@labrasa.example", "600 444 555", "Oportunidad"),
            ("Carmen Ortiz", "Floristería Ortiz", "carmen@floristeriaortiz.example", "600 555 666", "Lead"),
            ("Pablo Serrano", "Gimnasio Impulso", "pablo@gimnasioimpulso.example", "", "Lead"),
        ]
        for i, (name, company, email, phone, stage) in enumerate(people):
            ok(o("/guardar", dict(op="alta", name=name, company=company, email=email, phone=phone)))
            if stage != "Lead":
                ok(o("/guardar", dict(op="fase", id=i + 1, stage=stage)))
        if not rich:
            return self

        def quote(id, index, lines, states):
            first, *rest = lines
            ok(o("/guardar", dict(op="presupuesto", id=id, index=0, text=first[0], qty=first[1], price=first[2], rate=21)))
            for l in rest:
                ok(o("/guardar", dict(op="linea", id=id, index=index, text=l[0], qty=l[1], price=l[2], rate=21)))
            for status in states:
                ok(o("/guardar", dict(op="estado", id=id, index=index, status=status)))

        quote(1, 0, [("Página web corporativa", 1, "1200"), ("Mantenimiento mensual", 12, "60")], ["Enviado", "Aceptado"])
        quote(2, 0, [("Tienda online de recambios", 1, "2400")], ["Enviado", "Aceptado"])
        quote(3, 0, [("Página web corporativa", 1, "1200")], ["Enviado"])
        day = lambda n: time.strftime("%Y-%m-%d", time.localtime(time.time() + n * 86400))
        # El día con el que el CRM fecha los presupuestos.
        today = re.search(r"name=date min='([^']+)'", self.get("").text)[1]
        ok(o("/guardar", dict(op="tarea", id=3, text="Llamar para resolver dudas del presupuesto", date=day(0))))
        ok(o("/guardar", dict(op="asignar", id=5, name=REP)))
        ok(o("/guardar", dict(op="asignar", id=6, name=REP)))
        ok(o("/mando", dict(op="invoice", key="P-0001-001", value="F-2026-014", date=today)))
        ok(o("/mando", dict(op="payment", key="P-0001-001", value="F-2026-014", payment="Pendiente", due=day(15))))
        ok(o("/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=0, amount="1161,60", note="Transferencia · primer 50 %", op="pay")))
        rev = lambda: re.search(r"name=rev value='([^']*)'", self.get("/facturas/P-0002-001").text)[1]
        ok(o("/facturas/P-0002-001", dict(rev=rev(), op="draft", name="Talleres Puig e Hijos S.L.", tax="12345678Z", address="Polígono Industrial Norte 4, 08201 Sabadell", operation=today, withheld="0")))
        ok(o("/facturas/P-0002-001", dict(rev=rev(), op="register", reference="F-2026-015", date=today, due=day(30), amount="2904", confirm="yes")))
        prev = lambda key: int((re.search(r"name=rev value=(\d+)", self.get("/proyectos?open=" + key).text) or [0, 0])[1])
        for task in ["Arquitectura y contenidos", "Diseño de la página de inicio"]:
            ok(o("/proyectos", dict(key="P-0001-001", rev=prev("P-0001-001"), task=task)))
        ok(o("/proyectos", dict(op="create", key="", rev=0, back="card", title="Plantilla de propuestas", tag="Interno", priority=1, phase=1, start=day(-4), due=day(12), brief="Unificar el formato.", client=0, assigned="")))
        return self


# ── lectura de páginas ──
def main_html(s):
    m = re.search(r"<main[^>]*>(.*?)</main>", s, re.S)
    return m.group(1) if m else s


def attr(a, name):
    m = re.search(r"(?:^|\s)" + name + r"=(?:\"([^\"]*)\"|'([^']*)'|([^\s>]*))", a)
    if not m:
        return None
    return html.unescape(next(x for x in m.groups() if x is not None))


def text(s):
    """Texto legible de la zona principal de una página."""
    s = main_html(s)
    s = re.sub(r"<svg.*?</svg>", "", s, flags=re.S)

    def chosen(m):
        opts = re.findall(r"<option([^>]*)>([^<]*)", m.group(0))
        sel = [t for a, t in opts if re.search(r"\sselected\b", a)] or [t for a, t in opts[:1]]
        return " [" + html.unescape("|".join(sel)).strip() + "] "

    s = re.sub(r"<select.*?</select>", chosen, s, flags=re.S)
    s = re.sub(r"<(br|/p|/div|/li|/tr|/h1|/h2|/h3|/article|/label|/a|/summary|/small|/td|/th|/button|/dd|/dt)[^>]*>", "\n", s)
    s = re.sub(r"<input[^>]*type=.?hidden[^>]*>", "", s)
    s = re.sub(r"<input[^>]*type=.?checkbox[^>]*>", lambda m: "[x] " if re.search(r"\schecked\b", m.group(0)) else "[ ] ", s)
    s = re.sub(r"<input([^>]*)>", lambda m: " {" + (attr(m.group(1), "value") or "") + "} ", s)
    s = re.sub(r"<textarea[^>]*>(.*?)</textarea>", r" {\1} ", s, flags=re.S)
    s = re.sub(r"<[^>]+>", " ", s)
    s = html.unescape(s)
    return "\n".join(re.sub(r"\s+", " ", l).strip() for l in s.split("\n") if l.strip())


def forms(s):
    out = []
    for m in re.finditer(r"<form([^>]*)>(.*?)</form>", main_html(s), re.S):
        attrs, body = m.group(1), m.group(2)
        act = attr(attrs, "action") or ""
        data, buttons = [], []
        for el in re.finditer(r"<(input|select|textarea|button)([^>]*)>(.*?)(?=<input|<select|<textarea|<button|$)", body, re.S):
            tag, a, rest = el.group(1), el.group(2), el.group(3)
            name = attr(a, "name")
            if tag == "button":
                buttons.append((name, attr(a, "value"), attr(a, "formaction")))
                continue
            if not name:
                continue
            val = attr(a, "value") or ""
            if tag == "input":
                ty = attr(a, "type") or "text"
                if ty in ("checkbox", "radio"):
                    if re.search(r"\schecked\b", a):
                        data.append((name, val or "on"))
                elif ty not in ("submit", "file"):
                    data.append((name, val))
            elif tag == "select":
                opts = re.findall(r"<option([^>]*)>", rest.split("</select>")[0])
                sel = [o for o in opts if re.search(r"\sselected\b", o)]
                pick = sel[0] if sel else (opts[0] if opts else "")
                data.append((name, attr(pick, "value") or ""))
            elif tag == "textarea":
                data.append((name, html.unescape(rest.split("</textarea>")[0])))
        out.append({"action": act[4:] if act.startswith("/crm") else act, "data": data, "buttons": buttons, "html": body})
    return out


def form(s, ends):
    return next(f for f in forms(s) if f["action"].endswith(ends))


def setv(data, **kw):
    d = [(k, v) for k, v in data if k not in kw]
    for k, v in kw.items():
        if v is None:
            continue
        d += [(k, x) for x in v] if isinstance(v, (list, tuple)) else [(k, v)]
    return d


CONTADORES = ("Filas detectadas", "Por decidir", "Con errores", "Nuevos", "Se actualizarán", "Duplicados", "Excluidas")


def summary(s):
    """Contadores del paso de revisión, por su etiqueta."""
    t = text(s)
    out = {}
    for k in CONTADORES:
        m = re.search(r"^" + re.escape(k) + r" ([\d.]+)$", t, re.M)
        if m:
            out[k] = int(m.group(1).replace(".", ""))
    # Cada fila está en un grupo y solo en uno, y las pestañas dicen las mismas cuentas que las cifras.
    if len(out) == len(CONTADORES):
        assert out["Filas detectadas"] == sum(out[k] for k in CONTADORES[1:]), out
        pestanas = {k: int(n.replace(".", "")) for k, n in re.findall(r"<a href='[^']*/revisar[^']*'[^>]*>([^<]+) <b>([\d.]+)</b></a>", s)}
        assert all(pestanas[k] == out[k] for k in CONTADORES[1:]) and pestanas["Todas"] == out["Filas detectadas"], (pestanas, out)
    return out


class Asistente:
    """Recorre el asistente de importación paso a paso."""

    def __init__(self, crm, who=OWNER):
        self.c, self.who, self.id = crm, who, None

    def subir(self, kind, file, name=None, raw=None):
        r = self.c.upload(kind, file, name, raw, who=self.who)
        self.id = r.id
        self.base = f"/datos/i/{self.id}"
        return r

    def pagina(self, paso, extra=""):
        return self.c.follow(f"{self.base}/{paso}{extra}", who=self.who)

    def archivo(self, **kw):
        d = self.c.get(self.base + "/archivo", who=self.who).text
        f = form(d, "/archivo")
        kw.setdefault("op", "seguir")
        r = self.c.post(f["action"], setv(f["data"], **kw), who=self.who)
        return self.c.follow(r.location, who=self.who)

    def columnas(self, visto=True, **kw):
        d = self.c.get(self.base + "/columnas", who=self.who).text
        f = form(d, "/columnas")
        kw.setdefault("op", "seguir")
        r = self.c.post(f["action"], setv(f["data"], visto="1" if visto else None, **kw), who=self.who)
        return self.c.follow(r.location, who=self.who)

    def mapa(self):
        d = self.c.get(self.base + "/columnas", who=self.who).text
        return dict(x for x in form(d, "/columnas")["data"] if re.fullmatch(r"c\d+", x[0]))

    def revisar(self, data):
        r = self.c.post(self.base + "/revisar", data, who=self.who)
        return self.c.follow(r.location, who=self.who)

    def hasta_revisar(self, kind, file, archivo=None, columnas=None, **kw):
        r = self.subir(kind, file, **kw)
        assert self.id, f"la subida no creó borrador: {r.status} {text(r.text)[:300]}"
        self.archivo(**(archivo or {}))
        r = self.columnas(**(columnas or {}))
        assert r.path.endswith("/revisar"), "no se llegó a la revisión: " + text(r.text)[:700]
        return r

    def confirmar(self, repetir=False, confirmo=True):
        r = self.pagina("confirmar")
        if not r.path.endswith("/confirmar"):
            return r
        f = form(r.text, "/confirmar")
        p = self.c.post(f["action"], setv(f["data"], confirmo="1" if confirmo else None, repetir="1" if repetir else None), who=self.who)
        return self.c.follow(p.location, who=self.who)

    def cancelar(self):
        return self.c.post(self.base + "/cancelar", who=self.who)


# ── archivos ──
import csv as _csv, io as _io, zipfile as _zip


def leer_csv(raw):
    """Filas de un CSV nuestro: BOM, punto y coma y CRLF."""
    t = raw.decode("utf-8-sig") if isinstance(raw, bytes) else raw
    rows = list(_csv.reader(_io.StringIO(t), delimiter=";"))
    return rows[0], [dict(zip(rows[0], r)) for r in rows[1:]]


class Libro:
    """Lector mínimo de XLSX (ZIP + XML) para comprobar las hojas generadas."""

    def __init__(self, raw):
        self.zip = _zip.ZipFile(_io.BytesIO(raw))
        self.names = self.zip.namelist()
        wb = self.xml("xl/workbook.xml")
        rels = dict(re.findall(r'<Relationship Id="([^"]+)"[^>]*Target="([^"]+)"', self.xml("xl/_rels/workbook.xml.rels")))
        rels.update({k: v for v, k in re.findall(r'<Relationship[^>]*Target="([^"]+)"[^>]*Id="([^"]+)"', self.xml("xl/_rels/workbook.xml.rels"))})
        self.sheets = {}
        for name, rid in re.findall(r'<sheet name="([^"]+)"[^>]*r:id="([^"]+)"', wb):
            target = rels[rid].lstrip("/")
            self.sheets[html.unescape(name)] = target if target.startswith("xl/") else "xl/" + target
        self.strings = []
        if "xl/sharedStrings.xml" in self.names:
            for si in re.findall(r"<si>(.*?)</si>", self.xml("xl/sharedStrings.xml"), re.S):
                self.strings.append(html.unescape("".join(re.findall(r"<t[^>]*>(.*?)</t>", si, re.S))))

    def xml(self, name):
        return self.zip.read(name).decode("utf-8")

    def hoja(self, name):
        return self.xml(self.sheets[name])

    def filas(self, name):
        out = []
        for row in re.findall(r"<row[^>]*>(.*?)</row>", self.hoja(name), re.S):
            cells = {}
            for a, body in re.findall(r"<c ([^>]*?)(?:/>|>(.*?)</c>)", row, re.S):
                ref = re.search(r'r="([A-Z]+)\d+"', a)[1]
                col = 0
                for ch in ref:
                    col = col * 26 + ord(ch) - 64
                t = re.search(r't="(\w+)"', a)
                v = re.search(r"<v>(.*?)</v>", body or "", re.S)
                if t and t[1] == "s" and v:
                    val = self.strings[int(v[1])]
                elif t and t[1] == "inlineStr":
                    val = html.unescape("".join(re.findall(r"<t[^>]*>(.*?)</t>", body, re.S)))
                else:
                    val = html.unescape(v[1]) if v else ""
                cells[col] = val
            out.append([cells.get(i, "") for i in range(1, max(cells, default=0) + 1)])
        return out

    def formulas(self):
        return sum(len(re.findall(r"<f[ >]", self.xml(p))) for p in self.sheets.values())
