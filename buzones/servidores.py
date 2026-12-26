"""Servidores de correo simulados (IMAP, SMTP, POP3 y tokens de Microsoft) para probar el operario de buzones.

Todo es ficticio y local: solo se escucha en 127.0.0.1 (puertos efímeros) y en sockets Unix dentro de --dir. No
se resuelve ni se contacta ningún nombre real: el operario de pruebas recibe por código un resolutor y un conector
que llevan «imap.hostinger.com», «outlook.office365.com», etc. a estos servidores, con una CA creada al vuelo.

    python3 servidores.py --dir D [--origen https://crm.ejemplo] [--sin-microsoft] [--url-real] [--sin-operario]

      D/buzones.sock            operario completo de pruebas (CRM_BUZONES_DIR=D)
      D/buzones-control.sock    control del simulador: una petición JSON por conexión, como el operario
      D/buzones-enviados.jsonl  lo aceptado por el SMTP simulado (sobre, cabeceras y texto)
      D/buzones-operario.log    stderr del operario

NOMBRES. Los servidores del catálogo proveedores.json, más cualquier «*.proveedor.example» (tipo Dovecot). Una
etiqueta del nombre cambia el comportamiento sin usar el control:
  gmail outlook antiguo condstore sinuidl     otro tipo de servidor (carpetas virtuales, sin QRESYNC, sin MOVE ni UIDPLUS, solo CONDSTORE, POP3 sin UIDL)
  caducado ajeno autofirmado            certificado caducado, de otro nombre o sin CA
  sintls inyeccion                      no ofrece STARTTLS (ni TLS en los puertos cifrados) · inyecta texto antes de TLS
  lento caido inexistente interno       no contesta (12 s) · rechaza la conexión · el nombre no existe · resuelve a 10.0.0.5
Por ejemplo: caducado.proveedor.example, imap.antiguo.proveedor.example.
MX para `detect`: empresa-hostinger.example, empresa-google.example, empresa-microsoft.example, empresa-propia.example.

BUZONES. Cualquier dirección entra con la contraseña `clave-ficticia-1234`: el buzón se crea en ese momento con 40
mensajes. Con `crear` o `scale` se eligen contraseña, tipo y tamaño. En outlook.office365.com la contraseña se
rechaza (como en la realidad): se entra con OAuth. Si el destinatario de un envío es un buzón simulado, lo recibe.

CONTROL. {"op":…} → {"ok":true,…} o {"ok":false,"error":"motivo"}. `folder` admite la ruta o la función (inbox sent
drafts archive spam trash; por defecto inbox). Los mensajes se eligen con `uid` (número o lista), `mid`, `ultimos`:n
(los más recientes) o `todos`:true.
  ping                                                 → {pid, operario}
  cuentas                                              → buzones, con sus carpetas, UIDVALIDITY y recuentos
  crear       email, clave?, perfil? (dovecot gmail outlook antiguo condstore), mensajes?, alias? [dir], usuario?, uidl?,
              guarda_enviados?, retardo? (s que tarda en guardarlos)
  scale       email, total, + los de crear             buzón de `total` mensajes calculados por índice (hasta 100.000 o más)
  deliver     email, folder?, n?, from?, from_name?, to?, cc?, subject?, text?, html?, atts? [{name,mime,data(base64)|size}],
              mid?, irt?, refs?, date?, seen?, raw? (base64 del mensaje entero)     → {uids, pids, mids}
  flag        email, folder?, selección, seen?, flagged?, answered?
  move        email, folder?, selección, to             (como si se moviera desde otro programa)
  delete      email, folder?, selección                 eliminación definitiva en el servidor
  carpeta     email, folder, accion: crear | borrar | vaciar | renombrar (to), uso? (\\Sent…)
  uidvalidity email, folder?, valor?                    renumera la carpeta
  password    email, clave                              cambia la contraseña en el servidor
  token       email, accion: revocar | caducar          autorizaciones de Microsoft de ese buzón
  autorizar   url, email?                               consentimiento simulado: → {retorno, code, state}
  enviados    desde?                                    → {total, enviados:[{host,user,from,to,headers,text,size,at}]}
  fail        fallo, email?, host?, veces? (0 = hasta quitarlo), …     activa un fallo; fallo:"" los quita todos
  stats                                                 órdenes recibidas, conexiones, violaciones, memoria del operario
  operario    accion: parar | matar | arrancar
FALLOS: auth · desactivado · limite · dns · caido · timeout · corte_tls {reset?} (cierra durante el saludo TLS) · latencia {ms} · saludo_limite · preauth
  IMAP: corte_fetch {tras} · corte_orden {orden} · enorme · sinfin · basura · muchas · search_vacio · search_parcial ·
        exists_cero · vanished_falso (dice que ha desaparecido todo) · fetch_vacio · carpeta_no {folder} · fetch_no {uid, cabeceras?} (el servidor se niega a entregar ese mensaje)
  SMTP: smtp {fase: saludo ehlo auth mail rcpt data fin, codigo, texto?, destino?} · corte_contenido · corte_data {aceptado}
  POP3: pop_corte {tras}      Microsoft: token {error, estado?}
"""
import argparse, base64, contextlib, datetime, email.policy, functools, hashlib, json, os, re, secrets, signal, socket, socketserver
import ssl, struct, subprocess, sys, threading, time, zlib
from array import array
from bisect import bisect_left
from collections import Counter
from email.message import EmailMessage
from email.parser import BytesParser
from email.utils import formatdate
from pathlib import Path
from urllib.parse import parse_qs, urlencode, urlsplit

AQUI = Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
sys.path.insert(1, str(AQUI.parent/"tests"/"correo"))
import conector                                         # noqa: E402  (analizador, UTF-7 y clases del operario)
import datos                                            # noqa: E402  (mensajes ficticios por índice)

CLAVE = "clave-ficticia-1234"
MS = dict(id="11111111-2222-3333-4444-555555555555", secret="secreto-ficticio-de-microsoft", tenant="common")
VISTO, DESTACADO, RESPONDIDO, BORRADO, BORRADOR = 1, 2, 4, 8, 16
NOMBRE_MARCA = {VISTO: b"\\Seen", DESTACADO: b"\\Flagged", RESPONDIDO: b"\\Answered", BORRADO: b"\\Deleted", BORRADOR: b"\\Draft"}
MARCA = {v.lower(): k for k, v in NOMBRE_MARCA.items()}
MES = conector.MESES

COMUN = "IMAP4rev1 SASL-IR LITERAL+ ID UNSELECT CHILDREN NAMESPACE"
PERFILES = {
    "dovecot": dict(caps=COMUN+" ENABLE CONDSTORE QRESYNC SPECIAL-USE LIST-EXTENDED MOVE UIDPLUS", auth="PLAIN LOGIN", sep=b".", guarda=False,
                    carpetas=[(b"INBOX", b""), (b"INBOX.Drafts", b"\\Drafts"), (b"INBOX.Sent", b"\\Sent"), (b"INBOX.Junk", b"\\Junk"), (b"INBOX.Trash", b"\\Trash"),
                              (b"INBOX.Archive", b"\\Archive"), (b"INBOX.Clientes", b"\\Noselect"), (b"INBOX.Clientes.Dise&APE-o 2026", b"")]),
    "condstore": dict(caps=COMUN+" ENABLE CONDSTORE SPECIAL-USE MOVE UIDPLUS", auth="PLAIN", sep=b"/", guarda=False,
                      carpetas=[(b"INBOX", b""), (b"Drafts", b"\\Drafts"), (b"Sent", b"\\Sent"), (b"Spam", b"\\Junk"), (b"Trash", b"\\Trash"), (b"Archive", b"\\Archive")]),
    "outlook": dict(caps="IMAP4 "+COMUN+" MOVE UIDPLUS", auth="PLAIN XOAUTH2", sep=b"/", guarda=True,
                    carpetas=[(b"Archivo", b""), (b"Bandeja de salida", b""), (b"Borradores", b""), (b"Calendario", b""), (b"Contactos", b""), (b"Correo no deseado", b""),
                              (b"Elementos eliminados", b""), (b"Elementos enviados", b""), (b"INBOX", b""), (b"Proyectos", b"")]),
    "gmail": dict(caps="IMAP4rev1 SASL-IR LITERAL+ ID UNSELECT CHILDREN NAMESPACE X-GM-EXT-1 ENABLE CONDSTORE SPECIAL-USE LIST-EXTENDED MOVE UIDPLUS", auth="PLAIN XOAUTH2", sep=b"/", guarda=True,
                  carpetas=[(b"INBOX", b""), (b"[Gmail]", b"\\Noselect"), (b"[Gmail]/Borradores", b"\\Drafts"), (b"[Gmail]/Destacados", b"\\Flagged"), (b"[Gmail]/Enviados", b"\\Sent"),
                            (b"[Gmail]/Importantes", b"\\Important"), (b"[Gmail]/Papelera", b"\\Trash"), (b"[Gmail]/Spam", b"\\Junk"), (b"[Gmail]/Todos", b"\\All"), (b"Proyectos", b"")]),
    "antiguo": dict(caps="IMAP4rev1 ID", auth="PLAIN LOGIN", sep=b"/", guarda=False,
                    carpetas=[(b"Archive", b""), (b"Bulk Mail", b""), (b"Draft", b""), (b"Inbox", b""), (b"Sent", b""), (b"Trash", b"")]),
}
ETIQUETAS_PERFIL = {"gmail": "gmail", "outlook": "outlook", "antiguo": "antiguo", "condstore": "condstore"}
MX = {"empresa-hostinger.example": ["mx1.hostinger.com", "mx2.hostinger.com"], "empresa-google.example": ["aspmx.l.google.com", "alt1.aspmx.l.google.com"],
      "empresa-microsoft.example": ["empresa-microsoft-example.mail.protection.outlook.com"], "empresa-propia.example": ["mx.empresa-propia.example"]}
