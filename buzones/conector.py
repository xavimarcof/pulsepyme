"""Operario universal de correo del CRM: IMAP, SMTP, POP3 y OAuth de Microsoft.

Contrato en PROTOCOLO.md (junto a este archivo) y docs/interno/correo.md. Una petición JSON por conexión en un
socket Unix. Las contraseñas y los tokens se guardan cifrados (Fernet) y no aparecen en respuestas,
registros ni errores. Sin registro de peticiones: los fallos internos anotan solo operación y código.
La aplicación de Microsoft es de quien instala el CRM y llega por el mismo socket (`client_set`).

Dos garantías que conviene no romper al tocar este archivo:
- La orden POP3 de borrar no existe aquí, y en IMAP solo se expurgan UID concretos recién copiados.
- Una credencial solo se escribe en un `Canal` cifrado y verificado, hacia una IP pública ya comprobada.
"""
import base64, binascii, calendar, hashlib, hmac, http.client, ipaddress, json, mmap, os, re, secrets, socket, socketserver
import ssl, struct, sys, threading, time, unicodedata, zlib
from array import array
from bisect import bisect_left
from email import policy
from email.headerregistry import Address
from email.message import EmailMessage, Message
from email.utils import formatdate, getaddresses, make_msgid, parsedate_to_datetime
from itertools import groupby
from pathlib import Path
from urllib.parse import urlencode
from cryptography.fernet import Fernet

PEQUENA = 131072                # petición de cualquier operación salvo un envío con adjuntos
GRANDE = 40_000_000             # petición de un envío
MIME_MAX = 25_000_000           # mensaje más grande que se envía
LITERAL = 30_000_000            # literal IMAP o mensaje POP3
LINEA = 1_000_000               # línea de cualquier protocolo
TROZO = 1_000_000               # lo que se lee de cada mensaje al sincronizar; el resto, con `body`
TEXTO_SYNC, HTML_SYNC = 256*1024, 512*1024
TEXTO, HTML = 1 << 20, 2 << 20
SYNC_BYTES = 2_000_000          # tamaño aproximado de una respuesta de sync
PRESUPUESTO = 25                # segundos de una llamada a sync
CONEXION, ORDEN = 10, 20        # segundos para conectar y sin noticias del servidor
RECIENTES = 2000                # mensajes comparados por carpeta y pasada si el servidor no lleva la cuenta
BLOQUE = 25_000                 # mensajes por orden al preguntar cambios con CONDSTORE
TANDA = 50_000                  # mensajes por SEARCH: su respuesta cabe siempre en una línea
CUENTAS, ALTAS, ALTA_VIVE = 100, 20, 3600
DIARIO_DIAS, DIARIO_MAX = 30, 5000

PUERTOS = {("imap", 993): "tls", ("imap", 143): "starttls", ("pop3", 995): "tls", ("pop3", 110): "starttls",
           ("smtp", 465): "tls", ("smtp", 587): "starttls", ("web", 443): "tls"}
FINOS = {"host", "dns", "refused", "timeout", "tls", "starttls"}
PASOS = ("in_dns", "in_connect", "in_tls", "in_auth", "in_folders", "in_receive", "out_dns", "out_connect", "out_tls", "out_auth")
OPERACIONES = {"accounts", "detect", "draft", "draft_get", "draft_drop", "account_get", "test", "test_send", "commit", "oauth_start",
               "oauth_finish", "client_get", "client_set", "client_drop", "remove", "folders", "sync", "body", "attachment", "raw", "send", "modify", "check"}
MS_LOGIN = "login.microsoftonline.com"
MS_PERSONAL = "9188040d-6c67-4c5b-b112-36a304b66dad"        # inquilino de las cuentas personales
MS_ALCANCES = ("https://outlook.office.com/IMAP.AccessAsUser.All", "https://outlook.office.com/SMTP.Send")
# Un token de Microsoft solo viaja a estos servidores, diga lo que diga la cuenta.
MS_ENTRADA = {"outlook.office365.com"}
MS_SALIDA = {"smtp.office365.com", "smtp-mail.outlook.com"}
MSGID = re.compile(r"[!-;=?-~]{1,250}")
POL = policy.SMTP.clone(cte_type="7bit")
LIMITES = {"LIMIT", "OVERQUOTA", "INUSE", "THROTTLED"}
MUCHOS = re.compile(r"too many|rate.?limit|throttl|try again later|overquota|bandwidth|limit exceeded|exceeded the")
APAGADO = re.compile(r"disabled|not enabled|basicauthblocked|5\.7\.139|not connected|deshabilitad|desactivad")
MESES = ("Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec")

class Fallo(Exception):
    """El mensaje es solo el código del protocolo; `extra` va tal cual en la respuesta (nunca texto del servidor)."""
    def __init__(self, codigo, porque="", **extra):
        super().__init__(codigo)
        self.codigo = codigo
        self.extra = dict(extra, **({"why": porque} if porque else {}))

def registrar(op, codigo):
    print(f"buzones: {op if op in OPERACIONES else 'desconocida'}: {codigo}", file=sys.stderr, flush=True)

def entero(valor, bajo, alto, defecto):
    return max(bajo, min(alto, valor)) if isinstance(valor, int) and not isinstance(valor, bool) else defecto

def atomico(ruta, datos, modo=0o600, disco=True):
    tmp = ruta.with_name(ruta.name+".tmp")
    fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, modo)
    with os.fdopen(fd, "wb") as f:
        f.write(datos)
        if disco:
            f.flush()
            os.fsync(f.fileno())
    tmp.replace(ruta)

# ── Destinos permitidos ──

VETADOS = ("localhost", "localdomain", "local", "internal", "intranet", "private", "corp", "home", "lan", "arpa", "onion", "invalid", "ts.net")
V4_NO = [ipaddress.ip_network(x) for x in (
    "0.0.0.0/8", "10.0.0.0/8", "100.64.0.0/10", "127.0.0.0/8", "169.254.0.0/16", "172.16.0.0/12", "192.0.0.0/24", "192.0.2.0/24",
    "192.31.196.0/24", "192.52.193.0/24", "192.88.99.0/24", "192.168.0.0/16", "192.175.48.0/24", "198.18.0.0/15", "198.51.100.0/24",
    "203.0.113.0/24", "224.0.0.0/4", "240.0.0.0/4")]
# Solo existe Internet dentro de 2000::/3; lo demás (mapeadas, NAT64, ULA, enlace local…) queda fuera por eso mismo.
V6_SI = ipaddress.ip_network("2000::/3")
V6_NO = [ipaddress.ip_network(x) for x in ("2001::/23", "2001:db8::/32", "2002::/16", "2620:4f:8000::/48", "3fff::/20")]

def publica(ip):
    try: a = ipaddress.ip_address(ip)
    except ValueError: return False
    if a.version == 4: return a.is_global and not a.is_multicast and not any(a in r for r in V4_NO)
    if getattr(a, "scope_id", None) or a not in V6_SI or any(a in r for r in V6_NO) or not a.is_global: return False
    # ISATAP lleva una IPv4 en la mitad baja: vale lo que valga esa IPv4.
    bajo = int(a) & 0xFFFFFFFFFFFFFFFF
    return (bajo >> 32) & 0xFDFFFFFF != 0x5EFE or publica(str(ipaddress.ip_address(bajo & 0xFFFFFFFF)))

def servidor(nombre):
    """Nombre DNS normalizado, o `host` si no puede ser un servidor de Internet."""
    if not isinstance(nombre, str) or not 4 <= len(nombre) <= 253: raise Fallo("host")
    n = nombre.lower()
    if not n.isascii():
        try: n = n.encode("idna").decode()
        except UnicodeError: raise Fallo("host") from None
    partes = n.split(".")
    if len(partes) < 2 or not all(re.fullmatch(r"[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?", p) for p in partes): raise Fallo("host")
    if not re.fullmatch(r"[a-z]{2,63}|xn--[a-z0-9-]{2,59}", partes[-1]): raise Fallo("host")
    if any(n == v or n.endswith("."+v) for v in VETADOS): raise Fallo("host")
    return n

class Dns:
    """Consultas mínimas (A, AAAA, MX) al resolutor de /etc/resolv.conf, sin dominios de búsqueda ni /etc/hosts."""
    TIPOS = {"A": 1, "CNAME": 5, "MX": 15, "AAAA": 28}
    def __init__(self, servidores=None, puerto=53, espera=2.5):
        self.puerto, self.espera = puerto, espera
        self.servidores = servidores
    def _lista(self):
        if self.servidores: return self.servidores
        try: filas = Path("/etc/resolv.conf").read_text(errors="replace").splitlines()
        except OSError: filas = []
        out = []
        for f in filas:
            m = re.match(r"\s*nameserver\s+([0-9A-Fa-f:.]+)\s*$", f)
            if m: out.append(m[1])
        return out[:3] or ["127.0.0.53"]
    @staticmethod
    def _nombre(b, i, vueltas=0):
        partes, fin, largo = [], None, 0
        while True:
            n = b[i]
            if n & 0xC0 == 0xC0:
                destino = (n & 0x3F) << 8 | b[i+1]
                if fin is None: fin = i+2
                vueltas += 1
                if vueltas > 32 or destino >= i: raise ValueError
                i = destino
                continue
            if n > 63: raise ValueError
            i += 1
            if not n: return ".".join(partes), (i if fin is None else fin)
            largo += n+1
            if largo > 254 or i+n > len(b): raise ValueError
            partes.append(b[i:i+n].decode("ascii", "replace").lower())
            i += n
    def _leer(self, b, ident, pregunta):
        """(rcode, truncada, registros) o None si no es la respuesta a nuestra pregunta."""
        try:
            if len(b) < 12 or b[:2] != ident: return None
            marcas, qd, an = struct.unpack("!HHH", b[2:8])
            if not marcas & 0x8000 or marcas & 0x7800 or qd != 1 or b[12:12+len(pregunta)].lower() != pregunta: return None
            i = 12+len(pregunta)
            filas = []
            for _ in range(min(an, 64)):
                if marcas & 0x0200: break
                dueno, i = self._nombre(b, i)
                tipo, clase, _, largo = struct.unpack("!HHIH", b[i:i+10])
                i += 10
                dato = b[i:i+largo]
                if len(dato) != largo: raise ValueError
                if clase == 1:
                    if tipo == 1 and largo == 4: filas.append((dueno, "A", str(ipaddress.IPv4Address(dato))))
                    elif tipo == 28 and largo == 16: filas.append((dueno, "AAAA", str(ipaddress.IPv6Address(dato))))
                    elif tipo == 5: filas.append((dueno, "CNAME", self._nombre(b, i)[0]))
                    elif tipo == 15: filas.append((dueno, "MX", (struct.unpack("!H", dato[:2])[0], self._nombre(b, i+2)[0])))
                i += largo
            return marcas & 15, bool(marcas & 0x0200), filas
        except (ValueError, IndexError, struct.error): return None
    def _pregunta(self, ip, nombre, tipo, tcp):
        ident = secrets.token_bytes(2)
        q = b"".join(bytes([len(p)])+p.encode() for p in nombre.split("."))+b"\0"+struct.pack("!HH", self.TIPOS[tipo], 1)
        paquete = ident+struct.pack("!HHHHH", 0x0100, 1, 0, 0, 0)+q
        limite = time.monotonic()+self.espera
        with socket.socket(socket.AF_INET6 if ":" in ip else socket.AF_INET, socket.SOCK_STREAM if tcp else socket.SOCK_DGRAM) as s:
            s.settimeout(self.espera)
            s.connect((ip, self.puerto))        # conectado: el núcleo descarta lo que no venga del resolutor
            if tcp:
                s.sendall(struct.pack("!H", len(paquete))+paquete)
                def exacto(n):
                    b = b""
                    while len(b) < n:
                        s.settimeout(max(0.01, limite-time.monotonic()))
                        t = s.recv(n-len(b))
                        if not t: raise OSError
                        b += t
                    return b
                return self._leer(exacto(struct.unpack("!H", exacto(2))[0]), ident, q)
            s.send(paquete)
            while True:
                queda = limite-time.monotonic()
                if queda <= 0: raise TimeoutError
                s.settimeout(queda)
                r = self._leer(s.recv(4096), ident, q)
                if r: return r
    def consulta(self, nombre, tipo):
        """Registros del tipo pedido siguiendo los CNAME de la propia respuesta. `dns` si el nombre no existe."""
        for ip in self._lista()*2:
            try:
                r = self._pregunta(ip, nombre, tipo, False)
                if r and r[1]: r = self._pregunta(ip, nombre, tipo, True)
            except OSError: continue
            if not r: continue
            if r[0] == 3: raise Fallo("dns")
            if r[0]: continue
            for _ in range(8):
                salto = next((v for d, t, v in r[2] if t == "CNAME" and d == nombre), None)
                if not salto or tipo == "CNAME": break
                nombre = salto
            return [v for d, t, v in r[2] if t == tipo and d == nombre]
        raise Fallo("network", "dns")
    def direcciones(self, nombre):
        out, error = [], None
        for tipo in ("A", "AAAA"):
            try: out += self.consulta(nombre, tipo)
            except Fallo as e:
                if e.codigo == "dns": raise
                error = e
        if not out and error: raise error
        return out
    def mx(self, dominio):
        filas = sorted(self.consulta(dominio, "MX"))
        return [n for _, n in filas if re.fullmatch(r"[a-z0-9_.-]{3,253}", n)]

def contexto_tls():
    """TLS 1.2 o superior con las CA del sistema. Sin create_default_context: no se atiende a variables de entorno."""
    c = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)     # verifica cadena y nombre
    c.minimum_version = ssl.TLSVersion.TLSv1_2
    c.hostname_checks_common_name = False
    ca = "/etc/ssl/certs/ca-certificates.crt"
    if os.path.exists(ca): c.load_verify_locations(ca)
    else: c.load_default_certs()
    return c

class Canal:
    """Conexión con lectura acotada. `limite` es el instante en que se abandona la operación entera."""
    def __init__(self, s, limite):
        self.s, self.limite = s, limite
        try: s.setsockopt(socket.IPPROTO_TCP, socket.TCP_NODELAY, 1)
        except OSError: pass
        self.buf = bytearray()
        self.i = 0
        self.cifrado = False
        self.espera = CONEXION      # hasta recibir el saludo del servidor; después, ORDEN
    def _plazo(self, tope=0):
        queda = self.limite-time.monotonic()
        if queda <= 0: raise Fallo("timeout")
        self.s.settimeout(min(queda, tope or self.espera))
    def saludo(self, tope=65536):
        l = self.linea(tope)
        self.espera = ORDEN
        return l
    def _recibir(self, vista=None):
        self._plazo()
        try:
            if vista is not None:
                n = self.s.recv_into(vista, min(len(vista), 1 << 16))
                if n: return n
            else:
                d = self.s.recv(1 << 16)
                if d:
                    self.buf += d
                    return len(d)
        except TimeoutError: raise Fallo("timeout") from None
        except (OSError, ValueError): raise Fallo("network", "cut") from None
        raise Fallo("network", "cut")
    def linea(self, tope=LINEA):
        desde = self.i
        while True:
            j = self.buf.find(b"\n", desde)
            if j >= 0:
                l = bytes(self.buf[self.i:j])
                self.i = j+1
                if self.i > 1 << 16:
                    del self.buf[:self.i]
                    self.i = 0
                if len(l) > tope: raise Fallo("network", "hostile")
                return l[:-1] if l.endswith(b"\r") else l
            desde = len(self.buf)
            if desde-self.i > tope: raise Fallo("network", "hostile")
            self._recibir()
    def exacto(self, n):
        out = bytearray(n)
        vista = memoryview(out)
        hay = min(n, len(self.buf)-self.i)
        vista[:hay] = self.buf[self.i:self.i+hay]
        self.i += hay
        if self.i == len(self.buf):
            self.buf.clear()
            self.i = 0
        while hay < n: hay += self._recibir(vista[hay:])
        return out
    def escribir(self, datos):
        vista = memoryview(datos)
        try:
            for i in range(0, len(vista), 1 << 16):
                self._plazo()
                self.s.sendall(vista[i:i+(1 << 16)])
        except TimeoutError: raise Fallo("timeout") from None
        except (OSError, ValueError): raise Fallo("network", "cut") from None
    def cifrar(self, contexto, nombre):
        # Lo recibido antes de TLS no lo ha firmado nadie: se descarta.
        self.buf.clear()
        self.i = 0
        self._plazo()
        try:
            self.s = contexto.wrap_socket(self.s, server_hostname=nombre, do_handshake_on_connect=False)
            self._plazo(CONEXION)
            self.s.do_handshake()
        except ssl.SSLCertVerificationError as e:
            raise Fallo("tls", detail={10: "expired", 9: "expired", 62: "name", 18: "untrusted", 19: "untrusted", 20: "untrusted", 21: "untrusted"}.get(e.verify_code, "invalid")) from None
        except TimeoutError: raise Fallo("timeout") from None
        # Un cierre durante el saludo TLS es un corte: `tls` queda para lo que el certificado o el protocolo tienen mal.
        except (ssl.SSLEOFError, ssl.SSLZeroReturnError, ssl.SSLSyscallError): raise Fallo("network", "cut") from None
        except (ssl.SSLError, ValueError): raise Fallo("tls", detail="protocol") from None
        except OSError: raise Fallo("network", "cut") from None
        self.cifrado = True
    def cerrar(self):
        try: self.s.close()
        except OSError: pass

class Red:
    """Única salida a Internet: comprueba el nombre y TODAS sus direcciones y conecta a la IP comprobada."""
    def __init__(self, resolver=None, abrir=None, contexto=None, mx=None):
        dns = Dns()
        self.resolver = resolver or dns.direcciones
        self.mx = mx or dns.mx
        self.abrir = abrir or (lambda ip, puerto, espera: socket.create_connection((ip, puerto), espera))
        self.contexto = contexto or contexto_tls()
    def conectar(self, nombre, puerto, tipo, limite, paso=lambda k: None):
        paso("dns")
        nombre = servidor(nombre)
        if (tipo, puerto) not in PUERTOS: raise Fallo("host")
        ips = list(dict.fromkeys(self.resolver(nombre)))
        if not ips: raise Fallo("dns")
        if not all(publica(ip) for ip in ips): raise Fallo("host")
        paso("connect")
        final = min(limite, time.monotonic()+CONEXION)
        error = Fallo("network")
        for ip in ips[:4]:
            queda = final-time.monotonic()
            if queda <= 0: raise Fallo("timeout")
            try: return Canal(self.abrir(ip, puerto, queda), limite)
            except TimeoutError: error = Fallo("timeout")
            except ConnectionRefusedError: error = Fallo("refused")
            except OSError:
                if error.codigo == "network": error = Fallo("network", "unreachable")
        raise error from None

# ── IMAP ──

def de_utf7(b):
    """Nombre de carpeta IMAP (UTF-7 modificado) → texto."""
    def trozo(m):
        if not m[1]: return "&"
        d = m[1].replace(",", "/")
        return base64.b64decode(d+"="*(-len(d) % 4)).decode("utf-16-be")
    try: return re.sub(r"&([A-Za-z0-9+,]*)-", trozo, b.decode("ascii"))
    except (ValueError, UnicodeError): return b.decode("utf-8", "replace")

def a_utf7(s):
    out = []
    for claro, grupo in groupby(s, lambda c: " " <= c <= "~"):
        t = "".join(grupo)
        out.append(t.replace("&", "&-") if claro else "&"+base64.b64encode(t.encode("utf-16-be")).decode().rstrip("=").replace("/", ",")+"-")
    return "".join(out).encode()

FICHA = re.compile(rb'\s*(?:(\()|(\))|"((?:[^"\\]|\\.)*)"|((?:[^\s()"\[]|\[[^\]]*\])+))')
LIT = re.compile(rb"~?\{(\d{1,12})\+?\}$")

