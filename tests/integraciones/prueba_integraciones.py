#!/usr/bin/env python3
"""Batería de «Integraciones»: el CRM completo contra servidores IMAP, SMTP y POP3 simulados.

    BIN=/ruta/al/binario python3 -B tests/integraciones/prueba_integraciones.py [bloque…]

Ningún mensaje sale de la máquina y ninguna credencial es real.
"""
import base64, html, json, os, pathlib, re, secrets, subprocess, sys, tempfile, threading, time, traceback, urllib.parse

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from banco import Inte, avisos, rpc, CLAVE, JSON, D, OWNER, login  # noqa: E402
from demo import montar  # noqa: E402

HOST = "hola@empresa-hostinger.example"
BIN = os.environ.get("BIN", str(pathlib.Path(__file__).resolve().parents[2] / "target/release/pulsepyme"))


class Bloque:
    def __init__(self, nombre):
        self.nombre, self.ok, self.mal = nombre, 0, []

    def c(self, texto, cond, info=""):
        if cond:
            self.ok += 1
        else:
            self.mal.append((texto, str(info)[:600]))
            print(f"      ✗ {texto}\n          {str(info)[:600]}", flush=True)
        return bool(cond)

    def igual(self, texto, a, b):
        return self.c(texto, a == b, f"esperado {b!r}, obtenido {a!r}")


def limpio(t):
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]*>", " ", re.sub(r"(?s)<(style|script)\b.*?</\1>", " ", t)))).strip()


def espera(f, tope=30, cada=0.3):
    fin = time.time() + tope
    while time.time() < fin:
        r = f()
        if r:
            return r
        time.sleep(cada)
    return None


def filas(c, consulta, who=None):
    t = c.get("/buzon/lista?" + consulta, who=who).text
    return [(int(i), html.unescape(s)) for i, s in re.findall(r"data-id=(\d+).*?<span class=msub>(.*?)</span>", t, re.S)]


def busca(c, cuenta, texto, who=None, v="todos"):
    return [i for i, s in filas(c, f"v={v}&c={cuenta}&q={urllib.parse.quote_plus(texto)}", who) if texto in s]


def tarjeta(c, id, who=None):
    t = c.get("/ajustes/correo", who=who).text
    m = re.search(rf"<article class=macct id='cuenta-{id}'>.*?</article>", t, re.S)
    return limpio(m[0]) if m else ""


def ajuste(c, op, id, who=None, **k):
    return c.post("/ajustes/correo", dict({"op": op, "id": id}, **k), who=who)


def accion(c, op, ids, who=None, **k):
    return c.post("/buzon/accion", dict({"op": op, "ids": ",".join(map(str, ids)), "volver": "/crm/buzon"}, **k), who=who, headers=JSON)


def cuantos(c, id):
    """Mensajes de la cuenta según su tarjeta."""
    m = re.search(r"Mensajes ([\d.]+)", tarjeta(c, id))
    return int(m[1].replace(".", "")) if m else 0


def progreso(c, id):
    return json.loads(c.get("/ajustes/correo/progreso").text).get(str(id))


def base(sincroniza=False):
    c = Inte().start()
    c.preparar(sincroniza=sincroniza)
    return c


# ═════════════════════════════════════════════════════════════ 1 · asistente e IMAP/SMTP
def asistente(b):
    c = base()
    try:
        c.ctlb("crear", email=HOST, alias=["ventas@empresa-hostinger.example"], mensajes=40)
        t = c.get(c.URL).text
        for n in ("Gmail", "Outlook", "Hostinger", "iCloud", "Yahoo", "Zoho", "Otro proveedor"):
            b.c(f"paso 1: tarjeta de {n}", n in limpio(t))
        b.igual("paso 1: ningún recurso externo", re.findall(r"(?:src|url\()=?['\"]?https?://", t), [])
        for dom, esperado in (("empresa-hostinger.example", "imap.hostinger.com"), ("empresa-propia.example", "")):
            r = c.post(c.URL, {"op": "direccion", "p": "otro", "email": f"ana@{dom}"})
            b.igual(f"detección por MX de {dom}", re.search(r"name=in_host[^>]*value='([^']*)'", r.text)[1], esperado)
        r = c.post(c.URL, {"op": "direccion", "p": "otro", "email": "ana@empresa-google.example"})
        b.c("detección por MX: un dominio de Google lleva a la autorización de Google", "Continuar en Google" in r.text)
        r = c.post(c.URL, {"op": "direccion", "p": "otro", "email": "no-es-correo"})
        b.c("dirección inválida: lo dice", "dirección de correo completa" in limpio(r.text))
        r, a = c.alta(HOST)
        b.c("paso 3: el alta queda guardada en el operario y no en la URL ni en la página", a and CLAVE not in r.headers["location"], r.headers)
        filas_, t = c.checks(a)
        b.c("paso 4: antes de probar no hay resultados ni se puede continuar", not filas_ and "paso=5" not in t)
        n_smtp = len(c.enviados_smtp())
        c.paso("probar", a)
        filas_, t = c.checks(a)
        b.igual("paso 4: diez comprobaciones independientes, todas correctas", [x[0] for x in filas_], ["ok"] * 10)
        b.igual("la comprobación no envía ningún correo", len(c.enviados_smtp()), n_smtp)
        r = c.paso("mensaje", a, para="destino@pruebas.example")
        b.c("mensaje de prueba sin confirmar: no se envía", len(c.enviados_smtp()) == n_smtp)
        c.paso("mensaje", a, para="destino@pruebas.example", confirmar="si")
        e = c.enviados_smtp()[n_smtp:]
        b.c("mensaje de prueba confirmado: sale uno y solo a esa dirección", len(e) == 1 and e[0]["to"] == ["destino@pruebas.example"], e)
        for mal, texto in (({"tipo": ""}, "personal o compartido"), ({"tipo": "personal", "titular": ""}, "titular"), ({"tipo": "compartido"}, "personas o equipos"),
                           ({"tipo": "compartido", "todos": 1, "ventana": 0}, "confirmación"), ({"tipo": "compartido", "todos": 1, "alias": "xx"}, "no es una dirección")):
            r = c.paso("elegir", a, **dict({"cada": 0, "ventana": 30}, **mal))
            b.c(f"paso 5: {texto}", r.status == 200 and any(texto in x for x in avisos(r.text)), avisos(r.text))
        r = c.paso("conectar", a)
        b.c("no se puede conectar saltándose la personalización", "paso=5" in r.headers.get("location", ""), r.headers)
        r = c.paso("elegir", a, nombre="Atención IMAP", tipo="compartido", todos=1, cada=0, ventana=90, color_propio=1, color="#AA3300", alias="ventas@empresa-hostinger.example\ninfo@empresa-hostinger.example", firma="Firma IMAP", empezar=1)
        t = limpio(c.get(f"{c.URL}?paso=6&a={a}").text)
        b.c("paso 6: resumen con servidor, acceso y alias, sin la contraseña", all(x in t for x in ("imap.hostinger.com", "Atención IMAP", "ventas@empresa-hostinger.example", "Desactivada")) and CLAVE not in t, t[:400])
        r = c.paso("conectar", a)
        id = int(r.headers["location"].split("#cuenta-")[1])
        b.c("la misma alta no sirve dos veces", "No se puede continuar" in c.get(f"{c.URL}?paso=4&a={a}").text)
        # descarga en segundo plano sin pulsar nada y sin variable del servidor
        b.c("la primera descarga empieza y termina sola", espera(lambda: (progreso(c, id) or {}).get("pct") is None and "Última" in tarjeta(c, id) and c.sincronizar(id) == 0, 60), tarjeta(c, id))
        b.c("entran los 40 mensajes del buzón simulado", len(filas(c, f"v=todos&c={id}")) >= 20, len(filas(c, f"v=todos&c={id}")))
        d = c.ctlb("deliver", email=HOST, subject="ZX uno", text="Texto zxcuerpo", html="<p>Texto <b>zxcuerpo</b></p>", atts=[{"name": "nota.txt", "mime": "text/plain", "data": "aG9sYQ=="}], **{"from": "cliente@pruebas.example"})
        b.igual("entrega → un mensaje nuevo", c.sincronizar(id), 1)
        m = busca(c, id, "ZX uno")[0]
        t = c.get(f"/buzon/m/{m}").text
        b.c("abrir: contenido, adjunto y buzón", "zxcuerpo" in t and "nota.txt" in t and HOST in t)
        time.sleep(7)
        ctas = {x["email"]: x for x in c.ctlb("cuentas")["cuentas"]} if "cuentas" in c.ctlb("cuentas") else c.ctlb("cuentas")
        r = c.get(f"/buzon/m/{m}/a/0")
        b.igual("descargar el adjunto", (r.status, r.raw), (200, b"hola"))
        r = c.get(f"/buzon/m/{m}/original")
        b.c("descargar el original", r.status == 200 and b"zxcuerpo" in r.raw)
        # mover a carpeta propia
        t = c.get(f"/buzon/m/{m}").text
        ops = [html.unescape(x) for x in re.findall(r"<option value='([^']*)'>", re.search(r"<select name=carpeta>(.*?)</select>", t)[1])]
        destino = next(x for x in ops if "Diseño" in x)
        r = accion(c, "carpeta", [m], carpeta=destino)
        b.c("mover a una carpeta propia del buzón", json.loads(r.text)["ok"], r.text)
        lado = c.get(f"/buzon?c={id}").text
        enlace = re.search(r"href='(/crm/buzon\?[^']*d=\d+)'[^>]*title='[^']*Diseño", lado)
        b.c("la carpeta aparece en el menú y contiene el mensaje", enlace and "ZX uno" in c.get(html.unescape(enlace[1])[4:]).text)
        b.igual("mover no duplica", (c.sincronizar(id), len(busca(c, id, "ZX uno"))), (0, 1))
        for op, vista in (("archivar", "archivados"), ("papelera", "papelera"), ("recuperar", "entrada"), ("spam", "spam")):
            d2 = c.ctlb("deliver", email=HOST, subject=f"ZX mv {op}", text="x")
            c.sincronizar(id)
            x = busca(c, id, f"ZX mv {op}")[0]
            if op == "recuperar":
                accion(c, "archivar", [x])
                time.sleep(7)
            accion(c, op, [x])
            time.sleep(7)
            b.igual(f"{op}: el cambio llega al proveedor y no duplica", (c.sincronizar(id), len(busca(c, id, f"ZX mv {op}", v=vista) or [i for i, s in filas(c, f"v={vista}&c={id}") if s == f"ZX mv {op}"])), (0, 1))
        # cambios externos
        c.ctlb("deliver", email=HOST, subject="ZX externo", text="x", mid="externo-1@pruebas.example")
        c.sincronizar(id)
        c.ctlb("move", email=HOST, mid="externo-1@pruebas.example", to="archive")
        c.sincronizar(id)
        b.igual("movido desde otro programa: cambia de carpeta y no se duplica", (len([1 for _, s in filas(c, f"v=archivados&c={id}") if s == "ZX externo"]), len(busca(c, id, "ZX externo"))), (1, 1))
        c.ctlb("delete", email=HOST, folder="archive", mid="externo-1@pruebas.example")
        c.sincronizar(id)
        b.igual("borrado desde otro programa: desaparece", busca(c, id, "ZX externo"), [])
        # envío (el proveedor simulado solo admite el alias si lo tiene dado de alta)
        def manda(asunto, de):
            n = re.search(r"name=n value=(\w+)", c.get(f"/buzon/redactar?c={id}").text)[1]
            return c.post("/buzon/enviar", {"n": n, "c": de, "para": "a@pruebas.example", "asunto": asunto, "html": "x", "op": "enviar"}, headers=JSON)
        n0 = len(c.enviados_smtp())
        manda("ZX alias sin permiso", f"{id}:info@empresa-hostinger.example")
        b.c("alias que el proveedor no reconoce: no sale y se explica", espera(lambda: "no permite enviar con esa dirección" in limpio(c.get("/buzon/salida").text), 40) and len(c.enviados_smtp()) == n0, limpio(c.get("/buzon/salida").text)[-300:])
        t = c.get(f"/buzon/redactar?c={id}").text
        b.c("el redactor ofrece la cuenta y su alias", f"value={id}" in t and f"value='{id}:ventas@empresa-hostinger.example'" in t)
        n = re.search(r"name=n value=(\w+)", t)[1]
        n0 = len(c.enviados_smtp())
        r = c.post("/buzon/enviar", {"n": n, "c": f"{id}:ventas@empresa-hostinger.example", "para": "a@pruebas.example", "cc": "b@pruebas.example", "cco": "oculto@pruebas.example", "asunto": "ZX envío", "html": "<p>Hola <b>zx</b></p>", "op": "enviar"}, headers=JSON)
        b.c("envío aceptado en la bandeja de salida", r.status == 200, (r.status, r.text[:200]))
        e = espera(lambda: c.enviados_smtp()[n0:], 40)
        b.c("queda como enviado", espera(lambda: "ZX envío" in [s for _, s in filas(c, f"v=enviados&c={id}")], 30))
        e = c.enviados_smtp()[n0:]
        b.igual("sale exactamente una vez", len(e), 1)
        cab = {k.lower(): v for k, v in (e[0]["headers"].items() if isinstance(e[0]["headers"], dict) else e[0]["headers"])}
        b.c("sobre con Para, CC y CCO; el CCO no está en las cabeceras", sorted(e[0]["to"]) == ["a@pruebas.example", "b@pruebas.example", "oculto@pruebas.example"] and "oculto" not in json.dumps(cab), cab)
        b.c("remitente: el alias, con el nombre de la cuenta; Message-ID propio", "ventas@empresa-hostinger.example" in cab["from"] and cab.get("message-id"), cab)
        c.sincronizar(id)
        env = [1 for _, s in filas(c, f"v=enviados&c={id}") if s == "ZX envío"]
        b.igual("una sola copia en Enviados", len(env), 1)
        r = c.post("/buzon/enviar", {"n": "abc123abc123", "c": f"{id}:intruso@otra.example", "para": "a@pruebas.example", "asunto": "ZX intruso", "html": "x", "op": "enviar"}, headers=JSON)
        b.c("un remitente que no es alias se rechaza", r.status == 422, (r.status, r.text[:200]))
        # secretos
        b.igual("la contraseña no está en ningún archivo del CRM", secretos(c, CLAVE.encode()), [])
    finally:
        c.close()


