"""Batería del operario de buzones contra servidores simulados. Sin red: todo ocurre en 127.0.0.1.

    python3 prueba_conector.py [--dir carpeta_temporal] [--rapida] [sección…]

--rapida omite los buzones de 100.000 mensajes. Código de salida 0 solo si todas las comprobaciones pasan.
"""
import argparse, base64, email, hashlib, json, os, random, re, socket, ssl, struct, sys, tempfile, threading, time, urllib.parse
from email import policy
from pathlib import Path

sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).resolve().parent))
import conector as C                                    # noqa: E402
import servidores as S                                  # noqa: E402
from servidores import CLAVE, MS, Simulador, rpc        # noqa: E402

SES = "huella-de-sesion-1"
bien, mal = 0, []
SECRETOS = {CLAVE, MS["secret"]}        # se amplía durante la batería y se busca al final en todas partes
VISTO = []                                      # respuestas del operario, para la misma búsqueda

def ok(cond, que, *detalle):
    global bien
    if cond: bien += 1
    else:
        mal.append(que)
        print("  FALLA", que, *[str(d)[:600] for d in detalle], flush=True)

def secreto(texto):
    SECRETOS.add(texto)
    return texto

class Banco:
    """Un simulador con su operario, y atajos para hablar con ambos."""
    def __init__(self, base, nombre, **k):
        self.dir = Path(base)/nombre
        self.sim = Simulador(self.dir, **k)
        self.m = self.sim.mundo
    def __enter__(self): return self
    def __exit__(self, *a): self.sim.cerrar()
    def q(self, op, **k):
        v = rpc(self.sim.sock, dict(v=2, op=op, **k))
        VISTO.append(json.dumps(v)[:200000] if op not in ("attachment", "raw") else "")
        return v
    def s(self, op, **k):
        v = self.sim.control(dict(op=op, **k))
        return v
    def falla(self, fallo="", **k): return self.s("fail", fallo=fallo, **k)
    def cuenta(self, m, host="imap.hostinger.com", proto="imap", salida=None, start=False, sent="auto", **k):
        pe = {("imap", False): 993, ("imap", True): 143, ("pop3", False): 995, ("pop3", True): 110}[proto, start]
        t = "starttls" if start else "tls"
        c = dict(address=m, brand="otro", auth="password", sent=sent, out=None if salida == "" else dict(host=salida or host, port=587 if start else 465, tls=t, user=m, method="auto"), **k)
        c["in"] = dict(proto=proto, host=host, port=pe, tls=t, user=m, method="auto")
        return c
    def probar(self, cuenta, clave=CLAVE, **k):
        d = self.q("draft", session=SES, account=cuenta, password=clave, **k)
        if not d["ok"]: return d, {}
        t = self.q("test", session=SES, draft=d["draft"])
        return d, {c["key"]: (c["state"], c["why"]) for c in t.get("checks", [])} | dict(_=t)
    def conectar(self, m, host="imap.hostinger.com", clave=CLAVE, **k):
        d, t = self.probar(self.cuenta(m, host, **k), clave)
        v = self.q("commit", session=SES, draft=d.get("draft", ""))
        ok(v["ok"] and v["address"] == m, f"conectar {m} en {host}", d, t, v)
        return v
    def lee(self, m, cur="", limit=100, bodies=False, window=0, veces=400, **k):
        """Repite sync hasta terminar. Devuelve (mensajes, idos, cursor, respuestas)."""
        ms, idos, rs = [], [], []
        for _ in range(veces):
            r = self.q("sync", account=m, cursor=cur, limit=limit, bodies=bodies, window=window, **k)
            rs.append(r)
            if not r["ok"]: break
            ms += r["messages"]
            idos += r["gone"]
            cur = r["cursor"]
            if not r["more"]: break
        return ms, idos, cur, rs
    def ordenes(self): return dict(self.m.ordenes)

def local(b, nombre="local", microsoft=MS, **k):
    """Operario dentro de este proceso, con el mismo mundo simulado: para mirar por dentro."""
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
    tls.load_verify_locations(b.m.ca.pem)
    d = b.dir/nombre
    d.mkdir(exist_ok=True)
    k = dict(red=C.Red(b.m.resolver, b.m.abrir, tls, b.m.mx), **k)
    clave = b.dir/(nombre+".key")
    if not clave.exists():
        clave.touch(0o600)
        clave.write_bytes(C.Fernet.generate_key())
    con = C.Conector(d, clave.read_bytes(), "https://crm.example", **k)
    con.clave = clave.read_bytes()
    if microsoft: con.op_client_set(dict(microsoft, brand="microsoft"))
    return con

def pide(con, op, **k):
    try: return dict(ok=True, **con.procesar(dict(v=2, op=op, **k)))
    except C.Fallo as e: return dict(e.extra, ok=False, error=e.codigo)

# ── 1. Destinos ──

def destinos(base):
    malas = """0.0.0.0 0.1.2.3 10.0.0.5 10.255.255.255 100.64.0.1 100.127.255.254 100.100.100.100 127.0.0.1 127.255.1.2 169.254.169.254 172.16.0.1 172.31.255.255
        192.0.0.8 192.0.2.7 192.88.99.1 192.168.1.1 198.18.0.1 198.19.255.255 198.51.100.4 203.0.113.9 224.0.0.1 239.1.1.1 240.0.0.1 255.255.255.255
        :: ::1 ::ffff:127.0.0.1 ::ffff:10.0.0.1 ::ffff:8.8.8.8 ::127.0.0.1 ::8.8.8.8 64:ff9b::a00:1 64:ff9b::808:808 64:ff9b:1::1 100::1 2001::1 2001:0:4136:e378:8000:63bf:3fff:fdd2
        2001:2::1 2001:10::1 2001:20::1 2001:db8::1 2002:7f00:1:: 2002:a00:1::1 2002:808:808::1 3fff::1 fc00::1 fd7a:115c:a1e0::1 fe80::1 fe80::1%eth0 fec0::1 ff02::1 5f00::1
        2a00:1450::5efe:10.0.0.1 2a00:1450::200:5efe:192.168.0.1 basura 1.2.3 300.1.1.1""".split()
    for ip in malas: ok(not C.publica(ip), "dirección vetada "+ip)
    for ip in ("8.8.8.8", "45.90.0.1", "172.32.0.1", "100.128.0.1", "2a00:1450:4003::1", "2606:4700::1111", "2a00:1450::5efe:808:808"): ok(C.publica(ip), "dirección pública "+ip)
    nombres = ["localhost", "imap", "127.0.0.1", "1.2.3.4", "::1", "[::1]", "0x7f000001", "0x7f.1", "127.1", "2130706433", "017700000001", "imap.localhost", "a.local", "a.internal", "a.lan", "nas.home.arpa",
               "srv.red-inventada.ts.net", "ts.net", "x.arpa", "x.home", "x.corp", "a..b.com", ".a.com", "a.com.", "a_b.com", "a b.com", "a.com/x", "a.com:25", "user@a.com", "-a.com", "a-.com", "a.com\r\nX", "a.com\0", "a.1", "a.0x1",
               "x"*64+".com", "a."*130+"com", "", None, 5, ["a.com"], "ｌocalhost", "127。0。0。1", "metadata.google.internal", "LOCALHOST", "X.TS.NET"]
    for n in nombres:
        try:
            C.servidor(n)
            ok(False, f"nombre vetado {n!r}")
        except C.Fallo as e: ok(e.codigo == "host", f"nombre vetado {n!r}")
    for n, v in (("IMAP.Hostinger.com", "imap.hostinger.com"), ("correo.españa.es", "correo.xn--espaa-rta.es"), ("mail.empresa.xn--p1ai", "mail.empresa.xn--p1ai")): ok(C.servidor(n) == v, "nombre permitido "+n)
    # Cambio de DNS entre llamadas: manda siempre la dirección comprobada en esa misma conexión.
    turno, abiertas = [["45.90.0.9"], ["127.0.0.1"], ["45.90.0.9", "10.0.0.1"], ["2a00:1450::9", "::1"], [], ["45.90.0.9"]], []
    class Falsa:
        def setsockopt(self, *a): pass
        def close(self): pass
    red = C.Red(lambda h: turno.pop(0), lambda ip, p, t: (abiertas.append((ip, p)), Falsa())[1], ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT), lambda d: [])
    res = []
    for _ in range(6):
        try:
            red.conectar("imap.empresa.es", 993, "imap", time.monotonic()+5)
            res.append("ok")
        except C.Fallo as e: res.append(e.codigo)
    ok(res == ["ok", "host", "host", "host", "dns", "ok"], "DNS cambiante", res)
    ok(abiertas == [("45.90.0.9", 993)]*2 and not turno, "una resolución por conexión y a la IP comprobada", abiertas, turno)
    for tipo, p in (("imap", 25), ("imap", 22), ("smtp", 25), ("smtp", 993), ("pop3", 993), ("imap", 995), ("smtp", 2525), ("web", 80)):
        try:
            C.Red(lambda h: ["45.90.0.9"], lambda *a: Falsa(), ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT), None).conectar("a.empresa.es", p, tipo, time.monotonic()+5)
            ok(False, f"puerto {tipo}/{p}")
        except C.Fallo as e: ok(e.codigo == "host", f"puerto {tipo}/{p}")
    # Contexto real: sin interruptores.
    os.environ["SSLKEYLOGFILE"] = str(Path(base)/"claves-tls.txt")
    c = C.contexto_tls()
    del os.environ["SSLKEYLOGFILE"]
    ok(c.verify_mode == ssl.CERT_REQUIRED and c.check_hostname and c.minimum_version == ssl.TLSVersion.TLSv1_2 and not c.keylog_filename and c.cert_store_stats()["x509_ca"] > 50, "contexto TLS de producción")
    fuente = (Path(C.__file__)).read_text()
    entorno = fuente.split("def principal():")
    ok("environ" not in entorno[0] and set(re.findall(r'environ(?:\.get\(|\[)"(\w+)"', entorno[1])) == {"CREDENTIALS_DIRECTORY", "STATE_DIRECTORY", "RUNTIME_DIRECTORY", "CRM_ORIGIN", "CRM_SERVICIO"}, "ninguna variable de entorno relaja nada")
    ok("DELE" not in fuente.replace("DELETED", "").replace("SELE", "") and not re.search(r'b"EXPUNGE"(?!, cuales)', fuente), "ni DELE ni EXPUNGE general en el código")
    ok(not re.search(r"CERT_NONE|_create_unverified|check_hostname *= *False|verify_mode", fuente), "verificación TLS sin interruptor en el código")

# ── 2. DNS ──

def dns(base):
    def nom(n): return b"".join(bytes([len(p)])+p.encode() for p in n.split("."))+b"\0"
    def rr(n, tipo, d): return (n if isinstance(n, bytes) else nom(n))+struct.pack("!HHIH", tipo, 1, 60, len(d))+d
    ip = lambda x: socket.inet_aton(x)
    guion = {}
    vistos = []
    u, t = socket.socket(socket.AF_INET, socket.SOCK_DGRAM), None
    for _ in range(50):
        u.bind(("127.0.0.1", 0))
        try:
            t = socket.create_server(("127.0.0.1", u.getsockname()[1]))
            break
        except OSError:
            u.close()
            u = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
    def responde(p, tcp):
        i = 12
        n = []
        while p[i]:
            n.append(p[i+1:i+1+p[i]].decode())
            i += 1+p[i]
        q, tipo = p[12:i+5], struct.unpack("!H", p[i+1:i+3])[0]
        vistos.append((p[:2], ".".join(n), tipo))
        def m(filas, marcas=0x8180, ident=p[:2], q=q, an=None): return ident+struct.pack("!HHHHH", marcas, 1, len(filas) if an is None else an, 0, 0)+q+b"".join(filas)
        return guion[".".join(n)](m, tipo, tcp)
    def bucle_u():
        while True:
            try: p, de = u.recvfrom(4096)
            except OSError: return
            for r in responde(p, False): u.sendto(r, de)
    def bucle_t():
        while True:
            try: c, _ = t.accept()
            except OSError: return
            n = struct.unpack("!H", c.recv(2))[0]
            r = responde(c.recv(n), True)[0]
            c.sendall(struct.pack("!H", len(r))+r)
            c.close()
    for f in (bucle_u, bucle_t): threading.Thread(target=f, daemon=True).start()
    d = C.Dns(["127.0.0.1"], u.getsockname()[1], 0.4)
    A, AAAA, CNAME, MXT = 1, 28, 5, 15
    guion["bueno.example"] = lambda m, k, t: [m([rr(b"\xc0\x0c", A, ip("45.90.0.1"))]) if k == A else m([rr(b"\xc0\x0c", AAAA, socket.inet_pton(socket.AF_INET6, "2a00::1"))])]
    guion["falso.example"] = lambda m, k, t: [m([rr(b"\xc0\x0c", A, ip("6.6.6.6"))], ident=b"\0\0"), m([rr("falso.example", A, ip("6.6.6.6"))], q=nom("otro.example")+b"\0\1\0\1"), m([], marcas=0x0100), b"x", m([rr(b"\xc0\x0c", A, ip("45.90.0.2"))] if k == A else [])]
    guion["largo.example"] = lambda m, k, t: [m([rr(b"\xc0\x0c", A, ip("45.90.0.3"))]) if t else m([], marcas=0x8380)]
    guion["noexiste.example"] = lambda m, k, t: [m([], marcas=0x8183)]
    guion["roto.example"] = lambda m, k, t: [m([], marcas=0x8182)]
    guion["mudo.example"] = lambda m, k, t: []
    guion["bucle.example"] = lambda m, k, t: [m([b"\xc0\x1f"+struct.pack("!HHIH", 1, 1, 1, 4)+b"\1\2\3\4"], an=1), m([rr(b"\xc0\xff", A, ip("6.6.6.6"))])]
    guion["alias.example"] = lambda m, k, t: [m([rr("alias.example", CNAME, nom("destino.example")), rr("destino.example", A, ip("45.90.0.4")), rr("ajeno.example", A, ip("6.6.6.6"))] if k == A else [])]
    guion["correo.example"] = lambda m, k, t: [m([rr(b"\xc0\x0c", MXT, struct.pack("!H", 20)+nom("mx2.correo.example")), rr(b"\xc0\x0c", MXT, struct.pack("!H", 5)+b"\3mx1\xc0\x0c")])]
    guion["nulo.example"] = lambda m, k, t: [m([rr(b"\xc0\x0c", MXT, struct.pack("!H", 0)+b"\0")])]
    def que(f, *a):
        try: return f(*a)
        except C.Fallo as e: return e.codigo
    ok(que(d.direcciones, "bueno.example") == ["45.90.0.1", "2a00::1"], "DNS A y AAAA")
    ok(que(d.direcciones, "falso.example") == ["45.90.0.2"], "DNS: respuestas de otra consulta descartadas")
    ok(que(d.consulta, "largo.example", "A") == ["45.90.0.3"], "DNS truncado pasa a TCP")
    ok(que(d.direcciones, "noexiste.example") == "dns", "DNS inexistente")
    ok(que(d.direcciones, "roto.example") == "network", "DNS con error del resolutor")
    ok(que(d.direcciones, "mudo.example") == "network", "DNS sin respuesta")
    ok(que(d.direcciones, "bucle.example") == "network", "DNS con punteros en bucle")
    ok(que(d.direcciones, "alias.example") == ["45.90.0.4"], "DNS sigue el CNAME y no se deja colar otros nombres")
    ok(que(d.mx, "correo.example") == ["mx1.correo.example", "mx2.correo.example"], "MX por preferencia")
    ok(que(d.mx, "nulo.example") == [], "MX nulo")
    ids = {i for i, _, _ in vistos}
    ok(len(ids) > len(vistos)*0.9, "identificadores DNS aleatorios")
    u.close()
    t.close()

# ── 3. TLS y STARTTLS ──