def analizar(trozos):
    """Respuesta IMAP (líneas y literales alternados) → lista anidada. Átomos y cadenas en bytes; NIL = None."""
    pila = [[]]
    fichas = 0
    for k, t in enumerate(trozos):
        if k % 2:
            pila[-1].append(t)
            continue
        m = LIT.search(t) if k+1 < len(trozos) else None
        i, fin = 0, m.start() if m else len(t)
        while i < fin:
            m = FICHA.match(t, i, fin)
            if not m:
                if t[i:fin].strip(): raise Fallo("network", "hostile")
                break
            i = m.end()
            fichas += 1
            if fichas > 200_000: raise Fallo("network", "hostile")
            if m[1]:
                if len(pila) > 30: raise Fallo("network", "hostile")
                pila[-1].append([])
                pila.append(pila[-1][-1])
            elif m[2]:
                if len(pila) < 2: raise Fallo("network", "hostile")
                pila.pop()
            elif m[4] is not None: pila[-1].append(None if m[4].upper() == b"NIL" else m[4])
            else: pila[-1].append(re.sub(rb"\\(.)", rb"\1", m[3]))
    if len(pila) != 1: raise Fallo("network", "hostile")
    return pila[0]

class Lit(bytes):
    """Argumento que se envía como literal IMAP."""

def cita(b):
    return b'"'+b+b'"' if re.fullmatch(rb"[ !#-\[\]-~]*", b) else Lit(b)

def conjunto(uids):
    """UID → conjunto IMAP con rangos («4:9,12»)."""
    out = []
    for u in sorted(uids):
        if out and out[-1][1] == u-1: out[-1][1] = u
        else: out.append([u, u])
    return b",".join(b"%d" % a if a == b else b"%d:%d" % (a, b) for a, b in out)

def rangos(texto):
    out = []
    for p in bytes(texto).split(b","):
        m = re.fullmatch(rb"(\d{1,10})(?::(\d{1,10}))?", p)
        if not m: raise Fallo("network", "hostile")
        a, b = int(m[1]), int(m[2] or m[1])
        out.append((min(a, b), max(a, b)))
    return out