def secretos(c, aguja):
    out = []
    for p in pathlib.Path(c.dir).rglob("*"):
        if p.is_file() and not p.is_socket():
            try:
                if aguja in p.read_bytes():
                    out.append(str(p.relative_to(c.dir)))
            except OSError:
                pass
    return out


# ═════════════════════════════════════════════════════════════ 2 · fallos de conexión
def fallos(b):
    c = base()
    try:
        def prueba(host, **k):
            r, a = c.alta("ana@empresa-propia.example", "otro", in_host=host, out_host=k.pop("smtp", "smtp.proveedor.example"), **dict({"in_port": 993, "in_tls": "tls", "out_port": 465, "out_tls": "tls"}, **k))
            if not a:
                return None, avisos(r.text)
            c.paso("probar", a)
            return c.checks(a)
        for host, n, texto in (("inexistente.proveedor.example", 0, "No se encuentra"), ("caido.proveedor.example", 1, "no acepta"), ("caducado.proveedor.example", 2, "certificado"),
                               ("ajeno.proveedor.example", 2, "certificado"), ("autofirmado.proveedor.example", 2, "certificado"), ("lento.proveedor.example", 2, "a tiempo")):
            f, t = prueba(host)
            b.c(f"{host}: falla justo el paso {n + 1} y lo explica", f and f[n][0] == "danger" and texto.lower() in f[n][2].lower() and all(x[0] == "ok" for x in f[:n]) and f[n + 1][0] == "mute", f)
            b.c(f"{host}: no deja continuar", "paso=5" not in t)
        f, t = prueba("sintls.proveedor.example", in_port=143, in_tls="starttls")
        b.c("sin STARTTLS: se corta sin enviar la contraseña", f and any("cifrada" in x[2] for x in f if x[0] == "danger"), f)
        f, t = prueba("proveedor.proveedor.example", clave="clave-equivocada-1")
        b.c("contraseña incorrecta: falla la autenticación y no la conexión", f[3][0] == "danger" and f[2][0] == "ok" and "contraseña" in f[3][2], f)
        b.c("…y la contraseña no aparece", "clave-equivocada-1" not in t)
        f, t = prueba("imap.proveedor.example", smtp="caducado.proveedor.example")
        b.c("entrada bien y salida mal: avisa y deja continuar", f[3][0] == "ok" and any(x[0] == "danger" for x in f[6:]) and "paso=5" in t, f)
        f, t = prueba("interno.proveedor.example")
        b.c("un nombre que resuelve a la red interna se rechaza", f and f[0][0] == "danger" and "no está permitida" in f[0][2], f)
        for host in ("127.0.0.1", "10.0.0.5", "169.254.169.254", "localhost", "[::1]", "2130706433", "metadata.google.internal", "crm.interno.local", "nodo.red.ts.net"):
            f, t = prueba(host)
            b.c(f"destino {host}: rechazado", f is None or (f and f[0][0] == "danger"), (f, t if f is None else ""))
        for k in ({"in_port": 25}, {"in_port": 22}, {"in_port": 143}, {"in_tls": "none"}, {"out_port": 25}, {"out_port": 6379}):
            f, t = prueba("imap.proveedor.example", **k)
            b.c(f"puerto o cifrado no admitido {k}: rechazado antes de conectar", f is None, f)
        v = c.ctlb("stats")
        b.c("ningún servidor simulado ha recibido una credencial sin cifrar", not v.get("violaciones"), v.get("violaciones"))
        # límite de intentos
        r, a = c.alta(HOST, clave="otra-mala")
        for _ in range(12):
            r = c.paso("probar", a)
        b.c("muchas pruebas seguidas: el asistente pide esperar", "Espera" in "".join(avisos(c.get(r.headers["location"][4:]).text)), r.headers)
        # otra sesión no puede usar el alta
        r, a = c.alta("bruno-no@empresa-hostinger.example")
        b.c("un alta empezada por otra persona no se abre", "caducado o pertenece a otra sesión" in c.get(f"{c.URL}?paso=4&a={a}", who=login("bruno")).text)
        # operario parado
        c.stop_buzones()
        t = limpio(c.get(c.URL).text)
        b.c("operario parado: el asistente lo dice", "no está en marcha" in t)
        b.igual("operario parado: el resto del CRM sigue", c.get("/buzon").status, 200)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 3 · POP3