def tls(base):
    with Banco(base, "tls") as b:
        def fallo(host, **k):
            antes = b.ordenes()
            _, t = b.probar(b.cuenta(f"a@{host.replace('.proveedor', '')}", host, **k))
            aut = {x for x in ("LOGIN", "AUTHENTICATE", "SMTP AUTH", "POP USER", "POP PASS", "POP AUTH") if b.ordenes().get(x, 0) != antes.get(x, 0)}
            return t, aut
        for proto in ("imap", "pop3"):
            for host, esperado, detalle in (("caducado.proveedor.example", "tls", "expired"), ("ajeno.proveedor.example", "tls", "name"), ("autofirmado.proveedor.example", "tls", "untrusted")):
                for start in (False, True):
                    t, aut = fallo(host, proto=proto, start=start)
                    d = {c["key"]: c.get("detail") for c in t["_"]["checks"]}
                    ok(t["in_tls"] == ("fail", esperado) and t["in_auth"] == ("skip", "") and t["out_tls"] == ("fail", esperado) and t["out_auth"][0] == "skip" and not aut and not t["_"]["passed"], f"{proto} {host} starttls={start}: sin credencial", t, aut)
                    ok(d["in_tls"] == detalle, f"detalle {host} {proto} {start}", d)
            t, aut = fallo("sintls.proveedor.example", proto=proto, start=True)
            ok(t["in_tls"] == ("fail", "starttls") and t["out_tls"] == ("fail", "starttls") and not aut, f"{proto} sin STARTTLS se corta", t, aut)
            t, aut = fallo("sintls.proveedor.example", proto=proto)
            ok(t["in_tls"] == ("fail", "tls") and not aut, f"{proto} sin cifrado en puerto cifrado", t)
            for host in ("bueno.proveedor.example", "inyeccion.proveedor.example"):
                t, _ = fallo(host, proto=proto, start=True)
                ok(t["_"]["passed"] and all(v[0] in ("ok", "skip") for k, v in t.items() if k != "_"), f"STARTTLS {proto} {host}", t)
        # Lo inyectado antes de TLS no cuenta: las capacidades son las que se anuncian ya cifradas.
        con = local(b)
        c = C.Imap(con.red.conectar("inyeccion.antiguo.proveedor.example", 143, "imap", time.monotonic()+10))
        c.saludo()
        c.starttls(con.red.contexto, "inyeccion.antiguo.proveedor.example")
        ok(not c.caps and not c.c.buf, "inyección STARTTLS descartada")
        c.orden(b"CAPABILITY")
        ok("MOVE" not in c.caps and "AUTH=PLAIN" in c.caps, "capacidades leídas otra vez tras TLS", c.caps)
        c.salir()
        for clase, puerto, tipo in ((C.Imap, 143, "imap"), (C.Smtp, 587, "smtp"), (C.Pop, 110, "pop3")):
            c = clase(con.red.conectar("bueno.proveedor.example", puerto, tipo, time.monotonic()+10))
            c.saludo()
            for oauth in (False, True):
                try:
                    c.autenticar("a@b.example", CLAVE, "auto", oauth)
                    ok(False, f"{tipo}: credencial sin cifrar")
                except C.Fallo as e: ok(e.codigo == "starttls", f"{tipo}: la credencial exige canal cifrado")
            c.c.cerrar()
        b.falla("preauth", host="previo.proveedor.example")
        _, t = b.probar(b.cuenta("p@empresa.example", "previo.proveedor.example", salida=""))
        ok(t["in_tls"] == ("fail", "network") and t["out_dns"] == ("skip", "none"), "PREAUTH rechazado", t)
        b.falla()
        for host, esperado in (("caido.proveedor.example", ("in_connect", "refused")), ("inexistente.proveedor.example", ("in_dns", "dns")), ("interno.proveedor.example", ("in_dns", "host")), ("nadie.sin-servidor.example", ("in_dns", "dns"))):
            _, t = b.probar(b.cuenta("c@empresa.example", host))
            ok(t[esperado[0]] == ("fail", esperado[1]) and t["in_auth"][0] == "skip", f"{host}: {esperado[1]}", t)
        b.falla("timeout", host="mudo.proveedor.example")
        _, t = b.probar(b.cuenta("c@empresa.example", "mudo.proveedor.example", salida="bueno.proveedor.example"))
        ok(t["in_connect"] == ("fail", "timeout") and t["out_auth"][0] == "ok", "sin respuesta: timeout, y la salida se prueba igual", t)
        # Quien no contesta es `timeout` y quien cuelga es `network`; `tls` solo si el certificado o el protocolo están mal.
        b.falla("corte_tls", host="cuelga.proveedor.example")
        b.falla("corte_tls", host="reset.proveedor.example", reset=True)
        def lenta(proto, start):
            for host, por in (("lento", "timeout"), ("cuelga", "network"), ("reset", "network")):
                t0 = time.monotonic()
                _, t = b.probar(b.cuenta(f"{proto}{start}@empresa.example", host+".proveedor.example", proto=proto, start=start))
                # Con STARTTLS, el que nunca saluda se queda en la conexión: ni siquiera ha empezado el cifrado.
                paso = "connect" if start and host == "lento" else "tls"
                ok(t["in_"+paso] == t["out_"+paso] == ("fail", por) and time.monotonic()-t0 < 30, f"{host} {proto} y smtp starttls={start}: {por}", t)
        hs = [threading.Thread(target=lenta, args=(p, s)) for p in ("imap", "pop3") for s in (False, True)]
        for h in hs: h.start()
        for h in hs: h.join()
        b.falla()
        ok(not b.m.violaciones, "ninguna credencial sin cifrar", b.m.violaciones)

# ── 4. Altas ──

def altas(base):
    with Banco(base, "altas") as b:
        m = "alta@empresa.example"
        for mal_, campo in ((dict(address="sin-arroba"), "address"), (dict(auth="nada"), "auth"), (dict(sent="x"), "sent"), (dict(brand="A B"), "brand")):
            v = b.q("draft", session=SES, account=dict(b.cuenta(m), **mal_), password=CLAVE)
            ok(v["error"] == "invalid" and v["field"] == campo, f"alta no válida: {campo}", v)
        for lado, cambio, error in (("in", dict(port=25), "invalid"), ("in", dict(port=True), "invalid"), ("in", dict(tls="starttls"), "invalid"), ("in", dict(tls="none"), "invalid"), ("in", dict(proto="http"), "invalid"), ("in", dict(host="127.0.0.1"), "host"),
                                   ("out", dict(host="nas.local"), "host"), ("out", dict(port=25), "invalid"), ("in", dict(user="a\r\nb"), "invalid"), ("in", dict(method="cram"), "invalid"), ("in", dict(host="x.ts.net"), "host")):
            c = b.cuenta(m)
            c[lado] = dict(c[lado], **cambio)
            v = b.q("draft", session=SES, account=c, password=CLAVE)
            ok(not v["ok"] and v["error"] == error, f"alta con {lado}.{cambio}", v)
        ok(b.q("draft", session=SES, account=b.cuenta(m))["error"] == "invalid", "alta sin contraseña")
        ok(b.q("draft", session=SES, account=b.cuenta(m), password="a\r\nb")["error"] == "invalid", "contraseña con salto de línea")
        ok(b.q("draft", session="", account=b.cuenta(m), password=CLAVE)["error"] == "invalid", "alta sin sesión")
        d = b.q("draft", session=SES, account=b.cuenta(m), password=CLAVE)["draft"]
        ok(len(d) == 43, "identificador de 43 caracteres")
        for op in ("draft_get", "test", "commit", "draft_drop", "test_send"):
            ok(b.q(op, session="otra-sesion-distinta", draft=d, to="x@y.example")["error"] == "draft", f"{op} desde otra sesión")
        ok(b.q("commit", session=SES, draft=d)["error"] == "invalid", "commit sin probar")
        v = b.q("draft_get", session=SES, draft=d)
        ok(v["address"] == m and v["has_password"] and v["in"]["host"] == "imap.hostinger.com" and v["tested"] == 0 and v["checks"] == [] and v["edit"] == "" and "password" not in v and "password" not in v["account"], "draft_get sin secretos", v)
        t = b.q("test", session=SES, draft=d)
        ok(t["passed"] and [c["key"] for c in t["checks"]] == list(C.PASOS) and t["total"] == 33 and t["caps"]["folders"] and next(f for f in t["folders"] if f["role"] == "sent")["path"] == "INBOX.Sent", "test completo", t)
        ok(not any(f["path"] == "INBOX.Clientes" for f in t["folders"]) and any(f["path"] == "INBOX.Clientes.Diseño 2026" and f["name"] == "Diseño 2026" for f in t["folders"]), "carpetas legibles y sin las no seleccionables")
        ok(not b.m.enviados, "la prueba no envía nada")
        v = b.q("draft_get", session=SES, draft=d)
        ok(v["checks"] == t["checks"] and v["tested"] > 0 and v["folders"] == t["folders"], "draft_get recuerda la prueba")
        # Cambiar algo después de probar obliga a probar otra vez.
        c2 = b.cuenta(m, start=True)
        ok(b.q("draft", session=SES, account=c2, draft=d)["field"] == "password", "sustituir con otro puerto exige la contraseña")
        c2 = dict(b.cuenta(m), brand="hostinger")
        ok(b.q("draft", session=SES, account=c2, draft=d)["draft"] == d and b.q("commit", session=SES, draft=d)["error"] == "invalid", "sustituir conserva el alta y anula la prueba")
        b.q("test", session=SES, draft=d)
        v = b.q("commit", session=SES, draft=d)
        ok(v["ok"] and v["address"] == m and v["caps"]["trash"] and v["folders"], "commit", v)
        ok(b.q("draft_get", session=SES, draft=d)["error"] == "draft", "commit borra el alta")
        v = b.q("account_get", session=SES, account=m)
        ok(v["ok"] and v["address"] == m and v["brand"] == "hostinger" and v["in"]["user"] == m and v["out"]["port"] == 465 and v["sent"] == "auto" and v["has_password"] and "password" not in json.dumps(v).replace("has_password", "").replace("has_out_password", "").replace('"auth": "password"', ""), "account_get", v)
        ok(b.q("account_get", session=SES, account="nadie@x.example")["error"] == "account" and b.q("account_get", account=m)["error"] == "invalid", "account_get de cuenta desconocida o sin sesión")
        v = b.q("accounts")["accounts"]
        ok(len(v) == 1 and v[0]["state"] == "ok" and v[0]["proto"] == "imap" and v[0]["brand"] == "hostinger" and v[0]["auth"] == "password" and v[0]["sent"] == "auto" and v[0]["caps"]["pop3"] is False, "accounts", v)
        # Credencial incorrecta y acceso desactivado.
        _, t = b.probar(b.cuenta("otro@empresa.example"), secreto("incorrecta-9876"))
        ok(t["in_auth"] == ("fail", "auth") and t["in_folders"][0] == "skip" and t["out_auth"] == ("fail", "auth"), "contraseña incorrecta", t)
        _, t = b.probar(b.cuenta("otro2@empresa.example", "outlook.office365.com", salida="smtp.office365.com") | {"out": dict(host="smtp.office365.com", port=587, tls="starttls", user="otro2@empresa.example")})
        ok(t["in_auth"] == ("fail", "disabled"), "acceso con contraseña desactivado por el proveedor", t)
        b.falla("limite", host="saturado.proveedor.example")
        _, t = b.probar(b.cuenta("otro3@empresa.example", "saturado.proveedor.example"))
        ok(t["in_auth"] == ("fail", "limit") and t["out_auth"] == ("fail", "limit"), "proveedor saturado", t)
        b.falla()
        # Métodos de acceso y contraseñas raras (comillas, barra, eñe, espacios).
        rara = secreto('cl"ave\\ rara ñ€ {5}')
        b.s("crear", email="rara@empresa.example", clave=rara, perfil="antiguo", mensajes=3)
        for host in ("antiguo.proveedor.example", "bueno.proveedor.example"):
            for metodo in ("auto", "plain", "login"):
                for proto in ("imap", "pop3"):
                    if metodo != "auto" and proto == "pop3" and host.startswith("bueno"): continue
                    c = b.cuenta("rara@empresa.example", host, proto=proto)
                    c["in"]["method"] = c["out"]["method"] = metodo
                    con = local(b, "metodos")
                    v = pide(con, "draft", session=SES, account=c, password=rara)
                    t = pide(con, "test", session=SES, draft=v["draft"])
                    ok(t["passed"], f"método {metodo} {proto} {host} con contraseña rara", t["checks"])
        # Edición: conserva la contraseña solo si no cambia el destino.
        def edita(cuenta, **k): return b.q("draft", session=SES, account=cuenta, edit=m, **k)
        base_ = dict(b.cuenta(m), brand="hostinger")
        v = edita(dict(base_, sent="append"))
        ok(v["ok"] and b.q("draft_get", session=SES, draft=v["draft"])["edit"] == m, "editar sin tocar el destino conserva la contraseña", v)
        ok(b.q("test", session=SES, draft=v["draft"])["passed"] and b.q("commit", session=SES, draft=v["draft"])["ok"] and b.q("account_get", session=SES, account=m)["sent"] == "append", "commit de una edición")
        for lado, cambio in (("in", dict(host="imap.ladron.proveedor.example")), ("in", dict(user="otro@empresa.example")), ("in", dict(port=143, tls="starttls")), ("in", dict(proto="pop3", port=995)), ("out", dict(host="smtp.ladron.proveedor.example")), ("out", dict(port=587, tls="starttls")), ("out", dict(user="otro"))):
            c = json.loads(json.dumps(base_))
            c[lado].update(cambio)
            v = edita(c)
            ok(not v["ok"] and v["error"] == "invalid" and v["field"] == "password", f"editar {lado} {cambio} exige la contraseña", v)
        ok(edita(dict(base_, address="otra@empresa.example"))["field"] == "address", "editar no cambia la dirección")
        ok(b.q("draft", session=SES, account=base_, edit="nadie@x.example")["error"] == "account", "editar una cuenta desconocida")
        # Contraseñas distintas de entrada y salida.
        c = b.cuenta("doble@empresa.example", salida="bueno.proveedor.example")
        d = b.q("draft", session=SES, account=c, password=CLAVE, out_password=secreto("solo-salida-55"))["draft"]
        t = {x["key"]: x for x in b.q("test", session=SES, draft=d)["checks"]}
        ok(t["in_auth"]["state"] == "ok" and t["out_auth"]["why"] == "auth", "contraseña de salida propia", t)
        ok(b.q("draft", session=SES, account=c, draft=d, out_password=CLAVE)["ok"] and b.q("test", session=SES, draft=d)["passed"] and b.q("commit", session=SES, draft=d)["ok"], "corregir solo la de salida")
        ok(b.q("account_get", session=SES, account="doble@empresa.example")["has_out_password"], "constancia de la segunda contraseña")
        # Dar de alta otra vez la misma dirección en otro servidor sin decir que se edita.
        d, _ = b.probar(b.cuenta(m, "otra.proveedor.example"))
        ok(b.q("commit", session=SES, draft=d["draft"])["error"] == "account", "no se secuestra una cuenta conectada")
        d, _ = b.probar(b.cuenta(m))
        ok(b.q("commit", session=SES, draft=d["draft"])["ok"], "volver a conectar en el mismo servidor sí")
        # Entrada buena y salida mala: se puede conectar (solo recibir).
        d, t = b.probar(b.cuenta("solo@empresa.example", salida="caducado.proveedor.example"))
        ok(not t["_"]["passed"] and b.q("commit", session=SES, draft=d["draft"])["ok"], "commit con la salida fallida", t)
        # Sin carpeta de enviados: aviso, no error.
        b.s("crear", email="sinenviados@empresa.example", mensajes=2)
        b.s("carpeta", email="sinenviados@empresa.example", folder="sent", accion="borrar")
        _, t = b.probar(b.cuenta("sinenviados@empresa.example"))
        ok(t["in_folders"] == ("warn", "sent") and t["_"]["passed"], "sin Enviados: aviso", t)
        # Límites.
        con = local(b)
        d = pide(con, "draft", session=SES, account=b.cuenta("limites@empresa.example"), password=CLAVE)["draft"]
        r = [pide(con, "test", session=SES, draft=d) for _ in range(11)]
        ok(all(x["ok"] for x in r[:10]) and r[10]["error"] == "limit" and 500 < r[10]["retry"] <= 601, "diez pruebas por alta", r[10])
        d2 = pide(con, "draft", session="segunda-sesion", account=b.cuenta("limites@empresa.example"), password=CLAVE)["draft"]
        ok(pide(con, "test", session="segunda-sesion", draft=d2)["error"] == "limit", "otra alta del mismo buzón no da más intentos")
        r = [pide(con, "test_send", session="segunda-sesion", draft=d2, to="yo@empresa.example", from_name="Yo") for _ in range(4)]
        ok([x.get("error") for x in r] == [None]*3+["limit"], "tres envíos de prueba por hora", r)
        e = b.m.enviados[-1]
        ok(e["to"] == ["yo@empresa.example"] and "prueba" in dict(e["headers"])["Subject"].lower() and len([x for x in b.m.enviados if x["user"] == "limites@empresa.example"]) == 3, "mensaje de prueba", e)
        con.altas[d]["t"] -= C.ALTA_VIVE
        ok(pide(con, "draft_get", session=SES, draft=d)["error"] == "draft" and d not in con.altas, "el alta caduca a la hora")
        con = local(b, "veinte")
        ids = [pide(con, "draft", session=f"sesion-numero-{i % 4}", account=b.cuenta(f"n{i}@empresa.example"), password=CLAVE)["draft"] for i in range(20)]
        ok(pide(con, "draft", session="sesion-numero-1", account=b.cuenta("n@empresa.example"), password=CLAVE)["ok"] and len(con.altas) == 20 and ids[1] not in con.altas and ids[0] in con.altas, "la propia sesión recicla su alta más antigua")
        ok(pide(con, "draft", session="sesion-nueva-x", account=b.cuenta("n@empresa.example"), password=CLAVE)["ok"] and len(con.altas) == 20 and ids[0] not in con.altas and ids[2] in con.altas, "veinte altas vivas como máximo: a quien llega nuevo le cede la más antigua quien más acumula")
        ok(pide(con, "draft_get", session="sesion-numero-0", draft=ids[0])["error"] == "draft", "el alta cedida deja de existir, con su contraseña")
        ok(pide(con, "draft_drop", session="sesion-numero-2", draft=ids[2]) == dict(ok=True) and ids[2] not in con.altas, "draft_drop")
        con = local(b, "repartidas")
        ids = [pide(con, "draft", session=f"sesion-suelta-{i:02d}", account=b.cuenta(f"n{i}@empresa.example"), password=CLAVE)["draft"] for i in range(20)]
        ok(pide(con, "draft", session="sesion-nueva-x", account=b.cuenta("n@empresa.example"), password=CLAVE)["error"] == "limit" and set(con.altas) == set(ids), "con veinte personas distintas a la vez, la siguiente espera y nadie pierde la suya")
        # detect
        for correo, marca, por in (("a@empresa-hostinger.example", "hostinger", "mx"), ("a@empresa-google.example", "workspace", "mx"), ("a@empresa-microsoft.example", "microsoft365", "mx"), ("a@empresa-propia.example", "", ""), ("a@no-hay.example", "", ""), ("yo@icloud.com", "icloud", "dominio"), ("yo@hotmail.com", "outlook", "dominio")):
            v = b.q("detect", email=correo)
            ok(v["ok"] and (v["brand"], v["by"]) == (marca, por) and len(v["mx"]) <= 5, "detect "+correo, v)
        ok(b.q("detect", email="x")["error"] == "invalid" and b.q("detect", email="a@nas.ts.net")["brand"] == "", "detect no válido o interno")
        ok(pide(local(b, "sincat", catalogo="/no/existe.json"), "detect", email="a@empresa-hostinger.example") == dict(ok=True, brand="", by="", mx=["mx1.hostinger.com", "mx2.hostinger.com"]), "detect sin catálogo")
        # remove
        b.lee(m)
        ok(any((b.dir/"buzones-estado"/"estado").iterdir()), "estado de sincronización en disco")
        ok(b.q("remove", account=m) == dict(ok=True) and b.q("remove", account=m)["error"] == "account" and b.q("sync", account=m, cursor="")["error"] == "account", "remove")
        ok(not (b.dir/"buzones-estado"/"estado"/C.huella(m.encode(), 24)).exists(), "remove borra el estado")
        ok(len(b.m.buzones[m].carpetas[b"INBOX"].uids) == 33, "remove no toca el buzón")
        # Reinicio: las cuentas siguen; las altas (con contraseñas sin confirmar) no se escriben en disco.
        d = b.q("draft", session=SES, account=b.cuenta("x@empresa.example"), password=CLAVE)["draft"]
        b.s("operario", accion="matar")
        b.s("operario", accion="arrancar")
        ok({a["address"] for a in b.q("accounts")["accounts"]} == {"doble@empresa.example", "solo@empresa.example"} and b.q("draft_get", session=SES, draft=d)["error"] == "draft", "tras un reinicio quedan las cuentas")
        for malo, err in ((b"{", "invalid"), (b"[]", "unsupported"), (b'{"op":"sync"}', "unsupported"), (b'{"v":2,"op":"__init__"}', "unsupported"), (b'{"v":2,"op":["sync"]}', "unsupported"), (b'{"v":2,"op":"sync","account":{"a":1}}', "account"), (b"\xff\xfe", "invalid"), (b"["*100000, "invalid"), (b'"'+b"x"*200000+b'"', "large")):
            with socket.socket(socket.AF_UNIX) as s:
                s.connect(S.corta(b.dir)+"/buzones.sock")
                s.sendall(malo)
                s.shutdown(socket.SHUT_WR)
                v = json.loads(b"".join(iter(lambda: s.recv(65536), b"")))
            ok(v["ok"] is False and v["error"] == err, f"petición no válida {malo[:30]}", v)