SERVIDORES = ("imap.hostinger.com smtp.hostinger.com pop.hostinger.com outlook.office365.com smtp.office365.com smtp-mail.outlook.com login.microsoftonline.com "
              "imap.gmail.com smtp.gmail.com pop.gmail.com imap.mail.yahoo.com smtp.mail.yahoo.com pop.mail.yahoo.com imap.mail.me.com smtp.mail.me.com imap.zoho.eu smtp.zoho.eu").split()

class Corte(Exception): pass
class Mal(Exception): pass

# ── Certificados ──

class Autoridad:
    """CA de usar y tirar y certificados por nombre, con sus defectos a la carta."""
    def __init__(self, carpeta):
        from cryptography import x509
        from cryptography.hazmat.primitives import hashes, serialization
        from cryptography.hazmat.primitives.asymmetric import ec
        from cryptography.x509.oid import NameOID
        self.x, self.h, self.s, self.ec, self.oid = x509, hashes, serialization, ec, NameOID
        self.dir = Path(carpeta)
        self.clave = ec.generate_private_key(ec.SECP256R1())
        self.nombre = x509.Name([x509.NameAttribute(NameOID.COMMON_NAME, "CA ficticia de pruebas")])
        self.cert = self._crear(self.nombre, self.clave.public_key(), None, ca=True)
        self.pem = self.dir/"buzones-ca.pem"
        self.pem.write_bytes(self.cert.public_bytes(serialization.Encoding.PEM))
        self.contextos = {}
        self.cerrojo = threading.Lock()
    def _crear(self, sujeto, publica, host, ca=False, caducado=False, firma=None):
        x, hoy = self.x, datetime.datetime.now(datetime.timezone.utc)
        dia = datetime.timedelta(days=1)
        b = (x.CertificateBuilder().subject_name(sujeto).issuer_name(sujeto if firma else self.nombre).public_key(publica).serial_number(x.random_serial_number())
             .not_valid_before(hoy-(400 if caducado else 1)*dia).not_valid_after(hoy-dia if caducado else hoy+30*dia).add_extension(x.BasicConstraints(ca=ca, path_length=None), True))
        if host: b = b.add_extension(x.SubjectAlternativeName([x.DNSName(host)]), False)
        return b.sign(firma or self.clave, self.h.SHA256())
    def contexto(self, host):
        etiquetas = host.split(".")
        with self.cerrojo:
            if host not in self.contextos:
                clave = self.ec.generate_private_key(self.ec.SECP256R1())
                nombre = "otro-servidor.example" if "ajeno" in etiquetas else host
                sujeto = self.x.Name([self.x.NameAttribute(self.oid.COMMON_NAME, nombre[:60])])
                cert = self._crear(sujeto, clave.public_key(), nombre, caducado="caducado" in etiquetas, firma=clave if "autofirmado" in etiquetas else None)
                ruta = self.dir/("buzones-cert-"+secrets.token_hex(4)+".pem")
                ruta.write_bytes(clave.private_bytes(self.s.Encoding.PEM, self.s.PrivateFormat.PKCS8, self.s.NoEncryption())+cert.public_bytes(self.s.Encoding.PEM))
                c = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
                c.load_cert_chain(ruta)
                ruta.unlink()
                self.contextos[host] = c
            return self.contextos[host]

# ── Mensajes y buzones ──

def codifica(s): return s if s.isascii() else "=?UTF-8?B?"+base64.b64encode(s.encode()).decode()+"?="
def persona(p): return (codifica(p["n"])+" " if p["n"] else "")+"<"+p["a"]+">"

def mime_sintetico(direccion, i, base):
    """El sintético `i` como mensaje RFC 822 (a mano: hay que generarlos por decenas de miles)."""
    m = datos.sintetico(direccion, i, base)
    out = [f"From: {persona(m['from'])}", "To: "+", ".join(persona(p) for p in m["to"]), f"Subject: {codifica(m['subject'])}", f"Date: {formatdate(m['date'])}",
           f"Message-ID: <{m['mid']}>"]
    if m["irt"]: out.append(f"In-Reply-To: <{m['irt']}>")
    if m["refs"]: out.append("References: "+" ".join(f"<{x}>" for x in m["refs"]))
    out.append("MIME-Version: 1.0")
    def hoja(tipo, s): return f"Content-Type: text/{tipo}; charset=utf-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\n"+s.replace("\n", "\r\n")+"\r\n"
    cuerpo = hoja("plain", m["text"])
    if m["html"]: cuerpo = f'Content-Type: multipart/alternative; boundary="alt{i}"\r\n\r\n--alt{i}\r\n{cuerpo}--alt{i}\r\n{hoja("html", m["html"])}--alt{i}--\r\n'
    if m["atts"]:
        partes = "".join(f'--mix{i}\r\nContent-Type: {a["mime"]}; name="{a["name"]}"\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename="{a["name"]}"\r\n\r\n'
                         + base64.encodebytes(a["data"]).decode().replace("\n", "\r\n") for a in m["atts"])
        cuerpo = f'Content-Type: multipart/mixed; boundary="mix{i}"\r\n\r\n--mix{i}\r\n{cuerpo}{partes}--mix{i}--\r\n'
    return ("\r\n".join(out)+"\r\n"+cuerpo).encode()

class Carpeta:
    def __init__(self, ruta, uso, v):
        self.ruta, self.uso, self.v, self.n = ruta, uso, v, 1
        self.uids, self.src, self.mod, self.marcas = array("I"), array("q"), array("Q"), bytearray()
        self.modseq, self.idos = 1, []
    def poner(self, src, marcas=0):
        self.modseq += 1
        self.uids.append(self.n)
        self.src.append(src)
        self.mod.append(self.modseq)
        self.marcas.append(marcas)
        self.n += 1
        return self.n-1
    def quitar(self, uids):
        for u in uids:
            i = self.sitio(u)
            if i is None: continue
            self.modseq += 1
            self.idos.append((u, self.modseq))
            for x in (self.uids, self.src, self.mod, self.marcas): del x[i]
    def sitio(self, u):
        i = bisect_left(self.uids, u)
        return i if i < len(self.uids) and self.uids[i] == u else None
    def marcar(self, i, marcas):
        if self.marcas[i] != marcas:
            self.modseq += 1
            self.marcas[i], self.mod[i] = marcas, self.modseq

class Buzon:
    def __init__(self, direccion, clave, perfil, base, usuario="", alias=(), uidl=True, guarda=None, retardo=0.3):
        self.dir, self.clave, self.perfil, self.base = direccion, clave, perfil, base
        self.usuario, self.alias, self.uidl, self.retardo = usuario or direccion, {a.lower() for a in alias}, uidl, retardo
        self.guarda = PERFILES[perfil]["guarda"] if guarda is None else guarda
        self.cerrojo = threading.RLock()
        self.propios = []
        # UIDVALIDITY fija por dirección y carpeta: reiniciar el simulador no renumera los buzones que se crean solos.
        self.carpetas = {r: Carpeta(r, u, 1_600_000_000+zlib.crc32(direccion.encode()+r) % 90_000_000) for r, u in PERFILES[perfil]["carpetas"]}
    def llenar(self, total):
        """Mensajes sintéticos repartidos como indica datos.carpeta_sintetica; aquí solo se guardan sus índices."""
        destino = {k: self.busca(k) for k in ("inbox", "sent", "archive")}
        for i in range(total-1, -1, -1):
            g, pos = divmod(i, 3)
            r = datos.carpeta_sintetica(i)
            m = (0 if r != "sent" and i % 23 == 0 else VISTO) | (DESTACADO if i % 97 == 0 else 0) | (RESPONDIDO if g % 4 == 0 and pos == 2 else 0)
            destino[r].poner(i, m)
    def rol(self, c):
        if c.ruta.upper() == b"INBOX": return "inbox"
        r = conector.ROLES.get(c.uso.lower())
        if r: return r
        n = conector.llano(conector.de_utf7(c.ruta).split(PERFILES[self.perfil]["sep"].decode())[-1])
        return next((k for k, v in conector.NOMBRES.items() if n in v), "") if not c.uso else ""
    def busca(self, nombre):
        nombre = nombre or "inbox"
        crudo = nombre.encode("ascii") if nombre.isascii() and nombre.encode() in self.carpetas else conector.a_utf7(nombre)
        if crudo in self.carpetas: return self.carpetas[crudo]
        for c in self.carpetas.values():
            if self.rol(c) == nombre.lower(): return c
        raise Mal("carpeta desconocida")
    def contenido(self, src):
        return self.propios[-src-1][0] if src < 0 else _sintetico(self.dir, src, self.base)
    def fecha(self, src): return self.propios[-src-1][1] if src < 0 else datos.fecha_sintetica(self.base, src)
    def recibir(self, crudo, carpeta="inbox", marcas=0, fecha=None):
        with self.cerrojo:
            self.propios.append((bytes(crudo), int(fecha or time.time())))
            return self.busca(carpeta).poner(-len(self.propios), marcas)