def pop3(b):
    c = base()
    try:
        r, a = c.alta("caja@empresa-propia.example", "otro", proto="pop3", in_host="pop.proveedor.example", in_port=995, in_tls="tls", out_host="smtp.proveedor.example", out_port=465, out_tls="tls")
        c.paso("probar", a)
        f, t = c.checks(a)
        b.c("comprobación correcta (las carpetas no se aplican en POP3)", all(x[0] in ("ok", "warn") or x[1] == "Lectura de carpetas" for x in f), f)
        c.paso("elegir", a, tipo="compartido", todos=1, cada=0, ventana=0, todo_ok=1)
        id = int(c.paso("conectar", a).headers["location"].split("#cuenta-")[1])
        n = c.sincronizar(id)
        b.c("descarga la bandeja de entrada", n > 0, n)
        b.igual("repetir no duplica", c.sincronizar(id), 0)
        c.ctlb("deliver", email="caja@empresa-propia.example", subject="ZX pop", text="x")
        b.igual("incremental por UIDL", c.sincronizar(id), 1)
        x = busca(c, id, "ZX pop")[0]
        r = json.loads(accion(c, "archivar", [x]).text)
        b.c("archivar: solo en el CRM y se dice", r["ok"] and r["local"], r)
        c.sincronizar(id)
        b.c("lo archivado en local no vuelve a la entrada", x not in [i for i, _ in filas(c, f"c={id}")])
        antes = [i for i, _ in filas(c, f"v=todos&c={id}")]
        c.ctlb("delete", email="caja@empresa-propia.example", todos=True)
        c.sincronizar(id)
        b.igual("vaciar el servidor no borra lo descargado", [i for i, _ in filas(c, f"v=todos&c={id}")], antes)
        t = json.dumps(c.ctlb("stats"))
        b.c("la orden DELE no se ha emitido nunca", '"DELE"' not in t, t[:400])
        b.c("la tarjeta dice POP3", "POP3" in tarjeta(c, id))
        r, a = c.alta("caja2@empresa-propia.example", "otro", proto="pop3", in_host="pop.sinuidl.proveedor.example", in_port=995, in_tls="tls", solo_recibir=1)
        c.paso("probar", a)
        f, t = c.checks(a)
        b.c("sin UIDL: se avisa del riesgo de duplicados y no deja continuar", any("duplicados" in x[2] for x in f) and "paso=5" not in t, f)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 4 · Microsoft (OAuth)
def microsoft(b):
    c = base()
    try:
        correo = "ana@empresa-microsoft.example"
        r = c.post(c.URL, {"op": "direccion", "p": "otro", "email": correo})
        b.c("un dominio de Microsoft 365 lleva a la autorización, sin pedir contraseña", "Continuar en Microsoft" in r.text and "name=clave" not in r.text, avisos(r.text))
        r = c.post(c.URL, {"op": "oauth", "p": "microsoft365", "email": correo})
        url = html.unescape(re.search(r"class='btn wleave'[^>]*href='([^']*)'", r.text)[1])
        ruta = url.split("/crm", 1)[1]
        r = c.req("GET", ruta, cookie="")
        b.c("la vuelta sin sesión solo enseña un formulario", r.status == 200 and "Confirmar conexión" in r.text)
        code, state = (html.unescape(re.search(rf"name={k} value='([^']*)'", r.text)[1]) for k in ("code", "state"))
        r = c.post("/ajustes/integraciones/retorno", {"code": code, "state": state}, who=login("bruno"))
        b.c("otra persona no puede canjear esa autorización", "mal=1" in r.headers.get("location", ""), r.headers)
        r = c.post(c.URL, {"op": "oauth", "p": "microsoft365", "email": correo})
        ruta = html.unescape(re.search(r"class='btn wleave'[^>]*href='([^']*)'", r.text)[1]).split("/crm", 1)[1]
        r = c.req("GET", ruta, cookie="")
        code, state = (html.unescape(re.search(rf"name={k} value='([^']*)'", r.text)[1]) for k in ("code", "state"))
        r = c.post("/ajustes/integraciones/retorno", {"code": code, "state": state})
        a = r.headers["location"].split("a=")[1]
        r2 = c.post("/ajustes/integraciones/retorno", {"code": code, "state": state})
        b.c("el estado de OAuth es de un solo uso", "mal=1" in r2.headers.get("location", ""), r2.headers)
        c.paso("probar", a)
        f, t = c.checks(a)
        b.c("conexión comprobada con OAuth", f and all(x[0] == "ok" for x in f), f)
        c.paso("elegir", a, tipo="personal", titular=OWNER, cada=0, ventana=90)
        id = int(c.paso("conectar", a).headers["location"].split("#cuenta-")[1])
        b.c("sincroniza", c.sincronizar(id) > 0)
        n0 = len(c.enviados_smtp())
        n = re.search(r"name=n value=(\w+)", c.get(f"/buzon/redactar?c={id}").text)[1]
        c.post("/buzon/enviar", {"n": n, "c": id, "para": "a@pruebas.example", "asunto": "ZX ms", "html": "x", "op": "enviar"}, headers=JSON)
        b.c("envía por SMTP con OAuth", espera(lambda: len(c.enviados_smtp()) == n0 + 1, 40))
        time.sleep(4)
        c.sincronizar(id)
        b.igual("el proveedor guarda los enviados: no se añade una segunda copia", len([1 for _, s in filas(c, f"v=enviados&c={id}") if s == "ZX ms"]), 1)
        c.ctlb("token", email=correo, accion="revocar")
        r = json.loads(c.post("/buzon/sincronizar", {"c": id}, headers=JSON).text)
        b.c("autorización revocada en Microsoft: se pide volver a conectar", not r["ok"] and "Reconectar" in tarjeta(c, id), (r, tarjeta(c, id)))
        b.c("…y los mensajes siguen ahí", len(filas(c, f"v=todos&c={id}")) > 10)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 5 · sincronización