# ── 5. Lectura IMAP ──

HOSTS = {"qresync": "imap.hostinger.com", "condstore": "condstore.proveedor.example", "outlook": "outlook.proveedor.example", "antiguo": "antiguo.proveedor.example"}
PERFIL = {"qresync": "dovecot", "condstore": "condstore", "outlook": "outlook", "antiguo": "antiguo"}

def estado_real(b, m):
    """Lo que hay de verdad en el servidor: {pid: (rol o carpeta, no leído, destacado, respondido)}."""
    z = b.m.buzones[m]
    return {S.pid(c, u): (z.rol(c) or "folder", not k & 1, bool(k & 2), bool(k & 4)) for c in z.carpetas.values() for u, k in zip(c.uids, c.marcas)}

class Copia:
    """Lo que el CRM tendría guardado, aplicando cada respuesta como lo hace él."""
    def __init__(self): self.d, self.repes = {}, 0
    def aplica(self, rs):
        for r in rs:
            for m in r["messages"]:
                e = (m["folder"], m["unread"], m["starred"], m["answered"])
                if m.get("meta"):
                    if m["pid"] in self.d: self.d[m["pid"]] = e
                else:
                    self.repes += m["pid"] in self.d
                    self.d[m["pid"]] = e
            for p in r["gone"]: self.d.pop(p, None)
        return self

def lectura(base):
    with Banco(base, "lectura") as b:
        for tipo, host in HOSTS.items():
            m = f"{tipo}@empresa.example"
            b.s("scale", email=m, total=260, perfil=PERFIL[tipo])
            b.s("deliver", email=m, folder="spam", n=2)
            b.s("deliver", email=m, folder="INBOX.Clientes.Diseño 2026" if tipo == "qresync" else "drafts", n=2)
            b.conectar(m, host)
            # Primera lectura paginada; a la mitad se mata el operario y se sigue con el último cursor.
            copia = Copia()
            r1 = b.lee(m, limit=40, bodies=True, veces=3)
            copia.aplica(r1[3])
            ok(len(r1[0]) == 120 and r1[3][0]["total"] == 264 and r1[3][0]["exact"] and [r["done"] for r in r1[3]] == [40, 80, 120] and r1[3][2]["more"], f"{tipo}: paginación", [(r["total"], r["done"]) for r in r1[3]])
            b.s("operario", accion="matar")
            b.s("operario", accion="arrancar")
            r2 = b.lee(m, r1[2], limit=40, bodies=True)
            copia.aplica(r2[3])
            todo = r1[0]+[x for x in r2[0] if not x["meta"]]
            ok(copia.d == estado_real(b, m) and not copia.repes, f"{tipo}: primera lectura completa, exacta y sin repetidos tras matar el proceso", len(copia.d), copia.repes)
            ok(r2[3][-1]["done"] == r2[3][-1]["total"] == 264 and not any(r["gone"] or r["reset"] or r["renumbered"] for r in r1[3]+r2[3]), f"{tipo}: total y hecho", r2[3][-1])
            orden = [x["folder"] for x in todo]
            fechas = [x["date"] for x in todo if x["folder"] == "inbox"]
            ok(orden.index("sent") == orden.count("inbox") and "inbox" not in orden[orden.index("sent"):] and orden[orden.count("inbox"):][:orden.count("sent")] == ["sent"]*orden.count("sent"), f"{tipo}: entrada, enviados y resto")
            ok(fechas == sorted(fechas, reverse=True), f"{tipo}: de más reciente a más antiguo")
            ok(b.m.buzones[m].carpetas[b"INBOX" if tipo != "antiguo" else b"Inbox"].marcas.count(0)+b.m.buzones[m].busca("inbox").marcas.count(2)+b.m.buzones[m].busca("inbox").marcas.count(4) == sum(x["unread"] and x["folder"] == "inbox" for x in todo), f"{tipo}: leer no marca como leído")
            x = next(x for x in todo if x["atts"])
            ok(x["atts"][0]["name"].startswith("detalle-") and x["atts"][0]["mime"] == "text/csv" and x["atts"][0]["size"] > 20 and x["text"].startswith(("Buenos", "Hola")) and not x["cut"] and x["mid"].endswith("@carga.empresa.example"), f"{tipo}: contenido", x)
            real = S.datos.sintetico(m, int(x["mid"].split("-")[1].split(".")[0]), b.m.base)
            ok((x["subject"], x["text"].strip(), x["from"]["n"], x["to"][0]["a"], x["date"], x["refs"], x["irt"]) == (real["subject"], real["text"].strip(), real["from"]["n"], real["to"][0]["a"], real["date"], real["refs"], real["irt"]), f"{tipo}: fiel al original", x, real)
            cur = r2[2]
            antes = b.ordenes()
            r = b.lee(m, cur, bodies=True)
            ok(not r[0] and not r[1] and len(r[3]) == 1, f"{tipo}: sin cambios no hay nada", r[3])
            if tipo in ("qresync", "condstore"): ok(b.ordenes().get("UID SEARCH", 0) == antes.get("UID SEARCH", 0) and b.ordenes().get("EXAMINE") == antes["EXAMINE"], f"{tipo}: sin cambios no abre carpetas")
            cur = r[2]
            # Cambios de todo tipo, comparados al final con el buzón real.
            z = b.m.buzones[m]
            c = z.busca("inbox")
            b.s("flag", email=m, uid=list(c.uids[5:9]), seen=False)
            b.s("flag", email=m, ultimos=2, flagged=True, answered=True, seen=True)
            fuera = [S.pid(c, u) for u in c.uids[20:23]]
            b.s("delete", email=m, uid=list(c.uids[20:23]))
            mov = b.s("move", email=m, uid=[c.uids[30]], to="trash")
            nuevos = b.s("deliver", email=m, n=3, subject="Recién llegado")
            r = b.lee(m, cur, bodies=True)
            copia.aplica(r[3])
            ok(set(fuera) < set(r[1]) and len(r[1]) == 4 and not r[3][-1]["reset"], f"{tipo}: eliminaciones exactas", r[1], fuera)
            ok({x["pid"] for x in r[0] if not x["meta"]} == set(nuevos["pids"]+mov["pids"]), f"{tipo}: solo lo nuevo", [(x["pid"], x["meta"]) for x in r[0]])
            ok(copia.d == estado_real(b, m), f"{tipo}: incremental idéntico al servidor", set(copia.d.items()) ^ set(estado_real(b, m).items()))
            # La misma petición repetida (respuesta perdida) da lo mismo.
            otra = b.lee(m, cur, bodies=True)
            ok({x["pid"] for x in otra[0]} == {x["pid"] for x in r[0]} and set(otra[1]) == set(r[1]), f"{tipo}: repetir con el cursor anterior no pierde nada", otra[1])
            cur = otra[2]
            # Fallos que parecen eliminaciones y no lo son.
            for f in ("search_vacio", "search_parcial", "exists_cero"):
                b.falla(f)
                r = b.lee(m, cur, bodies=True, veces=5)
                ok(not r[1], f"{tipo}: {f} no elimina nada", len(r[1]))
                b.falla()
                cur = r[2]
            # Una eliminación real a la vez que el servidor dice (de todas las maneras) que ha desaparecido todo.
            b.s("delete", email=m, uid=int(c.uids[40]))
            for f in ("vanished_falso", "search_vacio", "fetch_vacio"): b.falla(f)
            r = b.lee(m, cur, bodies=True, veces=5)
            ok(not r[1], f"{tipo}: más desaparecidos que los que faltan: no se cree", len(r[1]))
            b.falla()
            r = b.lee(m, r[2], bodies=True)
            ok(len(r[1]) == 1, f"{tipo}: y después, solo el que falta", len(r[1]))
            copia.aplica(r[3])
            cur = r[2]
            r = b.lee(m, cur, bodies=True)
            copia.aplica(r[3])
            ok(not r[1] and copia.d == estado_real(b, m), f"{tipo}: tras los fallos todo sigue igual", len(r[1]))
            cur = r[2]
            # Carpeta vaciada de golpe: no se informa en esa pasada; solo si dura tres pasadas y una hora.
            b.s("carpeta", email=m, folder="archive", accion="vaciar")
            for _ in range(4):
                r = b.lee(m, cur, bodies=True)
                ok(not r[1], f"{tipo}: carpeta vacía de repente", r[1])
                cur = r[2]
            c_ = C.abrir_cursor(cur)
            for e in c_["f"]:
                if e["z"]: e["z"] -= 3700
            r = b.lee(m, C.cerrar_cursor(c_), bodies=True)
            copia.aplica(r[3])
            ok(r[1] and copia.d == estado_real(b, m), f"{tipo}: vacía de forma duradera sí", len(r[1]))
            cur = r[2]
            # Carpeta desaparecida, y otra nueva con mensajes.
            b.s("carpeta", email=m, folder="spam", accion="borrar")
            b.s("carpeta", email=m, folder="Reclamaciones ñ", accion="crear")
            b.s("deliver", email=m, folder="Reclamaciones ñ", n=2)
            r = b.lee(m, cur, bodies=True)
            ok(not r[1] and {(x["folder"], x["path"]) for x in r[0]} == {("folder", "Reclamaciones ñ")} and len(r[0]) == 2, f"{tipo}: carpeta desaparecida sin eliminaciones y carpeta nueva leída", r[1], [(x["folder"], x["path"]) for x in r[0]])
            cur = r[2]
            copia.aplica(r[3])
            # UIDVALIDITY nueva.
            viejo = f"{C.huella(b'INBOX')}.{c.v}."
            b.s("uidvalidity", email=m)
            r = b.lee(m, cur, bodies=True, limit=50)
            ok(r[3][0]["reset"] and r[3][0]["renumbered"] == [dict(path="INBOX", prefix=viejo)] and not r[1] and r[3][0]["more"], f"{tipo}: carpeta renumerada", r[3][0]["renumbered"], len(r[1]))
            for p in [p for p in copia.d if p.startswith(viejo)]: del copia.d[p]
            copia.d = {p: e for p, e in copia.d.items() if e[0] != "spam"}
            copia.aplica(r[3])
            ok(copia.d == estado_real(b, m), f"{tipo}: relectura completa tras renumerar", len(copia.d), len(estado_real(b, m)))
            cur = r[2]
            # Se pierde la memoria local: se rehace sin inventar eliminaciones y los cambios siguen llegando.
            for f in (b.dir/"buzones-estado"/"estado"/C.huella(m.encode(), 24)).iterdir(): f.write_bytes(b"BZ1\nbasura")
            b.s("flag", email=m, ultimos=1, seen=True, flagged=False)
            b.s("delete", email=m, uid=int(c.uids[3]))
            nuevo = b.s("deliver", email=m)["pids"]
            r = b.lee(m, cur, bodies=True)
            ok(not r[1] and nuevo[0] in {x["pid"] for x in r[0]} and not r[3][0]["reset"], f"{tipo}: estado local dañado", len(r[1]), len(r[0]))
            fin = {x["pid"]: x for x in r[0]}
            ok(any(p in fin and fin[p]["meta"] and not fin[p]["starred"] for p in [S.pid(c, c.uids[-2])]), f"{tipo}: marca cambiada con el estado dañado")
        ok(not b.m.violaciones, "lectura sin BODY[] ni EXPUNGE general", b.m.violaciones)
        # Marcado masivo y eliminación masiva real, repartidos en respuestas acotadas.
        for tipo, total in (("qresync", 5000), ("antiguo", 5000)):
            m = f"masivo-{tipo}@empresa.example"
            b.s("scale", email=m, total=total, perfil=PERFIL[tipo])
            b.conectar(m, HOSTS[tipo])
            ms, _, cur, rs = b.lee(m)
            copia = Copia().aplica(rs)
            ok(copia.d == estado_real(b, m) and not copia.repes, f"{tipo}: {total} mensajes")
            c = b.m.buzones[m].busca("inbox")
            b.s("flag", email=m, uid=[u for u in c.uids[-700:]], flagged=True)
            b.s("delete", email=m, uid=[u for u in c.uids[-1500:-200]])
            for _ in range(8 if tipo == "antiguo" else 1):
                ms, idos, cur, rs = b.lee(m, cur)
                copia.aplica(rs)
                ok(all(len(r["messages"]) <= 100 and len(r["gone"]) <= 1000 for r in rs), f"{tipo}: respuestas acotadas")
                if copia.d == estado_real(b, m): break
            ok(copia.d == estado_real(b, m), f"{tipo}: 700 marcas y 1.300 eliminaciones reales", len(copia.d), len(estado_real(b, m)))
            # Un cambio en lo más antiguo acaba llegando (por turnos si no hay CONDSTORE).
            b.s("flag", email=m, uid=int(c.uids[2]), flagged=not c.marcas[2] & 2)
            b.s("delete", email=m, uid=int(c.uids[10]))
            for _ in range(8):
                ms, idos, cur, rs = b.lee(m, cur)
                copia.aplica(rs)
                if copia.d == estado_real(b, m): break
            ok(copia.d == estado_real(b, m), f"{tipo}: cambios en mensajes antiguos")