def espera_de(texto):
    m = re.search(r"backoff time:? (\d{1,9}) *milli", texto)
    return min(86400, int(m[1])//1000+1) if m else 60

ROLES = {b"\\sent": "sent", b"\\drafts": "drafts", b"\\archive": "archive", b"\\junk": "spam", b"\\trash": "trash"}
VIRTUALES = {b"\\noselect", b"\\nonexistent", b"\\all", b"\\flagged", b"\\important"}
NOMBRES = {
    "sent": ("sent", "sent items", "sent messages", "sent mail", "enviados", "elementos enviados", "mensajes enviados", "correo enviado"),
    "drafts": ("drafts", "draft", "borradores", "borrador"),
    "archive": ("archive", "archives", "archivo", "archivados", "archivado", "archivar", "all mail", "todos"),
    "spam": ("junk", "spam", "junk email", "junk e-mail", "bulk mail", "bulk", "correo no deseado", "correo basura", "no deseado", "no deseados"),
    "trash": ("trash", "deleted items", "deleted messages", "deleted", "papelera", "papelera de reciclaje", "elementos eliminados", "eliminados", "mensajes eliminados", "bin"),
}
# Exchange enseña por IMAP carpetas que no son de correo.
NO_CORREO = {"calendar", "calendario", "contacts", "contactos", "tasks", "tareas", "notes", "notas", "journal", "diario", "outbox", "bandeja de salida",
             "sync issues", "problemas de sincronizacion", "conversation history", "historial de conversaciones", "rss feeds", "fuentes rss"}

def llano(s):
    s = unicodedata.normalize("NFKD", s.casefold())
    return "".join(c for c in s if not unicodedata.combining(c)).strip()

def huella(b, n=10): return hashlib.sha256(b).hexdigest()[:n]

class Imap:
    def __init__(self, canal, tope=LITERAL):
        self.c, self.tope = canal, tope
        self.n = 0
        self.caps = set()
        self.adios = ""
        self.puesto = {}
        self.identificado = False
    def _caps(self, b):
        self.caps = {x.decode("ascii", "replace").upper() for x in b.split()[:200]}
    def saludo(self):
        l = self.c.saludo()
        m = re.match(rb"\* (OK|PREAUTH|BYE)\b *(.*)", l, re.I | re.S)
        if not m: raise Fallo("network", "protocol")
        if m[1].upper() == b"BYE": raise self._error("BYE", "", m[2].decode("latin-1"), "saludo")
        # Una sesión ya abierta por el servidor no es la nuestra (y antes de TLS sería un engaño).
        if m[1].upper() == b"PREAUTH": raise Fallo("network", "protocol")
        k = re.match(rb"\[CAPABILITY ([^\]]*)\]", m[2], re.I)
        self.caps = set()
        if k: self._caps(k[1])
    def starttls(self, contexto, nombre):
        if not self.caps: self.orden(b"CAPABILITY")
        if "STARTTLS" not in self.caps: raise Fallo("starttls")
        try: self.orden(b"STARTTLS")
        except Fallo as e:
            if e.codigo in FINOS or e.extra.get("why") == "cut": raise
            raise Fallo("starttls") from None
        self.c.cifrar(contexto, nombre)
        self.caps = set()       # lo anunciado sin cifrar no cuenta
        self.adios = ""
    def _respuesta(self):
        trozos, total = [], 0
        while True:
            l = self.c.linea()
            trozos.append(l)
            m = LIT.search(l)
            # En el texto libre de un OK/NO/BAD no hay literales aunque termine en llaves.
            if not m or (len(trozos) == 1 and re.match(rb"\S+ (?:OK|NO|BAD|BYE|PREAUTH)\b|\+", l, re.I)): return trozos
            n = int(m[1])
            total += n
            if n > self.tope or total > self.tope+LINEA or len(trozos) > 60: raise Fallo("network", "hostile")
            trozos.append(self.c.exacto(n))
    def _error(self, estado, codigo, texto, fase):
        codigo, t = codigo.split(" ")[0].upper(), texto.lower()
        if codigo in LIMITES or MUCHOS.search(t): return Fallo("limit", retry=espera_de(t))
        if fase == "auth":
            if codigo == "CONTACTADMIN" or APAGADO.search(t): return Fallo("disabled")
            if codigo in ("UNAVAILABLE", "SERVERBUG") or "temporar" in t or estado in ("BAD", "BYE"): return Fallo("network", "protocol" if estado == "BAD" else "unavailable")
            return Fallo("auth")
        if codigo in ("NONEXISTENT", "TRYCREATE") or re.search(r"exist|not found|no such|unknown mailbox", t): return Fallo("gone")
        if codigo == "PRIVACYREQUIRED": return Fallo("starttls")
        return Fallo("network", {"NO": "refusal", "BAD": "protocol"}.get(estado, "unavailable"))
    def orden(self, *partes, al=None, fase="", sigue=()):
        """Envía una orden y espera su final. `al(tipo, trozos)` recibe las respuestas de datos; `sigue` son las
        contestaciones a cada «+» (SASL). Devuelve el código entre corchetes del OK («COPYUID 1 2 3» o vacío)."""
        self.n += 1
        tag = b"P%d" % self.n
        sigue = list(sigue)
        pendientes = []
        actual = tag
        for p in partes:
            if isinstance(p, tuple): p, largo = p[0], len(p[0])     # (vista,) = literal grande sin copiar
            elif isinstance(p, Lit): largo = len(p)
            else:
                actual += b" "+p
                continue
            actual += b" {%d}\r\n" % largo
            pendientes.append((actual, p))
            actual = b""
        for linea, dato in pendientes:
            self.c.escribir(linea)
            final = self._hasta(tag, al, fase, continuar=True)
            if final is not None: return final
            self.c.escribir(dato)
        self.c.escribir(actual+b"\r\n")
        while True:
            final = self._hasta(tag, al, fase, continuar=True)
            if final is not None: return final
            self.c.escribir((sigue.pop(0) if sigue else b"" if fase == "auth" else b"*")+b"\r\n")
    def _hasta(self, tag, al, fase, continuar):
        tope = 500_000
        while True:
            tope -= 1
            if tope < 0: raise Fallo("network", "hostile")
            try: tr = self._respuesta()
            except Fallo as e:
                if e.extra.get("why") == "cut" and self.adios: raise self._error("BYE", "", self.adios, fase) from None
                raise
            l = tr[0]
            if l[:1] == b"+":
                if continuar: return None
                raise Fallo("network", "protocol")
            if l[:2] == b"* ":
                self._dato(l, tr, al)
                continue
            m = re.match(rb"(\S+) (OK|NO|BAD)\b *(?:\[([^\]]*)\])? *(.*)", l, re.I | re.S)
            if not m or m[1] != tag: raise Fallo("network", "protocol")
            estado, codigo, texto = m[2].decode().upper(), (m[3] or b"").decode("latin-1"), m[4].decode("latin-1")
            if estado != "OK": raise self._error(estado, codigo, texto, fase)
            if codigo.upper().startswith("CAPABILITY "): self._caps(codigo[11:].encode("latin-1"))
            return codigo
    def _dato(self, l, tr, al):
        m = re.match(rb"\* (?:(\d{1,10}) )?([A-Za-z]+) ?", l)
        if not m: return
        tipo = m[2].upper().decode()
        if tipo == "CAPABILITY": self._caps(l[m.end():])
        elif tipo == "BYE": self.adios = l[m.end():].decode("latin-1") or "bye"
        elif tipo == "EXISTS" and m[1]: self.puesto["EXISTS"] = int(m[1])
        elif tipo == "OK":
            k = re.match(rb"\[([A-Za-z-]+) ?([^\]]*)\]", l[m.end():])
            if k: self.puesto[k[1].upper().decode()] = k[2].decode("latin-1")
        elif al: al(tipo, tr)
    def autenticar(self, usuario, clave, metodo="auto", oauth=False):
        if not self.c.cifrado: raise Fallo("starttls")
        if not self.caps: self.orden(b"CAPABILITY")
        u, k = usuario.encode(), clave.encode()
        def sasl(nombre, dato):
            dato = base64.b64encode(dato)
            if "SASL-IR" in self.caps: self.orden(b"AUTHENTICATE", nombre, dato, fase="auth")
            else: self.orden(b"AUTHENTICATE", nombre, fase="auth", sigue=[dato])
        antes = self.caps
        self.caps = set()
        try:
            if oauth:
                self.caps = antes
                if "AUTH=XOAUTH2" not in antes: raise Fallo("disabled")
                sasl(b"XOAUTH2", b"user="+u+b"\x01auth=Bearer "+k+b"\x01\x01")
            elif metodo == "plain" or (metodo == "auto" and "AUTH=PLAIN" in antes):
                self.caps = antes
                sasl(b"PLAIN", b"\0"+u+b"\0"+k)
            elif "LOGINDISABLED" not in antes: self.orden(b"LOGIN", cita(u), cita(k), fase="auth")
            elif "AUTH=LOGIN" in antes: self.orden(b"AUTHENTICATE", b"LOGIN", fase="auth", sigue=[base64.b64encode(u), base64.b64encode(k)])
            else: raise Fallo("disabled")
        finally:
            u = k = None
        if self.caps is antes or not self.caps:
            self.caps = set()
            self.orden(b"CAPABILITY")
        self.qresync = False
        if "ENABLE" in self.caps and "QRESYNC" in self.caps:
            try:
                self.orden(b"ENABLE", b"QRESYNC")
                self.qresync = True
            except Fallo as e:
                if e.extra.get("why") not in ("refusal", "protocol"): raise
    def carpetas(self, exchange=False):
        """Carpetas con mensajes: [{raw,path,name,role,sep}], sin las virtuales. La entrada va primero."""
        filas, virtuales = [], []
        def al(tipo, tr):
            if tipo != "LIST": return
            v = analizar(tr)
            if len(v) < 5 or not isinstance(v[2], list) or v[4] is None or isinstance(v[4], list): return
            crudo = bytes(v[4])
            if len(filas) >= 1000 or len(crudo) > 1000 or not crudo: return
            marcas = {x.lower() for x in v[2] if isinstance(x, bytes)}
            filas.append((crudo, marcas, v[3].decode("latin-1") if isinstance(v[3], bytes) else ""))
        extra = (b"RETURN", b"(SPECIAL-USE)") if {"LIST-EXTENDED", "SPECIAL-USE"} <= self.caps else ()
        self.orden(b"LIST", b'""', b'"*"', *extra, al=al)
        out, vistas = [], set()
        for crudo, marcas, sep in filas:
            if crudo.upper() == b"INBOX": crudo = b"INBOX"
            if crudo in vistas: continue
            vistas.add(crudo)
            ruta = de_utf7(crudo)
            ruta = re.sub(r"[\x00-\x1f\x7f]", " ", ruta)
            nombre = ruta.rsplit(sep, 1)[-1] if sep else ruta
            if marcas & VIRTUALES or (exchange and llano(ruta.split(sep, 1)[0] if sep else ruta) in NO_CORREO):
                virtuales.append(crudo)
                continue
            rol = "inbox" if crudo == b"INBOX" else next((r for m, r in ROLES.items() if m in marcas), "")
            out.append(dict(raw=crudo, path=ruta, name=nombre or ruta, role=rol, sep=sep))
        if not any(c["role"] == "inbox" for c in out): out.insert(0, dict(raw=b"INBOX", path="INBOX", name="INBOX", role="inbox", sep=""))
        puestos = set()
        for c in out:       # una sola carpeta por función: la primera que el servidor señale
            if c["role"] in puestos: c["role"] = ""
            elif c["role"]: puestos.add(c["role"])
        def arriba(c):
            padre = c["path"][:-len(c["name"])].strip(c["sep"] or " ")
            return padre.upper() in ("", "INBOX", "[GMAIL]")
        for rol, nombres in NOMBRES.items():
            if rol in puestos: continue
            mejor = min((c for c in out if not c["role"] and arriba(c) and llano(c["name"]) in nombres), key=lambda c: nombres.index(llano(c["name"])), default=None)
            if mejor: mejor["role"] = rol
        orden = ("inbox", "sent", "drafts", "archive", "", "spam", "trash")
        return sorted(out, key=lambda c: orden.index(c["role"]))
    def abrir(self, crudo, escribir=False):
        """Selecciona la carpeta: {v,n,exists,m}. Un NO del servidor es `gone` (esa carpeta, no la cuenta)."""
        def intentar():
            self.puesto = {}
            self.orden(b"SELECT" if escribir else b"EXAMINE", cita(crudo), *((b"(CONDSTORE)",) if "CONDSTORE" in self.caps else ()))
        try: intentar()
        except Fallo as e:
            if e.extra.get("why") != "refusal": raise
            # Algunos servidores (NetEase) exigen que el programa se identifique antes de abrir carpetas.
            if "ID" not in self.caps or self.identificado: raise Fallo("gone") from None
            self.identificado = True
            try:
                self.orden(b"ID", b'("name" "CRM" "version" "1")')
                intentar()
            except Fallo as e:
                if e.extra.get("why") in ("refusal", "protocol"): raise Fallo("gone") from None
                raise
        p = self.puesto
        def num(k, tope=0xFFFFFFFF):
            return int(p[k]) if str(p.get(k, "")).isdecimal() and int(p[k]) <= tope else 0
        info = dict(v=num("UIDVALIDITY"), n=num("UIDNEXT"), exists=p.get("EXISTS", 0), m=0 if "NOMODSEQ" in p else num("HIGHESTMODSEQ", 1 << 63))
        if not info["v"]: raise Fallo("unsupported", "uidvalidity")
        if not info["n"]:
            uids = []
            if info["exists"]: self.traer([b"*"], b"(UID)", lambda u, d: uids.append(u))
            info["n"] = max(uids, default=0)+1
        return info
    def estado(self, crudo):
        out = {}
        def al(tipo, tr):
            if tipo != "STATUS": return
            v = analizar(tr)
            if v and isinstance(v[-1], list):
                for k, x in zip(v[-1][::2], v[-1][1::2]):
                    if isinstance(k, bytes) and isinstance(x, bytes) and x.isdigit(): out[k.upper().decode("latin-1")] = int(x)
        try: self.orden(b"STATUS", cita(crudo), b"(UIDVALIDITY UIDNEXT MESSAGES UNSEEN"+(b" HIGHESTMODSEQ" if "CONDSTORE" in self.caps else b"")+b")", al=al)
        except Fallo as e:
            if e.extra.get("why") == "refusal": raise Fallo("gone") from None       # esa carpeta, no la cuenta
            raise
        return out
    def buscar(self, *criterio):
        out = array("I")
        def al(tipo, tr):
            if tipo != "SEARCH": return
            for x in tr[0].split()[2:]:
                if not x.isdigit(): break       # «(MODSEQ n)» al final
                if 0 < int(x) <= 0xFFFFFFFF: out.append(int(x))
            if len(out) > 2_000_000: raise Fallo("network", "hostile")
        self.orden(b"UID", b"SEARCH", *criterio, al=al)
        return array("I", sorted(set(out)))
    def lista(self, existen, *criterio):
        """SEARCH de toda la carpeta por tandas de números de secuencia: ninguna respuesta pasa de una línea."""
        out = array("I")
        for i in range(1, existen+1, TANDA): out.extend(self.buscar(b"%d:%d" % (i, min(existen, i+TANDA-1)), *criterio))
        return array("I", sorted(set(out)))
    def traer(self, conjuntos, items, al, extra=()):
        """UID FETCH. `al(uid, {clave: valor})`; las claves BODY[…] llegan como «BODY»."""
        def dato(tipo, tr):
            if tipo != "FETCH":
                if tipo == "VANISHED": al(0, dict(VANISHED=tr[0]))
                return
            v = analizar(tr)
            if len(v) != 4 or not isinstance(v[3], list): return
            d = {}
            for k, x in zip(v[3][::2], v[3][1::2]):
                if isinstance(k, bytes): d["BODY" if k.upper().startswith(b"BODY[") else k.upper().decode("latin-1")] = x
            u = d.get("UID")
            if isinstance(u, bytes) and u.isdigit() and 0 < int(u) <= 0xFFFFFFFF: al(int(u), d)
        for c in conjuntos: self.orden(b"UID", b"FETCH", c, items, *extra, al=dato)
    def salir(self):
        try:
            self.c.limite = min(self.c.limite, time.monotonic()+3)
            self.c.escribir(b"PZ LOGOUT\r\n")
        except Fallo: pass
        self.c.cerrar()

def marcas(lista):
    """\\Seen=1, \\Flagged=2, \\Answered=4."""
    b = 0
    for x in lista if isinstance(lista, list) else ():
        if isinstance(x, bytes): b |= {b"\\seen": 1, b"\\flagged": 2, b"\\answered": 4}.get(x.lower(), 0)
    return b

# ── POP3 ──

class Pop:
    """Lectura por POP3. El único cambio posible en un servidor POP3 es borrar, y esa orden no se escribe aquí."""
    def __init__(self, canal, tope=LITERAL):
        self.c, self.tope = canal, tope
        self.caps = {}
    def _linea(self, fase=""):
        l = self.c.linea(65536)
        if l[:3] == b"+OK" or l[:1] == b"+": return l
        t = l.decode("latin-1").lower()
        if l[:4].upper() != b"-ERR": raise Fallo("network", "protocol")
        if "[in-use]" in t or "[login-delay]" in t or MUCHOS.search(t): raise Fallo("limit", retry=espera_de(t))
        if "[sys/" in t: raise Fallo("network", "unavailable")
        if fase == "auth": raise Fallo("disabled" if APAGADO.search(t) else "auth")
        raise Fallo("network", "refusal")
    def orden(self, linea, fase=""):
        self.c.escribir(linea+b"\r\n")
        return self._linea(fase)
    def _varias(self):
        for _ in range(1_000_000):
            l = self.c.linea(65536)
            if l == b".": return
            yield l[1:] if l[:1] == b"." else l
        raise Fallo("network", "hostile")
    def _capa(self):
        self.caps = {}
        try: self.orden(b"CAPA")
        except Fallo as e:
            if e.extra.get("why") != "refusal": raise
            return
        for l in self._varias():
            k = l.decode("latin-1").upper().split()
            if k and len(self.caps) < 100: self.caps[k[0]] = k[1:]
    def saludo(self):
        self._linea()
        self.c.espera = ORDEN
    def starttls(self, contexto, nombre):
        self._capa()
        if "STLS" not in self.caps: raise Fallo("starttls")
        try: self.orden(b"STLS")
        except Fallo as e:
            if e.extra.get("why") == "refusal": raise Fallo("starttls") from None
            raise
        self.c.cifrar(contexto, nombre)
    def autenticar(self, usuario, clave, metodo="auto", oauth=False):
        if not self.c.cifrado: raise Fallo("starttls")
        if oauth: raise Fallo("unsupported")
        self._capa()
        u, k = usuario.encode(), clave.encode()
        if metodo == "plain" or (metodo == "auto" and "PLAIN" in self.caps.get("SASL", ())):
            self.orden(b"AUTH PLAIN", "auth")
            self.orden(base64.b64encode(b"\0"+u+b"\0"+k), "auth")
        else:
            self.orden(b"USER "+u, "auth")
            self.orden(b"PASS "+k, "auth")
    def cuantos(self):
        p = self.orden(b"STAT").split()
        if len(p) < 2 or not p[1].isdigit(): raise Fallo("network", "protocol")
        return int(p[1])
    def uidl(self):
        """[(número, huella de 12 bytes)] en el orden del servidor."""
        try: self.orden(b"UIDL")
        except Fallo as e:
            if e.extra.get("why") == "refusal": raise Fallo("unsupported", "uidl") from None
            raise
        out, vistos = [], set()
        for l in self._varias():
            p = l.split(None, 1)
            if len(p) != 2 or not p[0].isdigit() or not p[1].strip(): raise Fallo("unsupported", "uidl")
            h = hashlib.sha256(p[1].strip()).digest()[:12]
            if h in vistos: continue
            vistos.add(h)
            out.append((int(p[0]), h))
            if len(out) > 300_000: raise Fallo("network", "hostile")
        return out
    def tamanos(self):
        self.orden(b"LIST")
        out = {}
        for l in self._varias():
            p = l.split()
            if len(p) >= 2 and p[0].isdigit() and p[1].isdigit(): out[int(p[0])] = int(p[1])
        return out
    def mensaje(self, orden, tope):
        """Contenido de RETR o TOP. Si pasa de `tope` se abandona con `large` (y la conexión deja de servir)."""
        self.orden(orden)
        out = bytearray()
        while True:
            l = self.c.linea()
            if l == b".": return out
            if len(out)+len(l) > tope: raise Fallo("large")
            out += l[1:] if l[:1] == b"." else l
            out += b"\r\n"
    def salir(self):
        try:
            self.c.limite = min(self.c.limite, time.monotonic()+3)
            self.orden(b"QUIT")
        except Fallo: pass
        self.c.cerrar()

# ── SMTP ──

class Smtp:
    def __init__(self, canal, dominio="crm.invalid"):
        self.c, self.dominio = canal, dominio
        self.ext, self.secretos = {}, ()
    def _leer(self):
        textos = []
        while True:
            l = self.c.linea(8192)
            m = re.match(rb"(\d{3})([ -]?)(.*)", l, re.S)
            if not m or len(textos) > 200: raise Fallo("network", "protocol")
            textos.append(m[3].decode("latin-1"))
            if m[2] != b"-": return int(m[1]), textos
    def _error(self, codigo, textos, fase):
        t = " ".join(textos).lower()
        if fase == "auth":
            if APAGADO.search(t): return Fallo("disabled")
            if codigo in (421, 450, 451, 454) or MUCHOS.search(t): return Fallo("limit", retry=espera_de(t))
            return Fallo("auth") if codigo >= 500 else Fallo("network", "unavailable")
        if codigo < 500: return Fallo("limit", retry=300 if codigo in (450, 451) else espera_de(t)) if codigo in (421, 450, 451, 452, 454) else Fallo("network", "refusal")
        if codigo == 530: return Fallo("auth")
        if codigo == 552 or "5.3.4" in t: return Fallo("large")
        if fase == "saludo": return Fallo("refused")
        if fase == "mail" or re.search(r"5\.7\.60|send ?as|sender address rejected|not owned by", t): return Fallo("sender")
        return Fallo("invalid", "recipient" if fase == "rcpt" else "content" if fase == "data" else "refusal")
    def orden(self, linea, fase, bien=(250,)):
        self.c.escribir(linea+b"\r\n")
        codigo, textos = self._leer()
        if codigo not in bien: raise self._error(codigo, textos, fase)
        return codigo, textos
    def saludo(self):
        codigo, textos = self._leer()
        self.c.espera = ORDEN
        if codigo != 220: raise self._error(codigo, textos, "saludo")
        self._ehlo()
    def _ehlo(self):
        self.ext = {}
        for t in self.orden(b"EHLO "+self.dominio.encode(), "saludo")[1][1:]:
            p = t.upper().replace("=", " ", 1).split()
            if p: self.ext[p[0]] = self.ext.get(p[0], [])+p[1:]
    def starttls(self, contexto, nombre):
        if "STARTTLS" not in self.ext: raise Fallo("starttls")
        try: self.orden(b"STARTTLS", "saludo", (220,))
        except Fallo as e:
            if e.codigo in FINOS or e.extra.get("why") == "cut": raise
            raise Fallo("starttls") from None
        self.c.cifrar(contexto, nombre)
        self._ehlo()
    def autenticar(self, usuario, clave, metodo="auto", oauth=False):
        if not self.c.cifrado: raise Fallo("starttls")
        modos = self.ext.get("AUTH", [])
        u, k = usuario.encode(), clave.encode()
        self.secretos = (clave, base64.b64encode(k).decode(), base64.b64encode(b"\0"+u+b"\0"+k).decode())
        if oauth:
            if "XOAUTH2" not in modos: raise Fallo("disabled")
            codigo, textos = self.orden(b"AUTH XOAUTH2 "+base64.b64encode(b"user="+u+b"\x01auth=Bearer "+k+b"\x01\x01"), "auth", (235, 334))
            if codigo == 334: self.orden(b"", "auth", (235,))       # el 334 trae el motivo; la línea vacía pide el rechazo
        elif not modos: raise Fallo("disabled")
        elif metodo == "plain" or (metodo == "auto" and "PLAIN" in modos):
            self.orden(b"AUTH PLAIN "+base64.b64encode(b"\0"+u+b"\0"+k), "auth", (235,))
        elif "LOGIN" in modos:
            self.orden(b"AUTH LOGIN", "auth", (334,))
            self.orden(base64.b64encode(u), "auth", (334,))
            self.orden(base64.b64encode(k), "auth", (235,))
        else: raise Fallo("disabled")
    def enviar(self, remite, destinos, mime, antes):
        """Entrega el mensaje. Todo fallo anterior al punto final es un «no enviado» (`no`); después, `unknown`."""
        fase = dict(sent="no")
        try:
            cabe = next((int(x) for x in self.ext.get("SIZE", []) if x.isdigit()), 0)
            if cabe and len(mime) > cabe: raise Fallo("large")
            self.orden(b"MAIL FROM:<"+remite.encode()+b">"+(b" SIZE=%d" % len(mime) if "SIZE" in self.ext else b""), "mail")
            malos, error = [], None
            for d in destinos:
                self.c.escribir(b"RCPT TO:<"+d.encode()+b">\r\n")
                codigo, textos = self._leer()
                if codigo in (250, 251, 252): continue
                e = self._error(codigo, textos, "rcpt")
                if not error or error.codigo == "limit": error = e
                # Lo que contesta el servidor explica por qué. Si repite la contraseña, se calla.
                t = " ".join(textos)
                malos.append(dict(a=d, code=codigo, text="" if any(x in t for x in self.secretos if x) else linea(t, 500)))
            if malos:
                try: self.orden(b"RSET", "rcpt")
                except Fallo: pass
                error.extra.update(rejected=[x["a"] for x in malos], refused=malos)
                raise error
            antes()
            self.orden(b"DATA", "data", (354,))
            vista = mime.vista()
            previo = b"\r\n"
            for i in range(0, len(vista), 1 << 16):
                t = bytes(vista[i:i+(1 << 16)])
                doble = re.sub(rb"(?<=\r\n)\.", b"..", previo+t)[2:]        # puntos iniciales, también entre trozos
                self.c.escribir(doble)
                previo = (previo+t)[-2:]
            fin = b".\r\n" if previo == b"\r\n" else b"\r\n.\r\n"
            fase["sent"] = "unknown"
            self.c.limite = time.monotonic()+30
            self.c.escribir(fin)
            codigo, textos = self._leer()
            if codigo != 250:
                if 400 <= codigo < 600: fase["sent"] = "no"
                raise self._error(codigo, textos, "data")
        except Fallo as e:
            e.extra.update(fase)
            raise
    def salir(self):
        try:
            self.c.limite = min(self.c.limite, time.monotonic()+3)
            self.c.escribir(b"QUIT\r\n")
        except Fallo: pass
        self.c.cerrar()

# ── Mensaje recibido → Incoming ──

def palabras(s):
    """Palabras codificadas (RFC 2047) → texto. Lo que no se entiende se conserva."""
    if "=?" not in s: return s
    out, pos = [], 0
    for m in re.finditer(r"=\?([^?\s]{1,40})\?([bBqQ])\?([^?]*?)\?=", s):
        hueco = s[pos:m.start()]
        pos = m.end()
        try: dato = binascii.a2b_base64(m[3]+"===") if m[2] in "bB" else binascii.a2b_qp(m[3].encode("latin-1", "replace"), header=True)
        except (binascii.Error, ValueError):
            out.append(hueco+m[0])
            continue
        juego = m[1].split("*")[0].lower()
        if out and isinstance(out[-1], tuple) and not hueco.strip():
            if out[-1][0] == juego: out[-1] = (juego, out[-1][1]+dato)
            else: out.append((juego, dato))
        else: out += [hueco, (juego, dato)]
    out.append(s[pos:])
    return "".join(x if isinstance(x, str) else texto_de(x[1], x[0]) for x in out)

def texto_de(dato, juego):
    juego = (juego or "").strip().strip("\"'").lower()
    if juego in ("iso-8859-1", "latin1", "latin-1", "iso8859-1"): juego = "cp1252"      # como hacen los navegadores
    if juego in ("", "us-ascii", "ascii", "utf-8", "utf8", "unknown-8bit", "x-unknown"):
        try: return dato.decode("utf-8")
        except UnicodeDecodeError:
            if juego not in ("utf-8", "utf8"): juego = "cp1252"
    try: return dato.decode(juego or "utf-8", "replace")
    except (LookupError, ValueError, TypeError): return dato.decode("utf-8", "replace")

def recorta(s, tope):
    b = s.encode("utf-8", "replace")
    return (s, False) if len(b) <= tope else (b[:tope].decode("utf-8", "ignore"), True)

def linea(s, tope): return re.sub(r"[\x00-\x1f\x7f]+", " ", s).strip()[:tope]

def gente(valor):
    if not valor: return []
    out = []
    for nombre, dire in getaddresses([valor[:60000]], strict=False)[:300]:
        dire = dire.strip().lower()
        if "@" in dire and not re.search(r"[\s<>\x00-\x1f]", dire) and len(dire) <= 254: out.append(dict(n=linea(palabras(nombre), 200), a=dire))
    return out

def idents(valor):
    v = valor or ""
    return re.findall(r"<([^<>\s]{1,250})>", v) or [x for x in v.split() if len(x) <= 250][:1]

def cabeceras(buf, ini, fin):
    """({nombre: primer valor}, inicio del cuerpo) de una parte."""
    if buf[ini:ini+2] == b"\r\n": return {}, ini+2
    if buf[ini:ini+1] == b"\n": return {}, ini+1
    a, b = buf.find(b"\n\r\n", ini, fin), buf.find(b"\n\n", ini, fin)
    corte = min((x for x in (a, b) if x >= 0), default=-1)
    cuerpo = fin if corte < 0 else corte+(3 if corte == a else 2)
    bloque = bytes(buf[ini:min(fin if corte < 0 else corte, ini+262144)])
    try: texto = bloque.decode("utf-8")
    except UnicodeDecodeError: texto = bloque.decode("cp1252", "replace")
    out, nombre, partes = {}, None, []
    def cierra():
        if nombre: out.setdefault(nombre, "".join(partes).strip())
    for l in texto.split("\n")[:5000]:
        l = l.rstrip("\r")
        if l[:1] in (" ", "\t"): partes.append(" "+l.strip())
        else:
            cierra()
            k, dos, v = l.partition(":")
            nombre, partes = (k.strip().lower(), [v]) if dos and re.fullmatch(r"[!-9;-~]{1,100}\s*", k) else (None, [])
    cierra()
    return out, cuerpo

class Parte:
    __slots__ = ("num", "mime", "disp", "nombre", "cid", "juego", "cte", "ini", "fin", "adjunto")

def trozear(buf, ini, fin, borde):
    """[(inicio, fin)] de las partes de un multipart."""
    marca = b"--"+borde
    out, pos, desde = [], ini, None
    while len(out) < 300:
        j = buf.find(marca, pos, fin)
        if j < 0: break
        pos = j+len(marca)
        if j != ini and buf[j-1] != 10: continue
        final = buf[pos:pos+2] == b"--"
        k = buf.find(b"\n", pos, fin)
        k = fin if k < 0 else k
        if bytes(buf[pos+(2 if final else 0):k]).strip(b" \t\r"): continue
        if desde is not None:
            f = j-1 if j-1 >= desde else desde
            if f > desde and buf[f-1] == 13: f -= 1
            out.append((desde, max(desde, f)))
        desde = None if final else min(fin, k+1)
        pos = k
        if final: break
    if desde is not None and len(out) < 300: out.append((desde, fin))
    return out

def partes(buf, ini, fin, num="", nivel=0, cuenta=None):
    """Hojas del mensaje en orden, con la numeración de IMAP. Los mensajes adjuntos no se abren."""
    cuenta = cuenta if cuenta is not None else [0]
    cab, cuerpo = cabeceras(buf, ini, fin)
    m = Message()
    try:
        m["Content-Type"] = cab.get("content-type") or "text/plain"
        if cab.get("content-disposition"): m["Content-Disposition"] = cab["content-disposition"]
        mime, disp = m.get_content_type().lower(), (m.get_content_disposition() or "").lower()
        nombre, borde, juego = m.get_filename() or "", m.get_boundary() or "", m.get_param("charset") or ""
        if isinstance(juego, tuple): juego = juego[2]
    except Exception: mime, disp, nombre, borde, juego = "application/octet-stream", "", "", "", ""
    adjunto = bool(nombre) or disp == "attachment"
    if mime.startswith("multipart/") and disp != "attachment" and borde and nivel < 12:
        hijos = trozear(buf, cuerpo, fin, borde.encode("utf-8", "replace"))
        for k, (a, b) in enumerate(hijos):
            for p in partes(buf, a, b, f"{num}.{k+1}" if num else str(k+1), nivel+1, cuenta):
                yield p
        if hijos: return
    cuenta[0] += 1
    if cuenta[0] > 500: return
    p = Parte()
    p.num, p.mime, p.disp, p.nombre, p.juego, p.adjunto = num or "1", mime, disp, nombre, juego, adjunto
    p.cid = linea(cab.get("content-id", ""), 250).strip("<> ")
    p.cte = cab.get("content-transfer-encoding", "").split(";")[0].strip().lower()
    p.ini, p.fin = cuerpo, max(cuerpo, fin)
    yield p

NO_B64 = bytes(sorted(set(range(256))-set(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/=")))

def limpio(buf, p):
    """Trozos de base64 sin saltos ni basura, hasta el primer relleno."""
    for i in range(p.ini, p.fin, 1 << 20):
        t = bytes(buf[i:min(p.fin, i+(1 << 20))]).translate(None, NO_B64)
        j = t.find(b"=")
        yield t if j < 0 else t[:j]
        if j >= 0: return

def descifrado(buf, p):
    """Trozos del contenido de una parte que no está en base64."""
    i = p.ini
    while i < p.fin:
        j = min(p.fin, i+(1 << 20))
        if j < p.fin:
            k = buf.rfind(b"\n", i, j)
            if k > i: j = k+1
        t = bytes(buf[i:j])
        yield binascii.a2b_qp(t) if p.cte == "quoted-printable" else t
        i = j

def medida(buf, p):
    if p.cte == "base64": return sum(len(t) for t in limpio(buf, p))*3//4
    return sum(len(t) for t in descifrado(buf, p)) if p.cte == "quoted-printable" else p.fin-p.ini

def en_base64(buf, p=None):
    """El contenido de una parte (o el buffer entero) como trozos de base64 estándar."""
    if p is not None and p.cte == "base64":
        resto = b""
        for t in limpio(buf, p):
            t = resto+t
            corte = len(t)//4*4
            resto = t[corte:]
            yield t[:corte]
        if len(resto) > 1: yield resto+b"="*(4-len(resto))        # un solo carácter suelto no codifica nada
        return
    resto = b""
    fuente = descifrado(buf, p) if p is not None else (bytes(buf[i:i+(3 << 18)]) for i in range(0, len(buf), 3 << 18))
    for t in fuente:
        t = resto+t
        corte = len(t)//3*3
        resto = t[corte:]
        yield binascii.b2a_base64(t[:corte], newline=False)
    if resto: yield binascii.b2a_base64(resto, newline=False)

def texto_parte(buf, p, tope):
    """(texto, recortado) de una parte de texto, sin descodificar más de lo que cabe."""
    corto = min(p.fin, p.ini+tope*4+4096)
    crudo = bytes(buf[p.ini:corto])
    if p.cte == "base64":
        dato = b""
        for t in re.split(rb"=+", crudo.translate(None, NO_B64)):
            t = t[:len(t)-1] if len(t) % 4 == 1 else t
            dato += binascii.a2b_base64(t+b"="*(-len(t) % 4))
    elif p.cte == "quoted-printable": dato = binascii.a2b_qp(crudo)
    else: dato = crudo
    s = texto_de(dato, p.juego).replace("\0", "")
    if p.mime == "text/plain": s = s.replace("\r\n", "\n")
    s, cortado = recorta(s, tope)
    return (s.rstrip("\ufffd") if cortado or corto < p.fin else s), cortado or corto < p.fin

EXT = {"text/calendar": ".ics", "image/png": ".png", "image/jpeg": ".jpg", "image/gif": ".gif", "application/pdf": ".pdf",
       "message/rfc822": ".eml", "text/plain": ".txt", "text/html": ".html"}

def cuerpo_de(buf, topes, total):
    """text, html, atts, cut. `total` es el tamaño real si `buf` es solo el principio del mensaje."""
    hallado, queda = {"text/plain": [], "text/html": []}, {"text/plain": topes[0], "text/html": topes[1]}
    atts, cut = [], total > len(buf)
    for p in partes(buf, 0, len(buf)):
        if p.mime in hallado and not p.adjunto:
            if queda[p.mime] <= 0:
                cut = cut or p.fin > p.ini
                continue
            s, mas = texto_parte(buf, p, queda[p.mime])
            cut = cut or mas
            queda[p.mime] -= max(1, len(s.encode("utf-8", "replace")))
            hallado[p.mime].append(s)
            continue
        if p.mime.startswith("multipart/") or (p.fin <= p.ini and not p.nombre): continue
        if len(atts) >= 200:
            cut = True
            continue
        tam = medida(buf, p)
        if p.fin == len(buf) and total > len(buf): tam += (total-len(buf))*3//4 if p.cte == "base64" else total-len(buf)
        nombre = re.sub(r"[/\\]", "_", linea(palabras(p.nombre), 255)) or "adjunto-"+p.num+EXT.get(p.mime, "")
        atts.append(dict(pid=p.num, name=nombre, mime=linea(p.mime, 120), size=min(tam, 0xFFFFFFFF), cid=p.cid,
                         inline=p.disp == "inline" and bool(p.cid) or bool(p.cid and not p.disp)))
    return "\n".join(hallado["text/plain"]), "\n".join(hallado["text/html"]), atts, cut

def fecha_imap(b):
    try:
        m = re.fullmatch(rb"\s*(\d{1,2})-(\w{3})-(\d{4}) (\d\d):(\d\d):(\d\d) ([+-])(\d\d)(\d\d)", b)
        t = calendar.timegm((int(m[3]), MESES.index(m[2].decode().title())+1, int(m[1]), int(m[4]), int(m[5]), int(m[6])))
        return max(0, t-(1 if m[7] == b"+" else -1)*(int(m[8])*3600+int(m[9])*60))
    except (TypeError, ValueError, OverflowError): return 0

def fecha_cabecera(v):
    try: return max(0, int(parsedate_to_datetime(v).timestamp()))
    except (TypeError, ValueError, OverflowError, OSError, IndexError): return 0

def masivo(cab):
    """Correo masivo o automático, según sus cabeceras. Una lista en la que se escribe (`List-Post`) no cuenta: la
    dirección de una empresa puede ser un grupo, y por él llegan sus clientes."""
    solo = cab.get("auto-submitted", "").split(";")[0].strip().lower()
    if solo not in ("", "no"): return True
    if cab.get("list-post", "NO").strip().upper()[:2] != "NO": return False
    return bool(cab.get("list-unsubscribe")) or cab.get("precedence", "").strip().lower() in ("bulk", "junk")

def mensaje(base, buf, topes, total):
    """Incoming. Sin `topes` solo valen las cabeceras (cut). Un contenido incomprensible nunca detiene la lectura."""
    try: cab, _ = cabeceras(buf, 0, len(buf))
    except Exception: cab = {}
    def con(f, defecto):
        try: return f()
        except Exception: return defecto
    remite = con(lambda: gente(cab.get("from")), [])
    out = dict(base, thread="", size=min(total, 0xFFFFFFFF), meta=False, snippet="",
               to=con(lambda: gente(cab.get("to")), []), cc=con(lambda: gente(cab.get("cc")), []), bcc=con(lambda: gente(cab.get("bcc")), []),
               subject=con(lambda: linea(palabras(cab.get("subject", "")), 998), ""), mid=(idents(cab.get("message-id"))+[""])[0],
               irt=(idents(cab.get("in-reply-to"))+[""])[0], refs=idents(cab.get("references"))[-50:],
               reply_to=", ".join(p["a"] for p in con(lambda: gente(cab.get("reply-to")), [])[:5]), bulk=masivo(cab), text="", html="", atts=[], cut=True)
    out["from"] = remite[0] if remite else dict(n=con(lambda: linea(palabras(cab.get("from", "")), 200), ""), a="")
    out["date"] = base.get("date") or fecha_cabecera(cab.get("date", ""))
    if topes:
        r = con(lambda: cuerpo_de(buf, topes, total), None)
        if r:
            out["text"], out["html"], out["atts"], out["cut"] = r
            out["snippet"] = linea(out["text"][:2000], 200)
    return out

CABECERAS = b"BODY.PEEK[HEADER.FIELDS (FROM TO CC BCC SUBJECT DATE MESSAGE-ID IN-REPLY-TO REFERENCES REPLY-TO AUTO-SUBMITTED LIST-POST LIST-UNSUBSCRIBE PRECEDENCE)]<0.131072>"

# ── Mensaje enviado (RFC 822) ──

class Zona:
    """Memoria anónima para los pocos buffers de decenas de MB: crece sin copias y vuelve al sistema al soltarla."""
    def __init__(self, tope):
        self.mem = memoryview(mmap.mmap(-1, tope+1))
        self.n, self.tope = 0, tope
    def __len__(self): return self.n
    def __iadd__(self, d):
        if self.n+len(d) > self.tope: raise Fallo("large")
        self.mem[self.n:self.n+len(d)] = d
        self.n += len(d)
        return self
    def llenar(self, leer):
        while self.n <= self.tope:
            k = leer(self.mem[self.n:])
            if not k: return True
            self.n += k
        return False
    def acaba(self, cola): return self.n >= len(cola) and self.mem[self.n-len(cola):self.n] == cola
    def vista(self): return self.mem[:self.n]

def direccion(s):
    return isinstance(s, str) and len(s) <= 254 and bool(re.fullmatch(r"[A-Za-z0-9!#$%&'*+/=?^_`{|}~-]+(\.[A-Za-z0-9!#$%&'*+/=?^_`{|}~-]+)*@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)+", s))

def visible(v):
    if not isinstance(v, str) or len(v) > 200 or re.search(r"[\x00-\x1f\x7f]", v): raise Fallo("invalid")
    return v.strip()

def destinos(filas):
    out = []
    for p in filas or []:
        if not isinstance(p, dict) or not direccion(p.get("a")): raise Fallo("invalid", "recipient")
        out.append(Address(display_name=visible(p.get("n") or ""), addr_spec=p["a"]))
    return out

def plegar(m): return b"".join(POL.fold_binary(k, v) for k, v in m.raw_items())

def hoja(contenido, subtipo):
    p = EmailMessage(policy=POL)
    p.set_content(contenido, subtype=subtipo, charset="utf-8")
    del p["MIME-Version"]
    return p.as_bytes()

def envolver(dato, out):
    if isinstance(dato, str): dato = dato.encode("ascii")
    v = memoryview(dato)
    if len(v) % 4: raise Fallo("invalid")
    for i in range(0, len(v), 58368):
        try: crudo = binascii.a2b_base64(v[i:i+58368], strict_mode=True)
        except binascii.Error: raise Fallo("invalid") from None
        out += base64.encodebytes(crudo).replace(b"\n", b"\r\n")

def adjunto(a):
    if not isinstance(a, dict) or not isinstance(a.get("data"), (str, memoryview)): raise Fallo("invalid")
    nombre = re.sub(r"[\x00-\x1f\x7f/\\]", "_", a.get("name") or "")[:255].strip() or "adjunto"
    mime = str(a.get("mime") or "").lower()
    if not re.fullmatch(r"[a-z0-9!#$&^_.+-]{1,60}/[a-z0-9!#$&^_.+-]{1,60}", mime) or mime.startswith(("message/", "multipart/")): mime = "application/octet-stream"
    cid = a.get("cid") or ""
    if cid and not MSGID.fullmatch(cid): raise Fallo("invalid")
    h = EmailMessage(policy=POL)
    h.add_header("Content-Type", mime, name=nombre)
    h["Content-Transfer-Encoding"] = "base64"
    h.add_header("Content-Disposition", "inline" if a.get("inline") and cid else "attachment", filename=nombre)
    if cid: h["Content-ID"] = "<"+cid+">"
    return ("att", plegar(h)+b"\r\n", a["data"])

def volcar(nodo, out):
    if isinstance(nodo, bytes): out += nodo
    elif nodo[0] == "att":
        out += nodo[1]
        envolver(nodo[2], out)
    else:
        borde = ("=_mos_"+secrets.token_hex(16)).encode()
        out += b"Content-Type: multipart/"+nodo[0].encode()+b'; boundary="'+borde+b'"\r\n\r\n'
        for hijo in nodo[1]:
            out += b"--"+borde+b"\r\n"
            volcar(hijo, out)
            if not out.acaba(b"\r\n"): out += b"\r\n"
        out += b"--"+borde+b"--\r\n"

def componer(r, remite):
    """(mensaje, destinatarios del sobre, Message-ID). Los de Bcc van solo en el sobre."""
    try: return _componer(r, remite)
    except Fallo: raise
    except Exception: raise Fallo("invalid") from None

def _componer(r, remite):
    to, cc, bcc = (destinos(r.get(k)) for k in ("to", "cc", "bcc"))
    asunto, texto, html = (r.get(k) or "" for k in ("subject", "text", "html"))
    atts = r.get("atts") or []
    if not 0 < len(to)+len(cc)+len(bcc) <= 100 or not all(isinstance(x, str) for x in (asunto, texto, html)): raise Fallo("invalid")
    if len(asunto) > 998 or re.search(r"[\x00-\x1f\x7f]", asunto) or "\0" in texto or "\0" in html: raise Fallo("invalid")
    if not isinstance(atts, list) or len(atts) > 100: raise Fallo("invalid")
    if sum(len(a.get("data") or "") if isinstance(a, dict) else 0 for a in atts)+len(texto)+len(html) > MIME_MAX: raise Fallo("large")
    mid = r.get("mid") or make_msgid(domain=remite.split("@")[1]).strip("<>")
    if not isinstance(mid, str) or not MSGID.fullmatch(mid) or "@" not in mid: raise Fallo("invalid")
    h = EmailMessage(policy=POL)
    h["From"] = Address(display_name=visible(r.get("from_name") or ""), addr_spec=remite)
    for k, v in (("To", to), ("Cc", cc)):
        if v: h[k] = v
    if not to and not cc: h["To"] = "undisclosed-recipients:;"
    h["Subject"] = asunto
    h["Date"] = formatdate(localtime=False)
    out = Zona(MIME_MAX)
    out += plegar(h)
    out += b"Message-ID: <"+mid.encode()+b">\r\n"
    resp = r.get("reply") or {}
    if not isinstance(resp, dict): raise Fallo("invalid")
    refs = [x for x in resp.get("refs") or [] if isinstance(x, str) and MSGID.fullmatch(x)]
    padre = resp.get("mid") or ""
    if isinstance(padre, str) and MSGID.fullmatch(padre):
        out += b"In-Reply-To: <"+padre.encode()+b">\r\n"
        refs = [x for x in refs if x != padre]+[padre]
    if len(refs) > 30: refs = refs[:1]+refs[-29:]
    if refs: out += b"References: "+b"\r\n ".join(b"<"+x.encode()+b">" for x in refs)+b"\r\n"
    out += b"MIME-Version: 1.0\r\n"
    piezas = [adjunto(a) for a in atts]
    dentro = [p for p, a in zip(piezas, atts) if html and a.get("inline") and a.get("cid")]
    fuera = [p for p in piezas if not any(p is x for x in dentro)]
    cuerpo = hoja(texto, "plain")
    if html:
        rico = hoja(html, "html")
        cuerpo = ("alternative", [cuerpo, ("related", [rico, *dentro]) if dentro else rico])
    volcar(("mixed", [cuerpo, *fuera]) if fuera else cuerpo, out)
    sobre = list(dict.fromkeys(a.addr_spec for a in to+cc+bcc))
    return out, sobre, mid

# ── Lo que recuerda el operario de cada carpeta ──

class Recuerdo:
    """UID entregados de una carpeta y sus marcas (255 = sin comprobar). Es una caché: si falta o está dañada se
    reconstruye con el servidor, sin dar nada por eliminado."""
    def __init__(self, uids=(), marcas=None):
        self.uids = array("I", uids)
        self.marcas = bytearray(marcas) if marcas is not None else bytearray(b"\xff"*len(self.uids))
        self.sucio = False
    @classmethod
    def leer(cls, ruta):
        try: b = ruta.read_bytes()
        except OSError: return None
        n = (len(b)-8)//5
        if b[:4] != b"BZ1\n" or n < 0 or len(b) != 8+5*n or struct.unpack("<I", b[4:8])[0] != zlib.crc32(b[8:]): return None
        uids = array("I")
        uids.frombytes(b[8:8+4*n])
        return cls(uids, b[8+4*n:])
    def guardar(self, ruta):
        b = self.uids.tobytes()+self.marcas
        atomico(ruta, b"BZ1\n"+struct.pack("<I", zlib.crc32(b))+b, disco=False)
    def sitio(self, u):
        i = bisect_left(self.uids, u)
        return i if i < len(self.uids) and self.uids[i] == u else -1
    def anotar(self, u, m):
        i = self.sitio(u)
        if i >= 0:
            if self.marcas[i] != m: self.marcas[i], self.sucio = m, True
        else:
            i = bisect_left(self.uids, u)
            self.uids.insert(i, u)
            self.marcas.insert(i, m)
            self.sucio = True
    def quitar(self, fuera):
        fuera = set(fuera)
        quedan = [i for i, u in enumerate(self.uids) if u not in fuera]
        self.uids, self.marcas = array("I", [self.uids[i] for i in quedan]), bytearray(self.marcas[i] for i in quedan)
        self.sucio = True

class Vistos:
    """Huellas de UIDL (12 bytes) de un buzón POP3, en el orden en que se conocieron."""
    def __init__(self, filas=()): self.filas = list(filas)
    @classmethod
    def leer(cls, ruta):
        try: b = ruta.read_bytes()
        except OSError: return None
        if b[:4] != b"BP1\n" or (len(b)-8) % 12 or struct.unpack("<I", b[4:8])[0] != zlib.crc32(b[8:]): return None
        return cls(b[i:i+12] for i in range(8, len(b), 12))
    def guardar(self, ruta):
        b = b"".join(self.filas)
        atomico(ruta, b"BP1\n"+struct.pack("<I", zlib.crc32(b))+b, disco=False)

CAMPOS = "vnmpcdxzkytuq"
# v UIDVALIDITY · n siguiente UID por entregar · m HIGHESTMODSEQ · p último UID entregado hacia atrás (lo menor no se
# conoce) · c/d mensajes de la ventana y entregados · x mensajes con UID < n · z/k vista vacía desde / veces ·
# y sin leer según STATUS · t turno de repaso · u/q repaso por modseq a medias. Aparte: h huella, g recuerdo, l leyendo.

def cerrar_cursor(c): return base64.urlsafe_b64encode(zlib.compress(json.dumps(c, separators=(",", ":")).encode(), 6)).decode().rstrip("=")

def abrir_cursor(texto):
    try:
        z = zlib.decompressobj()
        b = z.decompress(base64.urlsafe_b64decode(texto+"="*(-len(texto) % 4)), 2_000_000)
        if z.unconsumed_tail: return None
        c = json.loads(b)
        num = lambda x: isinstance(x, int) and not isinstance(x, bool) and 0 <= x < 1 << 63
        if c["k"] not in ("imap", "pop3") or not all(isinstance(c[k], str) and len(c[k]) <= 16 for k in "asr") or not num(c["w"]) or not num(c["i"]): return None
        if not isinstance(c["f"], list) or len(c["f"]) > 1100: return None
        for e in c["f"]:
            if not re.fullmatch(r"[0-9a-f]{10}", e["h"]) or not re.fullmatch(r"([0-9a-f]{8})?", e["g"]) or not all(num(e[k]) for k in CAMPOS) or not isinstance(e["l"], bool): return None
        return c
    except (ValueError, TypeError, KeyError, AttributeError, zlib.error, RecursionError): return None

class Lectura:
    """Una llamada a `sync` sobre una conexión IMAP ya autenticada."""
    def __init__(self, con, a, r, im, limite):
        self.con, self.a, self.im, self.limite = con, a, im, limite
        self.tope = entero(r.get("limit"), 1, 100, 50)
        self.cuerpos = bool(r.get("bodies"))
        self.r = r
        self.mensajes, self.idos, self.renumeradas = [], [], []
        self.bytes = self.pasos = 0
        self.reinicio = False
        self.recuerdos = {}
        self.exacto = True
    def tarde(self): return time.monotonic() > self.limite
    def lleno(self): return self.pasos and (len(self.mensajes) >= self.tope or self.bytes > SYNC_BYTES or self.tarde())
    def base(self, c, e, u, m):
        return dict(pid=f"{e['h']}.{e['v']}.{u}", folder=c["role"] or "folder", path=c["path"], unread=not m & 1, starred=bool(m & 2), answered=bool(m & 4))
    def recuerdo(self, e): return self.recuerdos.get(e["h"])
    def cargar(self, e, info):
        """El recuerdo de la carpeta abierta; si se ha perdido, se rehace con lo que hay ahora."""
        rec = self.recuerdo(e)
        if rec: return rec
        rec = Recuerdo.leer(self.con.ruta(self.a, e)) if e["g"] else None
        if rec is None:
            if e["l"]: uids = [u for u in self.ventana_de(info) if u < e["n"]]
            elif e["p"] < e["n"]: uids = [u for u in self.todos(info) if e["p"] <= u < e["n"]]
            else: uids = []
            rec = Recuerdo(uids)
            rec.sucio = bool(uids) or bool(e["g"])
            e["x"] = 0          # sin memoria no hay prueba de ninguna eliminación
        self.recuerdos[e["h"]] = rec
        return rec
    def desde(self):
        if not self.ventana: return (b"ALL",)
        t = time.gmtime(time.time()-self.ventana*86400)
        return (b"SINCE", b"%d-%s-%d" % (t.tm_mday, MESES[t.tm_mon-1].encode(), t.tm_year))
    def todos(self, info):
        """Todos los UID de la carpeta abierta. Una lista que no cuadra con EXISTS es un fallo, no un buzón vacío."""
        uids = self.im.lista(info["exists"], b"ALL")
        if info["exists"]-len(uids) > max(5, info["exists"]//100): raise Fallo("network", "protocol")
        return uids
    def ventana_de(self, info):
        if not self.ventana or not info["exists"]: return self.todos(info)
        uids = self.im.lista(info["exists"], *self.desde())
        if not uids:
            ultimo = []
            self.im.traer([b"*"], b"(UID INTERNALDATE)", lambda u, d: ultimo.append(fecha_imap(d["INTERNALDATE"])) if isinstance(d.get("INTERNALDATE"), bytes) else None)
            if not ultimo or max(ultimo) > time.time()-self.ventana*86400+86400: raise Fallo("network", "protocol")
        return uids
    def foto(self, c, corta=False):
        """Primera noticia de una carpeta: desde aquí hacia atrás se lee la ventana; hacia delante, los cambios."""
        info = self.im.abrir(c["raw"])
        e = dict({k: 0 for k in CAMPOS}, h=huella(c["raw"]), g="", l=False, v=info["v"], n=info["n"], m=info["m"], p=info["n"], x=info["exists"])
        if not corta and info["exists"]:
            uids = [u for u in self.ventana_de(info) if u < info["n"]]
            if uids:
                rec = Recuerdo(uids)
                rec.sucio = True
                self.recuerdos[e["h"]] = rec
                e["c"], e["l"] = len(uids), True
        self.recuerdos.setdefault(e["h"], Recuerdo())
        return e
    def renumerar(self, c, e):
        """UIDVALIDITY nueva: los identificadores anteriores ya no valen y la carpeta se lee otra vez. Nada se elimina."""
        self.renumeradas.append(dict(path=c["path"], prefix=f"{e['h']}.{e['v']}."))
        self.reinicio = True
        self.recuerdos.pop(e["h"], None)
        e.update(self.foto(c))
    # ── entrega ──
    def entregar(self, c, e, uids, hecho):
        """Trae mensajes en el orden dado, por grupos. `hecho(grupo, {uid: marcas})` avanza el cursor tras cada uno
        completo, de modo que un corte nunca deja huecos. Falso si no cabía todo."""
        grupos = []
        if self.cuerpos:
            tam = {}
            self.im.traer([conjunto(uids)], b"(UID RFC822.SIZE)", lambda u, d: tam.__setitem__(u, int(d["RFC822.SIZE"])) if isinstance(d.get("RFC822.SIZE"), bytes) and d["RFC822.SIZE"].isdigit() else None)
            suma = 0
            for u in uids:
                n = min(tam.get(u, TROZO), TROZO)
                if not grupos or suma+n > TROZO or len(grupos[-1]) >= 25:
                    grupos.append([])
                    suma = 0
                grupos[-1].append(u)
                suma += n
            items = b"(UID FLAGS INTERNALDATE RFC822.SIZE BODY.PEEK[]<0.%d>)" % TROZO
        else:
            grupos = [uids[i:i+50] for i in range(0, len(uids), 50)]
            items = b"(UID FLAGS INTERNALDATE RFC822.SIZE "+CABECERAS+b")"
        topes = (TEXTO_SYNC, HTML_SYNC) if self.cuerpos else None
        for g in grupos:
            if self.lleno(): return False
            pedidos, traidos, ms = set(g), {}, {}
            def al(u, d):
                if u not in pedidos or "BODY" not in d: return
                buf = d["BODY"] or b""
                total = int(d["RFC822.SIZE"]) if isinstance(d.get("RFC822.SIZE"), bytes) and d["RFC822.SIZE"].isdigit() else len(buf)
                ms[u] = marcas(d.get("FLAGS"))
                fecha = d.get("INTERNALDATE")
                cab = "CABECERAS" in d
                traidos[u] = mensaje(dict(self.base(c, e, u, ms[u]), date=fecha_imap(fecha) if isinstance(fecha, bytes) else 0), buf,
                                     None if cab else topes, max(total, len(buf)+1) if len(buf) >= TROZO or cab or not self.cuerpos else len(buf))
                traidos[u]["size"] = min(max(total, len(buf)), 0xFFFFFFFF)
            self.pedir(g, items, al)
            for u in g:
                m = traidos.get(u)
                if m:
                    self.mensajes.append(m)
                    self.bytes += 1200+len(m["text"])+len(m["html"])
            self.pasos += 1
            hecho(g, ms)
        return True
    def pedir(self, g, items, al):
        """FETCH de un grupo. Si el servidor se niega (un mensaje dañado en su almacén), se pide de uno en uno y, del que
        falle, solo las cabeceras: un mensaje imposible no puede detener el buzón."""
        try: self.im.traer([conjunto(g)], items, al)
        except Fallo as e:
            if e.codigo != "gone" and e.extra.get("why") != "refusal": raise
            if len(g) > 1:
                for u in g: self.pedir([u], items, al)
            elif CABECERAS not in items: self.pedir(g, b"(UID FLAGS INTERNALDATE RFC822.SIZE "+CABECERAS+b")", lambda u, d: al(u, dict(d, CABECERAS=True)))
    def novedades(self, c, e, info):
        """Mensajes con UID ≥ n, del más antiguo al más nuevo. Devuelve (completo, llegados después de abrir)."""
        if info["n"] <= e["n"]: return True, 0
        uids = [u for u in self.im.buscar(b"UID", b"%d:*" % e["n"]) if u >= e["n"]]
        rec = self.cargar(e, info)
        tardios = sum(u >= info["n"] for u in uids)
        def hecho(g, ms):
            for u in g:
                if u in ms: rec.anotar(u, ms[u])
            e["n"] = g[-1]+1
            e["x"] += len(g)
            if e["l"]:
                e["c"] += len(g)
                e["d"] += len(g)
        i = 0
        while i < len(uids):
            if self.lleno(): return False, 0
            lote = uids[i:i+min(50, max(1, self.tope-len(self.mensajes)))]
            if not self.entregar(c, e, lote, hecho): return False, 0
            i += len(lote)
        e["n"] = max(e["n"], info["n"])
        return True, tardios
    def atras(self, c, e):
        """Primera lectura de una carpeta, de más reciente a más antiguo. Falso si queda algo."""
        info = self.im.abrir(c["raw"])
        if info["v"] != e["v"] or info["n"] < e["n"]:
            self.renumerar(c, e)
            info = self.im.abrir(c["raw"])
        rec = self.cargar(e, info)
        if not self.novedades(c, e, info)[0]: return False
        if not (info["m"] and e["m"]):
            # Sin CONDSTORE hay que saber cómo estaba cada mensaje al empezar, para reconocer después los cambios.
            hasta = bisect_left(rec.uids, e["p"])
            if 255 in rec.marcas[:hasta]:
                sin, des, res = (set(self.im.lista(info["exists"], k)) for k in (b"UNSEEN", b"FLAGGED", b"ANSWERED"))
                for i in range(hasta):
                    u = rec.uids[i]
                    if rec.marcas[i] == 255: rec.marcas[i] = (u not in sin)+2*(u in des)+4*(u in res)
                rec.sucio = True
        def hecho(g, ms):
            e["p"] = g[-1]
            e["d"] = min(e["c"], e["d"]+len(g))
            for u in g:
                i = rec.sitio(u)
                if i >= 0 and u in ms and rec.marcas[i] not in (255, ms[u]): rec.marcas[i], rec.sucio = ms[u], True
        while True:
            i = bisect_left(rec.uids, e["p"])
            if not i: break
            if self.lleno(): return False
            lote = rec.uids[max(0, i-min(50, max(1, self.tope-len(self.mensajes)))):i].tolist()[::-1]
            if not self.entregar(c, e, lote, hecho): return False
        e["l"], e["d"] = False, e["c"]
        return True
    # ── cambios ──
    def emitir(self, c, e, rec, cambios, fuera):
        """Pasa a la respuesta los cambios de marcas y las eliminaciones probadas. Falso si no caben todos."""
        for u in sorted(cambios, reverse=True):
            if len(self.mensajes) >= self.tope: return False
            i = rec.sitio(u)
            if i < 0 or rec.marcas[i] == cambios[u]: continue
            self.mensajes.append(dict(self.base(c, e, u, cambios[u]), meta=True, cut=False, thread=""))
            self.bytes += 200
            rec.marcas[i], rec.sucio = cambios[u], True
            self.pasos += 1
        if fuera:
            caben = fuera[:max(0, 1000-len(self.idos))]
            self.idos += [f"{e['h']}.{e['v']}.{u}" for u in caben]
            rec.quitar(caben)
            e["x"] = max(0, e["x"]-len(caben))
            self.pasos += 1
            if len(caben) < len(fuera): return False
        return True
    def confirmar(self, uids):
        """Segunda prueba de una ausencia vista por SEARCH: tampoco responde a un FETCH."""
        vivos = set()
        for i in range(0, len(uids), 500): self.im.traer([conjunto(uids[i:i+500])], b"(UID)", lambda u, d: vivos.add(u))
        return [u for u in uids if u not in vivos]
    def por_modseq(self, c, e, info, rec, real):
        faltan = e["x"]-real        # eliminaciones que explican los recuentos; nunca se informa de más
        if not e["u"]:
            if info["m"] == e["m"] and faltan <= 0:
                e["x"] = real
                return True
            e["q"], e["u"] = info["m"], e["n"]
        raro = False
        while True:
            ini, j = bisect_left(rec.uids, e["p"]), bisect_left(rec.uids, e["u"])
            if j <= ini: break
            i = max(ini, j-BLOQUE)
            bajo, alto = rec.uids[i], e["u"]-1
            conocidos = rec.uids[i:j]
            cambios, borrados = {}, []
            def al(u, d):
                if "VANISHED" in d:
                    m = re.match(rb"\* VANISHED \(EARLIER\) ([\d:,]+)$", d["VANISHED"], re.I)
                    if m: borrados.extend(rangos(m[1]))
                elif "FLAGS" in d: cambios[u] = marcas(d["FLAGS"])
            # (el servidor puede incluir en VANISHED identificadores que nunca se entregaron: se cruzan con los conocidos)
            self.im.traer([b"%d:%d" % (bajo, alto)], b"(UID FLAGS)", al, (b"(CHANGEDSINCE %d%s)" % (e["m"], b" VANISHED" if self.im.qresync else b""),))
            if self.im.qresync:
                fuera = set()
                for a, b in borrados:
                    x, y = bisect_left(conocidos, a), bisect_left(conocidos, b+1)
                    fuera.update(conocidos[x:y])
                fuera = sorted(fuera-set(cambios))
            elif faltan > 0:
                hay = set(self.im.buscar(b"UID", b"%d:%d" % (bajo, alto)))
                fuera = self.confirmar([u for u in conocidos if u not in hay])
            else: fuera = []
            if len(fuera) > max(0, faltan): fuera, raro = [], True
            antes = len(self.idos)
            entero_ = self.emitir(c, e, rec, cambios, fuera)
            faltan -= len(self.idos)-antes
            if not entero_: return False
            e["u"] = bajo
            if self.tarde() and i > ini: return False
        e["u"] = 0
        if not raro: e["m"], e["x"] = e["q"], real      # si las cuentas no cuadran se repite en la próxima pasada
        e["q"] = 0
        return True
    def por_turnos(self, c, e, info, rec, real):
        """Servidor sin CONDSTORE: los 2.000 más recientes en cada pasada y otros tantos antiguos por turno."""
        faltan = e["x"]-real
        ini, n = bisect_left(rec.uids, e["p"]), len(rec.uids)
        viejos = max(0, n-RECIENTES-ini)
        turnos = -(-viejos//RECIENTES)
        bloques = [(max(ini, n-RECIENTES), n)] if n > ini else []
        if turnos:
            alto = n-RECIENTES-(e["t"] % turnos)*RECIENTES
            bloques.append((max(ini, alto-RECIENTES), alto))
        raro = False
        for bajo, alto in [(rec.uids[a], rec.uids[b-1]) for a, b in bloques if b > a]:
            zona = (b"UID", b"%d:%d" % (bajo, alto))
            sin, des, res = (set(self.im.buscar(*zona, k)) for k in (b"UNSEEN", b"FLAGGED", b"ANSWERED"))
            conocidos = rec.uids[bisect_left(rec.uids, bajo):bisect_left(rec.uids, alto+1)]
            fuera = []
            if faltan > 0:
                hay = set(self.im.buscar(*zona))
                fuera = self.confirmar([u for u in conocidos if u not in hay])
                if len(fuera) > faltan: fuera, raro = [], True
                else: conocidos = [u for u in conocidos if u in hay]
            if raro: continue
            antes = len(self.idos)
            if not self.emitir(c, e, rec, {u: (u not in sin)+2*(u in des)+4*(u in res) for u in conocidos}, fuera): return False
            faltan -= len(self.idos)-antes
        e["t"] += 1
        if e["t"] >= turnos:
            # Vuelta completa. Tras dos sin encontrar lo que falta, eran mensajes que nunca se entregaron.
            e["t"] = 0
            e["k"] += 1
            if faltan <= 0 or e["k"] >= 2: e["x"], e["k"] = real, 0
        e["m"] = info["m"]
        return True
    def al_dia(self, c, e, atento):
        """Incremental de una carpeta. Falso si queda trabajo en ella."""
        s = self.im.estado(c["raw"])
        if s.get("UIDVALIDITY") == e["v"] and s.get("UIDNEXT") == e["n"] and s.get("MESSAGES") == e["x"] and not e["u"] and not e["z"]:
            if e["m"] and s.get("HIGHESTMODSEQ") == e["m"]: return True
            if not e["m"] and not s.get("HIGHESTMODSEQ") and not atento and s.get("UNSEEN") == e["y"]: return True
        info = self.im.abrir(c["raw"])
        if info["v"] != e["v"] or info["n"] < e["n"]:
            self.renumerar(c, e)
            return not e["l"]
        if not info["exists"] and e["x"]:
            # Vacía de repente: puede ser un fallo del proveedor. Solo se cree si dura (tres pasadas y una hora).
            e["z"], e["k"] = e["z"] or int(time.time()), e["k"]+1
            if e["k"] < 3 or time.time()-e["z"] < 3600: return True
        elif e["z"]: e["z"] = e["k"] = 0
        rec = self.cargar(e, info)
        if not e["x"]: e["x"] = info["exists"]-len([1 for u in (self.im.buscar(b"UID", b"%d:*" % e["n"]) if info["n"] > e["n"] else ()) if e["n"] <= u < info["n"]])
        entero_, tardios = self.novedades(c, e, info)
        if not entero_: return False
        real = info["exists"]+tardios
        if not (self.por_modseq if info["m"] and e["m"] else self.por_turnos)(c, e, info, rec, real): return False
        e["y"] = s.get("UNSEEN", 0)
        return True
    # ── orden general ──
    def hacer(self, dado):
        a, r = self.a, self.r
        previo = abrir_cursor(dado) if dado else None
        marca, sitio = huella(a["address"].encode(), 8), self.con.sitio(a)
        self.reinicio = bool(dado)
        cur, otro = None, []
        if previo and previo["k"] == "imap" and previo["a"] == marca:
            if previo["s"] == sitio: cur, self.reinicio = previo, False
            # Misma dirección en otro servidor: ningún identificador anterior vale.
            else: otro = previo["f"]
        self.ventana = cur["w"] if cur else entero(r.get("window"), 0, 36500, 30)
        cur = cur or dict(k="imap", a=marca, s=sitio, w=self.ventana, r="", i=0, f=[])
        viejos = {(e["h"], e["g"]) for e in (previo["f"] if previo else ()) if e["g"]}
        filas = {e["h"]: e for e in cur["f"]}
        todas = self.im.carpetas(self.con.exchange(a))
        self.con.recordar_carpetas(a, todas, self.im)
        pedidas = r.get("folders") or []
        if not isinstance(pedidas, list) or not all(isinstance(x, str) for x in pedidas): raise Fallo("invalid")
        elegidas = [c for c in todas if not pedidas or c["path"] in pedidas]
        for c in elegidas: c["h"] = huella(c["raw"])
        self.renumeradas = [dict(path=next((c["path"] for c in todas if huella(c["raw"]) == e["h"]), ""), prefix=f"{e['h']}.{e['v']}.") for e in otro]
        if len(filas) > 1000: filas = {h: e for h, e in filas.items() if any(huella(c["raw"]) == h for c in todas)}
        fin = r.get("finish") is True
        mas = False
        retraso = None
        fallidas = set()
        def con_carpeta(c, f):
            """Un NO a una carpeta no detiene las demás (salvo la entrada, sin la que no hay buzón)."""
            try: return f()
            except Fallo as e:
                if e.codigo != "gone": raise
                if c["role"] == "inbox": raise Fallo("network", "refusal") from None
                fallidas.add(c["h"])
                return True
        try:
            empieza = time.monotonic()
            for c in elegidas:
                if c["h"] in filas: continue
                if filas and time.monotonic() > empieza+(self.limite-empieza)/3:
                    self.exacto, mas = False, True
                    break
                e = con_carpeta(c, lambda: self.foto(c, fin))
                if e is not True: filas[c["h"]] = e
            if fin:
                for e in filas.values():
                    if e["l"]: e["l"], e["c"] = False, e["d"]
            leyendo = [c for c in elegidas if c["h"] in filas and filas[c["h"]]["l"]]
            if leyendo:
                entrada = elegidas[0]
                if entrada["role"] == "inbox" and entrada["h"] in filas and not filas[entrada["h"]]["l"]:
                    con_carpeta(entrada, lambda: self.al_dia(entrada, filas[entrada["h"]], False))
                for c in leyendo:
                    if self.lleno() or not con_carpeta(c, lambda: self.atras(c, filas[c["h"]])):
                        mas = True
                        break
            if not mas and not (leyendo and self.lleno()):
                cola = [c for c in elegidas if c["h"] in filas and not filas[c["h"]]["l"]]
                k = next((i for i, c in enumerate(cola) if c["h"] == cur["r"]), 0)
                cur["r"] = ""
                for i, c in enumerate(cola[k:], k):
                    e = filas[c["h"]]
                    if (i > k and self.tarde()) or self.lleno() or not con_carpeta(c, lambda: self.al_dia(c, e, c["role"] in ("inbox", "sent") or cur["i"] % 4 == i % 4)):
                        cur["r"], mas = c["h"], True
                        break
                else: cur["i"] = (cur["i"]+1) % 1000
            else: mas = True
        except Fallo as f:
            # Con algo ya leído se entrega, y el cursor continúa en ese punto.
            if not (self.mensajes or self.idos) or f.codigo not in FINOS | {"limit", "network"}: raise
            mas = True
            if f.codigo == "limit": retraso = max(1, f.extra.get("retry", 60))
        cur["f"] = list(filas.values())
        for e in cur["f"]:
            rec = self.recuerdos.get(e["h"])
            if rec and rec.sucio:
                e["g"] = secrets.token_hex(4)
                self.con.guardar_recuerdo(a, e, rec)
        self.con.barrer(a, viejos | {(e["h"], e["g"]) for e in cur["f"]})
        cuentan = [filas[c["h"]] for c in elegidas if c["h"] in filas]
        out = dict(messages=self.mensajes, gone=self.idos, cursor=cerrar_cursor(cur), more=mas, reset=self.reinicio,
                   total=sum(e["c"] for e in cuentan), done=sum(e["d"] for e in cuentan), exact=self.exacto, renumbered=self.renumeradas)
        if retraso: out["quota_retry"] = retraso
        return out

# ── Operario ──

class Trozos:
    """Contenido en base64 que se escribe en el socket según se calcula, sin copia entera."""
    def __init__(self, fuente): self.fuente = fuente

class Reloj:
    """Anota el resultado y la duración de cada paso de una prueba."""
    def __init__(self):
        self.filas = {k: dict(key=k, state="skip", why="", ms=0) for k in PASOS}
        self.ahora = None
        self.t = 0
    def abre(self, k):
        self.cierra()
        self.ahora, self.t = self.filas[k], time.monotonic()
    def cierra(self, estado="ok", porque="", detalle=""):
        if self.ahora:
            self.ahora.update(state=estado, why=porque, ms=int((time.monotonic()-self.t)*1000))
            if detalle: self.ahora["detail"] = detalle
        self.ahora = None
    def lista(self): return [self.filas[k] for k in PASOS]
    def bien(self, k): return self.filas[k]["state"] in ("ok", "warn")

SECRETOS = ("password", "out_password", "refresh")

class Conector:
    def __init__(self, estado, clave, origen="", red=None, catalogo=None, autorizar=None):
        """`red`, `catalogo` y `autorizar` solo los cambian las pruebas, por código."""
        self.dir = Path(estado)
        self.cofre = Fernet(clave)
        self.red = red or Red()
        self.catalogo = Path(catalogo) if catalogo else Path(__file__).with_name("proveedores.json")
        self.retorno = origen.rstrip("/")+"/crm/ajustes/integraciones/retorno" if origen else ""
        self.autorizar = autorizar
        self.cerrojo = threading.RLock()            # aplicación, cuentas, altas, autorizaciones, contadores
        self.pesada = threading.Semaphore(1)        # una petición o descarga grande a la vez (192 MB)
        self.plazas = threading.BoundedSemaphore(2)
        self.guardas, self.fichas, self.intentos = {}, {}, {}
        self.altas, self.pendientes = {}, {}
        self.cuentas = {}
        self.almacen = self.dir/"cuentas.enc"
        if self.almacen.exists():
            for a in json.loads(self.cofre.decrypt(self.almacen.read_bytes()))["cuentas"]: self.cuentas[a["address"]] = a
        self.ficha_ms = self.dir/"microsoft.enc"
        self.ms = json.loads(self.cofre.decrypt(self.ficha_ms.read_bytes())) if self.ficha_ms.exists() else None
        self.libro = self.dir/"enviados.diario"
        self.diario, self.enviando, self.anotados = {}, set(), 0
        self.cerrojo_diario = threading.Lock()
        self.leer_diario()

    # ── cuentas ──
    def guardar(self):
        atomico(self.almacen, self.cofre.encrypt(json.dumps({"cuentas": list(self.cuentas.values())}).encode()))
    def cuenta(self, r, clave="account"):
        with self.cerrojo:
            a = self.cuentas.get(str(r.get(clave) or "").lower())
            if not a: raise Fallo("account")
            return dict(a)
    def guarda(self, tipo, quien):
        with self.cerrojo: return self.guardas.setdefault((tipo, quien), threading.Lock())
    def cambiar(self, a, **datos):
        """Actualiza la cuenta guardada si su conexión sigue siendo la misma con la que se ha trabajado."""
        with self.cerrojo:
            viva = self.cuentas.get(a["address"])
            if viva and viva["rev"] == a["rev"] and any(viva.get(k) != v for k, v in datos.items()):
                viva.update(datos)
                self.guardar()
        a.update(datos)
    def contar(self, clave, maximo, segundos):
        ahora = time.monotonic()
        with self.cerrojo:
            if len(self.intentos) > 5000: self.intentos = {k: v for k, v in self.intentos.items() if ahora-v[-1] < 3600}
            v = [t for t in self.intentos.get(clave, ()) if ahora-t < segundos]
            if len(v) >= maximo: raise Fallo("limit", retry=int(segundos-(ahora-v[0]))+1)
            self.intentos[clave] = v+[ahora]
    @staticmethod
    def sitio(a): return huella(f"{a['in']['proto']}|{a['in']['host']}|{a['in']['user']}".encode(), 8)
    @staticmethod
    def exchange(a): return a["in"]["host"] in MS_ENTRADA
    @staticmethod
    def publico(a): return {k: a[k] for k in ("address", "brand", "auth", "in", "out", "sent")}
    def capacidades(self, a):
        pop = a["in"]["proto"] == "pop3"
        roles = {c["role"] for c in a.get("carpetas") or []}
        mueve = not pop and bool(a.get("mueve"))
        nota = ""
        if pop: nota = "Por POP3 solo se reciben mensajes nuevos: leer, mover o eliminar en el CRM no cambia nada en el buzón."
        elif not mueve: nota = "El servidor no permite mover mensajes con seguridad: esos cambios se guardan solo en el CRM."
        if not a["out"]: nota = (nota+" La cuenta no tiene servidor de salida: solo recibe.").strip()
        return dict(flags=not pop, moves=mueve, trash=mueve and "trash" in roles, spam=mueve and "spam" in roles, archive=mueve and "archive" in roles,
                    raw=True, attachments=True, html=True, send_attachments=bool(a["out"]), receipt=not pop and "sent" in roles and bool(a["out"]),
                    folders=mueve, pop3=pop, note=nota, scopes=[], send=bool(a["out"]))
    def recordar_carpetas(self, a, todas, im):
        datos = dict(carpetas=[dict(h=huella(c["raw"]), raw=c["raw"].decode("latin-1"), path=c["path"], role=c["role"]) for c in todas],
                     mueve=bool({"MOVE", "UIDPLUS"} & im.caps))
        self.cambiar(a, **datos)

    # ── recuerdos de sincronización ──
    def carpeta_estado(self, a): return self.dir/"estado"/huella(a["address"].encode(), 24)
    def ruta(self, a, e): return self.carpeta_estado(a)/f"{e['h']}.{e['g']}"
    def guardar_recuerdo(self, a, e, rec):
        with self.cerrojo:
            if a["address"] not in self.cuentas: raise Fallo("account")
            self.carpeta_estado(a).mkdir(parents=True, exist_ok=True, mode=0o700)
            rec.guardar(self.ruta(a, e))
    def barrer(self, a, vivos):
        """Se conservan los recuerdos del cursor recibido (por si la respuesta se pierde) y los del nuevo."""
        vivos = {f"{h}.{g}" for h, g in vivos}
        try:
            for f in self.carpeta_estado(a).iterdir():
                if f.name not in vivos: f.unlink(missing_ok=True)
        except OSError: pass

    # ── conexión ──
    def abrir(self, a, lado, limite, paso=lambda k: None, tope=LITERAL):
        """Conexión cifrada y autenticada con el servidor de entrada o de salida de una cuenta o alta."""
        d = a[lado]
        proto = "smtp" if lado == "out" else d["proto"]
        oauth = a["auth"] == "oauth"
        if oauth and d["host"] not in (MS_SALIDA if lado == "out" else MS_ENTRADA): raise Fallo("host")
        for ultima in (False, True) if oauth else (True,):
            canal = self.red.conectar(d["host"], d["port"], proto, limite, paso)
            try:
                cli = Smtp(canal, a["address"].split("@")[1]) if proto == "smtp" else Imap(canal, tope) if proto == "imap" else Pop(canal, tope)
                if PUERTOS[proto, d["port"]] == "tls":
                    paso("tls")
                    canal.cifrar(self.red.contexto, d["host"])
                    cli.saludo()
                else:
                    cli.saludo()
                    paso("tls")
                    cli.starttls(self.red.contexto, d["host"])
                paso("auth")
                if oauth: clave = self.acceso(a, ultima)
                else: clave = (a.get("out_password") if lado == "out" else None) or a["password"]
                try: cli.autenticar(d["user"], clave, d["method"], oauth)
                except Fallo as e:
                    if e.codigo != "auth" or ultima: raise
                    canal.cerrar()
                    continue        # el token puede haberse anulado antes de tiempo: una sola vez con otro nuevo
                finally: clave = None
                return cli
            except BaseException:
                canal.cerrar()
                raise
    def entrar(self, a, limite, tope=LITERAL):
        """Entrada de una cuenta conectada. Tras un rechazo no se insiste enseguida: podría bloquear el buzón."""
        if a.get("pausa", 0) > time.time(): raise Fallo("auth")
        try: cli = self.abrir(a, "in", limite, tope=tope)
        except Fallo as e:
            if e.codigo == "auth": self.rechazada(a)
            raise
        if a["state"] != "ok": self.cambiar(a, state="ok", pausa=0, rechazos=0)
        return cli
    def rechazada(self, a):
        n = a.get("rechazos", 0)+1
        self.cambiar(a, state="reauth", rechazos=n, pausa=int(time.time())+min(21600, 300*2**min(n-1, 10)))

    # ── Microsoft ──
    def op_client_get(self, r):
        self.de_microsoft(r)
        with self.cerrojo:
            ms = self.ms or {}
            return dict(ready=bool(self.ms and self.retorno), id=ms.get("id", ""), tenant=ms.get("tenant", ""), redirect=self.retorno,
                        accounts=sum(a["auth"] == "oauth" for a in self.cuentas.values()))
    def op_client_set(self, r):
        """El secreto no se anota ni se devuelve: solo se puede volver a leer el identificador."""
        self.de_microsoft(r)
        ident, clave, inquilino = (r[k].strip() if isinstance(r.get(k), str) else "" for k in ("id", "secret", "tenant"))
        ident, inquilino = ident.lower(), inquilino or "common"
        if not re.fullmatch(r"[0-9a-f]{8}(-[0-9a-f]{4}){3}-[0-9a-f]{12}", ident): raise Fallo("invalid", field="id")
        if not re.fullmatch(r"[A-Za-z0-9.-]{1,100}", inquilino): raise Fallo("invalid", field="tenant")
        with self.cerrojo:
            # Sin secreto se conserva el guardado, si es la misma aplicación.
            if not clave and self.ms and self.ms["id"] == ident: clave = self.ms["secret"]
            if not re.fullmatch(r"[!-~]{8,200}", clave): raise Fallo("invalid", field="secret")
            nueva = dict(id=ident, secret=clave, tenant=inquilino)
            atomico(self.ficha_ms, self.cofre.encrypt(json.dumps(nueva).encode()))
            otra = not self.ms or self.ms["id"] != ident
            self.ms = nueva
            self.sin_permisos(otra)
        return {}
    def op_client_drop(self, r):
        self.de_microsoft(r)
        with self.cerrojo:
            self.ficha_ms.unlink(missing_ok=True)
            self.ms = None
            self.sin_permisos(True)
        return {}
    @staticmethod
    def de_microsoft(r):
        if r.get("brand") != "microsoft": raise Fallo("unsupported")
    def sin_permisos(self, otra):
        """Microsoft da cada permiso a una aplicación: con otra, o sin ninguna, hay que volver a autorizar las cuentas."""
        self.pendientes.clear()
        self.fichas.clear()
        if otra: self.altas = {k: v for k, v in self.altas.items() if v["cuenta"]["auth"] != "oauth"}
        cambia = [a for a in self.cuentas.values() if otra and a["auth"] == "oauth" and a["state"] == "ok"]
        for a in cambia: a["state"] = "reauth"
        if cambia: self.guardar()
    def aplicacion(self):
        with self.cerrojo:
            if not self.ms or not self.retorno: raise Fallo("config")
            return self.ms
    def pedir_token(self, campos):
        ms = self.aplicacion()
        limite = time.monotonic()+15
        campos = dict(client_id=ms["id"], client_secret=ms["secret"], **campos)
        canal = self.red.conectar(MS_LOGIN, 443, "web", limite)
        try:
            canal.cifrar(self.red.contexto, MS_LOGIN)
            canal.s.settimeout(12)
            http_ = http.client.HTTPConnection(MS_LOGIN)
            http_.sock = canal.s
            http_.request("POST", f"/{ms['tenant']}/oauth2/v2.0/token", urlencode(campos).encode(), {"Content-Type": "application/x-www-form-urlencoded", "Accept": "application/json", "Connection": "close"})
            resp = http_.getresponse()
            datos = resp.read(262145)
            estado, espera = resp.status, resp.getheader("Retry-After") or ""
            if len(datos) > 262144: raise ValueError
            v = json.loads(datos)
            if not isinstance(v, dict): raise ValueError
        except Fallo: raise
        except TimeoutError: raise Fallo("timeout") from None
        except Exception: raise Fallo("network", "protocol") from None
        finally: canal.cerrar()
        if estado == 200 and isinstance(v.get("access_token"), str): return v
        error = v.get("error")
        if estado == 429: raise Fallo("limit", retry=int(espera) if espera.isdecimal() and len(espera) < 6 else 60)
        if error in ("invalid_grant", "interaction_required", "consent_required", "login_required"): raise Fallo("auth")
        # No es cosa de la persona: el identificador o el secreto guardados en Ajustes no valen, o han caducado.
        if error in ("invalid_client", "unauthorized_client"): raise Fallo("client")
        if error in ("invalid_request", "invalid_scope", "invalid_resource"): raise Fallo("config")
        raise Fallo("network", "unavailable")
    def acceso(self, a, nuevo=False):
        """Token de acceso, en memoria y renovado con cinco minutos de margen. Microsoft cambia el de renovación en
        cada uso: el nuevo se guarda antes de seguir."""
        quien = a.get("alta") or a["address"]
        with self.guarda("token", quien):
            with self.cerrojo:
                viva = self.altas.get(a["alta"], {}).get("cuenta") if a.get("alta") else self.cuentas.get(a["address"])
                if viva and viva["rev"] == a["rev"]: a["refresh"] = viva["refresh"]
                hay = self.fichas.get(quien)
            sello = huella(a["refresh"].encode(), 32)
            if hay and not nuevo and hay[1] > time.monotonic() and hay[2] == sello: return hay[0]
            v = self.pedir_token(dict(grant_type="refresh_token", refresh_token=a["refresh"], scope=" ".join(("openid", "email", "offline_access")+MS_ALCANCES)))
            otro = v.get("refresh_token")
            if isinstance(otro, str) and otro and otro != a["refresh"]:
                a["refresh"] = otro
                with self.cerrojo:
                    if viva and viva["rev"] == a["rev"]:
                        viva["refresh"] = otro
                        if not a.get("alta") and self.cuentas.get(a["address"]) is viva: self.guardar()
            self.apuntar_token(quien, v, a["refresh"])
            return v["access_token"]
    def apuntar_token(self, quien, v, refresh):
        vida = v.get("expires_in")
        with self.cerrojo:
            if isinstance(vida, (int, float)) and vida > 300: self.fichas[quien] = (v["access_token"], time.monotonic()+vida-300, huella(refresh.encode(), 32))
            else: self.fichas.pop(quien, None)
    def op_oauth_start(self, r):
        s = self.sesion(r)
        email = self.correo(r.get("email"))
        if r.get("brand") != "microsoft": raise Fallo("unsupported")
        ms = self.aplicacion()
        edita = str(r.get("edit") or "").lower()
        if edita:
            self.cuenta(r, "edit")
            if edita != email: raise Fallo("invalid", field="address")
        estado, verifica, nonce = secrets.token_urlsafe(32), secrets.token_urlsafe(64), secrets.token_urlsafe(24)
        reto = base64.urlsafe_b64encode(hashlib.sha256(verifica.encode()).digest()).decode().rstrip("=")
        ahora = time.monotonic()
        with self.cerrojo:
            self.pendientes = {k: v for k, v in self.pendientes.items() if ahora-v["t"] < 600}
            if len(self.pendientes) >= 32: self.pendientes.pop(next(iter(self.pendientes)))
            self.pendientes[estado] = dict(t=ahora, session=s, email=email, verifica=verifica, nonce=nonce, edit=edita, cliente=ms["id"])
        url = f"https://{MS_LOGIN}/{ms['tenant']}/oauth2/v2.0/authorize?"+urlencode(dict(
            client_id=ms["id"], response_type="code", redirect_uri=self.retorno, response_mode="query",
            scope=" ".join(("openid", "email", "offline_access")+MS_ALCANCES), state=estado, nonce=nonce, login_hint=email, prompt="select_account",
            code_challenge=reto, code_challenge_method="S256"))
        return dict(url=self.autorizar(url) if self.autorizar else url)
    def op_oauth_finish(self, r):
        s = self.sesion(r)
        if not all(isinstance(r.get(k), str) and 0 < len(r[k]) <= 8000 for k in ("state", "code")): raise Fallo("invalid")
        with self.cerrojo:
            p = self.pendientes.get(r["state"])
            if p and hmac.compare_digest(p["session"], s): del self.pendientes[r["state"]]     # de otra sesión: no se gasta
            else: p = None
        if not p or time.monotonic()-p["t"] >= 600: raise Fallo("state")
        try: v = self.pedir_token(dict(grant_type="authorization_code", code=r["code"], redirect_uri=self.retorno, code_verifier=p["verifica"], scope=" ".join(("openid", "email", "offline_access")+MS_ALCANCES)))
        except Fallo as e:
            if e.codigo == "auth": raise Fallo("state") from None
            raise
        if not isinstance(v.get("refresh_token"), str) or not v["refresh_token"]: raise Fallo("auth")
        dados = {x.lower() for x in str(v.get("scope") or "").split()}
        if not all(x.lower() in dados for x in MS_ALCANCES): raise Fallo("scope")
        try:
            medio = v["id_token"].split(".")[1]
            ident = json.loads(base64.urlsafe_b64decode(medio+"="*(-len(medio) % 4)))
            bien = ident["aud"] == p["cliente"] and ident["nonce"] == p["nonce"] and ident["exp"] > time.time()-300 and ident["iss"].startswith(f"https://{MS_LOGIN}/")
        except (KeyError, TypeError, ValueError, AttributeError, IndexError): bien = False
        if not bien: raise Fallo("state")
        # La dirección declarada orienta; la prueba definitiva es entrar por IMAP en ese buzón, sin la que no hay `commit`.
        dichas = {str(ident[k]).lower() for k in ("email", "preferred_username", "upn") if ident.get(k)}
        if dichas and p["email"] not in dichas: raise Fallo("account")
        personal = ident.get("tid") == MS_PERSONAL
        marca = "outlook" if personal else "microsoft365"
        ficha = next((x for x in self.proveedores() if x.get("clave") == marca), {})
        cuenta = dict(address=p["email"], brand=marca, auth="oauth", sent=ficha.get("enviados") if ficha.get("enviados") in ("auto", "append", "server") else "auto",
                      out=dict(host="smtp-mail.outlook.com" if personal else "smtp.office365.com", port=587, tls="starttls", user=p["email"], method="auto"),
                      refresh=v["refresh_token"], rev=secrets.token_hex(8))
        cuenta["in"] = dict(proto="imap", host="outlook.office365.com", port=993, tls="tls", user=p["email"], method="auto")
        with self.cerrojo:
            ident_ = self.nueva_alta(s, cuenta, p["edit"])
            self.apuntar_token(ident_, v, v["refresh_token"])
        return dict(draft=ident_, address=p["email"])

    # ── altas ──
    @staticmethod
    def sesion(r):
        s = r.get("session")
        if not isinstance(s, str) or not 8 <= len(s) <= 200 or not s.isascii(): raise Fallo("invalid", field="session")
        return s
    @staticmethod
    def correo(v):
        v = v.strip().lower() if isinstance(v, str) else ""
        if not direccion(v): raise Fallo("invalid", field="address")
        return v
    def proveedores(self):
        try:
            v = json.loads(self.catalogo.read_text("utf-8"))["proveedores"]
            return [p for p in v if isinstance(p, dict) and isinstance(p.get("clave"), str)]
        except (OSError, ValueError, KeyError, TypeError): return []
    def op_detect(self, r):
        dominio = self.correo(r.get("email")).split("@")[1]
        filas = self.proveedores()
        lista_ = lambda p, k: [x.lower() for x in p.get(k) or [] if isinstance(x, str) and x]
        for p in filas:
            if dominio in lista_(p, "dominios"): return dict(brand=p["clave"], by="dominio", mx=[])
        try: mx = [m for m in self.red.mx(servidor(dominio)) if m][:5]
        except Fallo as e: return dict(brand="", by="", mx=[], why=e.codigo)
        for m in mx:
            mejor = max(((len(s), p["clave"]) for p in filas for s in lista_(p, "mx") if m == s or m.endswith("."+s)), default=None)
            if mejor: return dict(brand=mejor[1], by="mx", mx=mx)
        return dict(brand="", by="", mx=mx)
    def limpiar_altas(self):
        ahora = time.monotonic()
        for k in [k for k, v in self.altas.items() if ahora-v["t"] >= ALTA_VIVE]: self.soltar_alta(k)
    def soltar_alta(self, k):
        self.altas.pop(k, None)
        self.fichas.pop(k, None)
        self.guardas.pop(("token", k), None)
    def nueva_alta(self, s, cuenta, edita, ident=""):
        with self.cerrojo:
            self.limpiar_altas()
            if not ident and len(self.altas) >= ALTAS:
                # Sale la más antigua de la propia sesión o, si no tiene, la de quien más acumula: los
                # asistentes que alguien deja a medias no impiden empezar a los demás.
                de = [v["session"] for v in self.altas.values()]
                quien = s if s in de else max(de, key=de.count)
                if quien != s and de.count(quien) < 2: raise Fallo("limit", retry=600)
                self.soltar_alta(next(k for k, v in self.altas.items() if v["session"] == quien))
            ident = ident or secrets.token_urlsafe(32)
            self.altas[ident] = dict(t=time.monotonic(), session=s, cuenta=dict(cuenta, alta=ident), edit=edita, checks=[], tested=0, folders=[], total=0, entra=False)
            return ident
    def alta(self, r):
        s, k = self.sesion(r), r.get("draft")
        with self.cerrojo:
            self.limpiar_altas()
            v = self.altas.get(k) if isinstance(k, str) else None
            if not v or not hmac.compare_digest(v["session"], s): raise Fallo("draft")
            return k, v
    def leer_cuenta(self, c):
        """La Cuenta de una petición, comprobada campo a campo."""
        if not isinstance(c, dict): raise Fallo("invalid", field="account")
        def lado(d, nombre, protos):
            if not isinstance(d, dict): raise Fallo("invalid", field=nombre)
            proto = d.get("proto") if nombre == "in" else "smtp"
            if proto not in protos: raise Fallo("invalid", field=nombre+".proto")
            host = servidor(d.get("host").strip() if isinstance(d.get("host"), str) else None)
            if isinstance(d.get("port"), bool) or (proto, d.get("port")) not in PUERTOS: raise Fallo("invalid", field=nombre+".port")
            if d.get("tls") != PUERTOS[proto, d["port"]]: raise Fallo("invalid", field=nombre+".tls")
            usuario = d.get("user")
            if not isinstance(usuario, str) or not 0 < len(usuario) <= 254 or re.search(r"[\x00-\x1f\x7f]", usuario): raise Fallo("invalid", field=nombre+".user")
            metodo = d.get("method") or "auto"
            if metodo not in ("auto", "plain", "login"): raise Fallo("invalid", field=nombre+".method")
            return dict(dict(proto=proto) if nombre == "in" else {}, host=host, port=d["port"], tls=d["tls"], user=usuario, method=metodo)
        marca = c.get("brand") or ""
        if not isinstance(marca, str) or not re.fullmatch(r"[a-z0-9_-]{0,40}", marca): raise Fallo("invalid", field="brand")
        if c.get("auth") not in ("password", "oauth"): raise Fallo("invalid", field="auth")
        if (c.get("sent") or "auto") not in ("auto", "append", "server"): raise Fallo("invalid", field="sent")
        out = dict(address=self.correo(c.get("address")), brand=marca, auth=c["auth"], sent=c.get("sent") or "auto", out=None if c.get("out") is None else lado(c["out"], "out", ("smtp",)))
        out["in"] = lado(c.get("in"), "in", ("imap", "pop3"))
        return out
    @staticmethod
    def secreto(r, k):
        v = r.get(k)
        if v is None or v == "": return None
        if not isinstance(v, str) or len(v) > 1024 or re.search(r"[\x00\r\n]", v): raise Fallo("invalid", field=k)
        return v
    def op_draft(self, r):
        s = self.sesion(r)
        nueva = self.leer_cuenta(r.get("account"))
        clave, clave_out = self.secreto(r, "password"), self.secreto(r, "out_password")
        ident, previa, edita = "", None, ""
        with self.cerrojo:
            if r.get("draft"):
                ident, v = self.alta(r)
                previa, edita = v["cuenta"], v["edit"]
            if r.get("edit"):
                guardada = self.cuenta(r, "edit")
                if edita and edita != guardada["address"]: raise Fallo("invalid", field="address")
                edita, previa = guardada["address"], previa or guardada
            if edita and nueva["address"] != edita: raise Fallo("invalid", field="address")
            igual = lambda lado: bool(previa and previa[lado] and nueva[lado] and all(previa[lado][k] == nueva[lado][k] for k in ("host", "port", "tls", "user")))
            if nueva["auth"] == "oauth":
                # El permiso de Microsoft solo sirve con sus servidores y con el buzón para el que se dio.
                if not previa or previa["auth"] != "oauth" or previa["address"] != nueva["address"]: raise Fallo("invalid", field="auth")
                if nueva["in"]["proto"] != "imap" or nueva["in"]["host"] not in MS_ENTRADA or (nueva["out"] and nueva["out"]["host"] not in MS_SALIDA): raise Fallo("host")
                nueva["refresh"] = previa["refresh"]
            else:
                # Una contraseña guardada nunca viaja a un destino distinto del que se comprobó con ella.
                conserva = previa if previa and previa["auth"] == "password" and previa["address"] == nueva["address"] else None
                if clave is None:
                    if not conserva or not igual("in"): raise Fallo("invalid", field="password", side="in")
                    nueva["password"] = conserva["password"]
                else: nueva["password"] = clave
                if nueva["out"]:
                    if clave_out is not None: nueva["out_password"] = clave_out
                    elif conserva and igual("out"):
                        if conserva.get("out_password"): nueva["out_password"] = conserva["out_password"]
                    elif clave is None: raise Fallo("invalid", field="password", side="out")
            nueva["rev"] = secrets.token_hex(8)
            return dict(draft=self.nueva_alta(s, nueva, edita, ident))
    def detalle(self, a):
        return dict(self.publico(a), account=self.publico(a), has_password=bool(a.get("password") or a.get("refresh")), has_out_password=bool(a.get("out_password")))
    def op_draft_get(self, r):
        with self.cerrojo:
            _, v = self.alta(r)
            return dict(self.detalle(v["cuenta"]), checks=v["checks"], tested=v["tested"], folders=v["folders"], total=v["total"], edit=v["edit"], caps=self.capacidades(v["cuenta"]))
    def op_draft_drop(self, r):
        with self.cerrojo: self.soltar_alta(self.alta(r)[0])
        return {}
    def op_account_get(self, r):
        self.sesion(r)
        return self.detalle(self.cuenta(r))
    def objeto(self, r):
        """(copia de la cuenta con sus secretos, clave de contador) de `draft` o `account`."""
        s = self.sesion(r)
        if r.get("draft"):
            with self.cerrojo:
                k, v = self.alta(r)
                return s, dict(v["cuenta"]), k
        a = self.cuenta(r)
        return s, a, a["address"]
    def op_test(self, r):
        s, a, quien = self.objeto(r)
        # Por alta, por buzón de destino (volver a crear el alta no da más intentos) y por sesión.
        self.contar(("prueba", quien), 10, 600)
        self.contar(("destino", a["in"]["host"], a["in"]["user"].lower()), 10, 600)
        self.contar(("sesion", s), 60, 600)
        reloj = Reloj()
        fin = time.monotonic()+45
        carpetas, total, im = [], 0, None
        try:
            im = self.abrir(a, "in", min(fin, time.monotonic()+30), lambda k: reloj.abre("in_"+k))
            reloj.abre("in_folders")
            if a["in"]["proto"] == "pop3":
                reloj.cierra("skip", "pop3")
                reloj.abre("in_receive")
                total = im.cuantos()
                filas = im.uidl()
                if total and not filas: raise Fallo("unsupported", "uidl")
                if filas: im.mensaje(b"TOP %d 0" % filas[-1][0], LINEA) if "TOP" in im.caps else im.tamanos()
                carpetas = [dict(path="INBOX", name="INBOX", role="inbox", count=total)]
                a.update(carpetas=[], mueve=False)
                reloj.cierra()
            else:
                todas = im.carpetas(self.exchange(a))
                a.update(carpetas=[dict(h=huella(c["raw"]), raw=c["raw"].decode("latin-1"), path=c["path"], role=c["role"]) for c in todas], mueve=bool({"MOVE", "UIDPLUS"} & im.caps))
                carpetas = self.con_recuento(im, todas, time.monotonic()+8)
                if any(c["role"] == "sent" for c in todas): reloj.cierra()
                else: reloj.cierra("warn", "sent")
                reloj.abre("in_receive")
                info = im.abrir(b"INBOX")
                total = info["exists"]
                if total:
                    leidos = []
                    im.orden(b"FETCH", b"%d" % total, b"(UID FLAGS BODY.PEEK[HEADER.FIELDS (DATE)])", al=lambda t, tr: leidos.append(t))
                    if "FETCH" not in leidos: raise Fallo("network", "protocol")
                reloj.cierra()
        except Fallo as e: self.fallo_prueba(reloj, e)
        finally:
            if im: im.salir()
        if not a["out"]: reloj.filas["out_dns"].update(why="none")
        else:
            sm = None
            try:
                sm = self.abrir(a, "out", fin, lambda k: reloj.abre("out_"+k))
                reloj.cierra()
            except Fallo as e: self.fallo_prueba(reloj, e)
            finally:
                if sm: sm.salir()
        filas = reloj.lista()
        bien, entra = all(c["state"] != "fail" for c in filas), reloj.bien("in_auth")
        with self.cerrojo:
            if a.get("alta"):
                v = self.altas.get(a["alta"])
                if v and v["cuenta"]["rev"] == a["rev"]:        # si se ha cambiado mientras tanto, la prueba no vale
                    v.update(checks=filas, tested=int(time.time()), folders=carpetas, total=total, entra=entra and reloj.filas["in_receive"]["why"] != "uidl")
                    v["cuenta"].update(carpetas=a.get("carpetas") or [], mueve=bool(a.get("mueve")))
            elif entra: self.cambiar(a, state="ok", pausa=0, rechazos=0, **({"carpetas": a["carpetas"], "mueve": a["mueve"]} if carpetas else {}))
            elif reloj.filas["in_auth"]["why"] == "auth": self.rechazada(a)
        return dict(checks=filas, passed=bien, folders=carpetas, caps=self.capacidades(a), total=total)
    @staticmethod
    def fallo_prueba(reloj, e):
        porque = e.extra.get("why", "") if e.codigo == "unsupported" else e.codigo
        reloj.cierra("fail", porque or e.codigo, e.extra.get("detail") or (e.extra.get("why", "") if e.codigo == "network" else ""))
    def con_recuento(self, im, todas, limite):
        out = []
        for c in todas:
            n = None
            if len(out) < 200 and time.monotonic() < limite:
                try: n = im.estado(c["raw"]).get("MESSAGES", 0)
                except Fallo as e:
                    if e.codigo != "gone": raise
            out.append(dict(path=c["path"], name=c["name"], role=c["role"], count=n or 0, **({} if n is not None else {"uncounted": True})))
        return out
    def op_test_send(self, r):
        s, a, _ = self.objeto(r)
        para = self.correo(r.get("to"))
        if not a["out"]: raise Fallo("unsupported", sent="no")
        self.contar(("aviso", a["address"]), 3, 3600)
        r = dict(from_name=r.get("from_name") or "", to=[dict(n="", a=para)], subject="Prueba de envío desde el CRM",
                 text="Este es un mensaje de prueba.\n\nSi lo ha recibido, el envío de correo de la cuenta "+a["address"]+" funciona correctamente. No es necesario responder.\n")
        mime, sobre, _ = componer(r, a["address"])
        try: sm = self.abrir(a, "out", time.monotonic()+30)
        except Fallo as e:
            e.extra["sent"] = "no"
            raise
        try: sm.enviar(a["address"], sobre, mime, lambda: None)
        finally: sm.salir()
        return {}
    def op_commit(self, r):
        with self.cerrojo:
            k, v = self.alta(r)
            a = {x: y for x, y in v["cuenta"].items() if x != "alta"}
            if not v["entra"]: raise Fallo("invalid", field="test")
            vieja = self.cuentas.get(a["address"])
            if v["edit"] and not vieja: raise Fallo("account")
            # Sin `edit` no se cambia de servidor una cuenta que ya existe: sería apropiarse de ella con otra conexión.
            if vieja and not v["edit"] and self.sitio(vieja) != self.sitio(a): raise Fallo("account", "exists")
            if not vieja and len(self.cuentas) >= CUENTAS: raise Fallo("unsupported", "full")
            a.update(state="ok", pausa=0, rechazos=0, added=vieja["added"] if vieja else int(time.time()), copia="", rev=secrets.token_hex(8))
            self.cuentas[a["address"]] = a
            self.guardar()
            ficha = self.fichas.pop(k, None)
            if ficha: self.fichas[a["address"]] = ficha
            else: self.fichas.pop(a["address"], None)
            carpetas = v["folders"]
            self.soltar_alta(k)
            return dict(address=a["address"], caps=self.capacidades(a), folders=carpetas)
    def op_remove(self, r):
        a = self.cuenta(r)
        g = self.guarda("cuenta", a["address"])
        libre = g.acquire(timeout=30)       # que una lectura en marcha no vuelva a escribir su estado
        try:
            with self.cerrojo:
                self.cuentas.pop(a["address"], None)
                self.fichas.pop(a["address"], None)
                self.guardar()
                d = self.carpeta_estado(a)
                if d.is_dir():
                    for f in d.iterdir(): f.unlink(missing_ok=True)
                    d.rmdir()
        finally:
            if libre: g.release()
        return {}

    # ── lectura ──
    def op_accounts(self, r):
        with self.cerrojo:
            return dict(accounts=[dict(address=a["address"], state=a["state"], scopes=[], caps=self.capacidades(a), proto=a["in"]["proto"], brand=a["brand"], auth=a["auth"], sent=a["sent"]) for a in self.cuentas.values()])
    def op_folders(self, r):
        a = self.cuenta(r)
        cli = self.entrar(a, time.monotonic()+20)
        try:
            if a["in"]["proto"] == "pop3": return dict(folders=[dict(path="INBOX", name="INBOX", role="inbox", count=cli.cuantos())])
            todas = cli.carpetas(self.exchange(a))
            self.recordar_carpetas(a, todas, cli)
            return dict(folders=self.con_recuento(cli, todas, time.monotonic()+10))
        finally: cli.salir()
    def op_sync(self, r):
        a = self.cuenta(r)
        dado = r.get("cursor") or ""
        if not isinstance(dado, str) or len(dado) > 400_000: raise Fallo("invalid", field="cursor")
        g = self.guarda("cuenta", a["address"])
        if not g.acquire(blocking=False): raise Fallo("busy")
        try:
            if not self.plazas.acquire(blocking=False): raise Fallo("busy")
            try:
                limite = time.monotonic()+entero(r.get("budget"), 2, PRESUPUESTO, PRESUPUESTO)
                pop = a["in"]["proto"] == "pop3"
                cli = self.entrar(a, limite+ORDEN, LITERAL if pop else TROZO+65536)
                try: return self.sync_pop(a, r, cli, dado, limite) if pop else Lectura(self, a, r, cli, limite).hacer(dado)
                finally: cli.salir()
            finally: self.plazas.release()
        finally: g.release()
    def sync_pop(self, a, r, pop, dado, limite):
        """POP3: lo conocido son huellas de UIDL. Lo que falte en el servidor no se da nunca por eliminado."""
        tope, cuerpos = entero(r.get("limit"), 1, 100, 50), bool(r.get("bodies"))
        filas = pop.uidl()
        numero = {h: n for n, h in filas}
        marca, sitio = huella(a["address"].encode(), 8), self.sitio(a)
        previo = abrir_cursor(dado) if dado else None
        cur = previo if previo and previo["k"] == "pop3" and (previo["a"], previo["s"]) == (marca, sitio) and len(previo["f"]) == 1 else None
        rec = Vistos.leer(self.ruta(a, cur["f"][0])) if cur and cur["f"][0]["g"] else None
        if cur and (rec is None or cur["f"][0]["p"] > len(rec.filas)): cur = None
        reinicio, sucio = bool(dado) and cur is None, False
        if cur is None:
            rec, sucio = Vistos(h for _, h in filas), True
            n = len(filas)
            cur = dict(k="pop3", a=marca, s=sitio, w=entero(r.get("window"), 0, 36500, 30), r="", i=0,
                       f=[dict({k: 0 for k in CAMPOS}, h="0"*10, g="", l=bool(n), p=n, c=n)])
        e = cur["f"][0]
        viejos = {(e["h"], e["g"])} if e["g"] else set()
        if r.get("finish") is True and e["l"]: e["l"], e["c"] = False, e["d"]
        desde = time.time()-cur["w"]*86400 if cur["w"] else 0
        tamanos = pop.tamanos()
        mensajes, peso, retraso, mas = [], 0, None, False
        lleno = lambda: mensajes and (len(mensajes) >= tope or peso > SYNC_BYTES or time.monotonic() > limite)
        try:
            conocidos = set(rec.filas)
            for n, h in filas:
                if h in conocidos: continue
                if lleno():
                    mas = True
                    break
                m = self.mensaje_pop(pop, n, h, tamanos.get(n, 0), cuerpos, (TEXTO_SYNC, HTML_SYNC), TROZO)
                mensajes.append(m)
                peso += 1200+len(m["text"])+len(m["html"])
                rec.filas.append(h)
                sucio = True
            while e["l"] and not mas:
                if not e["p"]:
                    e["l"], e["c"] = False, e["d"]
                    break
                if lleno():
                    mas = True
                    break
                h = rec.filas[e["p"]-1]
                if h in numero:
                    m = self.mensaje_pop(pop, numero[h], h, tamanos.get(numero[h], 0), cuerpos, (TEXTO_SYNC, HTML_SYNC), TROZO)
                    e["k"] = e["k"]+1 if desde and m["date"] and m["date"] < desde else 0
                    if e["k"] >= 10: e["l"], e["c"] = False, e["d"]       # diez seguidos anteriores a la ventana: basta
                    elif not e["k"]:
                        mensajes.append(m)
                        peso += 1200+len(m["text"])+len(m["html"])
                        e["d"] += 1
                e["p"] -= 1
                if time.monotonic() > limite and e["l"]:
                    mas = True
                    break
        except Fallo as f:
            if not mensajes or f.codigo not in FINOS | {"limit", "network"}: raise
            mas = True
            if f.codigo == "limit": retraso = max(1, f.extra.get("retry", 60))
        if sucio:
            e["g"] = secrets.token_hex(4)
            self.guardar_recuerdo(a, e, rec)
        self.barrer(a, viejos | {(e["h"], e["g"])})
        out = dict(messages=mensajes, gone=[], cursor=cerrar_cursor(cur), more=mas, reset=reinicio, total=e["c"], done=e["d"], exact=not cur["w"] or not e["l"], renumbered=[])
        if retraso: out["quota_retry"] = retraso
        return out
    def mensaje_pop(self, pop, n, h, tam, cuerpos, topes, trozo):
        base = dict(pid="u."+h.hex(), folder="inbox", path="INBOX", unread=True, starred=False, answered=False, date=0)
        if cuerpos and tam <= trozo:
            buf = pop.mensaje(b"RETR %d" % n, LITERAL)
            return mensaje(base, buf, topes, len(buf))
        try: buf = pop.mensaje(b"TOP %d %d" % (n, 2000 if cuerpos else 0), trozo*2)
        except Fallo as e:
            if e.extra.get("why") != "refusal": raise
            if tam > LITERAL: return dict(mensaje(base, b"", None, tam))
            buf = pop.mensaje(b"RETR %d" % n, LITERAL)
            return mensaje(base, buf, topes if cuerpos else None, len(buf))
        return mensaje(base, buf, topes if cuerpos else None, max(tam, len(buf)+1))
    @staticmethod
    def pid(v, pop=False):
        if not isinstance(v, str) or not re.fullmatch(r"u\.[0-9a-f]{24}" if pop else r"[0-9a-f]{10}\.[1-9]\d{0,9}\.[1-9]\d{0,9}", v): raise Fallo("invalid", field="pid")
        if pop: return bytes.fromhex(v[2:])
        h, a, b = v.split(".")
        if int(a) > 0xFFFFFFFF or int(b) > 0xFFFFFFFF: raise Fallo("invalid", field="pid")
        return h, int(a), int(b)
    def lugar(self, a, im, h):
        """Carpeta de un identificador: la conocida o, si no está, la lista actual del servidor."""
        for vuelta in (0, 1):
            for c in a.get("carpetas") or []:
                if c["h"] == h: return dict(c, raw=c["raw"].encode("latin-1"))
            if not vuelta: self.recordar_carpetas(a, im.carpetas(self.exchange(a)), im)
        raise Fallo("gone", "folder")
    def original(self, a, r, tope, corto=0):
        """(base del Incoming, contenido, tamaño real). Con `corto`, de un mensaje enorme se lee solo el principio."""
        pop = a["in"]["proto"] == "pop3"
        pid = self.pid(r.get("pid"), pop)
        cli = self.entrar(a, time.monotonic()+45)
        try:
            if pop:
                n = next((n for n, h in cli.uidl() if h == pid), None)
                if n is None: raise Fallo("gone")
                tam = cli.tamanos().get(n, 0)
                base = dict(pid=r["pid"], folder="inbox", path="INBOX", unread=True, starred=False, answered=False, date=0)
                if tam > tope:
                    if not corto: raise Fallo("large")
                    return base, cli.mensaje(b"TOP %d 5000" % n, corto*4), tam
                buf = cli.mensaje(b"RETR %d" % n, tope)
                return base, buf, len(buf)
            h, v, u = pid
            c = self.lugar(a, cli, h)
            if cli.abrir(c["raw"])["v"] != v: raise Fallo("gone", "uidvalidity")
            d = {}
            cli.traer([b"%d" % u], b"(UID FLAGS INTERNALDATE RFC822.SIZE)", lambda x, y: d.update(y) if x == u else None)
            if "UID" not in d: raise Fallo("gone")
            tam = int(d["RFC822.SIZE"]) if isinstance(d.get("RFC822.SIZE"), bytes) and d["RFC822.SIZE"].isdigit() else 0
            if tam > tope and not corto: raise Fallo("large")
            cli.traer([b"%d" % u], b"(UID BODY.PEEK[]<0.%d>)" % (corto if tam > tope else tope), lambda x, y: d.update(y) if x == u else None)
            if "BODY" not in d: raise Fallo("gone")
            m = marcas(d.get("FLAGS"))
            fecha = d.get("INTERNALDATE")
            base = dict(pid=r["pid"], folder=c["role"] or "folder", path=c["path"], unread=not m & 1, starred=bool(m & 2), answered=bool(m & 4), date=fecha_imap(fecha) if isinstance(fecha, bytes) else 0)
            buf = d["BODY"] or b""
            return base, buf, tam if tam > tope else len(buf)
        finally: cli.salir()
    def op_body(self, r):
        base, buf, tam = self.original(self.cuenta(r), r, LITERAL, 4_000_000)
        return dict(message=mensaje(base, buf, (TEXTO, HTML), tam))
    def op_attachment(self, r):
        a, cual = self.cuenta(r), r.get("att")
        tope = entero(r.get("max"), 1, LITERAL, LITERAL)
        if not isinstance(cual, str) or not re.fullmatch(r"\d{1,4}(\.\d{1,4}){0,15}", cual): raise Fallo("invalid", field="att")
        _, buf, _ = self.original(a, r, LITERAL)
        p = next((p for p in partes(buf, 0, len(buf)) if p.num == cual), None)
        if not p: raise Fallo("gone")
        n = medida(buf, p)
        if n > tope: raise Fallo("large")
        return dict(size=n, data=Trozos(en_base64(buf, p)))
    def op_raw(self, r):
        tope = entero(r.get("max"), 1, LITERAL, LITERAL)
        _, buf, _ = self.original(self.cuenta(r), r, tope)
        return dict(size=len(buf), data=Trozos(en_base64(buf)))
    def op_check(self, r):
        a, mid = self.cuenta(r), r.get("mid")
        mid = mid.strip("<> ") if isinstance(mid, str) else ""
        if not MSGID.fullmatch(mid): raise Fallo("invalid", field="mid")
        if a["in"]["proto"] == "pop3": raise Fallo("unsupported")
        im = self.entrar(a, time.monotonic()+20)
        try:
            c = self.enviados(a, im)
            if not c: raise Fallo("unsupported", "sent")
            pid = self.buscar_mid(im, c, mid)
            return dict(found=bool(pid), id=pid)
        finally: im.salir()
    def enviados(self, a, im):
        def cual(): return next((dict(c, raw=c["raw"].encode("latin-1")) for c in a.get("carpetas") or [] if c["role"] == "sent"), None)
        c = cual()
        if not c:
            self.recordar_carpetas(a, im.carpetas(self.exchange(a)), im)
            c = cual()
        return c
    def buscar_mid(self, im, c, mid):
        info = im.abrir(c["raw"])
        if not info["exists"]: return ""
        hay = im.buscar(b"HEADER", b"Message-ID", cita(b"<"+mid.encode()+b">"))
        return f"{c['h']}.{info['v']}.{hay[-1]}" if hay else ""

    # ── cambios en el buzón ──
    def op_modify(self, r):
        a = self.cuenta(r)
        if a["in"]["proto"] == "pop3": raise Fallo("unsupported")
        items, mover, ruta = r.get("items"), r.get("move") or "", r.get("move_path") or ""
        if not isinstance(items, list) or not 0 < len(items) <= 100 or not all(isinstance(x, dict) for x in items): raise Fallo("invalid", field="items")
        if mover not in ("", "inbox", "archive", "trash", "spam") or not isinstance(ruta, str) or (mover and ruta): raise Fallo("invalid", field="move")
        pids = [self.pid(x.get("pid")) for x in items]
        pone, quita = [], []
        for k, marca in (("unread", b"\\Seen"), ("starred", b"\\Flagged"), ("answered", b"\\Answered")):
            if isinstance(r.get(k), bool): (pone if r[k] != (k == "unread") else quita).append(marca)
        if not (pone or quita or mover or ruta): raise Fallo("invalid")
        g = self.guarda("cuenta", a["address"])
        if not g.acquire(blocking=False): raise Fallo("busy")
        try:
            im = self.entrar(a, time.monotonic()+45)
            try: return self.modificar(a, im, pids, pone, quita, mover, ruta)
            finally: im.salir()
        finally: g.release()
    def modificar(self, a, im, pids, pone, quita, mover, ruta):
        destino = None
        if mover or ruta:
            if not {"MOVE", "UIDPLUS"} & im.caps: raise Fallo("unsupported")
            def cual(): return next((dict(c, raw=c["raw"].encode("latin-1")) for c in a.get("carpetas") or [] if (c["path"] == ruta if ruta else c["role"] == mover)), None)
            destino = cual()
            if not destino:
                self.recordar_carpetas(a, im.carpetas(self.exchange(a)), im)
                destino = cual()
            if not destino: raise Fallo("unsupported", "folder")
        hechos, movidos, perdidos = 0, [], []
        fin = time.monotonic()+PRESUPUESTO
        try:
            for (h, v), grupo in groupby(pids, key=lambda p: p[:2]):
                uids = list(dict.fromkeys(p[2] for p in grupo))
                if hechos and time.monotonic() > fin: break
                try:
                    c = self.lugar(a, im, h)
                    vivos = im.buscar(b"UID", conjunto(uids)) if im.abrir(c["raw"], True)["v"] == v else ()
                except Fallo as e:
                    if e.codigo != "gone": raise
                    vivos = ()
                perdidos += [f"{h}.{v}.{u}" for u in uids if u not in vivos]
                vivos = [u for u in uids if u in vivos]
                if vivos:
                    cuales = conjunto(vivos)
                    for signo, lista_ in ((b"+", pone), (b"-", quita)):
                        if lista_: im.orden(b"UID", b"STORE", cuales, signo+b"FLAGS.SILENT", b"("+b" ".join(lista_)+b")")
                    if destino and destino["h"] == h: movidos += [dict(pid=f"{h}.{v}.{u}", new_pid=f"{h}.{v}.{u}", path=destino["path"]) for u in vivos]
                    elif destino: movidos += self.mover(im, h, v, vivos, cuales, destino)
                hechos += len(uids)
        except Fallo as e:
            if not hechos or e.codigo not in FINOS | {"limit", "network"}: raise
        if len(perdidos) == len(set(pids)): raise Fallo("gone")
        return dict(done=hechos, moved=movidos, gone=perdidos)
    def mover(self, im, h, v, uids, cuales, destino):
        """MOVE o, si no existe, COPY + \\Deleted + UID EXPUNGE de esos mismos UID. Nunca un EXPUNGE general."""
        im.puesto.pop("COPYUID", None)
        if "MOVE" in im.caps: codigo = im.orden(b"UID", b"MOVE", cuales, cita(destino["raw"]))
        else:
            codigo = im.orden(b"UID", b"COPY", cuales, cita(destino["raw"]))
            im.puesto.setdefault("COPYUID", codigo[8:] if codigo.upper().startswith("COPYUID ") else "")
            im.orden(b"UID", b"STORE", cuales, b"+FLAGS.SILENT", b"(\\Deleted)")
            im.orden(b"UID", b"EXPUNGE", cuales)
        dato = im.puesto.get("COPYUID") or (codigo[8:] if codigo.upper().startswith("COPYUID ") else "")
        m = re.fullmatch(r"(\d{1,10}) ([\d:,]+) ([\d:,]+)", dato.strip())
        if not m: return []     # sin COPYUID el identificador nuevo lo dirá la próxima lectura
        def lista_(s):
            out = []
            for x, y in rangos(s.encode()):
                if y-x > 1000 or len(out) > 1000: return []
                out += range(x, y+1)
            return out
        de, a_ = lista_(m[2]), lista_(m[3])
        if len(de) != len(a_): return []
        return [dict(pid=f"{h}.{v}.{x}", new_pid=f"{destino['h']}.{m[1]}.{y}", path=destino["path"]) for x, y in zip(de, a_) if x in uids]

    # ── envío ──
    def leer_diario(self):
        filas, n = {}, 0
        try: b = self.libro.read_bytes()[-8_000_000:]
        except OSError: return
        for l in b.splitlines():
            n += 1
            try:
                e = json.loads(l)
                if isinstance(e["key"], str) and e["state"] in ("started", "done", "rejected") and isinstance(e["at"], int):
                    filas.pop(e["key"], None)
                    filas[e["key"]] = dict(key=e["key"], state=e["state"], id=str(e.get("id") or ""), at=e["at"])
            except (ValueError, TypeError, KeyError): continue
        self.diario = filas
        self.podar_diario()
        if n != len(self.diario): self.reescribir_diario()
    def podar_diario(self):
        desde = int(time.time())-DIARIO_DIAS*86400
        self.diario = {e["key"]: e for e in [e for e in self.diario.values() if e["at"] >= desde][-DIARIO_MAX:]}
    def reescribir_diario(self):
        atomico(self.libro, "".join(json.dumps(e)+"\n" for e in self.diario.values()).encode())
        self.anotados = 0
    def anotar(self, key, state, id=""):
        """Añade un estado y espera a que esté en el disco."""
        e = dict(key=key, state=state, id=id, at=int(time.time()))
        with self.cerrojo_diario:
            fd = os.open(self.libro, os.O_WRONLY | os.O_APPEND | os.O_CREAT, 0o600)
            try:
                os.write(fd, (json.dumps(e)+"\n").encode())
                os.fsync(fd)
            finally: os.close(fd)
            self.diario.pop(key, None)
            self.diario[key] = e
            self.anotados += 1
            if self.anotados >= DIARIO_MAX:
                self.podar_diario()
                self.reescribir_diario()
    def op_send(self, r):
        key = r.get("key")
        try:
            a = self.cuenta(r)
            if not isinstance(key, str) or not re.fullmatch(r"[!-~]{1,200}", key): raise Fallo("invalid", field="key")
        except Fallo as e:
            e.extra["sent"] = "no"
            raise
        with self.cerrojo_diario:
            antes = self.diario.get(key)
            if antes and antes["state"] == "done": return dict(id=antes["id"], thread="", confirmed=True, dup=True)
            if (antes and antes["state"] == "started") or key in self.enviando: raise Fallo("unconfirmed", sent="unknown")
            self.enviando.add(key)
        try: return self.enviar(a, r, key)
        finally:
            with self.cerrojo_diario: self.enviando.discard(key)
    def enviar(self, a, r, key):
        empieza = time.monotonic()
        try:
            if not a["out"]: raise Fallo("unsupported")
            remite = self.correo(r["from"]) if r.get("from") else a["address"]
            mime, sobre, mid = componer(r, remite)
            for x in r.get("atts") or []: x["data"] = ""        # la copia de la petición ya no hace falta
            sm = self.abrir(a, "out", empieza+75)
        except Fallo as e:
            e.extra["sent"] = "no"
            raise
        def anota():
            try: self.anotar(key, "started")
            except OSError: raise Fallo("storage") from None
        try: sm.enviar(remite, sobre, mime, anota)
        except Fallo as e:
            if e.extra.get("sent") == "no" and self.diario.get(key, {}).get("state") == "started":
                try: self.anotar(key, "rejected")
                except OSError: e.extra["sent"] = "unknown"
            raise
        except Exception:
            # Ni idea de hasta dónde llegó: se trata como dudoso.
            raise Fallo("network", sent="unknown") from None
        finally: sm.salir()
        try: self.anotar(key, "done")
        except OSError: pass
        # Entregado: lo que ocurra con la copia en Enviados ya no cambia el resultado.
        pid, copia = "", "none"
        if a["in"]["proto"] == "imap" and r.get("keep") is not False:
            try: pid, copia = self.copiar(a, mime, mid, empieza+105)
            except Fallo: copia = "failed"
            except Exception as e:
                registrar("send", "copia:"+type(e).__name__)
                copia = "failed"
        if pid:
            try: self.anotar(key, "done", pid)
            except OSError: pass
        return dict(id=pid, thread="", confirmed=True, copy=copia)
    def copiar(self, a, mime, mid, limite):
        """Copia en Enviados según `sent`. En `auto` se recuerda quién la guarda para no esperar cada vez."""
        im = self.entrar(a, min(limite, time.monotonic()+45))
        try:
            c = self.enviados(a, im)
            if not c: return "", "none"
            sabe = a.get("copia") or ""
            if a["sent"] != "append":
                espera = (0, 2) if a["sent"] == "server" or sabe == "server" else (0,) if sabe == "append" else (0, 1.5, 3.5)
                for s in espera:
                    if s: time.sleep(s)
                    pid = self.buscar_mid(im, c, mid)
                    if pid:
                        if a["sent"] == "auto" and sabe != "server": self.cambiar(a, copia="server")
                        return pid, "server"
                if a["sent"] == "server": return "", "none"
                if sabe == "server":
                    # El proveedor suele guardarla y hoy tarda: no se duplica, pero la próxima vez se vuelve a comprobar.
                    self.cambiar(a, copia="")
                    return "", "none"
            codigo = im.orden(b"APPEND", cita(c["raw"]), b"(\\Seen)", (mime.vista(),))
            if a["sent"] == "auto" and sabe != "append": self.cambiar(a, copia="append")
            m = re.fullmatch(r"APPENDUID (\d{1,10}) (\d{1,10})", codigo, re.I)
            return (f"{c['h']}.{m[1]}.{m[2]}" if m else self.buscar_mid(im, c, mid)), "append"
        finally: im.salir()

    # ── reparto ──
    def procesar(self, r):
        if not isinstance(r, dict) or r.get("v") != 2: raise Fallo("unsupported")
        op = r.get("op")
        if not isinstance(op, str) or op not in OPERACIONES: raise Fallo("unsupported")
        try: return getattr(self, "op_"+op)(r)
        except Fallo as e:
            # Fuera de las pruebas y del alta, un fallo de conexión es siempre `network`, con su causa en `why`.
            if e.codigo in FINOS and op not in ("test", "test_send", "draft", "detect"): raise Fallo("network", **dict(e.extra, why=e.codigo)) from None
            raise

# ── Socket ──

def izar(buf):
    """JSON de una petición grande. Los base64 largos bajo «data» quedan como vistas de `buf`, sin copiarse."""
    marca = "\0"+secrets.token_hex(8)+":"
    piezas, vistas, pos = [], [], 0
    for m in re.finditer(rb':\s*"([A-Za-z0-9+/=_\-]{65536,})"', buf):
        piezas += [bytes(buf[pos:m.start(1)]), b"\\u0000"+marca[1:].encode()+str(len(vistas)).encode()]
        vistas.append(memoryview(buf)[m.start(1):m.end(1)])
        pos = m.end(1)
    piezas.append(bytes(buf[pos:]))
    if sum(len(p) for p in piezas) > 8_000_000: raise Fallo("large", sent="no")
    def pon(x, k=None):
        if isinstance(x, str) and x.startswith(marca): return vistas[int(x[len(marca):])] if k == "data" else str(vistas[int(x[len(marca):])], "ascii")
        if isinstance(x, list): return [pon(i) for i in x]
        if isinstance(x, dict): return {k: pon(v, k) for k, v in x.items()}
        return x
    return pon(json.loads(b"".join(piezas)))

def respuesta(v):
    dato = v.get("data")
    if not isinstance(dato, Trozos):
        yield json.dumps(v, ensure_ascii=False).encode("utf-8", "replace")
        return
    yield json.dumps({k: x for k, x in v.items() if k != "data"}, ensure_ascii=False).encode("utf-8", "replace")[:-1]+b',"data":"'
    yield from dato.fuente
    yield b'"}'

class Atiende(socketserver.StreamRequestHandler):
    def handle(self):
        self.connection.settimeout(8)
        con = self.server.conector
        tiene, op, r = False, "", None
        try:
            datos = self.rfile.read(PEQUENA+1)
            if len(datos) <= PEQUENA: r = json.loads(datos)
            else:
                # Solo un envío puede ser mayor. De uno en uno, y sus adjuntos nunca se copian enteros.
                tiene = con.pesada.acquire(timeout=25)
                self.connection.settimeout(30)
                zona = Zona(GRANDE if tiene else 0)
                zona += datos[:zona.tope]
                if not zona.llenar(self.rfile.readinto):
                    for _ in range(2*GRANDE >> 18):         # se lee hasta el final para que la respuesta llegue
                        if not self.rfile.read(1 << 18): break
                    raise Fallo("large" if tiene else "busy", sent="no")
                r = izar(zona.vista())
                datos = zona = None
                if not isinstance(r, dict) or r.get("op") != "send": raise Fallo("large", sent="no")
            datos = None
            if isinstance(r, dict) and not self.server.de_casa(r.pop("servicio", "")): raise Fallo("denied", sent="no")
            op = r.get("op") if isinstance(r, dict) else ""
            op = op if isinstance(op, str) else ""
            if not tiene and op in ("body", "attachment", "raw"):
                tiene = con.pesada.acquire(timeout=25)
                if not tiene: raise Fallo("busy")
            v = dict(ok=True, **con.procesar(r))
        except Fallo as e: v = dict(e.extra, ok=False, error=e.codigo)
        except (OSError, UnicodeDecodeError, json.JSONDecodeError, RecursionError): v = dict(ok=False, error="invalid" if not op else "network")
        except Exception as e:
            # Ni el mensaje de la excepción ni la petición: solo la operación, la clase y la línea.
            t = e.__traceback__
            while t.tb_next and t.tb_next.tb_frame.f_code.co_filename == __file__: t = t.tb_next
            registrar(op, f"interno:{type(e).__name__}:{t.tb_lineno}")
            v = dict(ok=False, error="network", why="internal")
        r = None
        try:
            for t in respuesta(v): self.wfile.write(t)
        except OSError: pass
        except Exception: registrar(op, "respuesta")
        finally:
            v = datos = None
            if tiene: con.pesada.release()

class Servidor(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    """Cuatro peticiones a la vez; las demás esperan en la cola del socket."""
    daemon_threads = True
    request_queue_size = 64
    def __init__(self, ruta, conector, plazas=4, servicio=""):
        super().__init__(ruta, Atiende)
        self.conector, self.servicio = conector, servicio
        self.huecos = threading.BoundedSemaphore(plazas)
    def process_request(self, request, client_address):
        self.huecos.acquire()
        try: super().process_request(request, client_address)
        except BaseException:
            self.huecos.release()
            raise
    def process_request_thread(self, request, client_address):
        try: super().process_request_thread(request, client_address)
        finally: self.huecos.release()
    def handle_error(self, request, client_address): pass
    def de_casa(self, clave):
        """Solo atiende al CRM: la entrada de internet la ejecuta el mismo usuario y también llega a este socket."""
        return not self.servicio or isinstance(clave, str) and hmac.compare_digest(clave.encode(), self.servicio.encode())

def servir(conector, directorio, servicio=""):
    ruta = Path(directorio)/"buzones.sock"
    ruta.unlink(missing_ok=True)
    with Servidor(str(ruta), conector, servicio=servicio) as s:
        ruta.chmod(0o660)
        s.serve_forever()

def principal():
    """Quien lo arranca dice dónde está todo: la clave del cofre, su carpeta y la del socket."""
    os.umask(0o077)
    clave = (Path(os.environ["CREDENTIALS_DIRECTORY"])/"buzones.key").read_bytes().strip()
    servicio = Path(os.environ["CRM_SERVICIO"]).read_text().strip() if os.environ.get("CRM_SERVICIO") else ""
    servir(Conector(os.environ["STATE_DIRECTORY"], clave, os.environ.get("CRM_ORIGIN", "")), os.environ["RUNTIME_DIRECTORY"], servicio)

if __name__ == "__main__": principal()