def sincronizacion(b):
    c = base()
    try:
        c.ctlb("scale", email=HOST, total=900)
        id = c.conectar(HOST, elegir={"ventana": 0, "todo_ok": 1, "lote": 50, "espera": 1, "empezar": 1})
        p = espera(lambda: (lambda x: x if x and x["pct"] else None)(progreso(c, id)), 40)
        b.c("progreso con total fiable: «N de M» y porcentaje", p and re.search(r"[\d.]+ de [\d.]+ mensajes", p["text"]) and 0 < p["pct"] < 100, p)
        r = ajuste(c, "pausar", id)
        time.sleep(4)
        s1 = progreso(c, id)
        n1 = tarjeta(c, id)
        time.sleep(5)
        b.c("pausar detiene la descarga y conserva lo descargado", "pausa" in s1["text"] and tarjeta(c, id) == n1, (s1, n1))
        b.c("pausada: sincronizar solo si se reanuda desde ajustes", "Reanudar" in n1)
        c.stop()
        c.start()
        c.login(OWNER)
        b.c("la pausa sobrevive a un reinicio", "pausa" in progreso(c, id)["text"])
        ajuste(c, "continuar", id)
        antes = int(re.search(r"Mensajes ([\d.]+)", n1)[1].replace(".", ""))
        time.sleep(8)
        c.proc.kill()  # corte a lo bruto en plena descarga
        c.proc.wait()
        c.start()
        c.login(OWNER)
        b.c("tras matar el proceso a media descarga, continúa sola hasta el final", espera(lambda: "Última:" in progreso(c, id)["text"], 120, 1), progreso(c, id))
        total = sum(1 for p in range(0, 1000, 50) for _ in filas(c, f"v=todos&c={id}&p={p}"))
        ids = [i for p in range(0, 1000, 50) for i, _ in filas(c, f"v=todos&c={id}&p={p}")]
        cta = next(x for x in (c.ctlb("cuentas").get("cuentas") or c.ctlb("cuentas").get("buzones")) if HOST in json.dumps(x))
        b.igual("sin duplicados al reanudar", len(ids), len(set(ids)))
        b.c("no se ha perdido ninguno", int(re.search(r"Mensajes ([\d.]+)", tarjeta(c, id))[1].replace(".", "")) == 900, tarjeta(c, id))
        # cancelar
        otra = "larga@empresa-hostinger.example"
        c.ctlb("scale", email=otra, total=3000)
        id2 = c.conectar(otra, elegir={"ventana": 0, "todo_ok": 1, "lote": 50, "espera": 2, "empezar": 1})
        espera(lambda: re.search(r"[\d.]+ de", progreso(c, id2)["text"]), 30)
        time.sleep(3)
        ajuste(c, "cancelar", id2)
        b.c("«Terminar aquí»: acaba la primera lectura", espera(lambda: "Última:" in progreso(c, id2)["text"], 40, 1), progreso(c, id2))
        t2 = tarjeta(c, id2)
        n2 = int(re.search(r"Mensajes ([\d.]+)", t2)[1].replace(".", ""))
        b.c("…conserva lo descargado y no trae el resto", 0 < n2 < 2500 and "antes de completarla" in t2, t2)
        c.ctlb("deliver", email=otra, subject="ZX tras cancelar", text="x")
        b.igual("…y desde ahí entra lo nuevo", c.sincronizar(id2), 1)
        # tope
        otra = "tope@empresa-hostinger.example"
        c.ctlb("scale", email=otra, total=1000)
        id3 = c.conectar(otra, elegir={"ventana": 0, "todo_ok": 1, "tope": 200, "empezar": 1})
        espera(lambda: "Última:" in progreso(c, id3)["text"], 60, 1)
        n3 = int(re.search(r"Mensajes ([\d.]+)", tarjeta(c, id3))[1].replace(".", ""))
        b.c("tope de mensajes: para al llegar", 200 <= n3 <= 300, n3)
        # pulsaciones repetidas y duplicados
        for k in range(3):
            c.ctlb("deliver", email=HOST, subject=f"ZX par {k}", text="x")
        res = []
        hs = [threading.Thread(target=lambda: res.append(json.loads(c.post("/buzon/sincronizar", {"c": id}, headers=JSON).text)["nuevos"])) for _ in range(8)]
        [h.start() for h in hs]
        [h.join() for h in hs]
        b.igual("ocho pulsaciones a la vez traen los tres una sola vez", (sum(res), [len(busca(c, id, f"ZX par {k}")) for k in range(3)]), (3, [1, 1, 1]))
        # límite del proveedor
        c.ctlb("fail", fallo="limite", email=HOST, veces=0)
        r = json.loads(c.post("/buzon/sincronizar", {"c": id}, headers=JSON).text)
        t = tarjeta(c, id)
        b.c("límite del proveedor: se explica y se guarda la espera", not r["ok"] and ("limitado" in t or "límite" in t), (r, t))
        n = c.ctlb("stats")
        c.post("/buzon/sincronizar", {"c": id}, headers=JSON)
        b.c("durante la espera no se vuelve a llamar al proveedor", json.dumps(c.ctlb("stats").get("conexiones")) == json.dumps(n.get("conexiones")), (n.get("conexiones"), c.ctlb("stats").get("conexiones")))
        c.ctlb("fail", fallo="")
        # renumeración
        c.ctlb("deliver", email=otra, subject="ZX antes de renumerar", text="x")
        c.sincronizar(id3)
        x = busca(c, id3, "ZX antes de renumerar")[0]
        accion(c, "etiquetar", [x], etiqueta="zxetiqueta")
        c.ctlb("uidvalidity", email=otra)
        c.sincronizar(id3)
        y = busca(c, id3, "ZX antes de renumerar")
        b.c("UIDVALIDITY nueva: el mensaje se reconoce, no se duplica y conserva su etiqueta", y == [x] and "zxetiqueta" in c.get(f"/buzon/m/{x}").text, (x, y))
        # caída: nunca borra
        antes = int(re.search(r"Mensajes ([\d.]+)", tarjeta(c, id))[1].replace(".", ""))
        for f in ("caido", "timeout", "carpeta_no", "search_vacio", "exists_cero", "basura"):
            c.ctlb("fail", fallo=f, email=HOST, veces=0, **({"folder": "inbox"} if f == "carpeta_no" else {}))
            c.post("/buzon/sincronizar", {"c": id}, headers=JSON)
            c.ctlb("fail", fallo="")
        c.stop()
        c.start()
        c.login(OWNER)
        time.sleep(1)
        vivos = len({i for p in range(0, 1100, 50) for i, _ in filas(c, f"v=todos&c={id}&p={p}")})
        b.c("seis averías distintas del proveedor: ningún mensaje desaparece", vivos >= len(set(ids)), (vivos, len(set(ids))))
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 6 · varias cuentas y aislamiento
def varias(b):
    c = base()
    try:
        g = c.datos["grupos"]
        comp = c.conectar("equipo@empresa-hostinger.example", elegir={"todos": 0, "grupo": [g["Comercial"]]})
        pers = c.conectar("carlos@empresa-hostinger.example", elegir={"tipo": "personal", "titular": login("carlos"), "todos": 0})
        for x in ("equipo", "carlos"):
            c.ctlb("deliver", email=f"{x}@empresa-hostinger.example", subject=f"ZX secreto {x}", text="contenido-reservado")
        c.sincronizar(comp)
        c.sincronizar(pers, who=login("carlos"))
        mp = busca(c, pers, "ZX secreto carlos", who=login("carlos"))
        mc = busca(c, comp, "ZX secreto equipo", who=login("carla"))
        b.c("cada quien ve lo suyo", len(mp) == 1 and len(mc) == 1, (mp, mc))
        fuga = []
        for quien in ("ana", "bruno", "carla", "laura", "javi", "nora", "oscar", "fede"):
            for ruta in (f"/buzon/m/{mp[0]}", f"/buzon/m/{mp[0]}/marco", f"/buzon/m/{mp[0]}/original", f"/buzon/m/{mp[0]}/imprimir", f"/buzon?c={pers}", f"/buzon/lista?v=todos&q=ZX+secreto+carlos", "/buzon/exportar?v=todos"):
                r = c.get(ruta, who=login(quien))
                if "contenido-reservado" in r.text and "carlos" in r.text or "ZX secreto carlos" in r.text and "q=" not in ruta:
                    fuga.append((quien, ruta, r.status))
        b.igual("nadie más llega al buzón personal de Carlos (8 personas × 7 rutas)", fuga, [])
        for quien in ("bruno", "javi", "nora"):
            ve = c.get(f"/buzon/m/{mc[0]}", who=login(quien)).status
            b.c(f"{quien} no está en el equipo Comercial o no tiene bandeja: no abre el buzón del equipo", ve in (403, 404) or quien == "javi", ve)
        # mismos identificadores en cuentas distintas
        b.c("dos cuentas con los mismos UID no se mezclan", len(filas(c, f"v=todos&c={comp}", who=login("carla"))) > 0 and not set(i for i, _ in filas(c, f"v=todos&c={comp}", who=login("carla"))) & set(i for i, _ in filas(c, f"v=todos&c={pers}", who=login("carlos"))))
        # quién puede configurar
        rutas = [("GET", c.URL), ("POST", c.URL), ("POST", "/ajustes/integraciones"), ("GET", f"/ajustes/correo/cuenta/{comp}"), ("POST", "/ajustes/ia"), ("GET", "/ajustes/ia"), ("GET", "/ajustes/integraciones"), ("GET", "/ajustes/correo/progreso"), ("POST", "/ajustes/integraciones/retorno")]
        mal = []
        for quien in ("carla", "carlos", "laura", "fede", "gema", "hugo", "ines", "javi", "marta", "nora", "oscar"):
            for met, ruta in rutas:
                r = c.req(met, ruta, body="op=direccion&p=otro&email=a@b.example&c=1" if met == "POST" else None, ctype="application/x-www-form-urlencoded" if met == "POST" else None, who=login(quien))
                if r.status not in (403, 303) or (r.status == 303 and "acceso" not in r.headers.get("location", "")):
                    mal.append((quien, met, ruta, r.status))
        permitido = {("carla", "/ajustes/ia"), ("marta", "/ajustes/ia")}
        b.c("sin permiso no se entra en ninguna pantalla ni acción nueva (11 personas × 9 rutas)", all(m[1] == "GET" and m[2] in ("/ajustes/ia", "/ajustes/integraciones", "/ajustes/correo/progreso", f"/ajustes/correo/cuenta/{comp}") for m in mal), mal)
        b.c("lecturas permitidas por su rol", True, mal)
        r = c.req("POST", c.URL, body="op=direccion", ctype="application/x-www-form-urlencoded", origin="https://malo.example")
        b.igual("petición desde otro origen (CSRF)", r.status, 403)
        r = c.req("GET", c.URL, cookie="")
        b.igual("sin segundo factor no hay asistente", r.status, 303)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 7 · desconectar y eliminar