def lectura2(base):
    with Banco(base, "lectura2") as b:
        m = "varios@empresa.example"
        b.s("scale", email=m, total=3000)
        b.conectar(m)
        # Ventana, metadatos y carpetas elegidas.
        dias = 5
        ms, _, cur, rs = b.lee(m, window=dias)
        corte = time.mktime(time.gmtime(time.time()-dias*86400)[:3]+(0,)*6)
        esperados = sum(b.m.buzones[m].fecha(s) >= corte for c in b.m.buzones[m].carpetas.values() for s in c.src)
        ok(len(ms) == rs[-1]["total"] == rs[-1]["done"] == esperados and rs[0]["exact"] and min(x["date"] for x in ms) >= corte, "ventana de cinco días", len(ms), esperados)
        ok(all(x["cut"] and not x["text"] and x["mid"] and x["from"]["a"] and x["to"] and x["date"] and x["subject"] for x in ms) and any(x["refs"] and x["irt"] for x in ms), "sin cuerpos llegan todas las cabeceras", ms[0])
        b.s("flag", email=m, uid=1, flagged=True)
        nuevo = b.s("deliver", email=m)["pids"]
        ms, idos, cur, _ = b.lee(m, cur, window=dias)
        ok([x["pid"] for x in ms] == nuevo and not idos, "lo anterior a la ventana ni se entrega ni se menciona", [x["pid"] for x in ms])
        ms, _, cur2, rs = b.lee(m, folders=["INBOX.Sent"], window=3)
        ok(ms and {x["path"] for x in ms} == {"INBOX.Sent"}, "solo las carpetas elegidas")
        ms, _, cur2, rs = b.lee(m, cur2, folders=["INBOX.Sent", "INBOX.Archive"], window=3)
        ok(ms and {x["path"] for x in ms} == {"INBOX.Archive"}, "una carpeta añadida después se lee desde cero", {x["path"] for x in ms})
        # Fin anticipado: desde ahí solo cambios.
        r = b.lee(m, limit=20, veces=2)
        f = b.q("sync", account=m, cursor=r[2], limit=20, window=0, bodies=False, finish=True)
        ok(not f["messages"] and not f["more"] and f["done"] == f["total"] == 40, "finish", {k: f[k] for k in ("more", "done", "total")})
        nuevo = b.s("deliver", email=m, folder="sent")["pids"]
        b.s("flag", email=m, ultimos=1, answered=True)
        ms, idos, _, _ = b.lee(m, f["cursor"])
        ok({(x["pid"], x["meta"]) for x in ms} >= {(nuevo[0], False)} and len(ms) == 2 and not idos, "tras finish llegan los cambios de lo leído y lo nuevo", [(x["pid"], x["meta"]) for x in ms])
        f = b.q("sync", account=m, cursor="", limit=20, window=0, bodies=False, finish=True)
        ok(not f["messages"] and not f["more"], "finish desde el principio")
        # Correo nuevo durante una primera lectura larga.
        r = b.lee(m, limit=100, veces=2)
        nuevo = b.s("deliver", email=m)["pids"][0]
        r2 = b.lee(m, r[2], limit=100, veces=1)
        ok(nuevo in {x["pid"] for x in r2[0]}, "lo recién llegado no espera al final de la primera lectura")
        # Cortes: se entrega lo leído y se sigue en ese punto, sin huecos.
        copia, cur = Copia(), ""
        for vuelta in range(200):
            if vuelta < 12: b.falla("corte_fetch", tras=(vuelta*7) % 30, veces=1)
            v = b.q("sync", account=m, cursor=cur, limit=60, window=0, bodies=True)
            b.falla()
            if not v["ok"]:
                ok(v["error"] == "network" and v["why"] == "cut", "corte antes de leer nada", v)
                continue
            copia.aplica([v])
            cur = v["cursor"]
            if not v["more"]: break
        ok(copia.d == estado_real(b, m) and not copia.repes, "cortes en mitad de FETCH: ni huecos ni repetidos", len(copia.d), copia.repes)
        # Un SEARCH vacío al empezar no se confunde con un buzón sin mensajes; uno sin nada en la ventana, sí.
        for ventana in (0, 3):
            b.falla("search_vacio")
            v = b.q("sync", account=m, cursor="", window=ventana)
            ok(not v["ok"] and v["error"] == "network", f"SEARCH vacío en la primera lectura (ventana {ventana})", v.get("total"))
            b.falla()
        b.s("crear", email="viejo@empresa.example")
        b.s("deliver", email="viejo@empresa.example", date=int(time.time())-90*86400)
        b.conectar("viejo@empresa.example")
        ok(b.lee("viejo@empresa.example", window=7)[3][-1] | dict(cursor="") == dict(ok=True, messages=[], gone=[], cursor="", more=False, reset=False, total=0, done=0, exact=True, renumbered=[]), "nada en la ventana")
        ok(len(b.lee("viejo@empresa.example", window=120)[0]) == 1, "y con una ventana mayor, uno")
        # Un mensaje dañado en el almacén del proveedor no detiene a los demás.
        c = b.m.buzones[m].busca("inbox")
        malo = S.pid(c, c.uids[-3])
        for solo_cab in (False, True):
            b.falla("fetch_no", uid=int(c.uids[-3]), cabeceras=solo_cab)
            r = b.lee(m, limit=60, bodies=True, veces=2)
            v = {x["pid"]: x for x in r[0]}
            ok(len(r[0]) == 120 and r[3][-1]["ok"] and r[3][-1]["done"] == 120+solo_cab and (malo not in v if solo_cab else v[malo]["cut"] and v[malo]["mid"] and not v[malo]["text"]), "mensaje que el servidor no entrega", len(r[0]), v.get(malo))
            b.falla()
        # Límites del proveedor.
        b.falla("limite", email=m)
        v = b.q("sync", account=m, cursor=cur)
        ok(v["error"] == "limit" and v["retry"] >= 1, "límite al entrar", v)
        b.falla()
        b.falla("saludo_limite", host="imap.hostinger.com")
        ok(b.q("sync", account=m, cursor=cur)["error"] == "limit", "límite en el saludo")
        b.falla()
        # Fallos de conexión: `network` con su causa.
        for f, por in (("caido", "refused"), ("timeout", "timeout"), ("dns", "dns")):
            b.falla()
            b.falla(f, host="imap.hostinger.com")
            v = b.q("sync", account=m, cursor=cur)
            ok((v["error"], v["why"]) == ("network", por), f"sync con {f}", v)
        b.falla()
        # Credencial cambiada: `auth`, sin insistir; probar la cuenta la recupera.
        b.s("password", email=m, clave=secreto("nueva-clave-del-buzon"))
        n = b.ordenes()["AUTHENTICATE"]
        r = [b.q("sync", account=m, cursor=cur)["error"] for _ in range(4)]
        ok(r == ["auth"]*4 and b.ordenes()["AUTHENTICATE"] == n+1 and b.q("accounts")["accounts"][0]["state"] == "reauth", "credencial rechazada: un solo intento", r, b.ordenes()["AUTHENTICATE"]-n)
        d, t = b.probar(b.cuenta(m), "nueva-clave-del-buzon", edit=m)
        ok(b.q("commit", session=SES, draft=d["draft"])["ok"] and b.q("sync", account=m, cursor=cur)["ok"] and b.q("accounts")["accounts"][0]["state"] == "ok", "nueva contraseña", t)
        b.s("password", email=m, clave="otra-vez-otra")
        b.q("sync", account=m, cursor=cur)
        b.s("password", email=m, clave="nueva-clave-del-buzon")
        ok(b.q("test", session=SES, account=m)["passed"] and b.q("sync", account=m, cursor=cur)["ok"], "test sobre la cuenta la recupera")
        # Carpeta sin permiso: las demás siguen.
        b.falla("carpeta_no", email=m, folder="sent")
        b.s("deliver", email=m, folder="inbox")
        b.s("deliver", email=m, folder="sent")
        ms, idos, cur, rs = b.lee(m, cur)
        ok(rs[-1]["ok"] and [x["folder"] for x in ms] == ["inbox"] and not idos, "una carpeta sin permiso no detiene el resto", rs[-1].get("error"))
        b.falla()
        ms, idos, cur, rs = b.lee(m, cur)
        ok([x["folder"] for x in ms] == ["sent"], "y se recupera después")
        b.falla("carpeta_no", email=m, folder="inbox")
        b.s("deliver", email=m)
        ok(b.q("sync", account=m, cursor=cur)["error"] == "network", "sin acceso a la entrada: error, no vacío")
        b.falla()
        ms, idos, cur, rs = b.lee(m, cur)
        # Cursores ajenos o rotos: empezar de nuevo, sin eliminar.
        for malo in ("basura", "AAAA", C.cerrar_cursor(dict(C.abrir_cursor(cur), a="0"*8)), C.cerrar_cursor(dict(C.abrir_cursor(cur), k="pop3"))):
            v = b.q("sync", account=m, cursor=malo, limit=5)
            ok(v["ok"] and v["reset"] and v["more"] and not v["gone"] and v["messages"], "cursor no válido "+malo[:8], v.get("error"))
        ok(b.q("sync", account=m, cursor=5)["error"] == "invalid", "cursor de otro tipo")
        # La misma dirección pasa a otro servidor: identificadores anteriores sin validez, nada eliminado.
        d, _ = b.probar(b.cuenta(m, "nuevo.proveedor.example"), "nueva-clave-del-buzon", edit=m)
        ok(b.q("commit", session=SES, draft=d["draft"])["ok"], "cambio de servidor")
        v = b.q("sync", account=m, cursor=cur, limit=5)
        ok(v["reset"] and not v["gone"] and any(x["path"] == "INBOX" and x["prefix"].startswith(C.huella(b"INBOX")+".") for x in v["renumbered"]) and v["more"], "cambio de servidor: carpetas renumeradas", v["renumbered"])
        # Servidor que exige identificarse (ID) antes de abrir carpetas.
        b.conectar("ident@empresa.example", "exigente.proveedor.example")
        ok(len(b.lee("ident@empresa.example")[0]) == 40, "servidor que exige ID")
        # Ocupado: una operación de lectura o cambio por cuenta.
        b.falla("latencia", ms=150, host="nuevo.proveedor.example")
        res = {}
        h = threading.Thread(target=lambda: res.update(a=b.q("sync", account=m, cursor="", limit=5)))
        h.start()
        time.sleep(0.4)
        ok(b.q("sync", account=m, cursor="")["error"] == "busy" and b.q("modify", account=m, items=[dict(pid="0123456789.1.1", path="INBOX")], unread=False)["error"] == "busy", "ocupado")
        h.join()
        ok(res["a"]["ok"], "la primera termina")
        b.falla()
        v = b.q("folders", account=m)
        ok(v["ok"] and {f["role"] for f in v["folders"]} >= {"inbox", "sent", "drafts", "archive", "spam", "trash", ""} and v["folders"][0]["count"] > 2000, "folders", v)
        # Muchas carpetas y poco presupuesto: el recuento se reparte entre llamadas.
        m = "carpetas@empresa.example"
        b.s("crear", email=m, mensajes=30)
        for i in range(60):
            b.s("carpeta", email=m, folder=f"INBOX.P{i:02d}", accion="crear")
            b.s("deliver", email=m, folder=f"INBOX.P{i:02d}")
        b.conectar(m)
        b.falla("latencia", ms=20, email=m)
        ms, idos, cur, rs = b.lee(m, budget=2)
        ok(len(ms) == 90 and not rs[0]["exact"] and rs[-1]["exact"] and rs[-1]["total"] == rs[-1]["done"] == 90 and len(rs) > 2, "recuento repartido", len(ms), len(rs), rs[-1]["total"])
        b.falla()

# ── 6. Contenidos ──