_sintetico = functools.lru_cache(maxsize=256)(mime_sintetico)

def pid(c, u): return f"{hashlib.sha256(b'INBOX' if c.ruta.upper() == b'INBOX' else c.ruta).hexdigest()[:10]}.{c.v}.{u}"

def componer(r, direccion):
    """Mensaje RFC 822 de los campos de `deliver`."""
    m = EmailMessage(policy=email.policy.SMTP)
    m["From"] = persona(dict(n=r.get("from_name") or "", a=r.get("from") or "remitente@cliente.example"))
    m["To"] = r.get("to") or direccion
    if r.get("cc"): m["Cc"] = r["cc"]
    m["Subject"] = r.get("subject") or "Mensaje de prueba"
    m["Date"] = formatdate(r.get("date") or time.time())
    m["Message-ID"] = "<"+(r.get("mid") or f"sim-{secrets.token_hex(8)}@cliente.example")+">"
    if r.get("irt"): m["In-Reply-To"] = "<"+r["irt"]+">"
    if r.get("refs"): m["References"] = " ".join("<"+x+">" for x in r["refs"])
    m.set_content(r.get("text") or "Hola:\n\nEste es un mensaje ficticio.\n")
    if r.get("html"): m.add_alternative(r["html"], subtype="html")
    for a in r.get("atts") or []:
        dato = base64.b64decode(a["data"]) if "data" in a else (b"0123456789abcdef"*(a.get("size", 1000)//16+1))[:a.get("size", 1000)]
        tipo, sub = (a.get("mime") or "application/octet-stream").split("/")
        m.add_attachment(dato, maintype=tipo, subtype=sub, filename=a.get("name") or "adjunto.bin")
    return m.as_bytes()

# ── El mundo: nombres, puertos, buzones y fallos ──

class Mundo:
    def __init__(self, carpeta, origen="https://crm.example"):
        self.dir = Path(carpeta)
        self.origen = origen
        self.ca = Autoridad(self.dir)
        ref = self.dir/"buzones-base"
        if not ref.exists(): ref.write_text(str(int(time.time())))
        self.base = int(ref.read_text())
        self.cerrojo = threading.RLock()
        self.buzones, self.fallos = {}, []
        self.nombres, self.ips, self.oyentes = {}, {}, {}
        self.ordenes, self.conexiones, self.violaciones = Counter(), Counter(), []
        self.enviados = []
        self.registro = self.dir/"buzones-enviados.jsonl"
        self.codigos, self.renuevos, self.accesos = {}, {}, {}
        self.vida_token = 3600
        self.servidores = set(SERVIDORES)
        try:
            for p in json.loads((AQUI/"proveedores.json").read_text())["proveedores"]:
                for x in [p]+(p.get("alternativas") or []): self.servidores |= {x[k]["host"] for k in ("imap", "smtp", "pop3") if x.get(k)}
        except (OSError, ValueError, KeyError, TypeError): pass
    # ── fallos ──
    def fallo(self, nombre, host="", quien="", **igual):
        with self.cerrojo:
            for f in self.fallos:
                if f["fallo"] != nombre or (f.get("host") and f["host"] != host) or (f.get("email") and f["email"] != quien): continue
                if any(f.get(k) not in (None, "", v) for k, v in igual.items()): continue
                if f.get("veces"):
                    f["veces"] -= 1
                    if not f["veces"]: self.fallos.remove(f)
                return f
    def anota(self, que):
        with self.cerrojo: self.violaciones.append(que)
    # ── red simulada (lo que se inyecta en el operario) ──
    def resolver(self, host):
        e = host.split(".")
        if self.fallo("dns", host) or "inexistente" in e: return []
        if "interno" in e: return ["10.0.0.5"]
        if host not in self.servidores and not host.endswith(".proveedor.example"): return []
        with self.cerrojo:
            if host not in self.nombres:
                n = len(self.nombres)+1
                self.nombres[host] = f"45.90.{n//250}.{n%250+1}"        # pública en apariencia; nunca se usa de verdad
                self.ips[self.nombres[host]] = host
            return [self.nombres[host]]
    def mx(self, dominio):
        if dominio not in MX: raise conector.Fallo("dns")
        return list(MX[dominio])
    def puerto(self, ip, puerto):
        """Puerto local que atiende a esa dirección, o el nombre del fallo de conexión."""
        host = self.ips.get(ip)
        if not host or self.fallo("caido", host) or "caido" in host.split("."): return "refused"
        if self.fallo("timeout", host): return "timeout"
        tipo = {993: "imap", 143: "imap", 995: "pop3", 110: "pop3", 465: "smtp", 587: "smtp", 443: "web"}.get(puerto)
        if not tipo or (tipo == "web") != (host == conector.MS_LOGIN): return "refused"
        with self.cerrojo:
            if (host, puerto) not in self.oyentes: self.oyentes[host, puerto] = Oyente(self, host, puerto, tipo)
            return self.oyentes[host, puerto].puerto
    def abrir(self, ip, puerto, espera):
        p = self.puerto(ip, puerto)
        if p == "refused": raise ConnectionRefusedError
        if p == "timeout": raise TimeoutError
        return socket.create_connection(("127.0.0.1", p), espera)
    def cerrar(self):
        for o in self.oyentes.values(): o.cerrar()
    # ── acceso ──
    def perfil_de(self, host):
        e = host.split(".")
        for k, v in ETIQUETAS_PERFIL.items():
            if k in e: return v
        if "office365" in host or "outlook" in host: return "outlook"
        return "antiguo" if "yahoo" in host or "aol" in host else "dovecot"
    def entrar(self, host, usuario, clave):
        """Buzón, o excepción con el motivo: auth | desactivado | limite."""
        usuario = usuario.lower()
        with self.cerrojo:
            for f in ("limite", "desactivado", "auth"):
                if self.fallo(f, host, usuario): raise Mal(f)
            if host == "outlook.office365.com": raise Mal("desactivado")
            b = self.buzones.get(usuario) or next((b for b in self.buzones.values() if b.usuario.lower() == usuario), None)
            if b is None and clave == CLAVE and "@" in usuario: b = self.crear(usuario, perfil=self.perfil_de(host), uidl="sinuidl" not in host.split("."), mensajes=40)
            if b is None or b.clave != clave: raise Mal("auth")
            return b
    def entrar_token(self, host, usuario, token):
        with self.cerrojo:
            for f in ("limite", "desactivado", "auth"):
                if self.fallo(f, host, usuario.lower()): raise Mal(f)
            quien, vence = self.accesos.get(token, ("", 0))
            if quien != usuario.lower() or vence < time.time(): raise Mal("auth")
            return self.buzones.get(quien) or self.crear(quien, perfil="outlook", mensajes=40)
    def crear(self, direccion, clave=CLAVE, perfil="dovecot", mensajes=0, **mas):
        direccion = direccion.lower()
        if perfil not in PERFILES or not conector.direccion(direccion): raise Mal("datos no válidos")
        b = Buzon(direccion, clave, perfil, self.base, **mas)
        if mensajes: b.llenar(mensajes)
        with self.cerrojo: self.buzones[direccion] = b
        return b
    def aceptar(self, host, buzon, remite, destinos, crudo):
        cab = BytesParser(policy=email.policy.default).parsebytes(crudo, headersonly=False)
        texto = cab.get_body(("plain",))
        fila = dict(host=host, user=buzon.dir, to=destinos, headers=[[k, str(v)] for k, v in cab.items()], size=len(crudo), at=int(time.time()), text=(texto.get_content() if texto else "")[:4000],
                    atts=[dict(name=p.get_filename() or "", size=len(p.get_payload(decode=True) or b""), sha=hashlib.sha256(p.get_payload(decode=True) or b"").hexdigest()) for p in cab.iter_attachments()])
        fila["from"] = remite
        with self.cerrojo:
            self.enviados.append(fila)
            with open(self.registro, "a") as f: f.write(json.dumps(fila, ensure_ascii=False)+"\n")
        for d in destinos:
            b = self.buzones.get(d.lower())
            if b: b.recibir(crudo)
        if buzon.guarda:
            t = threading.Timer(buzon.retardo, lambda: buzon.recibir(crudo, "sent", VISTO))
            t.daemon = True
            t.start()
    # ── Microsoft ──
    def consentir(self, url, quien=""):
        q = {k: v[0] for k, v in parse_qs(urlsplit(url).query).items()}
        codigo = "codigo-"+secrets.token_urlsafe(24)
        with self.cerrojo: self.codigos[codigo] = dict(email=(quien or q.get("login_hint", "")).lower(), reto=q["code_challenge"], nonce=q["nonce"], uri=q["redirect_uri"], alcance=q["scope"])
        return dict(retorno=q["redirect_uri"]+"?"+urlencode(dict(code=codigo, state=q["state"])), code=codigo, state=q["state"])
    def canjear(self, c):
        """(estado HTTP, respuesta) del punto de tokens."""
        f = self.fallo("token")
        if f: return f.get("estado", 400), dict(error=f.get("error", "invalid_grant"), error_description="detalle que no debe salir")
        if c.get("client_id") != MS["id"] or c.get("client_secret") != MS["secret"]: return 401, dict(error="invalid_client")
        with self.cerrojo:
            nonce = None
            if c.get("grant_type") == "authorization_code":
                k = self.codigos.pop(c.get("code"), None)
                reto = base64.urlsafe_b64encode(hashlib.sha256(c.get("code_verifier", "").encode()).digest()).decode().rstrip("=")
                if not k or reto != k["reto"] or c.get("redirect_uri") != k["uri"]: return 400, dict(error="invalid_grant")
                quien, nonce, alcance = k["email"], k["nonce"], k["alcance"]
            elif c.get("grant_type") == "refresh_token":
                k = self.renuevos.pop(c.get("refresh_token"), None)         # rotación estricta: el anterior deja de valer
                if not k: return 400, dict(error="invalid_grant")
                quien, alcance = k
            else: return 400, dict(error="unsupported_grant_type")
            a, r = "acceso-secreto-"+secrets.token_urlsafe(40), "renuevo-secreto-"+secrets.token_urlsafe(40)
            self.accesos[a] = (quien, time.time()+self.vida_token)
            self.renuevos[r] = (quien, alcance)
        v = dict(token_type="Bearer", access_token=a, refresh_token=r, expires_in=self.vida_token, scope=" ".join(x for x in alcance.split() if x.startswith("https:")))
        if nonce:
            personal = quien.split("@")[1].split(".")[0] in ("outlook", "hotmail", "live")
            ident = dict(aud=MS["id"], iss="https://login.microsoftonline.com/x/v2.0", exp=int(time.time())+3600, nonce=nonce, email=quien, tid=conector.MS_PERSONAL if personal else "aaaaaaaa-0000-0000-0000-000000000000")
            v["id_token"] = ".".join(base64.urlsafe_b64encode(json.dumps(x).encode()).decode().rstrip("=") for x in (dict(alg="none"), ident))+".firma"
        return 200, v
    # ── control ──
    def elegir(self, c, r):
        if r.get("todos"): return list(c.uids)
        if r.get("ultimos"): return list(c.uids[-int(r["ultimos"]):])
        if r.get("mid"):
            b = r["mid"].encode()
            return [u for u, s in zip(c.uids, c.src) if b in (r["_b"].contenido(s))]
        u = r.get("uid")
        return [x for x in (u if isinstance(u, list) else [u]) if isinstance(x, int)]
    def control(self, r):
        op = r.get("op")
        if op == "cuentas":
            return dict(cuentas=[dict(email=b.dir, perfil=b.perfil, usuario=b.usuario, carpetas=[dict(path=conector.de_utf7(c.ruta), role=b.rol(c), uidvalidity=c.v, uidnext=c.n, total=len(c.uids),
                                 sin_leer=sum(not m & VISTO for m in c.marcas)) for c in b.carpetas.values()]) for b in self.buzones.values()])
        if op in ("crear", "scale"):
            extra = {k: r[k] for k in ("usuario", "alias", "uidl", "retardo") if k in r}
            if "guarda_enviados" in r: extra["guarda"] = bool(r["guarda_enviados"])
            b = self.crear(r["email"], r.get("clave") or CLAVE, r.get("perfil") or "dovecot", int(r.get("total", r.get("mensajes", 0))), **extra)
            return dict(email=b.dir, clave=b.clave)
        if op == "enviados": return dict(total=len(self.enviados), enviados=self.enviados[int(r.get("desde", 0)):])
        if op == "autorizar": return self.consentir(r["url"], r.get("email", ""))
        if op == "fail":
            with self.cerrojo:
                if not r.get("fallo"): self.fallos.clear()
                else: self.fallos.append({k: (v.lower() if k in ("email", "host") else v) for k, v in r.items() if k != "op"})
                return dict(fallos=len(self.fallos))
        if op == "stats":
            return dict(ordenes=dict(self.ordenes), conexiones=dict(self.conexiones), violaciones=list(self.violaciones), fallos=list(self.fallos), enviados=len(self.enviados))
        if op == "resolver": return dict(ips=self.resolver(r["host"]))
        if op == "mx": return dict(mx=self.mx(r["dominio"]))
        if op == "puerto": return dict(puerto=self.puerto(r["ip"], r["puerto"]))
        b = self.buzones.get(str(r.get("email")).lower())
        if not b: raise Mal("buzón desconocido")
        r["_b"] = b
        if op == "password":
            b.clave = r["clave"]
            return {}
        if op == "token":
            with self.cerrojo:
                self.accesos = {k: v for k, v in self.accesos.items() if v[0] != b.dir}
                if r.get("accion") == "revocar": self.renuevos = {k: v for k, v in self.renuevos.items() if v[0] != b.dir}
            return {}
        with b.cerrojo:
            if op == "deliver":
                uids, mids = [], []
                for k in range(int(r.get("n", 1))):
                    x = dict(r)
                    if r.get("n", 1) > 1 and r.get("subject"): x["subject"] = f"{r['subject']} {k+1}"
                    crudo = base64.b64decode(r["raw"]) if r.get("raw") else componer(x, b.dir)
                    uids.append(b.recibir(crudo, r.get("folder"), VISTO if r.get("seen") else 0, r.get("date")))
                    m = re.search(rb"(?im)^message-id:\s*<([^>]*)>", crudo[:20000])
                    mids.append(m[1].decode("latin-1") if m else "")
                c = b.busca(r.get("folder"))
                return dict(uids=uids, pids=[pid(c, u) for u in uids], mids=mids)
            if op == "carpeta":
                crudo, que = conector.a_utf7(r["folder"]), r.get("accion")
                if que == "crear": b.carpetas.setdefault(crudo, Carpeta(crudo, (r.get("uso") or "").encode(), int(time.time())+len(b.carpetas)))
                elif que == "borrar": del b.carpetas[b.busca(r["folder"]).ruta]
                elif que == "vaciar":
                    c = b.busca(r["folder"])
                    c.quitar(list(c.uids))
                elif que == "renombrar":
                    c = b.carpetas.pop(b.busca(r["folder"]).ruta)
                    c.ruta = conector.a_utf7(r["to"])
                    b.carpetas[c.ruta] = c
                else: raise Mal("acción desconocida")
                return {}
            c = b.busca(r.get("folder"))
            if op == "uidvalidity":
                c.v = int(r.get("valor") or c.v+1)
                c.uids, c.n, c.idos = array("I", range(1, len(c.uids)+1)), len(c.uids)+1, []
                c.modseq += 1
                return dict(uidvalidity=c.v)
            uids = self.elegir(c, r)
            if op == "flag":
                for u in uids:
                    i = c.sitio(u)
                    if i is None: continue
                    m = c.marcas[i]
                    for k, bit in (("seen", VISTO), ("flagged", DESTACADO), ("answered", RESPONDIDO)):
                        if isinstance(r.get(k), bool): m = m | bit if r[k] else m & ~bit
                    c.marcar(i, m)
                return dict(n=len(uids))
            if op == "move":
                d = b.busca(r["to"])
                nuevos = [d.poner(c.src[c.sitio(u)], c.marcas[c.sitio(u)]) for u in uids if c.sitio(u) is not None]
                c.quitar(uids)
                return dict(uids=nuevos, pids=[pid(d, u) for u in nuevos])
            if op == "delete":
                c.quitar(uids)
                return dict(n=len(uids))
        raise Mal("operación desconocida")

class Oyente:
    """Un puerto efímero de 127.0.0.1 que hace de `host:puerto`."""
    def __init__(self, m, host, puerto, tipo):
        self.m, self.host, self.externo, self.tipo = m, host, puerto, tipo
        self.s = socket.create_server(("127.0.0.1", 0), backlog=64)
        self.puerto = self.s.getsockname()[1]
        threading.Thread(target=self.bucle, daemon=True).start()
    def cerrar(self):
        with contextlib.suppress(OSError): self.s.shutdown(socket.SHUT_RDWR)
        self.s.close()
    def bucle(self):
        while True:
            try: c, _ = self.s.accept()
            except OSError: return
            threading.Thread(target=self.atender, args=(c,), daemon=True).start()
    def atender(self, c):
        clase = {"imap": SesionImap, "pop3": SesionPop, "smtp": SesionSmtp, "web": SesionWeb}[self.tipo]
        with self.m.cerrojo: self.m.conexiones[self.tipo] += 1
        s = clase(self.m, self.host, c, self.externo in (993, 995, 465, 443))
        try:
            c.settimeout(60)
            c.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
            if "lento" in self.host.split("."):
                time.sleep(12)
                return
            if s.implicito and "sintls" not in self.host.split("."): s.cifrar()
            s.vivir()
        except (Corte, OSError, ValueError, conector.Fallo): pass
        finally:
            with contextlib.suppress(OSError): s.c.close()

class Sesion:
    def __init__(self, m, host, c, implicito):
        self.m, self.host, self.c, self.implicito = m, host, c, implicito
        self.cifrado, self.buf, self.out, self.b = False, b"", bytearray(), None
        self.etiquetas = host.split(".")
    def cifrar(self):
        f = self.m.fallo("corte_tls", self.host)
        if f:
            self.c.recv(100)
            if f.get("reset"): self.c.setsockopt(socket.SOL_SOCKET, socket.SO_LINGER, struct.pack("ii", 1, 0))
            raise Corte
        self.c = self.m.ca.contexto(self.host).wrap_socket(self.c, server_side=True)
        self.cifrado, self.buf = True, b""
    def linea(self):
        while b"\n" not in self.buf:
            d = self.c.recv(65536)
            if not d: raise Corte
            self.buf += d
        l, self.buf = self.buf.split(b"\n", 1)
        return l.rstrip(b"\r")
    def exacto(self, n):
        t, k = [self.buf[:n]], len(self.buf[:n])
        self.buf = self.buf[n:]
        while k < n:
            d = self.c.recv(min(65536, n-k))
            if not d: raise Corte
            t.append(d)
            k += len(d)
        return b"".join(t)
    def di(self, *trozos):
        for t in trozos: self.out += t
        self.out += b"\r\n"
        if len(self.out) > 1 << 16: self.suelta()
    def suelta(self):
        d, self.out = bytes(self.out), bytearray()
        self.c.sendall(d)
    def nota(self, orden):
        with self.m.cerrojo: self.m.ordenes[orden] += 1
        f = self.m.fallo("latencia", self.host, self.b.dir if self.b else "")
        if f: time.sleep(f.get("ms", 100)/1000)
    def credencial(self):
        if not self.cifrado: self.m.anota("credencial sin cifrar en "+self.host)

# ── IMAP ──

def fecha_interna(t):
    g = time.gmtime(t)
    return f'"{g.tm_mday:2d}-{MES[g.tm_mon-1]}-{g.tm_year} {g.tm_hour:02d}:{g.tm_min:02d}:{g.tm_sec:02d} +0000"'.encode()

def nombre(b): return b'"'+b+b'"'

class SesionImap(Sesion):
    def caps(self):
        p = PERFILES[self.m.perfil_de(self.host) if not self.b else self.b.perfil]
        c = p["caps"]
        if not self.b:
            c = " ".join(x for x in c.split() if x in ("IMAP4", "IMAP4rev1", "SASL-IR", "ID", "LITERAL+"))
            if self.cifrado: c += "".join(" AUTH="+x for x in p["auth"].split())
            else: c += " LOGINDISABLED"+("" if "sintls" in self.etiquetas else " STARTTLS")
        return c.encode()
    def vivir(self):
        self.sel = None
        if self.m.fallo("saludo_limite", self.host):
            self.di(b"* BYE Too many connections, try again later")
            return self.suelta()
        self.di(b"* PREAUTH bienvenido" if self.m.fallo("preauth", self.host) else b"* OK [CAPABILITY "+self.caps()+b"] listo {7}")
        self.suelta()
        while True:
            trozos = []
            while True:
                l = self.linea()
                trozos.append(l)
                k = re.search(rb"\{(\d+)(\+?)\}$", l)
                if not k: break
                if not k[2]: self.c.sendall(b"+ adelante\r\n")
                trozos.append(self.exacto(int(k[1])))
            t = conector.analizar(trozos)
            if len(t) < 2:
                self.di(b"* BAD orden vacia")
                self.suelta()
                continue
            self.tag, orden = t[0], t[1].upper().decode()
            resto = t[2:]
            if orden == "UID": orden, resto = "UID "+resto[0].upper().decode(), resto[1:]
            self.nota(orden)
            if self.m.fallo("corte_orden", self.host, self.b.dir if self.b else "", orden=orden): raise Corte
            f = getattr(self, "o_"+orden.replace(" ", "_"), None)
            try:
                if not f: raise Mal("BAD orden desconocida")
                if not self.b and orden not in ("CAPABILITY", "NOOP", "LOGOUT", "ID", "STARTTLS", "LOGIN", "AUTHENTICATE"): raise Mal("BAD sin entrar")
                final = f(resto) or b"hecho"
                if self.tag: self.di(self.tag, b" OK ", final)
            except Mal as e: self.di(self.tag, b" ", str(e).encode())
            self.suelta()
            if orden == "LOGOUT": raise Corte
    def o_CAPABILITY(self, r): self.di(b"* CAPABILITY ", self.caps())
    def o_NOOP(self, r): pass
    def o_LOGOUT(self, r): self.di(b"* BYE adios")
    def o_ID(self, r):
        self.identificado = True
        self.di(b'* ID ("name" "simulado")')
    def o_STARTTLS(self, r):
        if self.cifrado or "sintls" in self.etiquetas: raise Mal("BAD no disponible")
        falso = b"* CAPABILITY IMAP4rev1 AUTH=PLAIN MOVE\r\nP2 OK inyectado\r\nP3 OK inyectado\r\n" if "inyeccion" in self.etiquetas else b""
        self.c.sendall(self.tag+b" OK adelante\r\n"+falso)
        self.cifrar()
        self.tag = b""
    def _entra(self, f):
        self.credencial()
        try: self.b = f()
        except Mal as e:
            raise Mal({"auth": "NO [AUTHENTICATIONFAILED] Authentication failed.", "desactivado": "NO BasicAuthBlocked-LogonFailed: IMAP access is disabled", "limite": "NO [LIMIT] Too many simultaneous connections"}[str(e)]) from None
        return b"[CAPABILITY "+self.caps()+b"] dentro"
    def o_LOGIN(self, r): return self._entra(lambda: self.m.entrar(self.host, r[0].decode(), r[1].decode()))
    def o_AUTHENTICATE(self, r):
        modo = r[0].upper()
        def pide(aviso=b""):
            self.c.sendall(b"+ "+aviso+b"\r\n")
            return self.linea()
        if modo == b"LOGIN":
            u = base64.b64decode(pide(b"VXNlcm5hbWU6"))
            k = base64.b64decode(pide(b"UGFzc3dvcmQ6"))
            return self._entra(lambda: self.m.entrar(self.host, u.decode(), k.decode()))
        dato = base64.b64decode(r[1] if len(r) > 1 else pide())
        if modo == b"PLAIN":
            _, u, k = dato.split(b"\0")
            return self._entra(lambda: self.m.entrar(self.host, u.decode(), k.decode()))
        if modo == b"XOAUTH2" and "XOAUTH2" in PERFILES[self.m.perfil_de(self.host)]["auth"]:
            k = re.fullmatch(rb"user=([^\x01]*)\x01auth=Bearer ([^\x01]*)\x01\x01", dato)
            try: return self._entra(lambda: self.m.entrar_token(self.host, k[1].decode(), k[2].decode()))
            except Mal:
                pide(base64.b64encode(b'{"status":"401"}'))
                raise
        raise Mal("NO mecanismo no admitido")
    def o_ENABLE(self, r):
        self.di(b"* ENABLED ", b" ".join(r))
    def o_LIST(self, r):
        sep = PERFILES[self.b.perfil]["sep"]
        for c in list(self.b.carpetas.values()):
            self.di(b"* LIST (", c.uso if "SPECIAL-USE" in PERFILES[self.b.perfil]["caps"] or c.uso == b"\\Noselect" else b"", b') "', sep, b'" ', nombre(c.ruta))
    def _carpeta(self, n):
        n = b"INBOX" if n.upper() == b"INBOX" else n
        c = next((c for k, c in self.b.carpetas.items() if (b"INBOX" if k.upper() == b"INBOX" else k) == n), None)
        if not c or c.uso == b"\\Noselect": raise Mal("NO [NONEXISTENT] Mailbox doesn't exist")
        f = self.m.fallo("carpeta_no", self.host, self.b.dir)
        if f and self.b.busca(f.get("folder")) is c: raise Mal("NO [NOPERM] sin permiso")
        return c
    def o_STATUS(self, r):
        c = self._carpeta(r[0])
        with self.b.cerrojo:
            v = dict(MESSAGES=len(c.uids), UIDNEXT=c.n, UIDVALIDITY=c.v, UNSEEN=sum(not m & VISTO for m in c.marcas), HIGHESTMODSEQ=c.modseq)
        if self.m.fallo("exists_cero", self.host, self.b.dir): v.update(MESSAGES=0, UNSEEN=0)
        self.di(b"* STATUS ", nombre(c.ruta), b" (", b" ".join(k.upper()+b" %d" % v[k.upper().decode()] for k in r[1]), b")")
    def _abre(self, r, escribir):
        self.sel = None
        c = self._carpeta(r[0])
        if self.host.startswith("exigente") and not getattr(self, "identificado", False): raise Mal("NO SELECT Unsafe Login. Please identify")
        n = 0 if self.m.fallo("exists_cero", self.host, self.b.dir) else len(c.uids)
        self.di(b"* FLAGS (\\Answered \\Flagged \\Deleted \\Seen \\Draft)")
        self.di(b"* %d EXISTS" % n)
        self.di(b"* 0 RECENT")
        self.di(b"* OK [UIDVALIDITY %d] UIDs valid" % c.v)
        self.di(b"* OK [UIDNEXT %d] Predicted next UID" % c.n)
        if "CONDSTORE" in PERFILES[self.b.perfil]["caps"]: self.di(b"* OK [HIGHESTMODSEQ %d] Highest" % c.modseq)
        self.sel, self.escribible = c, escribir
        return b"[READ-WRITE] abierta" if escribir else b"[READ-ONLY] abierta"
    def o_SELECT(self, r): return self._abre(r, True)
    def o_EXAMINE(self, r): return self._abre(r, False)
    def _hay(self):
        if not self.sel: raise Mal("BAD ninguna carpeta abierta")
        return self.sel
    def _rango(self, texto, lista):
        """Índices de `lista` (ordenada) que caen en un conjunto IMAP."""
        out, tope = set(), lista[-1] if lista else 0
        for p in texto.decode().split(","):
            a, _, b = p.partition(":")
            a, b = (tope if x == "*" else int(x) for x in (a, b or a))
            a, b = min(a, b), max(a, b)
            out.update(range(bisect_left(lista, a), bisect_left(lista, b+1)))
        return sorted(out)
    def o_UID_SEARCH(self, r):
        c = self._hay()
        with self.b.cerrojo:
            idx = range(len(c.uids))
            i = 0
            while i < len(r):
                k = r[i].upper()
                i += 1
                if k == b"ALL": continue
                if re.fullmatch(rb"[\d:,*]+", k): idx = [x for x in self._rango(k, range(1, len(c.uids)+1)) if x in idx]
                elif k == b"UID":
                    dentro = self._rango(r[i], c.uids)
                    idx = dentro if isinstance(idx, range) else [x for x in dentro if x in set(idx)]
                    i += 1
                elif k in (b"UNSEEN", b"SEEN", b"FLAGGED", b"ANSWERED"):
                    bit = {b"UNSEEN": VISTO, b"SEEN": VISTO, b"FLAGGED": DESTACADO, b"ANSWERED": RESPONDIDO}[k]
                    idx = [x for x in idx if bool(c.marcas[x] & bit) != (k == b"UNSEEN")]
                elif k == b"SINCE":
                    d, m, a = r[i].decode().split("-")
                    desde = datetime.datetime(int(a), MES.index(m)+1, int(d), tzinfo=datetime.timezone.utc).timestamp()
                    idx = [x for x in idx if self.b.fecha(c.src[x]) >= desde]
                    i += 1
                elif k == b"HEADER":
                    campo, valor = r[i].lower(), r[i+1]
                    i += 2
                    s = re.fullmatch(rb"<sint-(\d+)\..*>", valor)
                    if s: idx = [x for x in idx if c.src[x] == int(s[1])]
                    else: idx = [x for x in idx if c.src[x] < 0 and re.search(rb"(?im)^"+re.escape(campo)+rb":[^\n]*"+re.escape(valor), self.b.contenido(c.src[x]).split(b"\r\n\r\n", 1)[0])]
                else: raise Mal("BAD criterio desconocido")
            uids = [c.uids[x] for x in idx]
        if self.m.fallo("search_vacio", self.host, self.b.dir): uids = []
        if self.m.fallo("search_parcial", self.host, self.b.dir): uids = uids[::2]
        self.di(b"* SEARCH"+b"".join(b" %d" % u for u in uids))
    def o_FETCH(self, r): return self._trae(r, False)
    def o_UID_FETCH(self, r): return self._trae(r, True)
    def _trae(self, r, por_uid):
        c = self._hay()
        desde, idos = 0, False
        if len(r) > 2:
            desde, idos = int(r[2][1]), b"VANISHED" in r[2]
        cosas = r[1] if isinstance(r[1], list) else [r[1]]
        with self.b.cerrojo:
            idx = self._rango(r[0], c.uids if por_uid else range(1, len(c.uids)+1))
            filas = [(i+1, c.uids[i], c.src[i], c.marcas[i], c.mod[i]) for i in idx if c.mod[i] > desde]
            if idos:
                a, _, b = r[0].decode().partition(":")
                fuera = sorted({u for u, m in c.idos if m > desde and int(a) <= u <= int(b or a)})
                if self.m.fallo("vanished_falso", self.host, self.b.dir): fuera = list(range(int(a), int(b or a)+1))
                if fuera: self.di(b"* VANISHED (EARLIER) ", conector.conjunto(fuera))
        quien = self.b.dir
        if self.m.fallo("fetch_vacio", self.host, quien): filas = []
        con_cuerpo = any(x.upper().startswith(b"BODY") for x in cosas)
        corte = self.m.fallo("corte_fetch", self.host, quien) if con_cuerpo else None
        if con_cuerpo:
            if self.m.fallo("enorme", self.host, quien): self.di(b"* 1 FETCH (UID 1 BODY[] {99999999999}")
            if self.m.fallo("basura", self.host, quien): self.di(b"* 1 FETCH (UID 1 FLAGS (((( BODY[] ) \"")
            if self.m.fallo("sinfin", self.host, quien):
                for _ in range(400): self.c.sendall(b"* 1 FETCH (UID 1 "*4096)
            if self.m.fallo("muchas", self.host, quien):
                for _ in range(1000): self.c.sendall(b"* 1 EXISTS\r\n"*4096)
            for f in [f for f in self.m.fallos if f["fallo"] == "fetch_no" and f.get("email") in (None, "", quien)]:
                if any(u == f["uid"] for _, u, _, _, _ in filas) and (f.get("cabeceras") or any(b"BODY.PEEK[]" in x.upper() for x in cosas)): raise Mal("NO [SERVERBUG] Message could not be retrieved")
        for k, (seq, u, src, m, mod) in enumerate(filas):
            piezas = []
            for x in cosas:
                y = x.upper()
                if y == b"UID": piezas.append(b"UID %d" % u)
                elif y == b"FLAGS": piezas.append(b"FLAGS ("+b" ".join(n for b, n in NOMBRE_MARCA.items() if m & b)+b")")
                elif y == b"INTERNALDATE": piezas.append(b"INTERNALDATE "+fecha_interna(self.b.fecha(src)))
                elif y == b"RFC822.SIZE": piezas.append(b"RFC822.SIZE %d" % len(self.b.contenido(src)))
                elif y.startswith(b"BODY"):
                    q = re.fullmatch(rb"BODY(\.PEEK)?\[([^\]]*)\](?:<(\d+)\.(\d+)>)?", y)
                    if not q: raise Mal("BAD parte")
                    if not q[1]: self.m.anota("BODY[] sin PEEK")
                    crudo = self.b.contenido(src)
                    if q[2].startswith(b"HEADER.FIELDS"):
                        quiere = set(re.search(rb"\((.*)\)", q[2])[1].lower().split())
                        lineas, bien = [], False
                        for l in crudo.split(b"\r\n\r\n", 1)[0].split(b"\r\n"):
                            if l[:1] not in b" \t" or not l: bien = l.split(b":")[0].lower() in quiere
                            if bien: lineas.append(l)
                        crudo = b"\r\n".join(lineas)+b"\r\n\r\n"
                    donde = b""
                    if q[3]:
                        crudo = crudo[int(q[3]):int(q[3])+int(q[4])]
                        donde = b"<%d>" % int(q[3])
                    piezas.append(b"BODY["+q[2]+b"]"+donde+b" {%d}\r\n" % len(crudo)+crudo)
            if desde: piezas.append(b"MODSEQ (%d)" % mod)
            fila = b"* %d FETCH (" % seq+b" ".join(piezas)+b")"
            if corte and k >= corte.get("tras", 0):
                self.out += fila[:len(fila)//2]
                self.suelta()
                raise Corte
            self.di(fila)
    def o_UID_STORE(self, r):
        c = self._hay()
        if not self.escribible: raise Mal("NO solo lectura")
        bits = sum(MARCA.get(x.lower(), 0) for x in r[2])
        with self.b.cerrojo:
            for i in self._rango(r[0], c.uids): c.marcar(i, c.marcas[i] | bits if r[1][:1] == b"+" else c.marcas[i] & ~bits)
    def _copia(self, r):
        c = self._hay()
        d = self._carpeta(r[1])
        origen = [c.uids[i] for i in self._rango(r[0], c.uids)]
        destino = [d.poner(c.src[c.sitio(u)], c.marcas[c.sitio(u)]) for u in origen]
        return c, d, origen, b"[COPYUID %d %s %s] " % (d.v, conector.conjunto(origen), conector.conjunto(destino)) if origen and "UIDPLUS" in PERFILES[self.b.perfil]["caps"] else b""
    def o_UID_COPY(self, r):
        with self.b.cerrojo: return self._copia(r)[3]+b"copiado"
    def o_UID_MOVE(self, r):
        if "MOVE" not in PERFILES[self.b.perfil]["caps"] or self.m.fallo("sin_move", self.host): raise Mal("BAD MOVE no existe")
        with self.b.cerrojo:
            c, d, origen, codigo = self._copia(r)
            if codigo: self.di(b"* OK ", codigo)
            c.quitar(origen)
    def o_UID_EXPUNGE(self, r):
        c = self._hay()
        if "UIDPLUS" not in PERFILES[self.b.perfil]["caps"]: raise Mal("BAD no existe")
        with self.b.cerrojo: c.quitar([c.uids[i] for i in self._rango(r[0], c.uids) if c.marcas[i] & BORRADO])
    def o_EXPUNGE(self, r):
        self.m.anota("EXPUNGE general")
        c = self._hay()
        with self.b.cerrojo: c.quitar([u for u, m in zip(c.uids, c.marcas) if m & BORRADO])
    def o_APPEND(self, r):
        c = self._carpeta(r[0])
        m = sum(MARCA.get(x.lower(), 0) for x in r[1]) if isinstance(r[1], list) else 0
        self.b.recibir(r[-1], conector.de_utf7(c.ruta), m)
        return b"[APPENDUID %d %d] guardado" % (c.v, c.n-1) if "UIDPLUS" in PERFILES[self.b.perfil]["caps"] else b"guardado"

# ── SMTP ──

class SesionSmtp(Sesion):
    def vivir(self):
        self.remite, self.destinos = None, []
        self.responde(220, "saludo", "listo")
        while True:
            l = self.linea()
            orden = l.split(b" ")[0].upper().decode("latin-1")
            self.nota("SMTP "+orden)
            if orden in ("EHLO", "HELO"): self.ehlo()
            elif orden == "STARTTLS":
                if self.cifrado or "sintls" in self.etiquetas: self.responde(502, "", "no")
                else:
                    self.c.sendall(b"220 adelante\r\n"+(b"250-falso\r\n250 AUTH PLAIN\r\n235 inyectado\r\n" if "inyeccion" in self.etiquetas else b""))
                    self.cifrar()
            elif orden == "AUTH": self.auth(l)
            elif orden == "MAIL":
                m = re.match(rb"MAIL FROM:<([^>]*)>", l, re.I)
                dire = m[1].decode().lower() if m else ""
                if not self.b: self.responde(530, "", "5.7.0 Authentication required")
                elif dire not in {self.b.dir, self.b.usuario.lower()} | self.b.alias: self.responde(553, "", "5.7.1 Sender address rejected: not owned by user")
                elif self.responde(250, "mail", "2.1.0 Ok"): self.remite, self.destinos = dire, []
            elif orden == "RCPT":
                d = re.match(rb"RCPT TO:<([^>]*)>", l, re.I)[1].decode()
                if self.responde(250, "rcpt", "2.1.5 Ok", destino=d): self.destinos.append(d)
            elif orden == "DATA": self.data()
            elif orden == "RSET":
                self.remite, self.destinos = None, []
                self.responde(250, "", "Ok")
            elif orden == "QUIT":
                self.responde(221, "", "adios")
                return
            else: self.responde(502, "", "orden desconocida")
    def responde(self, codigo, fase, texto, **igual):
        f = self.m.fallo("smtp", self.host, self.b.dir if self.b else "", fase=fase, **igual) if fase else None
        if f: codigo, texto = f["codigo"], f.get("texto") or "fallo simulado: "+fase
        self.c.sendall(f"{codigo} {texto}\r\n".encode())
        return not f
    def ehlo(self):
        p = PERFILES[self.m.perfil_de(self.host)]
        f = self.m.fallo("smtp", self.host, fase="ehlo")
        if f: return self.c.sendall(f"{f['codigo']} fallo\r\n".encode())
        filas = ["hola", "SIZE 35000000", "8BITMIME"]
        if self.cifrado: filas.append("AUTH "+p["auth"])
        elif "sintls" not in self.etiquetas: filas.append("STARTTLS")
        self.c.sendall("".join(f"250{'-' if i+1 < len(filas) else ' '}{x}\r\n" for i, x in enumerate(filas)).encode())
    def auth(self, l):
        self.credencial()
        p = l.split(b" ")
        def pide(t=b""):
            self.c.sendall(b"334 "+t+b"\r\n")
            return self.linea()
        try:
            f = self.m.fallo("smtp", self.host, fase="auth")
            if f: return self.c.sendall(f"{f['codigo']} {f.get('texto') or 'fallo'}\r\n".encode())
            if p[1].upper() == b"LOGIN": u, k = base64.b64decode(pide(b"VXNlcm5hbWU6")), base64.b64decode(pide(b"UGFzc3dvcmQ6"))
            else:
                dato = base64.b64decode(p[2] if len(p) > 2 else pide())
                if p[1].upper() == b"XOAUTH2":
                    m = re.fullmatch(rb"user=([^\x01]*)\x01auth=Bearer ([^\x01]*)\x01\x01", dato)
                    try: self.b = self.m.entrar_token(self.host, m[1].decode(), m[2].decode())
                    except Mal:
                        pide(base64.b64encode(b'{"status":"401"}'))
                        raise
                    return self.responde(235, "", "2.7.0 Authentication successful")
                _, u, k = dato.split(b"\0")
            self.b = self.m.entrar(self.host, u.decode(), k.decode())
            self.responde(235, "", "2.7.0 Authentication successful")
        except Mal as e:
            c, t = {"auth": (535, "5.7.8 Error: authentication failed"), "desactivado": (535, "5.7.139 Authentication unsuccessful, SmtpClientAuthentication is disabled for the Tenant"), "limite": (454, "4.7.0 Too many login attempts")}[str(e)]
            self.responde(c, "", t)
    def data(self):
        if not self.remite or not self.destinos: return self.responde(503, "", "falta el sobre")
        if not self.responde(354, "data", "adelante"): return
        quien = self.b.dir
        if self.m.fallo("corte_contenido", self.host, quien):
            self.linea()
            raise Corte
        lineas = []
        while True:
            l = self.linea()
            if l == b".": break
            lineas.append(l[1:] if l[:1] == b"." else l)
        crudo = b"\r\n".join(lineas)+b"\r\n"
        corte = self.m.fallo("corte_data", self.host, quien)
        f = None if corte else self.m.fallo("smtp", self.host, quien, fase="fin")
        if not f and (not corte or corte.get("aceptado", True)): self.m.aceptar(self.host, self.b, self.remite, list(self.destinos), crudo)
        if corte: raise Corte
        self.c.sendall(f"{f['codigo']} {f.get('texto') or 'rechazado'}\r\n".encode() if f else b"250 2.0.0 Ok: queued as SIMULADO\r\n")
        self.remite, self.destinos = None, []

# ── POP3 ──

class SesionPop(Sesion):
    def vivir(self):
        self.usuario, self.enviados = "", 0
        self.di(b"+OK listo")
        self.suelta()
        while True:
            l = self.linea()
            orden, _, resto = l.decode("utf-8", "replace").partition(" ")
            orden = orden.upper()
            self.nota("POP "+orden)
            if orden == "DELE": self.m.anota("DELE")
            try: getattr(self, "o_"+orden, self.nada)(resto)
            except Mal as e: self.di(b"-ERR "+str(e).encode())
            self.suelta()
            if orden == "QUIT": return
    def nada(self, r): raise Mal("orden desconocida")
    def o_CAPA(self, r):
        self.di(b"+OK")
        for x in ["TOP", "USER"]+(["UIDL"] if "sinuidl" not in self.etiquetas else [])+(["SASL PLAIN"] if self.cifrado else [] if "sintls" in self.etiquetas else ["STLS"]): self.di(x.encode())
        self.di(b".")
    def o_STLS(self, r):
        if self.cifrado or "sintls" in self.etiquetas: raise Mal("no disponible")
        self.c.sendall(b"+OK adelante\r\n"+(b"+OK inyectado\r\n.\r\n" if "inyeccion" in self.etiquetas else b""))
        self.cifrar()
    def _entra(self, u, k):
        self.credencial()
        try: self.b = self.m.entrar(self.host, u, k)
        except Mal as e: raise Mal({"auth": "[AUTH] Authentication failed.", "desactivado": "[AUTH] POP3 access is disabled", "limite": "[IN-USE] Too many connections"}[str(e)]) from None
        c = self.b.busca("inbox")
        with self.b.cerrojo: self.foto = list(zip(c.uids, c.src))
        self.v = c.v
        self.di(b"+OK dentro")
    def o_USER(self, r):
        self.credencial()
        self.usuario = r
        self.di(b"+OK")
    def o_PASS(self, r): self._entra(self.usuario, r)
    def o_AUTH(self, r):
        self.c.sendall(b"+ \r\n")
        _, u, k = base64.b64decode(self.linea()).split(b"\0")
        self._entra(u.decode(), k.decode())
    def _n(self, r):
        n = int(r.split()[0])
        if not self.b or not 0 < n <= len(self.foto): raise Mal("no existe")
        return self.b.contenido(self.foto[n-1][1])
    def o_STAT(self, r): self.di(b"+OK %d 1000" % len(self.foto))
    def o_LIST(self, r):
        self.di(b"+OK")
        for i, (_, s) in enumerate(self.foto): self.di(b"%d %d" % (i+1, len(self.b.contenido(s))))
        self.di(b".")
    def o_UIDL(self, r):
        if "sinuidl" in self.etiquetas or not self.b.uidl: raise Mal("orden desconocida")
        self.di(b"+OK")
        for i, (u, _) in enumerate(self.foto): self.di(b"%d %d-%d" % (i+1, self.v, u))
        self.di(b".")
    def _manda(self, crudo):
        self.enviados += 1
        f = self.m.fallo("pop_corte", self.host, self.b.dir) if any(x["fallo"] == "pop_corte" and self.enviados > x.get("tras", 0) for x in self.m.fallos) else None
        self.di(b"+OK")
        lineas = crudo.split(b"\r\n")
        for l in lineas[:-1] if not lineas[-1] else lineas:
            if f:
                self.suelta()
                raise Corte
            self.di(b"."+l if l[:1] == b"." else l)
        self.di(b".")
    def o_RETR(self, r): self._manda(self._n(r))
    def o_TOP(self, r):
        cab, _, cuerpo = self._n(r).partition(b"\r\n\r\n")
        self._manda(cab+b"\r\n\r\n"+b"".join(l+b"\r\n" for l in cuerpo.split(b"\r\n")[:int(r.split()[1])]))
    def o_DELE(self, r): self.di(b"+OK borrado")
    def o_NOOP(self, r): self.di(b"+OK")
    def o_QUIT(self, r): self.di(b"+OK adios")

# ── Tokens de Microsoft ──

class SesionWeb(Sesion):
    def vivir(self):
        self.nota("WEB token")
        primera = self.linea().decode()
        largo = 0
        while True:
            l = self.linea().lower()
            if not l: break
            if l.startswith(b"content-length:"): largo = int(l.split(b":")[1])
        campos = {k: v[0] for k, v in parse_qs(self.exacto(largo).decode()).items()}
        estado, v = self.m.canjear(campos) if re.match(r"POST /[^/]+/oauth2/v2\.0/token ", primera) else (404, {})
        b = json.dumps(v).encode()
        self.c.sendall(f"HTTP/1.1 {estado} X\r\nContent-Type: application/json\r\n{'Retry-After: 33' if estado == 429 else 'X-A: b'}\r\nContent-Length: {len(b)}\r\nConnection: close\r\n\r\n".encode()+b)

# ── Proceso completo: control + operario ──

@functools.lru_cache(maxsize=None)
def corta(carpeta):
    """La misma carpeta por una ruta breve: un socket Unix no admite más de 107 caracteres."""
    carpeta = str(carpeta)
    return carpeta if len(carpeta) < 80 else f"/proc/self/fd/{os.open(carpeta, os.O_RDONLY | os.O_DIRECTORY)}"

def rpc(ruta, peticion, espera=120):
    """Una petición JSON a un socket Unix (el del operario o el de control)."""
    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as s:
        s.settimeout(espera)
        s.connect(corta(Path(ruta).parent)+"/"+Path(ruta).name)
        s.sendall(json.dumps(peticion, ensure_ascii=False).encode())
        s.shutdown(socket.SHUT_WR)
        t = []
        while b := s.recv(1 << 16): t.append(b)
    return json.loads(b"".join(t))

class Atiende(socketserver.StreamRequestHandler):
    def handle(self):
        try:
            r = json.loads(self.rfile.read())
            v = dict(ok=True, **self.server.sim.control(r))
        except Mal as e: v = dict(ok=False, error=str(e))
        except conector.Fallo as e: v = dict(ok=False, error=e.codigo)
        except Exception as e: v = dict(ok=False, error=type(e).__name__+": "+str(e)[:200])
        with contextlib.suppress(OSError): self.wfile.write(json.dumps(v, ensure_ascii=False).encode())

class Control(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True
    request_queue_size = 128

class Simulador:
    """Mundo + socket de control + operario en un proceso aparte (que se puede matar y medir)."""
    def __init__(self, carpeta, origen="https://crm.example", microsoft=True, url_real=False, operario=True):
        self.dir = Path(carpeta)
        self.dir.mkdir(parents=True, exist_ok=True)
        self.mundo = Mundo(self.dir, origen)
        self.args = [] if microsoft else ["--sin-microsoft"]
        if url_real: self.args.append("--url-real")
        self.origen, self.proc = origen, None
        self.sock, self.ruta_control = self.dir/"buzones.sock", self.dir/"buzones-control.sock"
        self.ruta_control.unlink(missing_ok=True)
        self.servidor = Control(corta(self.dir)+"/buzones-control.sock", Atiende)
        self.servidor.sim = self
        self.ruta_control.chmod(0o600)
        threading.Thread(target=self.servidor.serve_forever, daemon=True).start()
        if operario: self.arrancar()
    def control(self, r):
        if r.get("op") == "ping": return dict(pid=os.getpid(), operario=self.proc.pid if self.proc and self.proc.poll() is None else 0)
        if r.get("op") == "operario":
            if r.get("accion") in ("parar", "matar"): self.parar(r["accion"] == "matar")
            elif r.get("accion") == "arrancar": self.arrancar()
            else: raise Mal("acción desconocida")
            return {}
        v = self.mundo.control(r)
        if r.get("op") == "stats": v["operario"] = self.memoria()
        return v
    def memoria(self):
        try: t = Path(f"/proc/{self.proc.pid}/status").read_text()
        except (OSError, AttributeError): return {}
        return dict(pid=self.proc.pid, rss_kb=int(re.search(r"VmRSS:\s+(\d+)", t)[1]), max_kb=int(re.search(r"VmHWM:\s+(\d+)", t)[1]), hilos=int(re.search(r"Threads:\s+(\d+)", t)[1]))
    def arrancar(self):
        if self.proc and self.proc.poll() is None: return
        self.sock.unlink(missing_ok=True)
        with open(self.dir/"buzones-operario.log", "ab") as log:
            self.proc = subprocess.Popen([sys.executable, "-B", str(Path(__file__).resolve()), "--operario", str(self.dir), "--origen", self.origen]+self.args, stdout=log, stderr=log, env=dict(os.environ, MALLOC_ARENA_MAX="2"))
        for _ in range(200):
            with contextlib.suppress(OSError):
                with socket.socket(socket.AF_UNIX) as s:
                    s.connect(corta(self.dir)+"/buzones.sock")
                    return
            if self.proc.poll() is not None: raise RuntimeError("el operario de pruebas no arranca: "+str(self.dir/"buzones-operario.log"))
            time.sleep(0.05)
        raise RuntimeError("el operario de pruebas no responde")
    def parar(self, matar=False):
        if self.proc:
            (self.proc.kill if matar else self.proc.terminate)()
            self.proc.wait()
    def cerrar(self):
        self.parar()
        self.servidor.shutdown()
        self.servidor.server_close()
        self.mundo.cerrar()
    def __enter__(self): return self
    def __exit__(self, *a): self.cerrar()

def operario(carpeta, origen, microsoft, url_real):
    """El operario de verdad, con el resolutor, el conector y la CA de pruebas inyectados por código."""
    d = Path(carpeta)
    os.umask(0o077)
    control = d/"buzones-control.sock"
    def pide(**r):
        v = rpc(control, r, 15)
        if not v["ok"]: raise conector.Fallo("dns" if v["error"] == "dns" else "network")
        return v
    def abrir(ip, puerto, espera):
        p = pide(op="puerto", ip=ip, puerto=puerto)["puerto"]
        if p == "refused": raise ConnectionRefusedError
        if p == "timeout": raise TimeoutError
        return socket.create_connection(("127.0.0.1", p), espera)
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    tls.minimum_version = ssl.TLSVersion.TLSv1_2
    tls.load_verify_locations(d/"buzones-ca.pem")
    red = conector.Red(resolver=lambda h: pide(op="resolver", host=h)["ips"], abrir=abrir, contexto=tls, mx=lambda x: pide(op="mx", dominio=x)["mx"])
    clave = d/"buzones-clave"
    if not clave.exists(): clave.write_bytes(conector.Fernet.generate_key())
    (d/"buzones-estado").mkdir(exist_ok=True)
    padre = os.getppid()
    def vigila():
        while os.getppid() == padre: time.sleep(0.5)
        os._exit(0)
    threading.Thread(target=vigila, daemon=True).start()
    operario = conector.Conector(d/"buzones-estado", clave.read_bytes(), origen, red, autorizar=None if url_real else lambda u: pide(op="autorizar", url=u)["retorno"])
    if microsoft and not operario.ms: operario.op_client_set(dict(MS, brand="microsoft"))
    conector.servir(operario, corta(d))

def principal():
    p = argparse.ArgumentParser(description="Servidores de correo simulados y operario de pruebas")
    p.add_argument("--dir")
    p.add_argument("--operario", help=argparse.SUPPRESS)
    p.add_argument("--origen", default=os.environ.get("CRM_ORIGIN") or "https://crm.example", help="CRM_ORIGIN del CRM de pruebas (URI de retorno de Microsoft)")
    p.add_argument("--sin-microsoft", action="store_true", help="como si no hubiera aplicación de Microsoft registrada")
    p.add_argument("--url-real", action="store_true", help="oauth_start devuelve la URL de Microsoft en vez del retorno ya consentido")
    p.add_argument("--sin-operario", action="store_true")
    a = p.parse_args()
    if a.operario: return operario(a.operario, a.origen, not a.sin_microsoft, a.url_real)
    if not a.dir: p.error("falta --dir")
    fin = threading.Event()
    for s in (signal.SIGTERM, signal.SIGINT): signal.signal(s, lambda *_: fin.set())
    with Simulador(a.dir, a.origen, not a.sin_microsoft, a.url_real, not a.sin_operario):
        print("listo", flush=True)
        fin.wait()

if __name__ == "__main__": principal()