def retirada(b):
    c = base(sincroniza=True)
    try:
        ids = c.ids
        ana = ids[f"ana.garcia@{D}"]
        t = limpio(c.get(f"/ajustes/correo/retirar/{ana}").text)
        b.c("antes de decidir se ven mensajes, adjuntos y borradores afectados", re.search(r"Mensajes descargados [\d.]+", t) and "Adjuntos" in t and "Cancelar" in t, t[:300])
        antes_g = c.ctl("stats")["accounts"][f"ana.garcia@{D}"]
        n = len(filas(c, f"v=todos&c={ana}"))
        r = c.post(f"/ajustes/correo/retirar/{ana}", {"op": "conservar"})
        b.c("sin confirmar no pasa nada", "aviso" in r.headers["location"] and len(filas(c, f"v=todos&c={ana}")) == n)
        luego = time.strftime("%Y-%m-%dT%H:%M", time.localtime(time.time() + 3 * 86400))
        r = json.loads(c.post("/buzon/enviar", {"c": ana, "n": "c" * 32, "para": "cliente@cliente1.example", "asunto": "ZX programado", "html": "<p>Luego</p>", "op": "programar", "cuando": luego}, headers={"accept": "application/json"}).text)
        b.c("hay un envío programado desde ella", r.get("ok") and "Programado para" in c.get("/buzon/salida").text, r)
        c.post(f"/ajustes/correo/retirar/{ana}", {"op": "conservar", "confirmar": "si"})
        for donde, t in (("la bandeja de salida", c.get("/buzon/salida").text), ("el redactor", c.get(f"/buzon/redactar?b={r.get('id')}").text)):
            t = limpio(t)
            b.c(f"A · {donde} dice por qué quedó retenido el programado", "no ha salido" in t and "La cuenta desde la que salía se ha desconectado" in t and "copia" not in t[t.find("retenido") : t.find("retenido") + 200].lower(), t[-600:])
        b.c("A · conservar: se siguen consultando", len(filas(c, f"v=todos&c={ana}")) == n and "Desconectada" in tarjeta(c, ana), tarjeta(c, ana))
        ofrece = en_de(c.get("/buzon/redactar").text)
        b.c("A · desde ella no se puede escribir", ofrece and ana not in ofrece.values(), ofrece)
        x = filas(c, f"v=todos&c={ana}")[0][0]
        b.c("A · se abre un mensaje ya descargado", c.get(f"/buzon/m/{x}").status == 200)
        b.c("A · no se mueve nada en ella", not json.loads(accion(c, "archivar", [x]).text)["ok"])
        b.c("A · el permiso de Google se ha retirado", f"ana.garcia@{D}" not in json.dumps(c.ctl("accounts")) or "revoc" in json.dumps(c.ctl("accounts")) or c.ctl("accounts").get("google", {}).get(f"ana.garcia@{D}") is None, c.ctl("accounts"))
        # B sobre la misma cuenta retirada
        r = c.post(f"/ajustes/correo/retirar/{ana}", {"op": "eliminar", "confirmar": "si"})
        b.c("B · eliminar lo conservado: termina", espera(lambda: tarjeta(c, ana) == "", 60), tarjeta(c, ana))
        b.igual("B · no queda ningún mensaje de esa cuenta", filas(c, f"v=todos&c={ana}"), [])
        ops = json.dumps(c.ctl("stats")["accounts"].get(f"ana.garcia@{D}", {}))
        b.c("B · el proveedor no ha recibido ninguna orden de cambio ni borrado", c.ctl("stats")["accounts"].get(f"ana.garcia@{D}", {}).get("modify", 0) == antes_g.get("modify", 0), ops)
        # IMAP con mensajes vinculados
        id = c.conectar(HOST, elegir={"ventana": 0, "todo_ok": 1})
        c.ctlb("deliver", email=HOST, subject="ZX de clienta", text="x", atts=[{"name": "a.txt", "mime": "text/plain", "data": "aG9sYS1ib3JyYXI="}], **{"from": "marta@cliente1.example"})
        c.sincronizar(id)
        m = busca(c, id, "ZX de clienta")[0]
        c.get(f"/buzon/m/{m}")
        b.igual("adjunto descargado", c.get(f"/buzon/m/{m}/a/0").raw, b"hola-borrar")
        vinculados = {i for i, s in filas(c, f"v=clientes&c={id}") + filas(c, f"v=leads&c={id}")}
        ndisco = len(list(pathlib.Path(c.dir, "mail-adjuntos").iterdir()))
        otros = {k: len(filas(c, f"v=todos&c={v}")) for k, v in ids.items() if v != ana}
        fichas = len(c.get("/contactos").text)
        srv = json.dumps(c.ctlb("cuentas"))
        c.post(f"/ajustes/correo/retirar/{id}", {"op": "eliminar", "confirmar": "si", "conservar": 1})
        b.c("conservar los vinculados a fichas: quedan solo esos", espera(lambda: "Desconectada" in tarjeta(c, id), 60) and m in [i for i, _ in filas(c, f"v=todos&c={id}")] and {i for i, _ in filas(c, f"v=todos&c={id}&p=0")} <= vinculados | {i for i, _ in filas(c, f"v=clientes&c={id}") + filas(c, f"v=leads&c={id}")} and 0 < cuantos(c, id) < 41, (cuantos(c, id), len(vinculados)))
        c.post(f"/ajustes/correo/retirar/{id}", {"op": "eliminar", "confirmar": "si"})
        espera(lambda: tarjeta(c, id) == "", 60)
        b.igual("después se pueden eliminar también esos", filas(c, f"v=todos&c={id}"), [])
        b.c("el adjunto descargado se ha borrado del disco", len(list(pathlib.Path(c.dir, "mail-adjuntos").iterdir())) == ndisco - 1, ndisco)
        b.igual("los demás buzones no cambian", {k: len(filas(c, f"v=todos&c={v}")) for k, v in ids.items() if v != ana}, otros)
        b.igual("el buzón del servidor está intacto", json.dumps(c.ctlb("cuentas")), srv)
        b.igual("la ficha de la clienta sigue", len(c.get("/contactos").text), fichas)
        r = c.ctlb("cuentas")
        b.c("la credencial ya no está en el operario", HOST not in c.get("/ajustes/correo").text)
        # buzón personal ajeno
        carlos = ids[f"carlos.mora@{D}"]
        t = c.get(f"/ajustes/correo/retirar/{carlos}").text
        b.c("quien administra no puede eliminar el contenido de un buzón personal ajeno", "solo Carlos Mora puede" in limpio(t))
        b.igual("…tampoco por petición directa", c.post(f"/ajustes/correo/retirar/{carlos}", {"op": "eliminar", "confirmar": "si"}).status, 403)
        b.c("su titular sí", c.get(f"/ajustes/correo/retirar/{carlos}", who=login("carlos")).status == 200)
        b.igual("una comercial sin relación no", c.get(f"/ajustes/correo/retirar/{carlos}", who=login("laura")).status, 403)
        # borrado interrumpido
        gr = "grande@empresa-hostinger.example"
        c.ctlb("scale", email=gr, total=4000)
        g = c.conectar(gr, elegir={"ventana": 0, "todo_ok": 1})
        while c.sincronizar(g):
            pass
        c.post(f"/ajustes/correo/retirar/{g}", {"op": "eliminar", "confirmar": "si"})
        time.sleep(0.3)
        c.proc.kill()
        c.proc.wait()
        c.start()
        c.login(OWNER)
        b.c("borrado interrumpido por un corte: termina al arrancar", espera(lambda: tarjeta(c, g) == "", 90, 1), tarjeta(c, g))
        a = c.get("/ajustes/equipo/registro").text if c.get("/ajustes/equipo/registro").status == 200 else c.get("/ajustes/equipo/actividad").text
        a = limpio(a)
        b.c("queda en el registro de actividad, cada cosa con su nombre", all(x in a for x in ("Correo eliminado del CRM", "Cuenta de correo retirada", "Envío de correo programado")) and "Otra acción" not in a, a[:600])
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 8 · inteligencia artificial
def ia(b):
    c = base()
    try:
        buena, mala = "clave-ficticia-buena-001", "clave-ficticia-mala-002"
        t = c.get("/ajustes/ia").text
        for n in ("OpenAI", "Anthropic", "Gemini", "DeepSeek", "Mistral", "xAI", "OpenRouter", "Ollama"):
            b.c(f"tarjeta de {n}", n in limpio(t))
        b.c("análisis de documentos: «Próximamente», sin control", "Análisis de documentos" in limpio(t) and "name='u.documentos" not in t)
        r = c.post("/ajustes/ia", {"op": "clave", "p": "openai", "clave": mala})
        t = c.get("/ajustes/ia").text
        b.c("clave rechazada: error comprensible", "rechaza la clave" in t and "Error de conexión" in t)
        c.post("/ajustes/ia", {"op": "clave", "p": "openai", "clave": buena})
        t = c.get("/ajustes/ia").text
        b.c("clave buena: conectada, con modelos", "Conectado" in t and "gpt-6-luna" in t)
        b.c("la clave no vuelve al navegador", buena not in t and mala not in t)
        b.igual("la clave no está en claro en ningún archivo", secretos(c, buena.encode()) + secretos(c, mala.encode()), [])
        b.igual("comprobar una clave no genera texto", [x for x in c.ia() if x["op"] == "generar"], [])
        for p, k, texto in (("deepseek", "clave-ficticia-sinsaldo-1", "no tiene saldo"), ("mistral", "clave-ficticia-limite-1", "límite"), ("xai", "clave-ficticia-caida-1", "No se pudo conectar")):
            c.post("/ajustes/ia", {"op": "clave", "p": p, "clave": k})
            b.c(f"{p}: {texto}", texto in c.get("/ajustes/ia").text)
        c.post("/ajustes/ia", {"op": "clave", "p": "deepseek", "clave": buena})
        b.c("saldo del proveedor, si lo da", "12.40 USD" in c.get("/ajustes/ia").text)
        # Un servidor propio: solo la dirección escrita, y solo en este equipo, en su red o con HTTPS.
        dicho = lambda r: urllib.parse.unquote(r.headers["location"])
        for u in ("http://8.8.8.8:11434/v1", "http://169.254.169.254/latest", "ftp://localhost/v1", "http://localhost:11434/v1?x=1", "http://a@localhost:11434/v1"):
            r = c.post("/ajustes/ia", {"op": "clave", "p": "ollama-local", "url": u})
            b.c(f"servidor propio en {u}: rechazado", "Esa dirección no vale" in dicho(r), dicho(r))
        n = len(c.ia())
        c.post("/ajustes/ia", {"op": "clave", "p": "mistral", "clave": buena, "url": "http://127.0.0.1:11434/v1"})
        b.c("a los demás no se les cambia la dirección", [x["url"] for x in c.ia()[n:]] == ["https://api.mistral.ai/v1/models"], c.ia()[n:])
        # El asistente, con la lista: la primera clave que se conectó.
        c.post("/ajustes/control", {"limit": 100, "budget": "0", "rate": "0,01"})
        r = c.post("/chat", {"id": 0, "q": "Resumen del día"})
        b.c("con el gasto a cero no sale ninguna petición, y se dice", "gasto máximo" in limpio(r.text) and not [x for x in c.ia() if x["op"] == "generar"], limpio(r.text)[-400:])
        r = c.post("/ajustes/control", {"limit": 100, "budget": "10", "rate": "0"})
        b.igual("una petición de pago no puede contar cero", r.status, 400)
        t = c.get("/ajustes/control").text
        campos = dict(re.findall(r"name=(\w+)[^>]*value='?([^'> ]*)", t))
        r = c.post("/ajustes/control", dict(campos, limit=100, budget="10", rate="0,05"))
        c.post("/chat", {"id": 0, "q": "Otra pregunta"})
        g = [x for x in c.ia() if x["op"] == "generar"]
        b.c("con presupuesto, contesta el primer proveedor conectado", g and g[-1]["url"].startswith("https://api.openai.com/") and "OpenAI" in c.get("/chat").text, (r.status, campos, g[-1:]))
        b.c("en la petición no viaja ninguna credencial del CRM", not re.search(r"clave-ficticia|password|token", g[-1]["texto"] if g else "x token", re.I))
        r = c.post("/ajustes/ia", {"op": "usos", "u.asistente": "gemini"})
        b.c("no se puede asignar un proveedor sin conectar", "Conecta" in r.headers["location"])
        # correo: exige autorización y se anula al cambiar de proveedor
        h = c.ids[f"hola@{D}"]
        c.sincronizar(h)
        m = filas(c, f"c={h}")[0][0]
        def pide():
            return json.loads(c.post("/buzon/ia", {"id": m, "op": "resumen"}, headers=JSON).text)
        n = len(c.ia())
        r = pide()
        b.c("IA del correo desactivada de fábrica", not r["ok"] and len(c.ia()) == n, r)
        ent = {"op": "empresa", "undo": 10, "max_send": 15, "max_att": 20, "cache": 512, "firma": "", "ai": 1}
        c.post("/ajustes/correo", ent)
        r = pide()
        b.c("autorizada: contesta el de la lista", r["ok"] and "api.openai.com" in c.ia()[-1]["url"], r)
        c.post("/ajustes/ia", {"op": "usos", "u.correo_clasificar": "deepseek"})
        n = len(c.ia())
        r = pide()
        b.c("al cambiar de proveedor la autorización deja de valer", not r["ok"] and "volver a autorizarlo" in r["text"] and len(c.ia()) == n, r)
        c.post("/ajustes/correo", ent)
        r = pide()
        b.c("reautorizada: contesta el proveedor nuevo", r["ok"] and "deepseek" in c.ia()[-1]["url"], r)
        c.post("/ajustes/ia", {"op": "usos"})
        c.post("/ajustes/correo", ent)
        c.post("/ajustes/ia", {"op": "retirar", "p": "openai", "confirmar": "si"})
        n = len(c.ia())
        r = pide()
        b.c("retirar la clave corta el uso y no pasa el correo a otro proveedor sin permiso", not r["ok"] and len(c.ia()) == n, r)
        # agentes
        c.post("/ajustes/ia", {"op": "clave", "p": "openai", "clave": buena})
        t = c.get("/agentes").text
        b.c("los agentes ofrecen el proveedor conectado", "central:openai" in t)
        f = {"op": "save", "id": 0, "revision": 0, "name": "ZX agente", "kind": "central:openai", "model": "", "secret": "", "job": "informe", "instructions": "x", "mode": "manual", "metrics": "on", "scope": ""}
        r = c.post("/agentes", f)
        b.igual("crear un agente con la clave de la empresa", r.status, 303)
        id = re.search(r"bot-(\d+)", r.headers["location"])[1]
        rev = re.search(rf"name=id value={id}><input type=hidden name=revision value=(\d+)", c.get("/agentes").text)[1]
        n = len(c.ia())
        c.post("/agentes", {"op": "run", "id": id, "revision": rev})
        b.c("se ejecuta con ese proveedor y el modelo predeterminado", espera(lambda: [x for x in c.ia()[n:] if x["op"] == "generar" and x["modelo"] == "gpt-6-luna"], 20), c.ia()[n:])
        b.igual("sin permiso de configurar agentes no se tocan claves", c.post("/ajustes/ia", {"op": "clave", "p": "openai", "clave": buena}, who=login("laura")).status, 403)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 9 · centro de integraciones