def contenido(base):
    with Banco(base, "contenido") as b:
        m = "partes@empresa.example"
        b.s("crear", email=m)
        b.conectar(m)
        pdf = random.Random(1).randbytes(300_001)
        enorme = random.Random(2).randbytes(2_500_000)
        casos = {
            "normal": dict(text="Hola, ñandú: €uros\n.punto\n", html="<p>Hola <b>ñ</b></p>", subject="Presupuesto ñ € "+"largo "*20, from_name="José Ñúñez, S.L.", atts=[dict(name="informe año.pdf", mime="application/pdf", data=base64.b64encode(pdf).decode())], refs=["a@b", "c@d"], irt="c@d", cc="otro@x.example"),
            "grande": dict(text="Texto del grande", html="<i>g</i>", atts=[dict(name="video.bin", data=base64.b64encode(enorme).decode()), dict(name="b.txt", mime="text/plain", data=base64.b64encode(b"hola").decode())]),
        }
        crudos = {
            "sinmime": b"From: a@b.example\nTo: x@y.example\nSubject: =?iso-8859-1?Q?Se=F1or?= =?utf-8?B?w7E=?=\n\nTexto simple con LF\n\xf1\n",
            "latin": b"From: \"=?utf-8?Q?P=C3=A9rez=2C_Ana?=\" <ANA@B.example>\r\nContent-Type: text/plain; charset=iso-8859-1\r\nContent-Transfer-Encoding: 8bit\r\nSubject: directo \xc3\xb1\r\n\r\nma\xf1ana \x80\r\n",
            "anidado": b"From: a@b.example\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=X\r\n\r\npreludio\r\n--X\r\nContent-Type: multipart/related; boundary=\"Y Z\"\r\n\r\n--Y Z\r\nContent-Type: multipart/alternative; boundary=W\r\n\r\n--W\r\nContent-Type: text/plain\r\n\r\nplano\r\n--W\r\nContent-Type: text/html\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\n<b>r=C3=ADo=\r\n s</b>\r\n--W--\r\n--Y Z\r\nContent-Type: image/png\r\nContent-ID: <foto1@x>\r\nContent-Transfer-Encoding: base64\r\n\r\niVBORw0KGgo=\r\n--Y Z--\r\n--X\r\nContent-Type: message/rfc822\r\nContent-Disposition: attachment\r\n\r\nSubject: dentro\r\n\r\nno abrir\r\n--X\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename*0*=UTF-8''a%C3%B1o%20; filename*1*=nuevo.bin\r\nContent-Transfer-Encoding: quoted-printable\r\n\r\nuno=3Ddos=\r\ntres\r\n--X--\r\nepilogo",
            "roto": b"From: roto\r\nContent-Type: multipart/mixed; boundary=\"Q\"\r\n\r\n--Q\r\nContent-Type: text/plain; charset=inventado-9\r\nContent-Transfer-Encoding: base64\r\n\r\naG9s!!YQ\r\n--Q\r\nContent-Type: application/x; name=\"../../etc/passwd\"\r\nContent-Transfer-Encoding: base64\r\n\r\nQUJDRA",
            "vacio": b"",
            "basura": bytes(random.Random(3).randbytes(5000)),
            "bomba": b"Content-Type: multipart/mixed; boundary=B\r\n\r\n"+b"--B\r\n\r\nx\r\n"*3000+b"--B--",
            "nido": b"".join(b"Content-Type: multipart/mixed; boundary=B%d\r\n\r\n--B%d\r\n" % (i, i) for i in range(300))+b"\r\nfondo",
            "boletin": b"From: a@b.example\r\nList-Unsubscribe: <https://b.example/baja>\r\nSubject: rebajas\r\n\r\nx",
            "masivo": b"From: a@b.example\r\nPrecedence: Bulk\r\nList-Post: NO (solo la empresa)\r\nSubject: masivo\r\n\r\nx",
            "ausente": b"From: a@b.example\r\nAuto-Submitted: auto-replied; owner=a\r\nSubject: ausente\r\n\r\nx",
            "grupo": b"From: a@b.example\r\nPrecedence: list\r\nList-Unsubscribe: <mailto:baja@b.example>\r\nList-Post: <mailto:grupo@b.example>\r\nAuto-Submitted: no\r\nSubject: grupo\r\n\r\nx",
            "cabezon": b"From: a@b.example\r\nSubject: enorme\r\nReferences: "+b"<x@y> "*300000+b"\r\n\r\ncuerpo",
        }
        ids = {k: b.s("deliver", email=m, **v)["pids"][0] for k, v in casos.items()}
        ids |= {k: b.s("deliver", email=m, raw=base64.b64encode(v).decode() if v else "Cg==")["pids"][0] for k, v in crudos.items()}
        ms, _, cur, rs = b.lee(m, bodies=True)
        por = {x["pid"]: x for x in ms}
        ok(rs[-1]["ok"] and set(ids.values()) == set(por), "ningún contenido detiene la lectura", rs[-1].get("error"), len(por))
        v = {k: por[p] for k, p in ids.items()}
        ok({k for k, x in v.items() if x["bulk"]} == {"boletin", "masivo", "ausente"}, "se sabe qué es correo masivo o automático, y un grupo no lo es", {k: x["bulk"] for k, x in v.items()})
        ok({x["pid"]: x["bulk"] for x in b.lee(m)[0]} == {k: x["bulk"] for k, x in por.items()}, "también sin descargar el cuerpo")
        n = v["normal"]
        ok(n["text"] == casos["normal"]["text"].replace("\n.punto", "\n.punto") and n["html"].strip() == casos["normal"]["html"] and n["from"] == dict(n="José Ñúñez, S.L.", a="remitente@cliente.example") and n["subject"] == casos["normal"]["subject"].strip() and n["refs"] == ["a@b", "c@d"] and n["irt"] == "c@d" and n["cc"][0]["a"] == "otro@x.example", "mensaje normal", n)
        ok([(a["name"], a["mime"], a["size"], a["inline"]) for a in n["atts"]] == [("informe año.pdf", "application/pdf", len(pdf), False)] and not n["cut"], "adjunto con acentos", n["atts"])
        g = v["grande"]
        ok(g["cut"] and g["text"].strip() == "Texto del grande" and g["atts"][0]["name"] == "video.bin" and abs(g["atts"][0]["size"]-len(enorme)) < 60000 and g["size"] > 3_000_000, "de un mensaje grande llega el texto y un adelanto de los adjuntos", {k: g[k] for k in ("cut", "atts", "size")})
        ok(v["sinmime"]["subject"] == "Señorñ" and v["sinmime"]["text"] == "Texto simple con LF\nñ\n", "sin MIME", v["sinmime"])
        ok(v["latin"]["text"] == "mañana €\n" and v["latin"]["from"] == dict(n="Pérez, Ana", a="ana@b.example") and v["latin"]["subject"] == "directo ñ", "latin-1", v["latin"])
        a = v["anidado"]
        ok(a["text"] == "plano" and a["html"] == "<b>río s</b>" and [(x["pid"], x["name"], x["inline"], x["cid"]) for x in a["atts"]] == [("1.2", "adjunto-1.2.png", True, "foto1@x"), ("2", "adjunto-2.eml", False, ""), ("3", "año nuevo.bin", False, "")], "partes anidadas", a)
        ok(v["roto"]["text"] == "hola" and v["roto"]["atts"][0]["name"] == ".._.._etc_passwd", "mensaje roto", v["roto"])
        ok(v["cabezon"]["subject"] == "enorme" and len(v["cabezon"]["refs"]) == 50, "cabecera de 1,8 MB", v["cabezon"]["subject"])
        ok(all(len(x["atts"]) <= 200 for x in ms), "adjuntos acotados")
        ms2, _, _, rs = b.lee(m)
        ok({x["pid"] for x in ms2} == set(por) and rs[-1]["ok"], "también sin cuerpos", rs[-1].get("error"))
        # body, attachment, raw
        x = b.q("body", account=m, pid=ids["grande"], path="INBOX")["message"]
        ok(not x["cut"] and [(y["name"], y["size"]) for y in x["atts"]] == [("video.bin", len(enorme)), ("b.txt", 4)] and x["unread"] and x["folder"] == "inbox" and x["path"] == "INBOX", "body completo", x["atts"])
        for k, att, quiere in (("normal", "2", pdf), ("grande", "2", enorme), ("grande", "3", b"hola"), ("anidado", "1.2", b"\x89PNG\r\n\x1a\n"), ("anidado", "2", b"Subject: dentro\r\n\r\nno abrir"), ("anidado", "3", b"uno=dostres"), ("roto", "2", b"ABCD")):
            r = b.q("attachment", account=m, pid=ids[k], path="INBOX", att=att, max=26_000_000)
            ok(r["ok"] and base64.b64decode(r["data"], validate=True) == quiere and r["size"] == len(quiere), f"adjunto {k} {att}", {y: r[y] for y in r if y != "data"})
        r = b.q("raw", account=m, pid=ids["grande"], path="INBOX", max=26_000_000)
        ok(base64.b64decode(r["data"], validate=True) == b.m.buzones[m].propios[1][0] and r["size"] == len(b.m.buzones[m].propios[1][0]), "raw idéntico byte a byte")
        for op, k, error in (("raw", dict(max=1000), "large"), ("attachment", dict(att="2", max=1000), "large"), ("attachment", dict(att="9"), "gone"), ("attachment", dict(att="../x"), "invalid"), ("attachment", dict(att=None), "invalid")):
            r = b.q(op, account=m, pid=ids["grande"], path="INBOX", **k)
            ok(r["error"] == error, f"{op} {k}", r)
        c = b.m.buzones[m].carpetas[b"INBOX"]
        for pid, error in ((f"{C.huella(b'INBOX')}.{c.v}.999999", "gone"), (f"{C.huella(b'INBOX')}.{c.v+1}.1", "gone"), (f"0123456789.{c.v}.1", "gone"), ("u."+"0"*24, "invalid"), ("x", "invalid"), (f"{C.huella(b'INBOX')}.{c.v}.1:*", "invalid"), (None, "invalid"), ("a"*10+".0.1", "invalid")):
            r = b.q("body", account=m, pid=pid, path="INBOX")
            ok(r["error"] == error, f"body con pid {pid}", r)
        ok(b.q("raw", account=m, pid=ids["normal"], path="INBOX")["ok"] and not c.marcas.count(1) and not b.m.violaciones, "abrir, descargar y leer no marca como leído")
        # El analizador propio, comparado con la biblioteca estándar sobre mensajes al azar.
        azar = random.Random(7)
        for i in range(60):
            r = dict(text="".join(azar.choice("añ€ .\n=xyz") for _ in range(azar.randrange(1, 400)))+"\n", subject="s", atts=[dict(name=f"f{j}.bin", data=base64.b64encode(azar.randbytes(azar.randrange(1, 5000))).decode()) for j in range(azar.randrange(0, 4))])
            if azar.random() < .5: r["html"] = "<p>"+r["text"]+"</p>"
            crudo = S.componer(r, m)
            t, h, atts, cut = C.cuerpo_de(crudo, (1 << 20, 1 << 20), len(crudo))
            e = email.message_from_bytes(crudo, policy=policy.default)
            suyos = [p.get_payload(decode=True) for p in e.iter_attachments()]
            nuestros = [base64.b64decode(b"".join(C.en_base64(crudo, p))) for p in C.partes(crudo, 0, len(crudo)) if p.adjunto]
            ok(t.strip("\n") == e.get_body(("plain",)).get_content().replace("\r\n", "\n").strip("\n") and nuestros == suyos and [a["size"] for a in atts] == [len(x) for x in suyos] and not cut, f"analizador contra la biblioteca estándar {i}", t[:80])

# ── 7. Cambios ──

def cambios(base):
    with Banco(base, "cambios") as b:
        for tipo, host in HOSTS.items():
            m = f"{tipo}@empresa.example"
            b.s("crear", email=m, perfil=PERFIL[tipo], mensajes=60)
            v = b.conectar(m, host)
            ms, _, cur, _ = b.lee(m)
            z = b.m.buzones[m]
            c = z.busca("inbox")
            items = [dict(pid=S.pid(c, u), path="INBOX") for u in c.uids[:3]]
            r = b.q("modify", account=m, items=items, unread=True, starred=True)
            ok(r["ok"] and r["done"] == 3 and r["moved"] == [] and [k & 3 for k in c.marcas[:3]] == [2]*3, f"{tipo}: no leído y destacado", r, list(c.marcas[:3]))
            r = b.q("modify", account=m, items=items, unread=False, starred=False)
            ok([k & 3 for k in c.marcas[:3]] == [1]*3, f"{tipo}: leído y sin destacar")
            if tipo == "antiguo":
                r = b.q("modify", account=m, items=items, move="trash")
                ok(r["error"] == "unsupported" and not v["caps"]["moves"] and not v["caps"]["trash"] and v["caps"]["flags"] and v["caps"]["note"] and len(z.busca("trash").uids) == 0, "sin MOVE ni UIDPLUS no se mueve nada", r)
                continue
            ok(v["caps"]["moves"] and v["caps"]["archive"] and v["caps"]["spam"], f"{tipo}: caps", v["caps"])
            for destino in ("trash", "inbox", "archive", "inbox", "spam", "inbox"):
                r = b.q("modify", account=m, items=items, move=destino)
                d = z.busca(destino)
                ok(r["ok"] and len(r["moved"]) == 3 and [x["pid"] for x in r["moved"]] == [x["pid"] for x in items] and {x["new_pid"] for x in r["moved"]} == {S.pid(d, u) for u in d.uids[-3:]} and all(x["path"] == C.de_utf7(d.ruta if d.ruta != b"Inbox" else b"INBOX") for x in r["moved"]), f"{tipo}: mover a {destino}", r)
                items = [dict(pid=x["new_pid"], path=x["path"]) for x in r["moved"]]
            ruta = {"qresync": "INBOX.Clientes.Diseño 2026", "condstore": "Archive", "outlook": "Proyectos"}[tipo]
            r = b.q("modify", account=m, items=items[:1], move_path=ruta, unread=True)
            ok(r["ok"] and r["moved"][0]["path"] == ruta and not z.busca(ruta).marcas[-1] & 1, f"{tipo}: mover a una carpeta propia y marcar a la vez", r)
            r = b.q("modify", account=m, items=[dict(pid=r["moved"][0]["new_pid"], path=ruta)], move_path=ruta)
            ok(r["moved"][0]["pid"] == r["moved"][0]["new_pid"], f"{tipo}: mover a la misma carpeta")
            copia = Copia()
            copia.aplica([dict(messages=ms, gone=[])])
            ms, idos, cur, rs = b.lee(m, cur)
            copia.aplica(rs)
            ok(copia.d == estado_real(b, m), f"{tipo}: la lectura siguiente cuadra")
        # COPY + UID EXPUNGE cuando no hay MOVE: solo desaparecen los pedidos, aunque otro esté marcado para borrar.
        S.PERFILES["dovecot"]["caps"] = S.PERFILES["dovecot"]["caps"].replace(" MOVE", "")
        try:
            m = "sinmove@empresa.example"
            b.s("crear", email=m, mensajes=30)
            b.conectar(m)
            c = b.m.buzones[m].carpetas[b"INBOX"]
            c.marcar(5, S.BORRADO)
            otro = c.uids[5]
            n = len(c.uids)
            r = b.q("modify", account=m, items=[dict(pid=S.pid(c, u), path="INBOX") for u in c.uids[1:3]], move="trash")
            ok(r["ok"] and len(r["moved"]) == 2 and len(c.uids) == n-2 and c.sitio(otro) is not None and b.ordenes().get("UID EXPUNGE") == 1, "COPY y expurgo solo de esos UID", r)
        finally: S.PERFILES["dovecot"]["caps"] += " MOVE"
        m = "qresync@empresa.example"
        c = b.m.buzones[m].carpetas[b"INBOX"]
        bueno, malo = S.pid(c, c.uids[0]), f"{C.huella(b'INBOX')}.{c.v}.99999"
        r = b.q("modify", account=m, items=[dict(pid=bueno, path="INBOX"), dict(pid=malo, path="INBOX")], starred=True)
        ok(r["ok"] and r["gone"] == [malo] and r["done"] == 2, "un mensaje que ya no está no impide el resto", r)
        ok(b.q("modify", account=m, items=[dict(pid=malo, path="INBOX")], starred=True)["error"] == "gone", "ninguno está: gone")
        ok(b.q("modify", account=m, items=[dict(pid=f"{C.huella(b'INBOX')}.{c.v-1}.1", path="INBOX")], unread=True)["error"] == "gone", "identificador de otra UIDVALIDITY")
        for k in (dict(items=[]), dict(items=[dict(pid="x")], unread=True), dict(items=[dict(pid=bueno)]), dict(items=[dict(pid=bueno)], move="delete"), dict(items=[dict(pid=bueno)]*101, unread=True), dict(items="x", unread=True), dict(items=[dict(pid=bueno)], move="trash", move_path="X")):
            ok(b.q("modify", account=m, **k)["error"] == "invalid", f"modify no válido {str(k)[:50]}")
        ok(b.q("modify", account=m, items=[dict(pid=bueno)], move_path="No existe") == dict(ok=False, error="unsupported", why="folder"), "carpeta de destino inexistente")
        b.s("carpeta", email=m, folder="archive", accion="borrar")
        b.q("folders", account=m)
        ok(b.q("modify", account=m, items=[dict(pid=bueno)], move="archive")["error"] == "unsupported" and not b.q("accounts")["accounts"][0]["caps"]["archive"], "sin carpeta de archivo no se inventa una")
        ok(not b.m.violaciones and "EXPUNGE" not in b.m.ordenes, "nunca EXPUNGE general", b.m.violaciones)

# ── 8. Envío ──

def envio(base):
    with Banco(base, "envio") as b:
        m = "envia@empresa.example"
        b.s("crear", email=m, mensajes=5, alias=["ventas@empresa.example"])
        b.s("crear", email="recibe@empresa.example")
        b.conectar(m)
        z = b.m.buzones[m]
        def carta(key, **k): return dict(dict(account=m, key=key, from_name="Ana Núñez, S.L.", to=[dict(n="Cliente ñ", a="recibe@empresa.example")], cc=[], bcc=[], subject="Propuesta ñ", text="Hola\n.\n..dos puntos\nfin", html="", mid=f"{key}@crm.example", atts=[], reply=None, forward=None), **k)
        def manda(key, **k): return b.q("send", **carta(key, **k))
        pdf = random.Random(5).randbytes(200_000)
        r = manda("k1", html='<p>Hola <img src="cid:logo@x"></p>', cc=[dict(n="", a="copia@x.example")], bcc=[dict(n="Oculto", a="oculto@secreto.example")],
                  atts=[dict(name="logo.png", mime="image/png", data=base64.b64encode(b"PNG").decode(), cid="logo@x", inline=True), dict(name="año.pdf", mime="application/pdf", data=base64.b64encode(pdf).decode(), cid="", inline=False)],
                  reply=dict(pid="", thread="", mid="padre@x.example", refs=["abuelo@x.example"], path=""))
        e = b.m.enviados[-1]
        h = dict(e["headers"])
        ok(r["ok"] and r["confirmed"] and r["thread"] == "" and e["from"] == m and e["to"] == ["recibe@empresa.example", "copia@x.example", "oculto@secreto.example"], "envío: sobre", r, e["to"])
        crudo = z.propios[-1][0]
        ok(b"oculto" not in crudo.lower() and not any(k.lower() == "bcc" for k, _ in e["headers"]), "Bcc solo en el sobre")
        ok(h["Message-ID"] == "<k1@crm.example>" and h["In-Reply-To"] == "<padre@x.example>" and h["References"].split() == ["<abuelo@x.example>", "<padre@x.example>"] and h["Subject"] == "Propuesta ñ" and h["From"] == '"Ana Núñez, S.L." <envia@empresa.example>' and h["Date"] and h["MIME-Version"] == "1.0", "envío: cabeceras", h)
        ok(e["text"].replace("\r\n", "\n").rstrip("\n") == "Hola\n.\n..dos puntos\nfin" and [(a["name"], a["sha"]) for a in e["atts"]] == [("año.pdf", hashlib.sha256(pdf).hexdigest())], "envío: texto con puntos y adjunto intactos", e["text"], e["atts"])
        ok(max(len(l) for l in crudo.split(b"\r\n")) <= 998 and crudo.isascii() and b"\n" not in crudo.replace(b"\r\n", b""), "envío: líneas y ASCII")
        c, primero = z.busca("sent"), r["id"]
        ok(r["copy"] == "append" and r["id"] == S.pid(c, c.uids[-1]) and c.marcas[-1] == 1 and sum(s < 0 for s in c.src) == 1, "auto: el servidor no la guarda, la guarda el operario (leída)", r)
        # Idempotencia.
        n = len(b.m.enviados)
        r2 = manda("k1")
        ok(r2["ok"] and r2["dup"] and r2["id"] == r["id"] and len(b.m.enviados) == n, "clave repetida: no se envía otra vez", r2)
        b.s("operario", accion="matar")
        b.s("operario", accion="arrancar")
        ok(manda("k1")["dup"] and len(b.m.enviados) == n, "ni después de matar el proceso")
        t0 = time.monotonic()
        r = manda("k2", **{"from": "ventas@empresa.example"})
        ok(r["ok"] and b.m.enviados[-1]["from"] == "ventas@empresa.example" and "ventas@empresa.example" in dict(b.m.enviados[-1]["headers"])["From"] and r["copy"] == "append" and time.monotonic()-t0 < 1.5, "alias, y lo aprendido evita esperar", r)
        r = manda("k3", **{"from": "jefe@otra.example"})
        ok(r["error"] == "sender" and r["sent"] == "no" and len(b.m.enviados) == n+1, "remitente ajeno rechazado", r)
        r = manda("k3")
        ok(r["ok"], "tras un rechazo la misma clave puede volver a intentarse", r)
        # Cada fase con 4xx y 5xx.
        n = len(b.m.enviados)
        for i, (fase, codigo, error) in enumerate((("saludo", 421, "limit"), ("saludo", 554, "refused"), ("ehlo", 550, "network"), ("auth", 535, "auth"), ("auth", 454, "limit"), ("mail", 451, "limit"), ("mail", 550, "sender"), ("mail", 552, "large"), ("rcpt", 450, "limit"), ("rcpt", 550, "invalid"), ("data", 451, "limit"), ("data", 554, "invalid"), ("fin", 452, "limit"), ("fin", 550, "invalid"), ("fin", 552, "large"))):
            b.falla("smtp", fase=fase, codigo=codigo, veces=1, texto="motivo con "+CLAVE)
            r = manda(f"fase{i}")
            ok(not r["ok"] and r["sent"] == "no" and (r["error"] == error or (error in ("refused", "network") and r["error"] in ("network", "refused", "invalid"))), f"SMTP {codigo} en {fase}", r)
            b.falla()
        ok(len(b.m.enviados) == n, "ningún rechazo llegó a enviarse")
        b.falla("smtp", fase="rcpt", codigo=550, destino="malo@x.example", texto="5.1.1 <malo@x.example> User\tunknown "+"x"*600)
        r = manda("parcial", to=[dict(n="", a="bueno@x.example"), dict(n="", a="malo@x.example")])
        ok(r["sent"] == "no" and r["rejected"] == ["malo@x.example"] and r["error"] == "invalid" and len(b.m.enviados) == n, "un destinatario rechazado: a ninguno", r)
        malo = r["refused"][0]
        ok(len(r["refused"]) == 1 and (malo["a"], malo["code"]) == ("malo@x.example", 550) and malo["text"].startswith("5.1.1 <malo@x.example> User unknown") and len(malo["text"]) == 500, "y lo que dijo el servidor de él", r)
        b.falla()
        b.falla("smtp", fase="rcpt", codigo=550, texto="su clave es "+CLAVE)
        r = manda("parcial2")
        ok(r["refused"] and r["refused"][0]["text"] == "" and CLAVE not in json.dumps(r), "si repite la contraseña, no sale", r)
        b.falla()
        for f, k, manda_, estado in (("corte_contenido", {}, 0, "no"), ("corte_data", dict(aceptado=True), 1, "unknown"), ("corte_data", dict(aceptado=False), 0, "unknown")):
            b.falla(f, veces=1, **k)
            r = manda("corte"+f+str(manda_), atts=[dict(name="x", mime="a/b", data=base64.b64encode(b"x"*3_000_000).decode())] if f == "corte_contenido" else [])
            ok(not r["ok"] and r["sent"] == estado and len(b.m.enviados) == n+manda_, f"{f} {k}: {estado}", r)
            n = len(b.m.enviados)
            b.falla()
        r = manda("cortecorte_data1")
        ok(r["error"] == "unconfirmed" and r["sent"] == "unknown" and len(b.m.enviados) == n, "un envío dudoso no se repite nunca", r)
        b.s("operario", accion="matar")
        b.s("operario", accion="arrancar")
        ok(manda("cortecorte_data1")["error"] == "unconfirmed" and len(b.m.enviados) == n, "tampoco tras reiniciar")
        # Qué hay en el disco en cada paso del diálogo SMTP.
        con = local(b)
        d = pide(con, "draft", session=SES, account=b.cuenta(m), password=CLAVE)["draft"]
        pide(con, "test", session=SES, draft=d)
        pide(con, "commit", session=SES, draft=d)
        original = C.Smtp._leer
        etapas = []
        def espia(self):
            etapas.append((con.libro.read_text() if con.libro.exists() else "").count('"started"'))
            return original(self)
        C.Smtp._leer = espia
        try: r = pide(con, "send", **carta("orden"))
        finally: C.Smtp._leer = original
        ok(r["ok"] and etapas[-2:] == [1, 1] and etapas[-3] == 0, "«empezado» está en disco antes de DATA y no antes de tiempo", etapas)
        # Enviar en paralelo la misma clave.
        res = []
        hs = [threading.Thread(target=lambda: res.append(manda("carrera"))) for _ in range(4)]
        n = len(b.m.enviados)
        for h in hs: h.start()
        for h in hs: h.join()
        ok(len(b.m.enviados) == n+1 and sum(x["ok"] for x in res) >= 1 and all(x["ok"] or x["error"] == "unconfirmed" for x in res), "cuatro peticiones con la misma clave, un envío", res)
        for k in (dict(to=[]), dict(to=[dict(a="x")]), dict(to=[dict(a="a@b.example>\r\nRCPT TO:<c@d.example")]), dict(subject="a\r\nBcc: x@y.example"), dict(from_name="a\nb"), dict(mid="sin arroba"), dict(mid="a b@c"), dict(atts=[dict(name="x", data="###")]), dict(atts="x"), {"from": "x\r\ny@z.example"}, dict(text=5)):
            r = manda("malo", **k)
            ok(r["error"] == "invalid" and r["sent"] == "no", f"send no válido {str(k)[:60]}", r)
        ok(manda("clave con espacio")["error"] == "invalid" and b.q("send", account="nadie@x.example", key="z")["sent"] == "no", "clave o cuenta no válidas")
        # check
        r = b.q("check", account=m, mid="<k1@crm.example>")
        ok(r["found"] and r["id"] == primero, "check encuentra lo enviado", r)
        ok(b.q("check", account=m, mid="nunca@x")["found"] is False and b.q("check", account=m, mid="a b")["error"] == "invalid", "check de lo que no existe")
        # Copia en Enviados en cada modo.
        for modo, host, perfil, esperado, copias in (("server", "imap.hostinger.com", "dovecot", "none", 0), ("append", "imap.hostinger.com", "dovecot", "append", 1), ("auto", "outlook.proveedor.example", "outlook", "server", 1), ("server", "outlook.proveedor.example", "outlook", "server", 1), ("auto", "antiguo.proveedor.example", "antiguo", "append", 1)):
            q = f"{modo}-{perfil}@empresa.example"
            b.s("crear", email=q, perfil=perfil, retardo=0.8)
            b.conectar(q, host, sent=modo)
            s = b.m.buzones[q].busca("sent")
            for i in range(2):
                r = b.q("send", **carta(f"{modo}{perfil}{i}", account=q))
                ok(r["ok"] and r["copy"] == esperado and (bool(r["id"]) == (esperado != "none")), f"copia {modo} en {perfil} ({i})", r)
            time.sleep(1)
            ok(len(s.uids) == copias*2, f"copia {modo} en {perfil}: ni falta ni se duplica", len(s.uids))
            if perfil == "outlook" and modo == "auto":
                ms, _, _, _ = b.lee(q)
                ok(r["id"] in {x["pid"] for x in ms} and sum(x["mid"] == "autooutlook1@crm.example" for x in ms) == 1, "la lectura siguiente trae la copia una vez")
        # La copia falla después de entregar: el envío sigue siendo un éxito.
        b.falla("corte_orden", orden="APPEND")
        r = manda("sincopia")
        ok(r["ok"] and r["confirmed"] and r["copy"] == "failed" and r["id"] == "", "fallo al guardar la copia", r)
        b.falla()
        # Solo recibir.
        b.conectar("sinsalida@empresa.example", salida="")
        r = b.q("send", **carta("ss", account="sinsalida@empresa.example"))
        ok(r["error"] == "unsupported" and r["sent"] == "no" and not next(a for a in b.q("accounts")["accounts"] if a["address"].startswith("sinsalida"))["caps"]["send_attachments"], "sin servidor de salida", r)
        # Por STARTTLS y con mensaje grande.
        b.conectar("start@empresa.example", "bueno.proveedor.example", start=True)
        gordo = random.Random(9).randbytes(12_000_000)
        r = b.q("send", **carta("gordo", account="start@empresa.example", atts=[dict(name="g.bin", mime="application/zip", data=base64.b64encode(gordo).decode())]))
        ok(r["ok"] and b.m.enviados[-1]["atts"][0]["sha"] == hashlib.sha256(gordo).hexdigest(), "12 MB por STARTTLS", r)
        r = b.q("send", **carta("enorme", atts=[dict(name="g.bin", mime="application/zip", data="A"*26_000_000)]))
        ok(r["error"] == "large" and r["sent"] == "no", "demasiado grande", r)
        r = b.q("send", **carta("inmensa", atts=[dict(name="g.bin", mime="application/zip", data="A"*44_000_000)]))
        ok(r["error"] == "large" and r["sent"] == "no", "petición mayor que el máximo", r)
        ok(not b.m.violaciones, "sin violaciones", b.m.violaciones)

# ── 9. POP3 ──