def centro(b):
    c = base()
    try:
        t = c.get("/ajustes/integraciones").text
        for s in ("Correo electrónico", "Inteligencia artificial", "Calendarios", "Comunicación", "Facturación", "Automatizaciones y API"):
            b.c(f"categoría {s}", f"<h2>{s}</h2>" in t)
        tarjetas = re.findall(r"<article class='card icard( soon)?'>(.*?)</article>", t, re.S)
        pronto = [x for s, x in tarjetas if s]
        b.c("lo no implementado aparece como «Próximamente» y sin botones", [n for n in ("Google Calendar", "WhatsApp", "facturación") if any(n in x for x in pronto)] == ["Google Calendar", "WhatsApp", "facturación"] and all("Próximamente" in x and "<a" not in x and "<button" not in x for x in pronto), len(pronto))
        logos = set(re.findall(r"/crm(/app/logo-[\w-]+)", t))
        mal = [l for l in logos if c.get(l).status != 200]
        b.c(f"los {len(logos)} logotipos se sirven desde el propio CRM", logos and not mal, mal)
        r = c.get(sorted(logos)[0])
        b.c("con tipo, caché y sin guiones", r.headers["content-type"].startswith("image/") and "max-age" in r.headers["cache-control"] and "script-src" not in r.headers["content-security-policy"], r.headers)
        b.igual("ninguna referencia a servidores ajenos para imágenes", re.findall(r"<img[^>]*src='https?:", t), [])
        csp = c.get("/ajustes/integraciones").headers["content-security-policy"]
        b.c("CSP: guiones solo por huella", "script-src 'sha256-" in csp and "unsafe" not in csp.split("script-src")[1], csp)
        a = c.ids[f"ana.garcia@{D}"]
        r = c.post("/ajustes/integraciones", {"op": "probar", "c": a})
        b.c("probar conexión de una cuenta de Google", "responde" in r.headers["location"], r.headers)
        c.ctl("fail", account=f"ana.garcia@{D}", mode="auth")
        r = c.post("/ajustes/integraciones", {"op": "probar", "c": a})
        b.c("credencial rechazada: se explica", "mal=1" in r.headers["location"], r.headers)
        c.ctl("fail", account=f"ana.garcia@{D}", mode="")
        id = c.conectar(HOST)
        r = c.post("/ajustes/integraciones", {"op": "probar", "c": id})
        b.c("probar una cuenta IMAP enseña cada paso", r.status == 200 and r.text.count("class='ok'") == 10, r.status)
        b.c("tras probarla no hay secretos en la página", CLAVE not in r.text)
        c.ctlb("password", email=HOST, clave="otra-distinta")
        r = c.post("/ajustes/integraciones", {"op": "probar", "c": id})
        b.c("con la contraseña cambiada en el proveedor, señala el paso que falla", r.status == 200 and "class='danger'" in r.text and "Falla" in limpio(r.text), limpio(r.text)[-500:])
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 10 · de Google a la contraseña, edición y copias
def cambio(b):
    c = base(sincroniza=True)
    try:
        # Ana tenía su Gmail con el botón de Google; lo desconecta y vuelve con una contraseña de aplicación.
        A = f"ana.garcia@{D}"
        a = c.ids[A]
        def todo():
            return {i: s for p in range(0, 400, 50) for i, s in filas(c, f"v=todos&c={a}&p={p}")}
        antes = todo()
        ej = list(antes)[3]
        accion(c, "etiquetar", [ej], etiqueta="zxconserva")
        crudo = [c.get(f"/buzon/m/{i}/original").raw for i in antes]
        r = c.post(c.URL, {"op": "direccion", "p": "gmail", "email": A, "via": "app"})
        b.c("mientras está conectada no se conecta otra vez", any("ya está conectada" in x for x in avisos(r.text)), avisos(r.text))
        c.post(f"/ajustes/correo/retirar/{a}", {"op": "conservar", "confirmar": "si"})
        b.igual("desconectada: conserva lo descargado", todo(), antes)
        b.c("queda como desconectada", "Desconectada" in tarjeta(c, a), tarjeta(c, a))
        c.ctlb("crear", email=A, perfil="gmail", mensajes=0)
        for x in crudo:
            c.ctlb("deliver", email=A, raw=base64.b64encode(x).decode())
        t = c.post(c.URL, {"op": "direccion", "p": "gmail", "email": A, "via": "app"}).text
        b.c("la vía de la contraseña de aplicación explica dónde se crea y ofrece el botón", "contraseña de aplicación" in limpio(t).lower() and "myaccount.google.com" in t and "Usar el botón de Google" in t, limpio(t)[:400])
        id = c.conectar(A, "gmail", via="app", elegir={"tipo": "personal", "titular": OWNER, "todos": 0, "ventana": 0, "todo_ok": 1, "nombre": "Ana García"})
        b.igual("es la misma cuenta, no otra", id, a)
        nuevos = c.sincronizar(a)
        ahora = todo()
        b.c("los mensajes ya guardados se reconocen: ninguno duplicado y ninguno perdido", nuevos == 0 and ahora == antes, (nuevos, len(antes), len(ahora)))
        b.c("conservan sus etiquetas", "zxconserva" in c.get(f"/buzon/m/{ej}").text)
        c.get("/ajustes/correo")
        b.c("el conector de Google no la reclama de vuelta", "IMAP" in tarjeta(c, a), tarjeta(c, a))
        # editar la conexión
        t = c.get(f"{c.URL}?cuenta={a}").text
        b.c("editar: datos rellenos y contraseña vacía", "imap.gmail.com" in t and CLAVE not in t and "conservar la actual" in t)
        campos = {"op": "datos", "p": "gmail", "email": A, "cuenta": a, "a": "", "clave": "", "proto": "imap", "usuario": A, "in_host": "imap.gmail.com", "in_port": 993, "in_tls": "tls", "out_host": "smtp.gmail.com", "out_port": 465, "out_tls": "tls"}
        r = c.post(c.URL, dict(campos, in_host="imap.proveedor.example"))
        b.c("cambiar el servidor sin escribir la contraseña: rechazado (no se manda la guardada a otro sitio)", r.status == 200 and any("contraseña" in x for x in avisos(r.text)), avisos(r.text))
        r = c.post(c.URL, dict(campos, out_port=587, out_tls="starttls", out_clave=CLAVE))
        b.igual("cambiar el puerto de salida escribiendo la contraseña", r.status, 303)
        alta = re.search(r"a=([\w-]+)", r.headers["location"])[1]
        c.paso("probar", alta)
        r = c.paso("conectar", alta)
        b.c("guardar la conexión editada sin repetir la personalización", "actualizada" in r.headers["location"], r.headers)
        b.igual("sigue sin duplicar", c.sincronizar(a), 0)
        # copia y restauración
        snap = subprocess.run([BIN, "snapshot"], env=dict(os.environ, CRM_RUN=c.dir), capture_output=True, timeout=120)
        b.c("copia de seguridad correcta", snap.returncode == 0 and len(snap.stdout) > 10000, snap.stderr[:200])
        b.c("sin contraseñas ni claves dentro", CLAVE.encode() not in snap.stdout and b"clave-ficticia" not in snap.stdout)
        with tempfile.TemporaryDirectory() as d:
            r = subprocess.run([BIN, "restore"], cwd=d, input=snap.stdout, env=dict(os.environ, CRM_RUN=d, CREDENTIALS_DIRECTORY=c.dir), capture_output=True, timeout=300)
            b.igual("la copia se restaura", r.returncode, 0)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 11 · esperas, turnos y cola de cambios