def pop3(base):
    with Banco(base, "pop3") as b:
        m = "pop@empresa.example"
        b.s("scale", email=m, total=200)
        v = b.conectar(m, "pop.hostinger.com", proto="pop3", salida="smtp.hostinger.com")
        ok(v["caps"]["pop3"] and not v["caps"]["flags"] and not v["caps"]["moves"] and v["caps"]["note"] and v["caps"]["raw"], "caps de POP3", v["caps"])
        z = b.m.buzones[m]
        c = z.busca("inbox")
        n = len(c.uids)
        r1 = b.lee(m, limit=30, bodies=True, veces=2)
        b.s("operario", accion="matar")
        b.s("operario", accion="arrancar")
        r2 = b.lee(m, r1[2], limit=30, bodies=True)
        ms = r1[0]+r2[0]
        ok(len(ms) == len({x["pid"] for x in ms}) == n == r2[3][-1]["total"] == r2[3][-1]["done"], "POP3: primera lectura reanudada, sin repetidos", len(ms), n)
        ok(all(re.fullmatch(r"u\.[0-9a-f]{24}", x["pid"]) and x["folder"] == "inbox" and x["path"] == "INBOX" and x["unread"] and x["text"] for x in ms) and [x["date"] for x in ms] == sorted((x["date"] for x in ms), reverse=True), "POP3: contenido y orden")
        esperado = "u."+hashlib.sha256(f"{c.v}-{c.uids[-1]}".encode()).hexdigest()[:24]
        ok(ms[0]["pid"] == esperado, "POP3: identificador", ms[0]["pid"], esperado)
        cur = r2[2]
        b.s("deliver", email=m, n=3, subject="Nuevo")
        b.s("delete", email=m, uid=list(c.uids[:20]))
        r = b.lee(m, cur, bodies=True)
        ok([x["subject"] for x in r[0]] == ["Nuevo 1", "Nuevo 2", "Nuevo 3"] and not r[1], "POP3: solo lo nuevo, y lo que falta no se elimina", len(r[0]), r[1])
        cur = r[2]
        b.s("carpeta", email=m, folder="inbox", accion="vaciar")
        r = b.lee(m, cur)
        ok(not r[0] and not r[1] and r[3][-1]["ok"], "POP3: buzón vacío")
        b.s("deliver", email=m, subject="Otra vez", atts=[dict(name="a.txt", mime="text/plain", data="aG9sYQ==")])
        b.s("deliver", email=m, subject="Grande", atts=[dict(name="g.bin", size=2_000_000)])
        r = b.lee(m, r[2], bodies=True)
        ok([x["subject"] for x in r[0]] == ["Otra vez", "Grande"] and r[0][1]["cut"] and not r[0][0]["cut"], "POP3: después sigue", r[0])
        p, g = r[0][0]["pid"], r[0][1]["pid"]
        x = b.q("body", account=m, pid=p, path="INBOX")
        ok(x["message"]["atts"][0]["name"] == "a.txt" and base64.b64decode(b.q("attachment", account=m, pid=p, path="INBOX", att="2")["data"]) == b"hola", "POP3: body y adjunto")
        ok(b.q("body", account=m, pid=g, path="INBOX")["message"]["atts"][0]["size"] == 2_000_000 and b.q("raw", account=m, pid=g, path="INBOX")["size"] == len(z.propios[-1][0]), "POP3: mensaje grande entero")
        ok(b.q("body", account=m, pid="u."+"0"*24, path="INBOX")["error"] == "gone", "POP3: mensaje que no está")
        ok(b.q("modify", account=m, items=[dict(pid=p, path="INBOX")], move="trash")["error"] == "unsupported" and b.q("check", account=m, mid="a@b")["error"] == "unsupported", "POP3: modify y check")
        ok(b.q("folders", account=m)["folders"] == [dict(path="INBOX", name="INBOX", role="inbox", count=2)], "POP3: folders")
        e = b.q("send", account=m, key="pop1", from_name="", to=[dict(n="", a="x@y.example")], subject="s", text="t", html="", mid="pop1@x")
        ok(e["ok"] and e["copy"] == "none", "POP3: envío", e)
        # Ventana, finish, estado perdido y cortes.
        b.s("scale", email="ventana@empresa.example", total=1500)
        b.conectar("ventana@empresa.example", "bueno.proveedor.example", proto="pop3", start=True)
        r = b.lee("ventana@empresa.example", window=3)
        ok(r[0] and min(x["date"] for x in r[0]) >= time.time()-3*86400-60 and len(r[0]) < 500 and not r[3][-1]["more"] and r[3][-1]["total"] == len(r[0]), "POP3: ventana", len(r[0]))
        ok(not b.lee("ventana@empresa.example", r[2], window=3)[0], "POP3: lo anterior a la ventana no reaparece")
        for f in (b.dir/"buzones-estado"/"estado"/C.huella(b"ventana@empresa.example", 24)).iterdir(): f.unlink()
        v = b.q("sync", account="ventana@empresa.example", cursor=r[2], window=3, limit=10)
        ok(v["reset"] and v["messages"] and not v["gone"], "POP3: sin memoria se vuelve a leer la ventana")
        v = b.q("sync", account="ventana@empresa.example", cursor=v["cursor"], limit=10, finish=True)
        ok(not v["more"] and not v["messages"] and v["done"] == v["total"] == 10, "POP3: finish", v)
        b.falla("pop_corte", tras=5, veces=1)
        v = b.q("sync", account="ventana@empresa.example", cursor="", window=0, limit=20)
        ok(v["ok"] and len(v["messages"]) == 5 and v["more"], "POP3: corte a mitad", len(v.get("messages", [])))
        b.falla()
        v2 = b.q("sync", account="ventana@empresa.example", cursor=v["cursor"], limit=20)
        ok(not {x["pid"] for x in v["messages"]} & {x["pid"] for x in v2["messages"]} and len(v2["messages"]) == 20, "POP3: y se sigue donde estaba")
        d, t = b.probar(b.cuenta("nouidl@empresa.example", "sinuidl.proveedor.example", proto="pop3"))
        ok(t["in_auth"][0] == "ok" and t["in_receive"] == ("fail", "uidl") and not t["_"]["passed"] and b.q("commit", session=SES, draft=d["draft"])["error"] == "invalid", "POP3 sin UIDL: se dice y no se conecta", t)
        b.s("crear", email="luego@empresa.example", mensajes=3)
        b.conectar("luego@empresa.example", "bueno.proveedor.example", proto="pop3")
        b.m.buzones["luego@empresa.example"].uidl = False
        v = b.q("sync", account="luego@empresa.example", cursor="")
        ok(v["error"] == "unsupported" and v["why"] == "uidl", "sync POP3 sin UIDL", v)
        ok("POP DELE" not in b.m.ordenes and "DELE" not in b.m.violaciones and b.m.ordenes["POP QUIT"] > 5 and not b.m.violaciones, "la orden DELE no se emite jamás", dict(b.m.ordenes))

# ── 10. Microsoft ──

def microsoft(base):
    with Banco(base, "ms", url_real=True) as b:
        v = b.q("client_get", brand="microsoft")
        ok(v == dict(ok=True, ready=True, id=MS["id"], tenant="common", redirect="https://crm.example/crm/ajustes/integraciones/retorno", accounts=0), "client_get, sin el secreto", v)
        def inicia(correo, **k):
            v = b.q("oauth_start", session=SES, brand="microsoft", email=correo, **k)
            return v, b.s("autorizar", url=v["url"]) if v["ok"] else {}
        v, a = inicia("ana@empresa.example")
        q = {k: x[0] for k, x in urllib.parse.parse_qs(urllib.parse.urlsplit(v["url"]).query).items()}
        ok(v["url"].startswith("https://login.microsoftonline.com/common/oauth2/v2.0/authorize?") and q["redirect_uri"] == "https://crm.example/crm/ajustes/integraciones/retorno" and q["code_challenge_method"] == "S256" and len(q["code_challenge"]) == 43 and len(q["state"]) == 43 and set(q["scope"].split()) == {"openid", "email", "offline_access", *C.MS_ALCANCES} and MS["secret"] not in v["url"], "URL de autorización", q)
        ok(b.q("oauth_finish", session="otra-sesion-x", state=a["state"], code=a["code"])["error"] == "state", "retorno de otra sesión")
        f = b.q("oauth_finish", session=SES, state=a["state"], code=a["code"])
        ok(f["ok"] and f["address"] == "ana@empresa.example" and len(f["draft"]) == 43, "oauth_finish", f)
        ok(b.q("oauth_finish", session=SES, state=a["state"], code=a["code"])["error"] == "state", "el estado es de un solo uso")
        g = b.q("draft_get", session=SES, draft=f["draft"])
        ok(g["auth"] == "oauth" and g["brand"] == "microsoft365" and g["in"]["host"] == "outlook.office365.com" and g["out"]["host"] == "smtp.office365.com" and g["has_password"], "alta creada", g)
        # El token no se puede llevar a otro servidor.
        c = {k: g[k] for k in ("address", "brand", "auth", "in", "out", "sent")}
        ok(b.q("draft", session=SES, draft=f["draft"], account=dict(c, out=dict(c["out"], host="smtp.ladron.proveedor.example")))["error"] == "host" and b.q("draft", session=SES, draft=f["draft"], account=c | {"in": dict(c["in"], host="imap.ladron.proveedor.example")})["error"] == "host", "el token solo viaja a Microsoft")
        ok(b.q("draft", session=SES, account=c)["error"] == "invalid", "alta oauth sin autorización")
        ok(b.q("commit", session=SES, draft=f["draft"])["error"] == "invalid", "commit oauth sin probar")
        t = b.q("test", session=SES, draft=f["draft"])
        ok(t["passed"] and not any(x["path"] in ("Calendario", "Contactos", "Bandeja de salida") for x in t["folders"]) and any(x["path"] == "Proyectos" for x in t["folders"]), "prueba oauth, sin carpetas que no son de correo", t)
        v = b.q("commit", session=SES, draft=f["draft"])
        ok(v["ok"], "commit oauth", v)
        m = "ana@empresa.example"
        ms, _, cur, _ = b.lee(m, bodies=True)
        ok(len(ms) == 40 and b.q("accounts")["accounts"][0]["auth"] == "oauth", "lectura con XOAUTH2", len(ms))
        r = b.q("send", account=m, key="ms1", from_name="Ana", to=[dict(n="", a="x@y.example")], subject="s", text="t", html="", mid="ms1@x")
        ok(r["ok"] and r["copy"] in ("server", "none") and len(b.m.buzones[m].busca("sent").uids) <= 6, "envío con XOAUTH2 sin duplicar la copia", r)
        # Renovación: rotación guardada, también tras matar el proceso.
        n = b.ordenes().get("WEB token", 0)
        ok(b.q("sync", account=m, cursor=cur)["ok"] and b.ordenes()["WEB token"] == n, "el token se reutiliza")
        for _ in range(3):
            b.s("operario", accion="matar")
            b.s("operario", accion="arrancar")
            ok(b.q("sync", account=m, cursor=cur)["ok"], "token renovado tras reiniciar (rotación guardada)")
        ok(b.ordenes()["WEB token"] == n+3, "una renovación por arranque")
        b.s("token", email=m, accion="caducar")
        ok(b.q("sync", account=m, cursor=cur)["ok"], "token anulado antes de tiempo: se renueva solo")
        b.falla("token", error="temporarily_unavailable", estado=503)
        b.s("token", email=m, accion="caducar")
        v = b.q("sync", account=m, cursor=cur)
        ok(v["error"] == "network" and b.q("accounts")["accounts"][0]["state"] == "ok", "Microsoft no disponible: no es un rechazo", v)
        b.falla()
        b.falla("token", error="x", estado=429)
        v = b.q("sync", account=m, cursor=cur)
        ok(v["error"] == "limit" and v["retry"] == 33, "Microsoft limita", v)
        b.falla()
        b.s("token", email=m, accion="revocar")
        v = b.q("sync", account=m, cursor=cur)
        ok(v["error"] == "auth" and b.q("accounts")["accounts"][0]["state"] == "reauth", "permiso revocado", v)
        v, a = inicia(m, edit=m)
        f = b.q("oauth_finish", session=SES, state=a["state"], code=a["code"])
        ok(b.q("draft_get", session=SES, draft=f["draft"])["edit"] == m and b.q("test", session=SES, draft=f["draft"])["passed"] and b.q("commit", session=SES, draft=f["draft"])["ok"] and b.q("sync", account=m, cursor=cur)["ok"], "volver a autorizar sigue con el mismo cursor")
        # Cuenta personal, otra cuenta elegida, y permisos que faltan.
        v, a = inicia("yo@outlook.com")
        f = b.q("oauth_finish", session=SES, state=a["state"], code=a["code"])
        g = b.q("draft_get", session=SES, draft=f["draft"])
        ok(g["brand"] == "outlook" and g["out"]["host"] == "smtp-mail.outlook.com" and b.q("test", session=SES, draft=f["draft"])["passed"], "cuenta personal", g)
        v = b.q("oauth_start", session=SES, brand="microsoft", email="a@empresa.example")
        a = b.s("autorizar", url=v["url"], email="b@empresa.example")
        ok(b.q("oauth_finish", session=SES, state=a["state"], code=a["code"])["error"] == "account", "se eligió otra cuenta")
        v = b.q("oauth_start", session=SES, brand="microsoft", email="a@empresa.example")
        a = b.s("autorizar", url=v["url"].replace("SMTP.Send", "Otro.Permiso"))
        ok(b.q("oauth_finish", session=SES, state=a["state"], code=a["code"])["error"] == "scope", "falta un permiso")
        v, a = inicia("a@empresa.example")
        ok(b.q("oauth_finish", session=SES, state=a["state"], code="inventado")["error"] == "state", "código falso")
        v = b.q("oauth_start", session=SES, brand="microsoft", email="a@empresa.example")
        a = b.s("autorizar", url=re.sub(r"nonce=[^&]*", "nonce=otro", v["url"]))
        ok(b.q("oauth_finish", session=SES, state=a["state"], code=a["code"])["error"] == "state", "nonce distinto")
        con = local(b)
        u = pide(con, "oauth_start", session=SES, brand="microsoft", email="a@empresa.example")["url"]
        a = b.s("autorizar", url=u)
        con.pendientes[a["state"]]["t"] -= 600
        ok(pide(con, "oauth_finish", session=SES, state=a["state"], code=a["code"])["error"] == "state", "la autorización caduca a los diez minutos")
        ok(b.q("oauth_start", session=SES, brand="google", email="a@b.example")["error"] == "unsupported" and b.q("oauth_start", session=SES, brand="microsoft", email="a@b.example", edit="a@b.example")["error"] == "account", "oauth_start no válido")
        sin = local(b, "sinms", None)
        empieza = lambda c: pide(c, "oauth_start", session=SES, brand="microsoft", email="a@b.example")
        ok(not pide(sin, "client_get", brand="microsoft")["ready"] and empieza(sin)["error"] == "config", "sin aplicación registrada: config")
        # La aplicación se guarda desde Ajustes: comprobada, cifrada y sin volver a enseñar el secreto.
        guarda = lambda c, **k: pide(c, "client_set", **dict(dict(MS, brand="microsoft"), **k))
        for campo, malo in (("id", "no-es-un-uuid"), ("id", ""), ("secret", "corto"), ("secret", ""), ("secret", "con espacios dentro"), ("tenant", "../otro")):
            v = guarda(sin, **{campo: malo})
            ok(v["error"] == "invalid" and v["field"] == campo, f"client_set: {campo} no válido", v)
        ok(not sin.ficha_ms.exists() and guarda(sin, brand="google")["error"] == "unsupported", "nada guardado")
        ok(guarda(sin)["ok"] and empieza(sin)["ok"], "guardada: ya se puede conectar")
        ok(MS["secret"].encode() not in sin.ficha_ms.read_bytes() and MS["secret"] not in json.dumps(pide(sin, "client_get", brand="microsoft")), "secreto cifrado y sin devolver")
        ok(guarda(sin, secret="", tenant="empresa.example")["ok"] and sin.ms == dict(MS, tenant="empresa.example"), "sin secreto se conserva el guardado")
        ok(C.Conector(sin.dir, sin.clave, "https://crm.example").ms == sin.ms, "sigue ahí al reiniciar")
        # Con otra aplicación, o sin ninguna, Microsoft no reconoce los permisos ya dados.
        antes = b.q("accounts")["accounts"][0]["state"]
        ok(antes == "ok" and b.q("client_set", brand="microsoft", **dict(MS, secret="otro-secreto-ficticio"))["ok"] and b.q("accounts")["accounts"][0]["state"] == "ok", "cambiar solo el secreto no desconecta")
        ok(b.q("sync", account=m, cursor=cur)["error"] == "client", "el secreto no vale: se dice, sin culpar a la cuenta")
        ok(b.q("client_set", brand="microsoft", **MS)["ok"] and b.q("sync", account=m, cursor=cur)["ok"], "con el secreto bueno vuelve a funcionar")
        ok(b.q("client_drop", brand="microsoft")["ok"] and not b.q("client_get", brand="microsoft")["ready"] and b.q("accounts")["accounts"][0]["state"] == "reauth", "sin aplicación, hay que volver a autorizar")
        ok(b.q("sync", account=m, cursor=cur)["ok"] is False, "y no se lee")
        ok(not b.m.violaciones, "sin violaciones", b.m.violaciones)
        for k in list(b.m.accesos)+list(b.m.renuevos): secreto(k)

# ── 11. Servidores hostiles ──