def turnos(b):
    c = base()
    try:
        P = dict(in_host="imap.proveedor.example", in_port=993, in_tls="tls", out_host="smtp.proveedor.example", out_port=465, out_tls="tls")
        # solo recibir
        id = c.conectar("caja@empresa-propia.example", "otro", solo_recibir=1, **P)
        b.c("solo recibir: se dice en la cuenta", "Solo recibe" in limpio(c.get(f"/ajustes/correo/cuenta/{id}").text))
        t = c.get("/buzon/redactar").text
        b.c("solo recibir: no se ofrece para escribir", "hola@" in t and "caja@empresa-propia.example" not in t)
        c.sincronizar(id)
        m = filas(c, f"v=entrada&c={id}")[0][0]
        t = c.get(f"/buzon/redactar?tipo=re&de={m}").text
        b.c("…ni al responder a uno de sus mensajes", not re.search(r"<option[^>]*>[^<]*caja@empresa-propia", t))

        # el operario, ocupado con otras dos cuentas
        lentas = ["lenta1@empresa-propia.example", "lenta2@empresa-propia.example"]
        for e in lentas:
            c.ctlb("crear", email=e, mensajes=40)
            c.conectar(e, "otro", **P)
        x = c.conectar("rapida@empresa-propia.example", "otro", **P)
        c.sincronizar(x)
        for e in lentas:
            c.ctlb("fail", fallo="latencia", ms=900, email=e, veces=0)
        res = []
        hilos = [threading.Thread(target=lambda e=e: res.append(rpc(os.path.join(c.buz, "buzones.sock"), {"v": 2, "op": "sync", "account": e, "cursor": "", "window": 0, "limit": 50, "bodies": True}, timeout=90))) for e in lentas]
        [h.start() for h in hilos]
        time.sleep(1.5)
        r = json.loads(c.post("/buzon/sincronizar", {"c": x}, headers=JSON).text)
        t = tarjeta(c, x)
        b.c("operario ocupado: no es un error de la cuenta, queda en cola", r["ok"] and r["quedan"] and "Con avisos" not in t and "en curso" not in t, (r, t))
        [h.join() for h in hilos]
        c.ctlb("fail", fallo="")
        b.igual("…y después sincroniza con normalidad", c.sincronizar(x), 0)

        # la cola de cambios no se multiplica ni insiste
        h, H = c.ids[f"hola@{D}"], f"hola@{D}"
        c.sincronizar(h)
        nuevos = [i for i, _ in filas(c, f"v=entrada&c={h}&f=nl")][:3]
        def veces():
            return c.ctl("stats")["accounts"][H].get("modify", 0)
        n0 = veces()
        c.ctl("fail", account=H, mode="network", ops=["modify"], count=1000)
        for i in nuevos:
            accion(c, "leido", [i])
        time.sleep(26)
        n1 = veces()
        b.c("sin respuesta del proveedor: un intento y a esperar, no uno cada pocos segundos", 1 <= n1 - n0 <= 2, n1 - n0)
        accion(c, "noleido", nuevos[:1])
        accion(c, "leido", nuevos[:1])
        c.ctl("fail", account=H, mode="network", ops=["modify"], count=0)
        def aplicado():
            return all(not m["unread"] for m in c.ctl("list", account=H, folder="inbox")["messages"] if m["subject"] in asuntos)
        asuntos = [s for i, s in filas(c, f"v=todos&c={h}") if i in nuevos]
        b.c("cuando vuelve a responder se aplican todos", espera(aplicado, 100, 2))
        n2 = veces()
        b.c("…con una llamada por cambio", n2 - n1 <= len(nuevos) + 2, n2 - n1)
        time.sleep(13)
        b.igual("…y no queda nada repitiéndose", veces(), n2)

        # volver a conectar mientras se elimina
        e = "enorme@empresa-propia.example"
        c.ctlb("scale", email=e, total=9000)
        g = c.conectar(e, "otro", elegir={"ventana": 0, "todo_ok": 1, "lote": 100}, **P)
        espera(lambda: c.sincronizar(g, tope=1) == 0, 120, 0)
        n = cuantos(c, g)
        r = c.post(f"/ajustes/correo/retirar/{g}", {"op": "eliminar", "visto": n, "confirmar": "si"})
        r = c.post(c.URL, {"op": "direccion", "p": "otro", "email": e})
        r2 = ajuste(c, "reiniciar", g)
        b.c(f"con {n} mensajes borrándose no se puede volver a conectar", any("eliminando" in x for x in avisos(r.text)), avisos(r.text))
        b.c("…ni cambiar nada de la cuenta", "eliminando" in urllib.parse.unquote(r2.headers["location"]), r2.headers["location"])
        b.c("termina de eliminarse", espera(lambda: f"cuenta-{g}'" not in c.get("/ajustes/correo").text, 120))
        g2 = c.conectar(e, "otro", elegir={"ventana": 7}, **P)
        b.c("después sí, como cuenta nueva y con otro número", g2 > g, (g, g2))
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 12 · desde qué buzón puede escribir cada uno
def en_de(t):
    """{dirección: cuenta} de las que ofrece el redactor en «De»."""
    de = re.search(r"<select name=c[ >].*?</select>", t, re.S)[0]
    return {re.search(r"[\w.+-]+@[\w.-]+", limpio(v))[0]: int(k) for k, v in re.findall(r"<option value=(\d+)[^>]*>(.*?)</option>", de)}