def hostiles(base):
    with Banco(base, "hostil") as b:
        m = "victima@empresa.example"
        b.s("crear", email=m, mensajes=30)
        b.conectar(m)
        ms, _, cur, _ = b.lee(m, bodies=True)
        b.s("deliver", email=m)
        for f in ("enorme", "basura", "sinfin", "muchas"):
            b.falla(f, email=m)
            t0 = time.monotonic()
            v = b.q("sync", account=m, cursor=cur, bodies=True)
            ok(not v["ok"] and v["error"] == "network" and time.monotonic()-t0 < 50, f"respuesta hostil: {f}", v)
            b.falla()
            ok(b.s("stats")["operario"]["max_kb"] < 120_000, f"memoria tras {f}", b.s("stats")["operario"])
        ok(len(b.q("sync", account=m, cursor=cur, bodies=True)["messages"]) == 1, "después todo sigue igual")
        # Analizador ante bytes al azar: solo puede fallar con un código del protocolo.
        azar = random.Random(11)
        trozos = [b"* 1 FETCH (", b"UID 5 ", b"FLAGS (\\Seen) ", b"(", b")", b'"a\\"b" ', b'"', b"BODY[HEADER.FIELDS (FROM)]<0> ", b"[", b"NIL ", b"\\", b"{5}", b"\x00\xff", b" "]
        raro = 0
        for _ in range(4000):
            try: C.analizar([b"".join(azar.choice(trozos) for _ in range(azar.randrange(1, 12)))])
            except C.Fallo: pass
            except Exception: raro += 1
        for _ in range(1500):
            buf = b"".join(azar.choice([b"Content-Type: multipart/mixed; boundary=a\r\n", b"--a\r\n", b"--a--", b"\r\n", b"\n", b"Content-Transfer-Encoding: base64\r\n", b"QUJD", b"Subject: =?x?b?zz?=\r\n", b"From: a <\r\n", b"Content-Type: text/html; charset=\"\xff\r\n", b"Content-Disposition: attachment; filename*=x'y'%zz\r\n", b"\xf1", b":"]) for _ in range(azar.randrange(0, 30)))
            try:
                v = C.mensaje(dict(pid="x", folder="inbox", path="", unread=True, starred=False, answered=False, date=0), buf, (1000, 1000), len(buf))
                json.dumps(v)
                for p in C.partes(buf, 0, len(buf)):
                    x = b"".join(C.en_base64(buf, p))
                    if len(base64.b64decode(x, validate=True)) != C.medida(buf, p): raro += 1
            except Exception: raro += 1
        ok(not raro, "bytes al azar: ninguna excepción inesperada", raro)
        t0 = time.monotonic()
        for veneno in (b"("*100000, b'"'+b"\\a"*400000, b"["*400000, b"a["*200000):
            try: C.analizar([veneno])
            except C.Fallo: pass
        C.palabras("=?"*50000)
        C.gente("<"*60000)
        C.idents("<"*200000)
        ok(time.monotonic()-t0 < 5, "entradas patológicas en tiempo acotado", time.monotonic()-t0)
        ok(C.de_utf7(b"INBOX.Dise&APE-o &- m&AOE-s") == "INBOX.Diseño & más" and all(C.de_utf7(C.a_utf7(s)) == s for s in ("Año/ñandú", "日本語", "a&b", "😀 emoji", "plano")), "UTF-7 modificado")
        ok(C.de_utf7(b"&zzz") == "&zzz" and C.de_utf7(b"&AAAAA-") is not None, "UTF-7 roto")

# ── 12. Varias cuentas a la vez, memoria y secretos ──

def concurrencia(base):
    with Banco(base, "muchas") as b:
        cuentas = [f"cuenta{i:02d}@empresa.example" for i in range(50)]
        for i, m in enumerate(cuentas):
            tipo = list(HOSTS)[i % 4]
            b.s("scale", email=m, total=300, perfil=PERFIL[tipo])
            b.conectar(m, HOSTS[tipo])
        hechos, hilos = {}, []
        pico = [0]
        cola = list(cuentas)
        def trabaja():
            while True:
                try: m = cola.pop(0)
                except IndexError: return
                copia, cur = Copia(), ""
                while True:
                    v = b.q("sync", account=m, cursor=cur, limit=100, window=0, bodies=True)
                    if v.get("error") == "busy":
                        time.sleep(0.02)
                        continue
                    if not v["ok"]: break
                    copia.aplica([v])
                    cur = v["cursor"]
                    if not v["more"]: break
                hechos[m] = copia
        def mira():
            while hilos and any(h.is_alive() for h in hilos):
                pico[0] = max(pico[0], b.s("stats")["operario"].get("hilos", 0))
                time.sleep(0.05)
        t0 = time.monotonic()
        hilos += [threading.Thread(target=trabaja) for _ in range(8)]
        for h in hilos: h.start()
        v = threading.Thread(target=mira)
        v.start()
        esperas = []
        while any(h.is_alive() for h in hilos):
            t1 = time.monotonic()
            b.q("accounts")
            esperas.append(time.monotonic()-t1)
            time.sleep(0.1)
        for h in hilos: h.join()
        v.join()
        dur = time.monotonic()-t0
        ok(len(hechos) == 50 and all(hechos[m].d == estado_real(b, m) and not hechos[m].repes for m in cuentas), "50 cuentas a la vez, cada una con lo suyo", len(hechos))
        mem = b.s("stats")["operario"]
        ok(pico[0] <= 8 and mem["max_kb"] < 150_000, "hilos y memoria con 50 cuentas", pico[0], mem)
        MEDIDAS.append(f"50 cuentas × 300 mensajes con 8 clientes: {dur:.0f} s, máximo {mem['max_kb']//1024} MB, {pico[0]} hilos; otra petición espera {max(esperas):.1f} s como mucho")

MEDIDAS = []

def memoria(base):
    with Banco(base, "memoria") as b:
        m = "enorme@empresa.example"
        b.s("scale", email=m, total=100_000)
        b.conectar(m)
        inicio = b.s("stats")["operario"]["rss_kb"]
        t0 = time.monotonic()
        ms, cur, n, pids, lento = 0, "", 0, set(), 0
        while True:
            t1 = time.monotonic()
            v = b.q("sync", account=m, cursor=cur, limit=100, window=0, bodies=False)
            VISTO.pop()
            lento = max(lento, time.monotonic()-t1)
            if not v["ok"]:
                ok(False, "100.000 mensajes", v)
                return
            pids.update(x["pid"] for x in v["messages"])
            ms += len(v["messages"])
            cur = v["cursor"]
            n += 1
            if not v["more"]: break
        dur = time.monotonic()-t0
        mem = b.s("stats")["operario"]
        ok(ms == len(pids) == v["total"] == v["done"] == 100_000, "100.000 mensajes leídos una vez cada uno", ms, len(pids), v["total"])
        ok(mem["max_kb"] < 192*1024, "100.000 mensajes dentro de la memoria", mem)
        MEDIDAS.append(f"100.000 mensajes (cabeceras): {dur:.0f} s en {n} llamadas, la más lenta {lento:.1f} s; memoria {inicio//1024} → máximo {mem['max_kb']//1024} MB; cursor {len(cur)} bytes")
        c = b.m.buzones[m].busca("inbox")
        nuevo = b.s("deliver", email=m)["pids"][0]
        b.s("flag", email=m, uid=int(c.uids[50]), flagged=not c.marcas[50] & 2)
        b.s("delete", email=m, uid=int(c.uids[1000]))
        t0 = time.monotonic()
        r = b.lee(m, cur, bodies=True)
        ok(nuevo in {x["pid"] for x in r[0]} and len(r[0]) == 2 and len(r[1]) == 1, "incremental sobre 100.000", len(r[0]), len(r[1]))
        MEDIDAS.append(f"incremental sobre 100.000 mensajes: {time.monotonic()-t0:.2f} s")
        r = b.lee(m, "", bodies=True, veces=40)
        ok(len(r[0]) == 4000, "4.000 mensajes con cuerpo", len(r[0]))
        # Lo más pesado: mensajes de casi 30 MB, abiertos, descargados y enviados mientras otras cuentas leen.
        gordo = random.Random(4).randbytes(20_500_000)
        p = b.s("deliver", email=m, atts=[dict(name="gordo.bin", data=base64.b64encode(gordo).decode())])["pids"][0]
        b.s("scale", email="otra@empresa.example", total=5000)
        b.conectar("otra@empresa.example")
        fin = threading.Event()
        def lee():
            cur = ""
            while not fin.is_set():
                v = b.q("sync", account="otra@empresa.example", cursor=cur, limit=100, window=0, bodies=True)
                cur = v["cursor"] if v["ok"] and v["more"] else ""
        h = threading.Thread(target=lee)
        h.start()
        r = b.q("attachment", account=m, pid=p, path="INBOX", att="2", max=26_000_000)
        ok(r["ok"] and base64.b64decode(r["data"]) == gordo, "adjunto de 20 MB")
        del r["data"]
        ok(b.q("raw", account=m, pid=p, path="INBOX", max=30_000_000)["ok"] and b.q("body", account=m, pid=p, path="INBOX")["message"]["atts"][0]["size"] == len(gordo), "original y cuerpo de 28 MB")
        r = b.q("send", account=m, key="gordo", from_name="", to=[dict(n="", a="x@y.example")], subject="s", text="t", html="", mid="gordo@x", atts=[dict(name="g.bin", mime="a/b", data=base64.b64encode(gordo[:18_000_000]).decode())])
        ok(r["ok"] and b.m.enviados[-1]["atts"][0]["sha"] == hashlib.sha256(gordo[:18_000_000]).hexdigest(), "envío de 24 MB", r)
        fin.set()
        h.join()
        mem = b.s("stats")["operario"]
        ok(mem["max_kb"] < 192*1024, "memoria con mensajes enormes", mem)
        MEDIDAS.append(f"adjunto, original y envío de 20-28 MB mientras otra cuenta lee: máximo {mem['max_kb']//1024} MB, después {mem['rss_kb']//1024} MB")
        # Lo mismo por POP3, que no puede leer un mensaje a trozos.
        b.conectar("pop@empresa.example", "bueno.proveedor.example", proto="pop3")
        b.s("scale", email="pop100@empresa.example", total=100_000)
        b.conectar("pop100@empresa.example", "bueno.proveedor.example", proto="pop3")
        t0 = time.monotonic()
        r = b.lee("pop100@empresa.example", limit=100, veces=3)
        ok(len(r[0]) == 300 and r[3][-1]["ok"], "POP3 con 90.000 mensajes en la entrada", r[3][-1].get("error"))
        mem = b.s("stats")["operario"]
        ok(mem["max_kb"] < 192*1024, "memoria POP3", mem)
        MEDIDAS.append(f"POP3 con {len(b.m.buzones['pop100@empresa.example'].busca('inbox').uids)} mensajes: {(time.monotonic()-t0)/3:.1f} s por llamada, máximo {mem['max_kb']//1024} MB")

def secretos(base):
    """Ninguna contraseña ni token, ni en base64, ni partido, en ningún archivo, registro o respuesta."""
    formas = {}
    for s in SECRETOS:
        for f in (s.encode(), base64.b64encode(s.encode()).rstrip(b"=")[:-1], urllib.parse.quote(s).encode(), json.dumps(s)[1:-1].encode(), s.encode()[:12] if len(s) >= 16 else s.encode()): formas[f] = s
    for s in SECRETOS:      # dentro de un AUTH PLAIN el base64 cae desplazado
        for k in (1, 2): formas[base64.b64encode(b"\0"*k+s.encode())[4:-4]] = s
    formas = {f: s for f, s in formas.items() if len(f) >= 8}
    halladas, archivos, cifrados = [], 0, 0
    for f in Path(base).rglob("*"):
        if not f.is_file() or f.name in ("buzones-enviados.jsonl",): continue
        archivos += 1
        dato = f.read_bytes()
        cifrados += f.name == "cuentas.enc" and dato.startswith(b"gAAAA")
        halladas += [(str(f.relative_to(base)), s[:4]) for x, s in formas.items() if x in dato]
        ok(not f.stat().st_mode & 0o077 or not re.search(r"estado|clave|local|metodos|veinte", str(f.relative_to(base))) or f.parent.parent.name == "tls", "permisos de "+f.name, oct(f.stat().st_mode))
    ok(not halladas and (len(VISTO) < 1000 or (archivos > 30 and cifrados >= 8)), "secretos en archivos y registros", halladas[:5], archivos, cifrados)
    junto = "\n".join(VISTO).encode()
    ok(not [s[:4] for x, s in formas.items() if x in junto], "secretos en respuestas", [s[:4] for x, s in formas.items() if x in junto])
    registros = "".join(f.read_text() for f in Path(base).rglob("buzones-operario.log"))
    ok(all(re.fullmatch(r"buzones: \w+: [\w:]+", l) for l in registros.splitlines()), "el registro solo lleva operación y código", registros[:500])
    ok("interno" not in registros, "ningún fallo interno durante la batería", registros[:500])
    # Las excepciones tampoco: se provocan fallos con la credencial en la mano y se mira la traza entera.
    import traceback
    with Banco(base, "trazas") as b:
        con = local(b)
        for host, f in (("bueno.proveedor.example", "auth"), ("bueno.proveedor.example", "limite"), ("bueno.proveedor.example", None)):
            b.falla(f) if f else b.falla("corte_orden", orden="AUTHENTICATE")
            for proto in ("imap", "pop3"):
                try: con.abrir(dict(b.cuenta("t@empresa.example", host, proto=proto), password=CLAVE), "in", time.monotonic()+5)
                except C.Fallo as e:
                    t = "".join(traceback.format_exception(e))+repr(e)+json.dumps(e.extra)
                    ok(not any(x.decode("latin-1") in t for x in formas), f"excepción sin credencial ({f}, {proto})", t)
            b.falla()
        # Un fallo interno inesperado tampoco la escribe.
        con.op_accounts = lambda r: 1/0
        srv = C.Servidor(S.corta(b.dir)+"/propio.sock", con)
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        import io
        viejo, sys.stderr = sys.stderr, io.StringIO()
        try: v = rpc(b.dir/"propio.sock", dict(v=2, op="accounts", password=CLAVE))
        finally: dicho, sys.stderr = sys.stderr.getvalue(), viejo
        srv.shutdown()
        srv.server_close()
        ok(v == dict(ok=False, error="network", why="internal") and re.fullmatch(r"buzones: accounts: interno:ZeroDivisionError:\d+\n", dicho), "fallo interno anotado sin contenido", v, dicho)

SECCIONES = dict(destinos=destinos, dns=dns, tls=tls, altas=altas, lectura=lectura, lectura2=lectura2, contenido=contenido, cambios=cambios, envio=envio, pop3=pop3, microsoft=microsoft, hostiles=hostiles, concurrencia=concurrencia, memoria=memoria, secretos=secretos)

def principal():
    p = argparse.ArgumentParser(description="Batería del operario de buzones")
    p.add_argument("--dir", help="carpeta para los temporales")
    p.add_argument("--rapida", action="store_true", help="omite los buzones de 100.000 mensajes")
    p.add_argument("secciones", nargs="*")
    a = p.parse_args()
    if set(a.secciones)-set(SECCIONES): p.error("secciones: "+" ".join(SECCIONES))
    t0 = time.monotonic()
    with tempfile.TemporaryDirectory(prefix="buz-", dir=a.dir) as d:
        for nombre, f in SECCIONES.items():
            if (a.secciones and nombre not in a.secciones) or (a.rapida and nombre == "memoria"): continue
            antes, fallos, t = bien, len(mal), time.monotonic()
            try: f(d)
            except Exception as e:
                import traceback
                traceback.print_exc()
                ok(False, f"{nombre}: la sección se ha interrumpido ({type(e).__name__})")
            print(f"{'bien' if len(mal) == fallos else 'MAL '} {nombre:13} {bien-antes:4} comprobaciones  {time.monotonic()-t:6.1f} s", flush=True)
    for m in MEDIDAS: print("  ·", m)
    print(f"{bien} comprobaciones correctas, {len(mal)} fallidas, {time.monotonic()-t0:.0f} s")
    return 1 if mal or not bien else 0

if __name__ == "__main__": sys.exit(principal())