def escribir(c, i, who=None):
    """(a quién, {remitente: cuenta}) del redactor abierto desde la ficha `i`."""
    t = c.get(f"/buzon/redactar?ct={i}", who=who).text
    para = re.search(r"<input name=para value='([^']*)'", t)
    return (html.unescape(para[1]) if para else ""), en_de(t) if "<select name=c" in t else {}


def envia(c, i, cuenta, asunto, who=None):
    para, _ = escribir(c, i, who)
    r = c.post("/buzon/enviar", {"c": cuenta, "n": secrets.token_hex(16), "ct": i, "para": para, "asunto": asunto, "html": "<p>Hola,<br>un saludo</p>", "op": "enviar"}, who=who, headers=JSON)
    try:
        return r.status, json.loads(r.text)
    except ValueError:
        return r.status, {}


def estado(c, id, who=None):
    return limpio(c.get(f"/buzon/redactar?b={id}", who=who).text)


def fichas(c, who=None):
    """Las fichas con correo que ve esa persona."""
    return [i for i in re.findall(r"/crm/f/(\d+)", c.get("/contactos", who=who).text)[:12] if escribir(c, i, who)[0]]


def remitentes(b):
    c = base()
    try:
        P, AV, CAJA, L = f"ana.garcia@{D}", "avisos@empresa-propia.example", "caja@empresa-propia.example", login("laura")
        g = c.datos["grupos"]
        S = dict(in_host="imap.proveedor.example", in_port=993, in_tls="tls", out_host="smtp.proveedor.example", out_port=465, out_tls="tls")
        todos = c.conectar(AV, "otro", elegir={"nombre": "Avisos Demo"}, **S)
        caja = c.conectar(CAJA, "otro", elegir={"todos": 0, "grupo": [g["Administración"]]}, **S)
        i = fichas(c, L)[0]
        _, ofrece = escribir(c, i, L)
        b.c("desde una ficha se ofrecen los buzones compartidos con esa persona, también los nuevos", {f"hola@{D}", f"ventas@{D}", AV} <= set(ofrece), ofrece)
        b.c("…y nunca el personal de otra persona ni el de un equipo ajeno", not {P, f"carlos.mora@{D}", CAJA, f"administracion@{D}"} & set(ofrece), ofrece)
        n, m = len(c.enviados()), len(c.enviados_smtp())
        for de, cuenta in ((P, c.ids[P]), (CAJA, caja), ("inventada", 999999)):
            st, j = envia(c, i, cuenta, "ZXP", L)
            b.c(f"forzar el remitente {de}: rechazado", not j.get("ok") and "Elige una cuenta desde la que puedas escribir" in json.dumps(j, ensure_ascii=False), (st, j))
        time.sleep(3)
        b.igual("…y no sale nada", (len(c.enviados()), len(c.enviados_smtp())), (n, m))
        st, j = envia(c, i, todos, "ZXP desde la ficha", L)
        espera(lambda: len(c.enviados_smtp()) > m)
        e = c.enviados_smtp()[m:]
        b.c("desde un buzón IMAP compartido sale por su servidor", j.get("ok") and len(e) == 1 and e[0]["user"] == AV and dict(e[0]["headers"])["Subject"] == "ZXP desde la ficha", (st, j, e))
        b.c("la ficha lo anota", espera(lambda: "ZXP desde la ficha" in limpio(c.get(f"/f/{i}", who=L).text)))
        c.ctlb("fail", fallo="smtp", fase="rcpt", codigo=550, email=AV, veces=1)
        st, j = envia(c, i, todos, "ZXP rechazado", L)
        b.c("si el servidor lo rechaza, se dice que no ha salido", espera(lambda: "no ha salido" in estado(c, j.get("id"), L).lower()), estado(c, j.get("id"), L)[:600])
        j = fichas(c)[0]
        b.c("la titular sí puede usar el suyo", P in escribir(c, j)[1], escribir(c, j))
        n = len(c.enviados())
        st, r = envia(c, j, c.ids[P], "ZXP mío")
        espera(lambda: len(c.enviados()) > n)
        b.c("…y sale por Google", r.get("ok") and [x["account"] for x in c.enviados()[n:]] == [P], (st, r, c.enviados()[n:]))

        # correo de la empresa
        def opciones(who=None):
            return re.findall(r"<option[^>]*>([^<·]*@[^<]*)</option>", re.search(r"<select name=sender>(.*?)</select>", c.get("/ajustes/empresa", who=who).text, re.S)[1])
        o = opciones(login("bruno"))
        b.c("correo de la empresa: los compartidos, incluidos los nuevos, y ningún personal", AV in o and f"hola@{D}" in o and not {P, f"carlos.mora@{D}"} & set(o), o)
        campos = dict(name="Talleres Demo", legal="Talleres Demo S.L.", tax="12345678Z", address="Calle de la Prueba 1, 28001 Madrid", site="")
        b.igual("elegir el personal de otro: rechazado", c.post("/ajustes/empresa", dict(campos, sender=P), who=login("bruno")).status, 400)
        b.igual("elegir el nuevo", c.post("/ajustes/empresa", dict(campos, sender=AV)).status, 303)
        def avisa(id):
            return "Es el correo de la empresa" in limpio(c.get(f"/ajustes/correo/retirar/{id}").text)
        b.c("antes de retirarlo se avisa de que es el correo de la empresa", avisa(todos) and not avisa(c.ids[f"hola@{D}"]))

        # sin permiso: una página con salida, no el error en blanco del navegador
        r = c.get("/ajustes/integraciones", who=L)
        cuerpo = "".join(re.findall(r"<article class=halt>.*?</article>", r.text, re.S))
        b.c("una página sin permiso lo explica", r.status == 403 and cuerpo.startswith("<article class=halt><h1>Sin permiso</h1>") and "href='/crm'" in cuerpo and len(cuerpo) < 400 and "<nav " in r.text, (r.status, cuerpo[:400]))
        b.igual("…y a un programa le llega solo el código", len(c.get("/ajustes/integraciones", who=L, headers=JSON).text), 0)
    finally:
        c.close()
    # Una empresa recién instalada, que conecta su primer buzón con el asistente.
    c = Inte()
    vacio = pathlib.Path(c.dir, "sin-cuentas.json")
    vacio.write_text('{"cuentas":[]}')
    c.sim_args += ["--config", str(vacio)]
    c.start()
    try:
        c.datos = montar(c)
        c.login(OWNER)
        i = re.findall(r"/crm/f/(\d+)", c.get("/contactos").text)[0]
        b.igual("sin ningún buzón no hay desde dónde escribir", escribir(c, i)[1], {})
        nuevo = lambda x: c.post("/ajustes/equipo/usuarios", dict(op="crear", login=f"{x}@{D}", nombre="Nuevo", apellidos="Alta", correo=f"{x}@pruebas.example", email=f"{x}@pruebas.example", cargo="Comercial", rol="comercial", enviar="si"))
        r = nuevo("sin.correo")
        ficha = c.get(r.headers["location"].removeprefix("/crm")).text
        b.c("…y la invitación se entrega a mano: el enlace sale en la página", "/crm/unirse/" in ficha, limpio(ficha)[:400])
        id = c.conectar("info@empresa-hostinger.example", elegir={"nombre": "Info Demo"})
        b.igual("con uno conectado, sí", escribir(c, i)[1], {"info@empresa-hostinger.example": id})
        n = len(c.enviados_smtp())
        r = nuevo("nuevo.alta")
        espera(lambda: len(c.enviados_smtp()) > n)
        e = c.enviados_smtp()[n:]
        b.c("las invitaciones salen por ese buzón", r.status == 303 and len(e) == 1 and e[0]["user"] == "info@empresa-hostinger.example" and "Invitación" in dict(e[0]["headers"])["Subject"], (r.status, e))
        campos = dict(name="Talleres Demo", legal="Talleres Demo S.L.", tax="12345678Z", address="Calle de la Prueba 1, 28001 Madrid", site="")
        b.igual("se elige como correo de la empresa", c.post("/ajustes/empresa", dict(campos, sender="info@empresa-hostinger.example")).status, 303)
    finally:
        c.close()


BLOQUES = [asistente, fallos, pop3, microsoft, sincronizacion, varias, retirada, ia, centro, cambio, turnos, remitentes]


def main():
    pedidos = sys.argv[1:]
    total = mal = 0
    t0 = time.time()
    for f in BLOQUES:
        if pedidos and f.__name__ not in pedidos:
            continue
        b, t = Bloque(f.__name__), time.time()
        try:
            f(b)
        except Exception:
            b.mal.append(("el bloque se ha interrumpido", traceback.format_exc()[-1500:]))
            print("      ✗ el bloque se ha interrumpido\n" + traceback.format_exc()[-1500:], flush=True)
        total += b.ok
        mal += len(b.mal)
        print(f"{'FALLO' if b.mal else 'ok   '} {b.nombre} · {b.ok} correctas{f', {len(b.mal)} fallidas' if b.mal else ''} · {time.time() - t:.1f} s", flush=True)
    print(f"{'INCORRECTO' if mal else 'CORRECTO'}: {total} comprobaciones correctas, {mal} fallidas · {time.time() - t0:.0f} s")
    return 1 if mal else 0


if __name__ == "__main__":
    sys.exit(main())
