#!/usr/bin/env python3
"""Pruebas funcionales del correo: acciones, sincronización, redactor y envío, integración
con el CRM, cuentas y OAuth simulado, IA y clasificación.

    BIN=/ruta/mostrador python3 -B tests/correo/prueba_envio.py [filtro]

Cada bloque levanta su propia instancia aislada del CRM con el simulador de proveedores
(`arnes.Correo`). Todo es ficticio y local: sockets Unix dentro de un directorio temporal;
los «envíos» solo se anotan en `enviados.jsonl`. No se usa la red ni se envía correo real.

Salida: una línea por bloque (`ok    nombre · N comprobaciones · T s` o `FALLO nombre` con
el detalle de cada comprobación fallida, marcada con ✗) y un resumen final
(`CORRECTO|FALLOS: X comprobaciones correctas, Y fallidas`). Las líneas con «·» bajo un bloque
son observaciones: algo que no se ha podido ejercitar o un comportamiento que conviene conocer,
no un fallo. Código de salida 0 solo si todo pasa. `filtro` es una subcadena del nombre del
bloque (p. ej. `3-` o `3-reinicio`). `HILOS=1` ejecuta los bloques en serie (por defecto, tres
a la vez; la batería completa tarda unos tres minutos).

Bloques:
  1-acciones-imap, 1-acciones-google ............. acciones sobre mensajes, locales y sincronizadas
  2-sincronizacion, 2-sinc-opciones-y-reinicio,
  2-sinc-automatica ............................... sincronización, fallos del proveedor, cursor, automática
  3-redactor, 3-envio-unico, 3-respuestas-y-reenvio,
  3-fallos-de-envio, 3-reinicio-con-envios,
  3-permisos-del-redactor ......................... redactor y envío (un solo envío, pase lo que pase)
  4-integracion-crm ............................... panel contextual, leads, tareas, notas, vínculos
  5-cuentas-acceso-oauth, 5-oauth-permiso-ampliado  cuentas, buzones personales, OAuth simulado
  6-ia-y-clasificacion ............................ IA apagada por defecto y sus llaves; reglas

Una comprobación que falla por un defecto del producto se deja fallando: no se rebaja.
"""
import base64, concurrent.futures, contextlib, datetime, hashlib, html, json, os, pathlib, re, socket, subprocess, sys, threading, time, traceback, urllib.parse, uuid, zoneinfo

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
from arnes import Correo, JSON, D, OWNER, login  # noqa: E402
from crm import ORIGIN, _Conn  # noqa: E402

HOLA, VENTAS, ADMIN, ANA, CARLOS = f"hola@{D}", f"ventas@{D}", f"administracion@{D}", f"ana.garcia@{D}", f"carlos.mora@{D}"
VISTAS = ("entrada", "enviados", "archivados", "spam", "papelera", "borradores")
MADRID = zoneinfo.ZoneInfo("Europe/Madrid")      # la instancia de pruebas corre con TZ=Europe/Madrid
PDF = b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n"


# ─────────────────────────────────────────────────────────────── marco de comprobaciones
class Bloque:
    def __init__(self, nombre):
        self.nombre, self.bien, self.fallos, self.notas = nombre, 0, [], []

    def c(self, nombre, cond, detalle=""):
        """Una comprobación con nombre. Devuelve si pasó."""
        if cond:
            self.bien += 1
        else:
            self.fallos.append((nombre, re.sub(r"\s+", " ", str(detalle))[:700]))
        return bool(cond)

    def igual(self, nombre, obtenido, esperado):
        return self.c(nombre, obtenido == esperado, f"esperado {esperado!r}, obtenido {obtenido!r}")

    def nota(self, texto):
        self.notas.append(texto)


@contextlib.contextmanager
def instancia(b, prepara=None, **kw):
    """Instancia aislada del CRM con su simulador, ya preparada (`preparar(**prepara)`).

    El arnés da por arrancado el servicio en cuanto existe su socket; con la máquina cargada
    (varios bloques a la vez) a veces aún no acepta conexiones y el arranque falla con
    «Connection refused». Solo el ARRANQUE se reintenta, y se anota; un fallo de conexión
    posterior (por ejemplo, si el CRM se cayera a mitad de bloque) no se reintenta ni se oculta."""
    ultimo = None
    for intento in range(3):
        c = Correo(**kw)
        try:
            c.start()
            c.preparar(**(prepara or {}))
        except OSError as e:
            ultimo = e
            b.nota(f"el arranque de la instancia falló ({type(e).__name__}) y se repitió: es una carrera del arnés con la máquina cargada, no del producto")
            try:
                c.close()
            except Exception:
                pass
            time.sleep(1 + 2 * intento)
            continue
        try:
            yield c
        finally:
            c.close()
        return
    raise ultimo


def L(quien):
    return quien if "@" in quien else login(quien)


def espera(f, tope=15.0, paso=0.25):
    """Repite `f` hasta que devuelva algo cierto o pase `tope` (segundos). Devuelve lo último."""
    fin = time.time() + tope
    while True:
        v = f()
        if v or time.time() >= fin:
            return v
        time.sleep(paso)


def limpio(s):
    """Texto legible de un trozo de HTML."""
    s = re.sub(r"(?s)<(svg|style|script)\b.*?</\1>", " ", s)
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"(?s)<[^>]+>", " ", s))).strip()


def aviso(r):
    """Texto del aviso que viaja en la redirección (…?aviso=…)."""
    m = re.search(r"[?&]aviso=([^&#]*)", r.headers.get("location", ""))
    return urllib.parse.unquote(m.group(1)) if m else ""


# ─────────────────────────────────────────────────────────────── cliente
def pide(c, metodo, ruta, datos=None, who="ana", js=False, hilos=False, ctype=None, crudo=None):
    """Petición como `who`. Por defecto la bandeja NO agrupa por conversaciones (cookie
    `mos_correo=cm`), para actuar y listar mensaje a mensaje; `hilos=True` usa la vista normal."""
    w = L(who)
    h = {}
    if not hilos:
        h["cookie"] = c.sessions.get(w, "") + "; mos_correo=cm"
    if js:
        h["accept"] = "application/json"
    if isinstance(datos, dict):
        datos = list(datos.items())
    for intento in range(6):
        try:
            if metodo == "GET":
                return c.get(ruta, who=w, headers=h)
            if crudo is not None:
                return c.req("POST", ruta, crudo, ctype, who=w, headers=h)
            return c.post(ruta, datos or [], who=w, headers=h)
        except (BrokenPipeError, ConnectionResetError):
            # Cuando el servidor rechaza por permisos responde y cierra sin leer el cuerpo; el
            # cliente del arnés, que manda cabeceras y cuerpo por separado, a veces se queda con
            # la tubería rota. La petición no llegó a procesarse: se repite.
            if intento == 5:
                raise
            time.sleep(0.05)


def J(r):
    try:
        return json.loads(r.text)
    except ValueError:
        return {}


def filas(c, cuenta=0, vista="todos", who="ana", **filtros):
    """Filas de la bandeja (mensaje a mensaje) de una vista, con todas sus páginas."""
    out, p = [], 0
    while True:
        q = urllib.parse.urlencode(dict(v=vista, c=cuenta, p=p, **filtros))
        r = pide(c, "GET", "/buzon/lista?" + q, who=who)
        if r.status != 200:
            return out
        total = int((re.search(r"data-total=(\d+)", r.text) or [0, 0])[1])
        trozos = re.findall(r"<li class='mrow([^']*)' data-id=(\d+) data-t=(\d+)>(.*?)</li>", r.text, re.S)
        for clases, id, hilo, cuerpo in trozos:
            cat = re.search(r"<i class='mtag cat( sug)?'[^>]*>([^<]*)</i>", cuerpo)
            out.append({
                "id": int(id), "hilo": int(hilo), "carpeta": vista, "noleido": " un" in clases,
                "destacado": "aria-pressed=true" in cuerpo,
                "asunto": html.unescape((re.search(r"<span class=msub>(.*?)</span>", cuerpo, re.S) or [0, ""])[1]),
                "de": limpio((re.search(r"<span class=mfrom>(.*?)</span>", cuerpo, re.S) or [0, ""])[1]),
                "marcas": [limpio(x) for x in re.findall(r"<i class='?mtag[^>]*>(.*?)</i>", cuerpo, re.S)],
                "cat": html.unescape(cat.group(2)) if cat else "", "sugerida": bool(cat and cat.group(1)),
                "solo_crm": "Solo CRM" in cuerpo,
                "asignado": html.unescape((re.search(r"title='Asignado a ([^']*)'", cuerpo) or [0, ""])[1]),
            })
        p += 50
        if p >= total or not trozos:
            return out


def inventario(c, cuenta, who="ana"):
    """Todos los mensajes de una cuenta que `who` ve, en cualquier carpeta: {id: fila}."""
    return {f["id"]: f for v in VISTAS for f in filas(c, cuenta, v, who)}


def busca(c, cuenta, asunto, who="ana"):
    """Filas (en cualquier carpeta) cuyo asunto es exactamente `asunto`. La vista de entrada
    con filtro busca en todo el correo, así que la entrada se deduce de «todos»."""
    out, vistos = [], set()
    for v in VISTAS[1:]:
        for f in filas(c, cuenta, v, who, asunto=asunto):
            if f["asunto"] == asunto:
                out.append(f)
                vistos.add(f["id"])
    for f in filas(c, cuenta, "todos", who, asunto=asunto):
        if f["asunto"] == asunto and f["id"] not in vistos:
            out.append(dict(f, carpeta="entrada"))
    return out


def uno(c, cuenta, asunto, who="ana"):
    """La única fila con ese asunto, o None si no hay exactamente una."""
    r = busca(c, cuenta, asunto, who)
    return r[0] if len(r) == 1 else None


def cuerpo(c, id, who="ana"):
    """Cuerpo del mensaje SIN marcarlo como leído (`parcial=2`): (estado HTTP, html)."""
    r = pide(c, "GET", f"/buzon/m/{id}?parcial=2", who=who)
    return r.status, r.text


def marcas(c, id, who="ana"):
    """Marcas de estado del mensaje abierto: {'No leído', 'Destacado', 'Respondido', 'Papelera'…}."""
    st, t = cuerpo(c, id, who)
    m = re.search(r"<dt>Estado<dd>(.*?)</dl>", t, re.S)
    return set(limpio(x) for x in re.findall(r"<i class=mtag>(.*?)</i>", m.group(1))) if m else set()


def panel(c, id, who="ana"):
    """Panel completo del mensaje (acciones + ficha). OJO: abrirlo lo marca como leído."""
    return pide(c, "GET", f"/buzon/m/{id}?parcial=1", who=who)


def accion(c, op, ids, who="ana", hilos=False, **extra):
    """POST /buzon/accion en JSON. Devuelve (estado HTTP, respuesta)."""
    datos = [("op", op)] + [("ids", i) for i in ids] + list(extra.items())
    r = pide(c, "POST", "/buzon/accion", datos, who=who, js=True, hilos=hilos)
    return r.status, J(r)


def sinc1(c, cuenta, who="ana"):
    """Una sola petición de «Sincronizar ahora» (JSON)."""
    r = pide(c, "POST", "/buzon/sincronizar", {"c": cuenta}, who=who, js=True)
    return r.status, J(r)


def registro(c):
    """Apuntes del registro de actividad, leídos de la copia de seguridad (como tests/permisos/marco.py)."""
    r = subprocess.run([c.exe, "snapshot"], env=c.env(), capture_output=True, timeout=120)
    if r.returncode != 0:
        raise RuntimeError("la copia de seguridad falla: " + r.stderr.decode("utf-8", "replace")[-300:])
    lineas = [l for l in r.stdout.split(b"\n") if l]
    cab = json.loads(lineas[0])
    n = cab.get("audit", 0)
    fin = len(lineas) - sum((cab.get("mail") or {}).values())      # las líneas del correo van detrás del registro
    return cab, ([json.loads(l) for l in lineas[fin - n:fin]] if n else [])


def apunte(c, accion_, **campos):
    """Último apunte del registro con esa acción y esos campos (subcadenas)."""
    for e in reversed(registro(c)[1]):
        if e.get("action") == accion_ and all(str(v) in str(e.get(k, "")) for k, v in campos.items()):
            return e
    return None


def fichas(c):
    return registro(c)[0]["contacts"]


def empresa(c, undo=10, firma="", ai=False, ai_gmail=False, max_send=15, who="ana"):
    """Ajustes de correo de la empresa."""
    datos = [("op", "empresa"), ("undo", undo), ("max_send", max_send), ("max_att", 20), ("cache", 512), ("firma", firma)]
    datos += [("ai", "1")] if ai else []
    datos += [("ai_gmail", "1")] if ai_gmail else []
    return pide(c, "POST", "/ajustes/correo", datos, who=who)


def tarjetas(c, who="ana"):
    """Tarjetas de cuenta de /ajustes/correo: {dirección: texto}. (La página redescubre cuentas.)"""
    t = pide(c, "GET", "/ajustes/correo", who=who).text
    return {html.unescape(m.group(1)): limpio(m.group(0)) for m in re.finditer(r"<article class=macct[^>]*><header>(?:<span class='?logo.*?</span>)?<h3>([^<]+)</h3>.*?</article>", t, re.S)}


# ─────────────────────────────────────────────────────────────── simulador
def entrega(c, cuenta, asunto, de=("Remitente de prueba", "remitente@pruebas-zx.example"), texto="Mensaje de prueba inyectado por la batería funcional.", **campos):
    """Hace llegar un mensaje al buzón simulado. Devuelve {pid, mid, thread…}."""
    m = dict({"subject": asunto, "from": {"n": de[0], "a": de[1]}, "text": texto}, **campos)
    r = c.ctl("deliver", account=cuenta, message=m)
    assert r.get("ok"), f"deliver: {r}"
    return r


def sim(c, cuenta, asunto=None):
    """Mensajes del buzón simulado (todos, o los de un asunto)."""
    ms = c.ctl("list", account=cuenta)["messages"]
    return ms if asunto is None else [m for m in ms if m["subject"] == asunto]


def sim1(c, cuenta, asunto):
    ms = sim(c, cuenta, asunto)
    return ms[0] if len(ms) == 1 else {}


def llamadas(c, cuenta, op):
    """Veces que el CRM ha pedido `op` al proveedor para esa cuenta."""
    return c.ctl("stats")["accounts"][cuenta].get(op, 0)


def fallo(c, cuenta, modo, ops, **campos):
    r = c.ctl("fail", account=cuenta, mode=modo, ops=list(ops), **campos)
    assert r.get("ok"), f"fail: {r}"


# ═══════════════════════════════════════════════════════════════ 1 · ACCIONES SOBRE MENSAJES
def acciones_imap(b):
    """IMAP: marcas y movimientos llegan al proveedor; archivar sin carpeta es local;
    categoría, etiquetas y asignación son del CRM; deshacer; nada se elimina."""
    with instancia(b, sim=["--sent-delay", "0.2"]) as c:
        H, V = c.ids[HOLA], c.ids[VENTAS]
        antes_h, antes_v = len(sim(c, HOLA)), len(sim(c, VENTAS))
        A = {k: f"ZX-H{k} accion" for k in range(1, 11)}
        for k in range(1, 9):
            entrega(c, HOLA, A[k], unread=k != 7, starred=k == 7)
        raiz = entrega(c, HOLA, A[9], mid="zx-h9-raiz@pruebas-zx.example")
        entrega(c, HOLA, A[10], irt=raiz["mid"])
        entrega(c, VENTAS, "ZX-V1 accion")
        b.igual("IMAP: los 10 mensajes entregados entran al sincronizar", c.sincronizar(H), 10)
        c.sincronizar(V)
        fila = lambda k: uno(c, H, A[k]) or {}
        ids = {k: fila(k).get("id") for k in A}
        b.c("cada mensaje entregado aparece una sola vez en el CRM", all(ids.values()), ids)
        v1 = (uno(c, V, "ZX-V1 accion") or {}).get("id")
        mod_v = llamadas(c, VENTAS, "modify")

        # ── Ronda 1: acciones sincronizadas y locales ──
        st, r = accion(c, "leido", [ids[1]])
        b.c("leído (IMAP): se aplica y NO se anuncia como local", st == 200 and r.get("ok") and r.get("n") == 1 and r.get("local") is False, r)
        b.c("leído: la respuesta ofrece deshacer", r.get("deshacer") is True, r)
        st, r = accion(c, "destacar", [ids[2]])
        b.c("destacar (IMAP): sincronizado", r.get("ok") and r.get("local") is False, r)
        st, r = accion(c, "papelera", [ids[3]])
        b.c("papelera (IMAP): sincronizado", r.get("ok") and r.get("local") is False, r)
        st, r = accion(c, "spam", [ids[4]])
        b.c("spam (IMAP con carpeta de spam): sincronizado", r.get("ok") and r.get("local") is False, r)
        st, r = accion(c, "archivar", [ids[5]])
        b.c("archivar en IMAP sin carpeta de archivo: la respuesta lo declara local", r.get("ok") and r.get("local") is True and "solo en el CRM" in r.get("texto", ""), r)
        st, r = accion(c, "leido", [ids[6], ids[8]])
        b.c("selección múltiple (ids repetido): 2 mensajes marcados de una vez", r.get("ok") and r.get("n") == 2, r)
        st, r = accion(c, "spam", [v1])
        b.c("spam en IMAP SIN carpeta de spam (ventas@): se declara local", r.get("ok") and r.get("local") is True and "solo en el CRM" in r.get("texto", ""), r)
        b.c("CRM tras la ronda 1: H1 leído, H2 destacado", fila(1).get("noleido") is False and fila(2).get("destacado") is True, (fila(1), fila(2)))
        b.c("CRM: H3 en la papelera, H4 en spam, H5 en archivados", (fila(3).get("carpeta"), fila(4).get("carpeta"), fila(5).get("carpeta")) == ("papelera", "spam", "archivados"), (fila(3), fila(4), fila(5)))
        b.c("CRM: el mensaje abierto enseña la marca «Papelera»", "Papelera" in marcas(c, ids[3]), marcas(c, ids[3]))
        b.c("las filas con un cambio local en IMAP (archivo sin carpeta en hola@, spam sin carpeta en ventas@) se muestran como «Solo CRM»",
            fila(5).get("solo_crm") is True and (uno(c, V, "ZX-V1 accion") or {}).get("solo_crm") is True, (fila(5), uno(c, V, "ZX-V1 accion")))
        ok = espera(lambda: sim1(c, HOLA, A[1]).get("unread") is False and sim1(c, HOLA, A[2]).get("starred") is True
                    and sim1(c, HOLA, A[3]).get("folder") == "trash" and sim1(c, HOLA, A[4]).get("folder") == "spam"
                    and sim1(c, HOLA, A[6]).get("unread") is False and sim1(c, HOLA, A[8]).get("unread") is False)
        b.c("proveedor (IMAP): leído, destacado, papelera, spam y el marcado múltiple llegan al buzón real", ok,
            {k: sim1(c, HOLA, A[k]) for k in (1, 2, 3, 4, 6, 8)})
        b.c("proveedor: el archivado local NO mueve el mensaje (sigue en INBOX; no se simula una carpeta)", sim1(c, HOLA, A[5]).get("path") == "INBOX", sim1(c, HOLA, A[5]))
        b.c("proveedor: spam local en ventas@ no llama a modify ni mueve nada", llamadas(c, VENTAS, "modify") == mod_v and sim1(c, VENTAS, "ZX-V1 accion").get("folder") == "inbox", sim1(c, VENTAS, "ZX-V1 accion"))
        b.c("CRM: ventas@ enseña el mensaje en spam", (uno(c, V, "ZX-V1 accion") or {}).get("carpeta") == "spam", uno(c, V, "ZX-V1 accion"))
        b.igual("sincronizar tras mover: no entra nada nuevo ni se duplica", c.sincronizar(H), 0)
        b.c("tras sincronizar, cada mensaje sigue una sola vez y donde se dejó (papelera, spam, archivados)",
            (fila(3).get("carpeta"), fila(4).get("carpeta"), fila(5).get("carpeta")) == ("papelera", "spam", "archivados"), (busca(c, H, A[3]), busca(c, H, A[4]), busca(c, H, A[5])))

        # ── Cambios que solo son del CRM: categoría, etiquetas, asignación ──
        mod_h = llamadas(c, HOLA, "modify")
        st, r = accion(c, "categoria", [ids[2]], cat="factura")
        b.c("categoría: se aplica", r.get("ok") and r.get("n") == 1, r)
        b.c("categoría puesta a mano: queda confirmada (no «sugerida»)", fila(2).get("cat") == "Factura recibida" and fila(2).get("sugerida") is False, fila(2))
        st, r = accion(c, "categoria", [ids[2]], cat="inventada")
        b.c("categoría inexistente: no cambia nada", r.get("n") == 0 and fila(2).get("cat") == "Factura recibida", r)
        st, r = accion(c, "etiquetar", [ids[2], ids[6]], etiqueta="zx-urgente")
        b.c("etiquetar en bloque: 2 mensajes", r.get("n") == 2, r)
        b.igual("el filtro por etiqueta devuelve exactamente los etiquetados", sorted(f["id"] for f in filas(c, H, "todos", et="zx-urgente")), sorted([ids[2], ids[6]]))
        st, r = accion(c, "quitar", [ids[6]], quitar="zx-urgente")
        b.igual("quitar etiqueta: solo queda en el otro mensaje", [f["id"] for f in filas(c, H, "todos", et="zx-urgente")], [ids[2]])
        st, r = accion(c, "asignar", [ids[2]], persona=login("javi"))
        b.c("asignar: la fila enseña a quién", r.get("n") == 1 and fila(2).get("asignado") == "Javi Roca", fila(2))
        b.c("asignar queda en el registro de actividad", apunte(c, "correo_asignar", after=login("javi")) is not None)
        st, r = accion(c, "asignar", [ids[2]], persona="nadie@fuera.example")
        b.c("asignar a alguien que no es del equipo: se rechaza", r.get("n") == 0 and fila(2).get("asignado") == "Javi Roca", r)
        b.igual("categoría, etiquetas y asignación no llaman al proveedor", llamadas(c, HOLA, "modify"), mod_h)

        # ── Ronda 2: lo contrario ──
        accion(c, "noleido", [ids[1]])
        accion(c, "nodestacar", [ids[2]])
        st, r3 = accion(c, "recuperar", [ids[3]])
        st, r4 = accion(c, "recuperar", [ids[4]])
        st, r5 = accion(c, "recuperar", [ids[5]])
        b.c("recuperar de papelera, spam y archivo: se aplica", all(x.get("n") == 1 for x in (r3, r4, r5)), (r3, r4, r5))
        b.c("CRM tras la ronda 2: todo vuelve a la entrada; H1 no leído, H2 sin destacar",
            all(fila(k).get("carpeta") == "entrada" for k in (3, 4, 5)) and fila(1).get("noleido") is True and fila(2).get("destacado") is False, [fila(k) for k in (1, 2, 3, 4, 5)])
        ok = espera(lambda: sim1(c, HOLA, A[1]).get("unread") is True and sim1(c, HOLA, A[2]).get("starred") is False
                    and sim1(c, HOLA, A[3]).get("folder") == "inbox" and sim1(c, HOLA, A[4]).get("folder") == "inbox")
        b.c("proveedor: no leído, quitar destacado y recuperar (papelera y spam → entrada) llegan al buzón", ok, {k: sim1(c, HOLA, A[k]) for k in (1, 2, 3, 4)})

        # ── Conversaciones: con la bandeja agrupada, la acción alcanza a toda la conversación ──
        st, r = accion(c, "papelera", [ids[10]], hilos=True)
        b.c("bandeja agrupada: enviar un mensaje a la papelera arrastra su conversación (2 mensajes)", r.get("n") == 2 and fila(9).get("carpeta") == "papelera" and fila(10).get("carpeta") == "papelera", (r, fila(9), fila(10)))

        # ── Deshacer: estado exacto, también en el proveedor ──
        st, r = accion(c, "papelera", [ids[6], ids[7]])
        b.c("papelera en bloque (H6 leído, H7 leído y destacado)", r.get("n") == 2 and r.get("deshacer") is True, r)
        ok = espera(lambda: sim1(c, HOLA, A[6]).get("folder") == "trash" and sim1(c, HOLA, A[7]).get("folder") == "trash" and sim1(c, HOLA, A[9]).get("folder") == "trash")
        b.c("proveedor: los dos mensajes (y la conversación anterior) están en la papelera del buzón", ok, (sim1(c, HOLA, A[6]), sim1(c, HOLA, A[7]), sim1(c, HOLA, A[9])))
        st, r = accion(c, "deshacer", [])
        b.c("deshacer: devuelve los 2 mensajes", st == 200 and r.get("n") == 2, r)
        f6, f7 = fila(6), fila(7)
        b.c("deshacer restaura el estado exacto en el CRM (entrada; H6 leído sin destacar; H7 leído y destacado)",
            f6.get("carpeta") == "entrada" and f7.get("carpeta") == "entrada" and not f6.get("noleido") and not f6.get("destacado") and not f7.get("noleido") and f7.get("destacado") is True, (f6, f7))
        st, r = accion(c, "deshacer", [])
        b.c("un segundo deshacer no encuentra nada que deshacer", r.get("n") == 0, r)
        ok = espera(lambda: sim1(c, HOLA, A[6]).get("folder") == "inbox" and sim1(c, HOLA, A[7]).get("folder") == "inbox")
        s7 = sim1(c, HOLA, A[7])
        b.c("deshacer también restaura el proveedor (de la papelera a la entrada, con sus marcas)", ok and s7.get("starred") is True and s7.get("unread") is False, (sim1(c, HOLA, A[6]), s7))
        # Deshacer antes de que el cambio haya salido hacia el proveedor.
        accion(c, "destacar", [ids[8]])
        st, r = accion(c, "deshacer", [])
        b.c("deshacer inmediato de «destacar»", r.get("n") == 1 and fila(8).get("destacado") is False, (r, fila(8)))
        time.sleep(7.5)                      # un ciclo completo de la cola de cambios
        b.c("proveedor: tras vaciarse la cola, el destacado deshecho no queda puesto", sim1(c, HOLA, A[8]).get("starred") is False, sim1(c, HOLA, A[8]))
        b.igual("sincronizar al final: nada nuevo, nada duplicado", c.sincronizar(H), 0)
        b.c("tras deshacer y sincronizar, H6 y H7 siguen una sola vez en la entrada", fila(6).get("carpeta") == "entrada" and fila(7).get("carpeta") == "entrada", (busca(c, H, A[6]), busca(c, H, A[7])))

        # ── No existe la eliminación definitiva ──
        cods = {op: accion(c, op, [ids[1]])[0] for op in ("eliminar", "borrar", "delete", "vaciar", "purgar")}
        b.c("no hay operación de eliminación definitiva (400 a eliminar/borrar/delete/vaciar/purgar)", set(cods.values()) == {400}, cods)
        b.igual("el buzón de hola@ conserva todos sus mensajes en el proveedor (los de antes + 10 entregados)", len(sim(c, HOLA)), antes_h + 10)
        b.igual("el buzón de ventas@ conserva todos sus mensajes en el proveedor", len(sim(c, VENTAS)), antes_v + 1)

        # ── Permisos ──
        st, r = accion(c, "leido", [ids[1]], who="laura")
        b.c("quien no ve el buzón (laura, sin permiso de bandeja) no puede actuar sobre sus mensajes", r.get("n", 0) == 0 and fila(1).get("noleido") is True, (st, r))
        st, r = accion(c, "papelera", [ids[1]], who="nora")
        b.c("solo lectura (nora): 403 al actuar", st == 403, st)


def acciones_google(b):
    """Gmail sin gmail.modify: todo queda solo en el CRM y se indica; con gmail.modify se sincroniza."""
    with instancia(b, sim=["--sent-delay", "0.2"]) as c:
        G, AD, CM = c.ids[ANA], c.ids[ADMIN], c.ids[CARLOS]
        antes_g, antes_a = len(sim(c, ANA)), len(sim(c, ADMIN))
        NG = {k: f"ZX-G{k} accion" for k in range(1, 7)}
        NA = {k: f"ZX-A{k} accion" for k in range(1, 7)}
        for k in NG:
            entrega(c, ANA, NG[k])
            entrega(c, ADMIN, NA[k])
        entrega(c, CARLOS, "ZX-C1 accion")
        c.sincronizar(G)
        c.sincronizar(AD)
        c.sincronizar(CM, who=login("carlos"))
        fg = lambda k: uno(c, G, NG[k]) or {}
        fa = lambda k: uno(c, AD, NA[k]) or {}
        g = {k: fg(k).get("id") for k in NG}
        a = {k: fa(k).get("id") for k in NA}
        b.c("los mensajes entregados a las dos cuentas de Google aparecen una sola vez", all(g.values()) and all(a.values()), (g, a))
        mod_g = llamadas(c, ANA, "modify")

        res = {op: accion(c, op, [g[k]])[1] for op, k in (("leido", 1), ("destacar", 2), ("archivar", 3), ("papelera", 4), ("spam", 5))}
        b.c("Gmail sin gmail.modify: leído, destacar, archivar, papelera y spam se aplican en el CRM", all(r.get("ok") and r.get("n") == 1 for r in res.values()), res)
        b.c("Gmail sin gmail.modify: cada respuesta declara el cambio como local («solo en el CRM»)", all(r.get("local") is True and "solo en el CRM" in r.get("texto", "") for r in res.values()), res)
        resa = {op: accion(c, op, [a[k]])[1] for op, k in (("leido", 1), ("destacar", 2), ("archivar", 3), ("papelera", 4), ("spam", 5))}
        b.c("Gmail con gmail.modify (administracion@): las mismas acciones NO se declaran locales", all(r.get("ok") and r.get("local") is False for r in resa.values()), resa)
        ok = espera(lambda: sim1(c, ADMIN, NA[1]).get("unread") is False and sim1(c, ADMIN, NA[2]).get("starred") is True and sim1(c, ADMIN, NA[3]).get("folder") == "archive"
                    and sim1(c, ADMIN, NA[4]).get("folder") == "trash" and sim1(c, ADMIN, NA[5]).get("folder") == "spam")
        b.c("proveedor (Gmail con gmail.modify): leído, destacado, archivo, papelera y spam llegan a Gmail", ok, {k: sim1(c, ADMIN, NA[k]) for k in range(1, 6)})
        time.sleep(1.0)
        b.igual("proveedor (Gmail sin gmail.modify): el CRM no llama a modify ni una vez", llamadas(c, ANA, "modify"), mod_g)
        sg = {k: sim1(c, ANA, NG[k]) for k in range(1, 6)}
        b.c("proveedor (Gmail sin gmail.modify): los mensajes siguen intactos en Gmail (no leídos, sin destacar, en la entrada)",
            all(m.get("unread") is True and m.get("starred") is False and m.get("folder") == "inbox" for m in sg.values()), sg)
        b.c("CRM: G1 leído, G2 destacado, G3 archivado, G4 en la papelera, G5 en spam",
            fg(1).get("noleido") is False and fg(2).get("destacado") is True and (fg(3).get("carpeta"), fg(4).get("carpeta"), fg(5).get("carpeta")) == ("archivados", "papelera", "spam"), [fg(k) for k in range(1, 6)])
        b.c("CRM: las filas movidas en local llevan la marca «Solo CRM»", all(fg(k).get("solo_crm") for k in (3, 4, 5)), [fg(k) for k in (3, 4, 5)])
        b.c("CRM: con gmail.modify las filas movidas NO llevan «Solo CRM»", not any(fa(k).get("solo_crm") for k in (3, 4, 5)), [fa(k) for k in (3, 4, 5)])
        p = panel(c, g[6]).text
        b.c("el mensaje abierto avisa de que en esa cuenta los cambios se guardan solo en el CRM y por qué (gmail.modify)",
            "estos cambios se guardan solo en el CRM" in p and "gmail.modify" in p, limpio(p)[-600:])
        b.c("abrir un mensaje lo marca leído en el CRM pero, sin gmail.modify, no en Gmail", fg(6).get("noleido") is False and sim1(c, ANA, NG[6]).get("unread") is True and llamadas(c, ANA, "modify") == mod_g, (fg(6), sim1(c, ANA, NG[6])))
        pa = panel(c, a[6]).text
        b.c("con gmail.modify el mensaje abierto NO enseña el aviso de «solo en el CRM»", "se guardan solo en el CRM" not in pa)
        t3 = limpio(pide(c, "GET", f"/ajustes/correo/cuenta/{G}").text)
        t5 = limpio(pide(c, "GET", f"/ajustes/correo/cuenta/{AD}").text)
        b.c("ajustes de la cuenta sin gmail.modify: «Solo en el CRM» y que hace falta el permiso adicional", "Marcar como leído y destacar Solo en el CRM" in t3 and "Requiere volver a autorizar con el permiso gmail.modify" in t3, t3[:900])
        b.c("ajustes de la cuenta con gmail.modify: «Sincronizado con el proveedor»", "Marcar como leído y destacar Sincronizado con el proveedor" in t5 and "Papelera Sincronizado con el proveedor" in t5, t5[:900])

        # Un cambio desde otro cliente no pisa lo fijado en el CRM.
        c.ctl("flag", account=ANA, pid=sim1(c, ANA, NG[3])["pid"], starred=True)
        b.igual("sincronizar la cuenta sin gmail.modify: nada nuevo", c.sincronizar(G), 0)
        b.c("lo archivado solo en el CRM sigue archivado tras sincronizar, y recoge el destacado hecho desde otro cliente", fg(3).get("carpeta") == "archivados" and fg(3).get("destacado") is True, busca(c, G, NG[3]))
        b.c("lo enviado a papelera/spam solo en el CRM sigue ahí tras sincronizar", (fg(4).get("carpeta"), fg(5).get("carpeta")) == ("papelera", "spam"), (fg(4), fg(5)))

        # Ronda 2 con gmail.modify + deshacer (cada persona tiene su propio deshacer).
        accion(c, "noleido", [a[1]])
        accion(c, "nodestacar", [a[2]])
        for k in (3, 4, 5):
            accion(c, "recuperar", [a[k]])
        st, r = accion(c, "papelera", [a[6]], who="bruno")
        b.c("bruno (Administración) envía A6 a la papelera", r.get("n") == 1, r)
        ok = espera(lambda: sim1(c, ADMIN, NA[1]).get("unread") is True and sim1(c, ADMIN, NA[2]).get("starred") is False
                    and all(sim1(c, ADMIN, NA[k]).get("folder") == "inbox" for k in (3, 4, 5)) and sim1(c, ADMIN, NA[6]).get("folder") == "trash")
        b.c("proveedor (Gmail con gmail.modify): no leído, quitar destacado, recuperar ×3 y la papelera de bruno llegan a Gmail", ok, {k: sim1(c, ADMIN, NA[k]) for k in NA})
        st, r = accion(c, "deshacer", [], who="bruno")
        b.c("bruno deshace: A6 vuelve a la entrada en el CRM", r.get("n") == 1 and fa(6).get("carpeta") == "entrada", (r, fa(6)))
        b.c("proveedor: el deshacer de bruno devuelve A6 a la entrada de Gmail", espera(lambda: sim1(c, ADMIN, NA[6]).get("folder") == "inbox"), sim1(c, ADMIN, NA[6]))
        # Deshacer un cambio local.
        st, r = accion(c, "papelera", [g[1]])
        st, r = accion(c, "deshacer", [])
        b.c("deshacer un cambio local (Gmail sin gmail.modify): G1 vuelve a la entrada, leído como estaba", r.get("n") == 1 and fg(1).get("carpeta") == "entrada" and fg(1).get("noleido") is False, (r, fg(1)))
        b.igual("al terminar, Gmail sin gmail.modify sigue sin una sola llamada a modify", llamadas(c, ANA, "modify"), mod_g)

        # Buzón personal ajeno.
        c1 = (uno(c, CM, "ZX-C1 accion", who="carlos") or {}).get("id")
        st, r = accion(c, "leido", [c1], who="carlos")
        b.c("carlos actúa en su buzón personal (local: sin gmail.modify)", r.get("n") == 1 and r.get("local") is True, r)
        st, r = accion(c, "papelera", [c1])
        b.c("la propietaria no puede actuar sobre un mensaje del buzón personal de carlos", r.get("n", 0) == 0 and (uno(c, CM, "ZX-C1 accion", who="carlos") or {}).get("carpeta") == "entrada", r)
        b.igual("Gmail conserva todos los mensajes de ana.garcia@ (nada se elimina)", len(sim(c, ANA)), antes_g + 6)
        b.igual("Gmail conserva todos los mensajes de administracion@", len(sim(c, ADMIN)), antes_a + 6)


# ═══════════════════════════════════════════════════════════════ 2 · SINCRONIZACIÓN
def cuenta_post(c, id, who="ana", **campos):
    """POST op=cuenta tal cual (sin comprobar el resultado). Listas → campo repetido."""
    datos = [("op", "cuenta"), ("id", id)]
    for k, v in campos.items():
        datos += [(k, x) for x in v] if isinstance(v, (list, tuple)) else [(k, v)]
    return pide(c, "POST", "/ajustes/correo", datos, who=who)


def elegido(c, id, campo):
    """Valor seleccionado de un <select> de la página de la cuenta."""
    t = pide(c, "GET", f"/ajustes/correo/cuenta/{id}").text
    m = re.search(rf"<select name={campo}[^>]*>(.*?)</select>", t, re.S)
    s = re.search(r"<option value=(\d+) selected>", m.group(1)) if m else None
    return int(s.group(1)) if s else None


def estado_sinc(c, cuenta, who="ana"):
    """Texto de estado de sincronización que enseña la bandeja (no redescubre cuentas)."""
    d = J(pide(c, "GET", f"/buzon/estado?c={cuenta}", who=who))
    return next((x.get("estado", "") for x in d.get("sync", []) if x.get("id") == cuenta), "")


def nota_interna(c, id, texto, who="ana"):
    return pide(c, "POST", "/buzon/crm", {"op": "nota", "m": id, "texto": texto, "volver": "/crm/buzon"}, who=who)


def sincronizacion(b):
    """Entrada de correo nuevo sin duplicar, cambios desde otro cliente, cursor caducado,
    caídas del proveedor, concurrencia y sincronización automática apagada por defecto."""
    with instancia(b, sim=["--sent-delay", "0.2"]) as c:
        H, V, G, CM = c.ids[HOLA], c.ids[VENTAS], c.ids[ANA], c.ids[CARLOS]
        # Automática APAGADA por defecto: una cuenta con intervalo y un mensaje esperando.
        # Desde «Integraciones», elegir una frecuencia en la cuenta ES pedir que se sincronice sola
        # (antes hacía falta además una variable del servidor). La cuenta en «Manual» no lo hace nunca.
        b.igual("dejar una cuenta en «Manual»", cuenta_post(c, CM, nombre="Carlos Mora", cada=0).status, 303)
        entrega(c, CARLOS, "ZX-AUTO apagada")
        t_auto, sinc_c = time.time(), llamadas(c, CARLOS, "sync")

        # ── Correo nuevo: una vez, y sincronizar N veces no duplica ──
        inv0 = inventario(c, H)
        entrega(c, HOLA, "ZX-S1 nuevo")
        st, r = sinc1(c, H)
        b.c("mensaje entregado: aparece al sincronizar (1 nuevo)", st == 200 and r.get("ok") and r.get("nuevos") == 1, r)
        s1 = uno(c, H, "ZX-S1 nuevo")
        b.c("el mensaje nuevo está una sola vez", s1 is not None, busca(c, H, "ZX-S1 nuevo"))
        rep = [sinc1(c, H)[1].get("nuevos") for _ in range(4)]
        b.igual("sincronizar 4 veces más no trae nada", rep, [0, 0, 0, 0])
        inv1 = inventario(c, H)
        b.c("tras sincronizar N veces: mismo número de mensajes e identificadores estables", set(inv1) == set(inv0) | {s1["id"] if s1 else 0}, (len(inv0), len(inv1)))

        # ── Cambios hechos desde otro cliente ──
        for k in (2, 3, 5, 6):
            entrega(c, HOLA, f"ZX-S{k} otro cliente")
        entrega(c, HOLA, "ZX-S4 otro cliente", de=("Marta Ferrer", "marta@cliente1.example"))
        for k in (2, 3, 4):
            entrega(c, ANA, f"ZX-GS{k} otro cliente")
        c.sincronizar(H)
        c.sincronizar(G)
        s = {k: (uno(c, H, f"ZX-S{k} otro cliente") or {}).get("id") for k in (2, 3, 4, 5, 6)}
        gs = {k: (uno(c, G, f"ZX-GS{k} otro cliente") or {}).get("id") for k in (2, 3, 4)}
        b.c("los mensajes de esta parte entran una sola vez", all(s.values()) and all(gs.values()), (s, gs))
        accion(c, "categoria", [s[3]], cat="proveedor")
        accion(c, "etiquetar", [s[3]], etiqueta="zx-mov")
        nota_interna(c, s[3], "Nota ZX del mensaje movido")
        pid = lambda cuenta, asunto: sim1(c, cuenta, asunto)["pid"]
        c.ctl("flag", account=HOLA, pid=pid(HOLA, "ZX-S2 otro cliente"), unread=False, starred=True)
        c.ctl("move", account=HOLA, pid=pid(HOLA, "ZX-S3 otro cliente"), folder="trash")
        c.ctl("move", account=HOLA, pid=pid(HOLA, "ZX-S4 otro cliente"), folder="trash")
        c.ctl("delete", account=HOLA, pid=pid(HOLA, "ZX-S5 otro cliente"))
        c.ctl("flag", account=ANA, pid=pid(ANA, "ZX-GS2 otro cliente"), unread=False, starred=True)
        c.ctl("move", account=ANA, pid=pid(ANA, "ZX-GS3 otro cliente"), folder="archive")
        c.ctl("delete", account=ANA, pid=pid(ANA, "ZX-GS4 otro cliente"))
        b.igual("sincronizar tras los cambios externos (IMAP): ningún mensaje «nuevo»", c.sincronizar(H), 0)
        c.sincronizar(G)
        f2 = uno(c, H, "ZX-S2 otro cliente") or {}
        b.c("IMAP: marcar leído y destacar desde otro cliente se refleja", f2.get("noleido") is False and f2.get("destacado") is True, f2)
        f3 = busca(c, H, "ZX-S3 otro cliente")
        b.c("IMAP: mover a la papelera desde otro cliente se refleja, una sola vez", len(f3) == 1 and f3[0]["carpeta"] == "papelera", f3)
        t3 = cuerpo(c, f3[0]["id"])[1] if f3 else ""
        b.c("IMAP: el mensaje movido desde otro cliente conserva lo que es del CRM (categoría confirmada, etiqueta y nota interna)",
            len(f3) == 1 and f3[0]["cat"] == "Proveedor" and "zx-mov" in f3[0]["marcas"] and "Nota ZX del mensaje movido" in t3, (f3, "nota presente" if "Nota ZX" in t3 else "nota ausente"))
        f4 = busca(c, H, "ZX-S4 otro cliente")
        b.c("IMAP: un mensaje vinculado a una ficha, movido desde otro cliente, sigue una sola vez (no se duplica)", len(f4) == 1 and f4[0]["carpeta"] == "papelera", f4)
        b.igual("IMAP: eliminar desde otro cliente se refleja (el proveedor lo comunicó expresamente)", busca(c, H, "ZX-S5 otro cliente"), [])
        g2 = uno(c, G, "ZX-GS2 otro cliente") or {}
        b.c("Gmail: leído y destacado desde otro cliente se reflejan", g2.get("noleido") is False and g2.get("destacado") is True, g2)
        g3 = busca(c, G, "ZX-GS3 otro cliente")
        b.c("Gmail: archivar desde otro cliente se refleja, una sola vez y con el mismo identificador", len(g3) == 1 and g3[0]["carpeta"] == "archivados" and g3[0]["id"] == gs[3], g3)
        b.igual("Gmail: eliminar desde otro cliente se refleja", busca(c, G, "ZX-GS4 otro cliente"), [])

        # ── Cursor caducado: nueva lectura acotada, sin borrados ni duplicados, conservando lo del CRM ──
        for cuenta, id in ((H, s[2]), (G, gs[2])):
            accion(c, "categoria", [id], cat="cobro")
            accion(c, "etiquetar", [id], etiqueta="zx-exp")
            pide(c, "POST", "/buzon/crm", {"op": "vincular", "m": id, "ficha": 3, "volver": "/crm/buzon"})
            nota_interna(c, id, "Nota ZX que debe sobrevivir")
        invh, invg = inventario(c, H), inventario(c, G)
        # Una baja que el proveedor ya no puede comunicar (el historial caduca): no se interpreta como eliminación.
        c.ctl("delete", account=HOLA, pid=pid(HOLA, "ZX-S6 otro cliente"))
        r1, r2 = c.ctl("expire", account=HOLA), c.ctl("expire", account=ANA)
        entrega(c, HOLA, "ZX-S7 tras caducar")
        nuevos_h = c.sincronizar(H)
        nuevos_g = c.sincronizar(G)
        b.c("cursor caducado (IMAP): la relectura solo cuenta como nuevo lo que de verdad lo es", nuevos_h == 1, nuevos_h)
        b.igual("cursor caducado (Gmail): ningún mensaje «nuevo»", nuevos_g, 0)
        invh2, invg2 = inventario(c, H), inventario(c, G)
        s7 = (uno(c, H, "ZX-S7 tras caducar") or {}).get("id", 0)
        b.c("cursor caducado (IMAP): ni borrados masivos ni duplicados (mismos identificadores + el nuevo)", set(invh2) == set(invh) | {s7}, (len(invh), len(invh2), sorted(set(invh) ^ set(invh2))[:10]))
        b.c("cursor caducado (Gmail): mismos identificadores exactos", set(invg2) == set(invg), (len(invg), len(invg2)))
        b.c("una baja que el proveedor no comunicó (historial caducado) no se toma como eliminación", s[6] in invh2, s[6])
        for nombre, cuenta, id, asunto in (("IMAP", H, s[2], "ZX-S2 otro cliente"), ("Gmail", G, gs[2], "ZX-GS2 otro cliente")):
            f = uno(c, cuenta, asunto) or {}
            t = cuerpo(c, id)[1]
            p = limpio(panel(c, id).text)
            b.c(f"cursor caducado ({nombre}): se conservan categoría confirmada y etiqueta", f.get("cat") == "Cobro" and f.get("sugerida") is False and "zx-exp" in f.get("marcas", []), f)
            b.c(f"cursor caducado ({nombre}): se conserva el vínculo con la ficha", "Lucía Navarro" in p and "Navarro Abogados" in p, p[-500:])
            b.c(f"cursor caducado ({nombre}): se conserva la nota interna", "Nota ZX que debe sobrevivir" in t)
        entrega(c, HOLA, "ZX-S8 tras relectura")
        b.igual("tras la relectura, la sincronización incremental sigue funcionando (1 nuevo)", c.sincronizar(H), 1)

        # ── Caídas del proveedor: nunca se interpretan como eliminación ──
        invv = inventario(c, V)
        entrega(c, VENTAS, "ZX-F1 durante la caida")
        esperado = {"network": "no responde", "auth": "volver a conectar"}
        for modo in ("network", "auth"):
            fallo(c, VENTAS, modo, ["sync"])
            st, r = sinc1(c, V)
            b.c(f"caída «{modo}»: la sincronización informa del error (no lo oculta)", st == 200 and r.get("ok") is False and esperado[modo] in r.get("error", ""), (st, r))
            b.c(f"caída «{modo}»: no se borra ni se mueve ningún mensaje", inventario(c, V) == invv, (len(invv), len(inventario(c, V))))
            e = estado_sinc(c, V)
            if modo == "auth":
                b.c("caída «auth»: la bandeja indica que hay que volver a conectar la cuenta", "volver a conectar" in e, e)
                tj = tarjetas(c).get(VENTAS, "")
                b.c("caída «auth»: los ajustes enseñan la cuenta en «Reconectar» y abrirlos no borra ese estado", "Reconectar" in tj and "volver a conectar" in estado_sinc(c, V), (tj[:300], estado_sinc(c, V)))
            else:
                b.c(f"caída «{modo}»: la bandeja enseña el error y el próximo intento", esperado[modo] in e and "Próximo intento" in e, e)
                tj = tarjetas(c).get(VENTAS, "")
                b.c(f"caída «{modo}»: los ajustes marcan la cuenta «Con avisos» con el motivo", "Con avisos" in tj and esperado[modo] in tj, tj[:300])
        st, r = sinc1(c, V)
        b.c("reintento tras las caídas: sincroniza bien y entra el mensaje que esperaba (1 nuevo)", r.get("ok") is True and r.get("nuevos") == 1, r)
        b.c("reintento: el mensaje está una sola vez y no falta ninguno de los anteriores", uno(c, V, "ZX-F1 durante la caida") is not None and set(invv) <= set(inventario(c, V)), busca(c, V, "ZX-F1 durante la caida"))
        tj = tarjetas(c).get(VENTAS, "")
        b.c("reintento: la cuenta vuelve a «Activa» sin avisos", "Activa" in tj and "Con avisos" not in tj and "Reconectar" not in tj, tj[:300])
        fallo(c, VENTAS, "busy", ["sync"])
        st, r = sinc1(c, V)
        tj = tarjetas(c).get(VENTAS, "")
        b.c("con el operario ocupado en otras cuentas no hay error: sigue en segundo plano y la cuenta no se marca", r.get("ok") is True and r.get("quedan") is True and "Con avisos" not in tj, (r, tj[:300]))
        # Al límite de uso del proveedor se le hace caso: hasta que pase no se le vuelve a preguntar, ni a mano.
        A = c.ids[ADMIN]
        inva = inventario(c, A)
        fallo(c, ADMIN, "limit", ["sync"], retry=600)
        st, r = sinc1(c, A)
        e, n = estado_sinc(c, A), llamadas(c, ADMIN, "sync")
        tj = tarjetas(c).get(ADMIN, "")
        b.c("límite de uso: se dice, y desde cuándo se puede seguir", r.get("ok") is False and "límite de uso" in r.get("error", "") and "ha limitado la descarga" in e and "a partir de" in e and "Con avisos" in tj and "ha limitado la descarga" in tj, (r, e, tj[:300]))
        st, r = sinc1(c, A)
        b.c("límite de uso: insistir no llama al proveedor ni pierde nada", r.get("ok") is False and llamadas(c, ADMIN, "sync") == n and inventario(c, A) == inva, (r, n, llamadas(c, ADMIN, "sync")))
        fallo(c, VENTAS, "slow", ["sync"], seconds=2.5)
        entrega(c, VENTAS, "ZX-F2 lento")
        t = time.time()
        st, r = sinc1(c, V)
        b.c("proveedor lento (2,5 s): la sincronización espera y termina bien, sin perder nada", r.get("ok") is True and r.get("nuevos") == 1 and time.time() - t >= 2.4, (r, round(time.time() - t, 1)))

        # ── Dos (seis) sincronizaciones simultáneas de la misma cuenta ──
        for k in (1, 2, 3):
            entrega(c, HOLA, f"ZX-P{k} simultaneo")
        antes = len(inventario(c, H))
        fallo(c, HOLA, "slow", ["sync"], seconds=1.5)
        res = []
        def lanza(quien):
            try:
                res.append(sinc1(c, H, who=quien))
            except Exception as e:
                res.append((0, {"error": repr(e)}))
        hs = [threading.Thread(target=lanza, args=(q,)) for q in ("ana", "ana", "carla", "javi", "ana", "bruno")]
        for h in hs:
            h.start()
        for h in hs:
            h.join()
        b.c("6 sincronizaciones simultáneas: todas responden 200", [x[0] for x in res] == [200] * 6, res)
        b.igual("6 sincronizaciones simultáneas: entre todas traen los 3 mensajes exactamente una vez", sum(x[1].get("nuevos", 0) for x in res), 3)
        b.c("6 sincronizaciones simultáneas: cada mensaje queda una sola vez", all(uno(c, H, f"ZX-P{k} simultaneo") for k in (1, 2, 3)) and len(inventario(c, H)) == antes + 3, len(inventario(c, H)) - antes)
        b.igual("después: sincronizar otra vez no trae nada", c.sincronizar(H), 0)

        # ── Sincronización automática apagada por defecto ──
        pag = limpio(pide(c, "GET", "/ajustes/correo").text)
        b.c("los ajustes explican que cada cuenta se sincroniza sola solo si se elige", "Cada cuenta se sincroniza sola solo si lo eliges en su configuración" in pag)
        time.sleep(max(0.0, 15.5 - (time.time() - t_auto)))
        b.igual("automática apagada: tras más de 15 s en «Manual», el CRM no ha llamado al proveedor", llamadas(c, CARLOS, "sync"), sinc_c)
        b.igual("automática apagada: el correo nuevo no ha entrado solo", busca(c, CM, "ZX-AUTO apagada", who="carlos"), [])
        b.igual("automática apagada: al pulsar «Sincronizar ahora» sí entra", c.sincronizar(CM, who=login("carlos")), 1)
        entrega(c, CARLOS, "ZX-AUTO elegida")
        b.igual("elegir «cada 5 minutos» en la cuenta", cuenta_post(c, CM, nombre="Carlos Mora", cada=5).status, 303)
        b.c("automática elegida en la cuenta: el correo entra solo, sin variable del servidor", espera(lambda: busca(c, CM, "ZX-AUTO elegida", who="carlos"), 30, 0.5))
        cuenta_post(c, CM, nombre="Carlos Mora", cada=0)


def sinc_opciones_y_reinicio(b):
    """Opciones de intervalo y ventana validadas en el servidor; ventana de la primera
    sincronización; reinicio del CRM a mitad de una primera sincronización paginada."""
    with instancia(b, prepara=dict(sincroniza=False), sim=["--sent-delay", "0.2"]) as c:
        H, V, AD = c.ids[HOLA], c.ids[VENTAS], c.ids[ADMIN]
        base = dict(nombre="Atención general", todos=1)
        ok = {n: (cuenta_post(c, H, cada=n, ventana=90, **base).status, elegido(c, H, "cada")) for n in (5, 15, 30, 60, 0)}
        b.c("intervalos admitidos (manual, 5, 15, 30, 60): se guardan", all(v == (303, n) for n, v in ok.items()), ok)
        mal = {n: cuenta_post(c, H, cada=n, ventana=90, **base).status for n in (1, 7, 10, 45, 61, 1440)}
        b.c("intervalos no admitidos (1, 7, 10, 45, 61, 1440): 400 en el servidor", set(mal.values()) == {400}, mal)
        b.igual("un intervalo rechazado no cambia el guardado", elegido(c, H, "cada"), 0)
        r = cuenta_post(c, H, cada=15, pausa=1, ventana=90, **base)
        t = pide(c, "GET", f"/ajustes/correo/cuenta/{H}").text
        b.c("«en pausa» se guarda junto al intervalo", r.status == 303 and "name=pausa value=1 checked" in t and elegido(c, H, "cada") == 15, r.status)
        b.c("una cuenta en pausa se muestra como tal (o como aún sin sincronizar)", any(x in tarjetas(c).get(HOLA, "") for x in ("en pausa", "Aún sin sincronizar")), tarjetas(c).get(HOLA, ""))
        cuenta_post(c, H, cada=0, ventana=90, **base)
        okv = {n: (cuenta_post(c, H, cada=0, ventana=n, **base).status, elegido(c, H, "ventana")) for n in (7, 30, 365, 90)}
        b.c("ventanas admitidas (7, 30, 90, 365 días): se guardan", all(v == (303, n) for n, v in okv.items()), okv)
        malv = {n: cuenta_post(c, H, cada=0, ventana=n, **base).status for n in (1, 8, 45, 180)}
        b.c("ventanas no admitidas (1, 8, 45, 180): 400 en el servidor", set(malv.values()) == {400}, malv)
        r = cuenta_post(c, H, cada=0, ventana=0, **base)
        b.c("«todo el buzón» sin confirmación expresa: no se guarda y se pide la casilla", r.status == 303 and "casilla de confirmación" in aviso(r) and elegido(c, H, "ventana") == 90, (r.status, aviso(r), elegido(c, H, "ventana")))
        r = cuenta_post(c, H, cada=0, ventana=0, todo_ok=1, **base)
        b.c("«todo el buzón» con confirmación expresa: se guarda", r.status == 303 and elegido(c, H, "ventana") == 0, (r.status, aviso(r), elegido(c, H, "ventana")))
        cuenta_post(c, H, cada=0, ventana=90, **base)
        b.igual("sin permiso de configurar cuentas (carla): 403 al guardar", cuenta_post(c, H, who="carla", cada=5, ventana=7, **base).status, 403)
        b.igual("…y nada cambia", (elegido(c, H, "cada"), elegido(c, H, "ventana")), (0, 90))

        # ── La ventana se respeta ──
        g = c.datos["grupos"]
        b.igual("ventas@ con ventana de 7 días", cuenta_post(c, V, nombre="Ventas", grupo=[g["Comercial"]], persona=[OWNER], cada=0, ventana=7).status, 303)
        ahora = time.time()
        c.sincronizar(V)
        todos_v = sim(c, VENTAS)
        en7 = sum(1 for m in todos_v if m["date"] >= ahora - 7 * 86400)
        n = len(inventario(c, V))
        b.c("primera sincronización con ventana de 7 días: solo entra lo de esos 7 días", n == en7 and 0 < n < len(todos_v), (n, en7, len(todos_v)))
        cuenta_post(c, V, nombre="Ventas", grupo=[g["Comercial"]], persona=[OWNER], cada=0, ventana=90)
        b.igual("terminada la primera sincronización, la ventana ya no se puede cambiar", elegido(c, V, "ventana"), 7)

        # ── Reinicio a mitad de la primera sincronización paginada (4 páginas de 50) ──
        ahora = time.time()
        en90 = sum(1 for m in sim(c, HOLA) if m["date"] >= ahora - 90 * 86400)
        fallo(c, HOLA, "slow", ["sync"], seconds=0.01, count=2)       # páginas 1 y 2, normales
        fallo(c, HOLA, "slow", ["sync"], seconds=4, count=1)          # la 3.ª se queda colgada
        def primera():
            try:
                sinc1(c, H)
            except Exception:
                pass
        h = threading.Thread(target=primera, daemon=True)
        h.start()
        llego = espera(lambda: llamadas(c, HOLA, "sync") >= 3, 15, 0.05)
        time.sleep(0.3)
        c.restart()
        h.join(20)
        espera(lambda: c.ctl("stats")["accounts"][HOLA].get("servidos", 0) >= 150, 8)   # el simulador termina de «servir» la página perdida
        servidos = c.ctl("stats")["accounts"][HOLA].get("servidos", 0)
        tras = inventario(c, H)
        b.c("el reinicio pilla la sincronización en la 3.ª página", llego and en90 > 150, (llego, en90))
        b.igual("tras el reinicio se conserva lo ya traído (2 páginas = 100 mensajes)", len(tras), 100)
        nuevos = c.sincronizar(H)
        b.igual("al reanudar solo se cuenta como nuevo lo que faltaba", nuevos, en90 - 100)
        b.igual("al reanudar el CRM pide al proveedor solo lo que faltaba (no repite las páginas ya guardadas)", c.ctl("stats")["accounts"][HOLA].get("servidos", 0) - servidos, en90 - 100)
        fin = inventario(c, H)
        b.c("resultado final: están todos los mensajes de la ventana, sin perder ni repetir ninguno", len(fin) == en90 and set(tras) <= set(fin), (len(fin), en90))
        b.igual("y una sincronización más no trae nada", c.sincronizar(H), 0)
        tj = tarjetas(c).get(HOLA, "")
        b.c("la cuenta queda «Activa», sin errores", "Activa" in tj and "Con avisos" not in tj, tj[:300])


def sinc_automatica(b):
    """Con un intervalo elegido en la cuenta, el correo entra solo; las cuentas
    en «Manual» o en pausa no se tocan."""
    with instancia(b, sim=["--sent-delay", "0.2"]) as c:
        H, V, AD = c.ids[HOLA], c.ids[VENTAS], c.ids[ADMIN]
        g = c.datos["grupos"]
        time.sleep(1.2)
        sv, sa = llamadas(c, VENTAS, "sync"), llamadas(c, ADMIN, "sync")
        entrega(c, HOLA, "ZX-AUTO encendida")
        entrega(c, VENTAS, "ZX-AUTO manual")
        entrega(c, ADMIN, "ZX-AUTO en pausa")
        b.igual("administracion@: intervalo de 5 min pero en pausa", cuenta_post(c, AD, nombre="Administración", grupo=[g["Administración"]], persona=[OWNER], cada=5, pausa=1).status, 303)
        b.igual("hola@: intervalo de 5 min", cuenta_post(c, H, nombre="Atención general", todos=1, cada=5).status, 303)
        llega = espera(lambda: uno(c, H, "ZX-AUTO encendida"), 30, 0.5)
        b.c("con intervalo en la cuenta: el correo nuevo entra solo (sin pulsar nada)", llega, busca(c, H, "ZX-AUTO encendida"))
        time.sleep(1.0)
        b.c("la cuenta en «Manual» no se sincroniza sola", llamadas(c, VENTAS, "sync") == sv and busca(c, V, "ZX-AUTO manual") == [], (sv, llamadas(c, VENTAS, "sync")))
        b.c("la cuenta en pausa no se sincroniza sola", llamadas(c, ADMIN, "sync") == sa and busca(c, AD, "ZX-AUTO en pausa") == [], (sa, llamadas(c, ADMIN, "sync")))
        b.c("la tarjeta de hola@ anuncia la próxima sincronización", "próxima" in tarjetas(c).get(HOLA, ""), tarjetas(c).get(HOLA, ""))
        b.igual("el mensaje que entró solo no se duplica al sincronizar a mano", (c.sincronizar(H), len(busca(c, H, "ZX-AUTO encendida"))), (0, 1))


# ═══════════════════════════════════════════════════════════════ 3 · REDACTOR Y ENVÍO
EXT = "externo-zx.example"


def formulario(c, consulta, who="ana"):
    """Campos del formulario del redactor (GET /buzon/redactar?…)."""
    r = pide(c, "GET", "/buzon/redactar?" + consulta, who=who)
    i = r.text.find("<form class=compose")
    t = r.text[i:r.text.find("</form>", i)] if i >= 0 else ""
    d = {"_estado": r.status, "_hay": i >= 0}
    for m in re.finditer(r"<input\b([^>]*)>", t):
        n = re.search(r"\bname=(\w+)", m.group(1))
        v = re.search(r"\bvalue=(?:'([^']*)'|\"([^\"]*)\"|([^\s>]*))", m.group(1))
        if n:
            d.setdefault(n.group(1), html.unescape(next((x for x in v.groups() if x is not None), "")) if v else "")
    m = re.search(r"<textarea name=html[^>]*>(.*?)</textarea>", t, re.S)
    d["html"] = html.unescape(m.group(1)) if m else ""
    if d.pop("texto", "") == "1":
        # Sin formato, el campo lleva texto. Lo que manda un navegador con guion es lo del editor.
        d["html"] = re.search(r" data-editor hidden>(.*?)</div>\s*<textarea", t, re.S)[1]
    m = re.search(r"<select name=c\b.*?</select>", t, re.S)
    d["_cuentas"] = [int(x) for x in re.findall(r"<option value=(\d+)", m.group(0))] if m else []
    d["_texto"] = limpio(t)
    return d


def ficha_formulario(d):
    """Un formulario sin guardar (`b=0`) lleva la ficha de un solo uso `n` que el redactor pone en
    la página. Cada formulario nuevo tiene la suya; quien quiera repetir el MISMO formulario
    (doble clic, recarga) pasa `n` a mano."""
    if not int(d.get("b") or 0) and "n" not in d:
        d["n"] = uuid.uuid4().hex


def guarda(crm, who="ana", **campos):
    """POST /buzon/borrador (JSON): guardado del borrador, también el automático."""
    d = dict({"b": 0, "op": "guardar", "html": "<p>Texto de prueba.</p>"}, **campos)
    ficha_formulario(d)
    r = pide(crm, "POST", "/buzon/borrador", d, who=who, js=True)
    return r.status, J(r)


def manda(crm, who="ana", **campos):
    """POST /buzon/enviar (JSON). Por defecto `op=enviar` desde un formulario sin guardar (`b=0`)."""
    d = dict({"b": 0, "op": "enviar", "html": "<p>Texto de prueba.</p>"}, **campos)
    ficha_formulario(d)
    r = pide(crm, "POST", "/buzon/enviar", d, who=who, js=True)
    return r.status, J(r)


def sube(c, b_, nombre, datos, who="ana"):
    """Adjunta un archivo al borrador (multipart, campo `archivo`)."""
    lim = uuid.uuid4().hex
    crudo = (f'--{lim}\r\nContent-Disposition: form-data; name="archivo"; filename="{nombre}"\r\n'
             "Content-Type: application/octet-stream\r\n\r\n").encode() + datos + f"\r\n--{lim}--\r\n".encode()
    r = pide(c, "POST", f"/buzon/borrador/adjunto?b={b_}", who=who, js=True, ctype=f"multipart/form-data; boundary={lim}", crudo=crudo)
    return r.status, J(r)


def sube_despacio(c, b_, nombre, datos, mientras, who="ana"):
    """Como `sube`, pero a medio camino hace otra cosa: lo que pasa con un archivo grande."""
    lim = uuid.uuid4().hex
    crudo = (f'--{lim}\r\nContent-Disposition: form-data; name="archivo"; filename="{nombre}"\r\n'
             "Content-Type: application/octet-stream\r\n\r\n").encode() + datos + f"\r\n--{lim}--\r\n".encode()
    w, medio = L(who), len(crudo) // 2
    con = _Conn(c.sock)
    con.putrequest("POST", f"/crm/buzon/borrador/adjunto?b={b_}")
    for k, v in {"tailscale-user-login": w, "cookie": c.sessions[w], "origin": ORIGIN, "accept": "application/json",
                 "content-type": f"multipart/form-data; boundary={lim}", "content-length": str(len(crudo))}.items():
        con.putheader(k, v)
    con.endheaders()
    con.send(crudo[:medio])
    time.sleep(0.4)
    hecho = mientras()
    con.send(crudo[medio:])
    r = con.getresponse()
    st, cuerpo_ = r.status, r.read()
    con.close()
    return st, json.loads(cuerpo_ or b"{}"), hecho


def adjuntos(trozo):
    """Nombres de los adjuntos de un trozo de HTML del redactor."""
    return [limpio(x) for x in re.findall(r"<li><a href='[^']*/a/\d+'>(.*?)</a>", trozo or "", re.S)]


def salida(c, id, who="ana"):
    """Texto de una fila de la bandeja de salida (estado y botones), o None si esa persona no la ve."""
    t = pide(c, "GET", "/buzon/salida", who=who).text
    m = re.search(rf"<li class='orow[^']*' id=s{id}(?: data-sale=\d+)?>(.*?)</li>", t, re.S)
    return limpio(m.group(1)) if m else None


def salida_op(c, id, op, who="ana"):
    r = pide(c, "POST", f"/buzon/salida/{id}", {"op": op}, who=who, js=True)
    return r.status, J(r)


def salidos(c, asunto=None, cuenta=None):
    """Envíos anotados por el simulador (lo único que «sale» en estas pruebas)."""
    return [e for e in c.enviados() if (asunto is None or e["subject"] == asunto) and (cuenta is None or e["account"] == cuenta)]


def hasta(c, id, texto, tope=15.0, who="ana"):
    """Espera a que la fila de salida enseñe `texto`."""
    return bool(espera(lambda: texto in (salida(c, id, who) or ""), tope))


def dirs(lista):
    return sorted(x["a"] for x in lista or [])


def a_la_hora(minutos):
    """Fecha y hora local (Madrid) para programar, como la manda el formulario."""
    return (datetime.datetime.now(MADRID) + datetime.timedelta(minutes=minutos)).strftime("%Y-%m-%dT%H:%M")


def redactor(b):
    with instancia(b, sim=["--sent-delay", "0.3"]) as c:
        H, V = c.ids[HOLA], c.ids[VENTAS]
        # ── firmas y su prioridad: persona > cuenta > empresa
        b.igual("guardar los ajustes de empresa (4 s para deshacer y firma de empresa)", empresa(c, undo=4, firma="Firma EMPRESA zx1").status, 303)
        f = formulario(c, f"c={H}")
        b.c("redactor nuevo: formulario vacío, sin borrador y con la cuenta pedida entre las elegibles",
            f["_hay"] and f.get("b") == "0" and f.get("para") == "" and f.get("asunto") == "" and H in f["_cuentas"], f)
        b.c("firma: sin otra más concreta se usa la de la empresa", "Firma EMPRESA zx1" in f["html"], f["html"])
        b.igual("guardar la firma de la cuenta hola@", pide(c, "POST", "/ajustes/correo", dict(op="firma", id=H, firma="Firma CUENTA zx2")).status, 303)
        f = formulario(c, f"c={H}")
        b.c("firma: la de la cuenta va por delante de la de la empresa", "Firma CUENTA zx2" in f["html"] and "EMPRESA" not in f["html"], f["html"])
        f = formulario(c, f"c={V}")
        b.c("firma: otra cuenta sin firma propia sigue con la de la empresa", "Firma EMPRESA zx1" in f["html"] and "CUENTA" not in f["html"], f["html"])
        b.igual("guardar la firma personal de ana", pide(c, "POST", "/buzon/preferencias", dict(op="firma", firma="Firma PERSONA zx3")).status, 303)
        f = formulario(c, f"c={H}")
        b.c("firma: la personal va por delante de la de la cuenta y la de la empresa",
            "Firma PERSONA zx3" in f["html"] and "CUENTA" not in f["html"] and "EMPRESA" not in f["html"], f["html"])
        f = formulario(c, f"c={H}", "carla")
        b.c("firma: la personal de ana no se aplica a otra persona (carla ve la de la cuenta)",
            "Firma CUENTA zx2" in f["html"] and "PERSONA" not in f["html"], f["html"])

        # ── borrador y guardado automático idempotente
        campos = dict(c=H, para=f"Uno <uno@{EXT}>, dos@{EXT}", cc=f"tres@{EXT}", cco=f"oculto@{EXT}", asunto="ZX-R1 propuesta",
                      html="<p>Hola <b>mundo</b></p><script>alert(1)</script><div>Firma PERSONA zx3</div>")
        st, j = guarda(c, **campos)
        B = j.get("id", 0)
        b.c("guardar borrador: responde con su identificador y la hora de guardado", st == 200 and j.get("ok") and B > 0 and "Borrador guardado" in j.get("guardado", ""), (st, j))
        for i in range(4):
            st, j = guarda(c, **dict(campos, b=B, asunto=f"ZX-R1 propuesta v{i}"))
        st, j = guarda(c, **dict(campos, b=B))
        b.c("guardado automático repetido: mismo borrador, no crea otros", st == 200 and j.get("id") == B, (st, j))
        t = pide(c, "GET", "/buzon/salida?e=borrador").text
        b.igual("tras 6 guardados hay un único borrador en la bandeja de salida", len(re.findall(r"<li class='orow", t)), 1)
        f = formulario(c, f"b={B}")
        b.c("el borrador se reabre con destinatarios, CC, CCO y asunto",
            f.get("b") == str(B) and "uno@" + EXT in f.get("para", "") and "dos@" + EXT in f.get("para", "")
            and f.get("cc") == "tres@" + EXT and f.get("cco") == "oculto@" + EXT and f.get("asunto") == "ZX-R1 propuesta", f)
        b.c("el borrador guardado no conserva código activo (<script>)", "<script" not in f["html"].lower() and "mundo" in f["html"], f["html"])
        f = formulario(c, f"b={B}", "carla")
        b.c("el borrador de ana no lo abre otra persona", not (f["_hay"] and f.get("asunto") == "ZX-R1 propuesta"), f)
        st, j = guarda(c, who="carla", **dict(campos, b=B, asunto="ZX-R1 pisado"))
        b.c("otra persona no puede escribir sobre el borrador de ana", formulario(c, f"b={B}").get("asunto") == "ZX-R1 propuesta", (st, j))
        b.igual("ningún guardado de borrador envía nada", len(c.enviados()), 0)

        # ── adjuntos
        st, j = sube(c, B, "propuesta.pdf", PDF)
        b.c("adjuntar un PDF: aceptado y listado en el borrador", st == 200 and adjuntos(j.get("adjuntos")) == ["propuesta.pdf"], (st, j))
        st, j = sube(c, B, "instalar.exe", b"MZ\x90\x00" + b"\0" * 200)
        b.c("adjuntar un ejecutable (.exe): rechazado con explicación", st in (400, 413, 415, 422) and not j.get("ok") and j.get("error"), (st, j))
        st, j = sube(c, B, "factura.pdf", b"MZ\x90\x00" + b"\0" * 200)
        b.c("adjuntar un ejecutable disfrazado de PDF: rechazado por su contenido", st in (400, 413, 415, 422) and not j.get("ok"), (st, j))
        st, j = sube(c, B, "macro.js", b"alert(1)")
        b.c("adjuntar un guion (.js): rechazado", st in (400, 413, 415, 422) and not j.get("ok"), (st, j))
        b.igual("bajar el tamaño máximo de envío a 1 MB", empresa(c, undo=4, firma="Firma EMPRESA zx1", max_send=1).status, 303)
        st, j = sube(c, B, "enorme.pdf", PDF + b"%" * (1300 * 1024))
        b.c("adjuntar un PDF mayor que el máximo de envío: rechazado", st in (400, 413, 422) and not j.get("ok") and j.get("error"), (st, str(j)[:300]))
        empresa(c, undo=4, firma="Firma EMPRESA zx1")
        st, j = sube(c, B, "anexo.pdf", PDF + b"% anexo\n")
        b.c("segundo PDF adjunto: el borrador lista los dos y ninguno de los rechazados",
            adjuntos(j.get("adjuntos")) == ["propuesta.pdf", "anexo.pdf"], (st, j))
        st, j = guarda(c, **dict(campos, b=B, quitar_adjunto=1))
        b.c("quitar un adjunto: queda solo el otro", adjuntos(j.get("adjuntos")) == ["propuesta.pdf"], (st, j))
        r = pide(c, "GET", f"/buzon/salida/{B}/a/0")
        b.c("el adjunto del borrador se descarga tal cual se subió", r.status == 200 and r.raw == PDF, (r.status, len(r.raw)))
        r = pide(c, "GET", f"/buzon/salida/{B}/a/0", who="carla")
        b.c("el adjunto del borrador de ana no lo descarga otra persona", r.status in (403, 404), r.status)

        # ── vista previa
        r = pide(c, "POST", "/buzon/borrador", dict(campos, b=B, op="previa"))
        t = limpio(r.text)
        b.c("vista previa: enseña remitente, destinatarios, CC, CCO, asunto, cuerpo con firma y adjunto",
            r.status == 200 and "Vista previa" in t and HOLA in t and "uno@" + EXT in t and "tres@" + EXT in t and "oculto@" + EXT in t
            and "ZX-R1 propuesta" in t and "Hola mundo" in t and "Firma PERSONA zx3" in t and "propuesta.pdf" in t, t[-600:])
        b.c("vista previa: no ejecuta código del cuerpo ni envía nada", "<script>alert(1)" not in r.text and len(c.enviados()) == 0)

        # ── enviar ahora, ventana para deshacer
        st, j = manda(c, **dict(campos, b=B))
        b.c("enviar ahora: queda en espera con la opción de deshacer y los segundos de la empresa",
            st == 200 and j.get("ok") and j.get("id") == B and j.get("deshacer") is True and j.get("espera") == 4 and j.get("estado") == "programado", (st, j))
        s = salida(c, B) or ""
        b.c("bandeja de salida: «Saliendo en unos segundos» con botón Deshacer", "Saliendo en unos segundos" in s and "Deshacer" in s, s)
        b.igual("durante la ventana de deshacer no ha salido nada", len(c.enviados()), 0)
        st, j = salida_op(c, B, "deshacer")
        b.c("deshacer dentro de la ventana: aceptado, vuelve al redactor", st == 200 and j.get("ok") and f"b={B}" in j.get("ir", ""), (st, j))
        b.c("tras deshacer vuelve a ser un borrador", "Borrador" in (salida(c, B) or ""), salida(c, B))
        time.sleep(8)
        b.igual("deshacer: pasada de sobra la ventana no se ha enviado nada", len(c.enviados()), 0)
        f = formulario(c, f"b={B}")
        b.c("deshacer: el borrador conserva texto, destinatarios y adjunto",
            f.get("asunto") == "ZX-R1 propuesta" and f.get("cco") == "oculto@" + EXT and "propuesta.pdf" in f["_texto"], f)
        st, j = manda(c, **dict(campos, b=B))
        b.c("enviar de nuevo el mismo borrador: aceptado", st == 200 and j.get("ok") and j.get("id") == B, (st, j))
        b.c("pasada la ventana el correo sale y queda «Enviado»", hasta(c, B, "Enviado", 20), salida(c, B))
        e = salidos(c, "ZX-R1 propuesta")
        b.igual("el correo ha salido exactamente una vez", len(e), 1)
        e = e[0] if e else {}
        b.c("lo enviado lleva la cuenta, los destinatarios, CC y CCO del redactor",
            e.get("account") == HOLA and dirs(e.get("to")) == sorted(["uno@" + EXT, "dos@" + EXT]) and dirs(e.get("cc")) == ["tres@" + EXT] and dirs(e.get("bcc")) == ["oculto@" + EXT], e)
        b.c("lo enviado lleva el cuerpo con la firma y sin código activo",
            "Hola" in e.get("html", "") and "Firma PERSONA zx3" in e.get("html", "") and "<script" not in e.get("html", "").lower() and "alert(1)" not in e.get("text", ""), (e.get("html"), e.get("text")))
        b.c("lo enviado lleva el PDF adjunto íntegro y solo ese",
            [(a["name"], a["sha256"]) for a in e.get("atts", [])] == [("propuesta.pdf", hashlib.sha256(PDF).hexdigest())], e.get("atts"))
        st, j = salida_op(c, B, "deshacer")
        b.c("deshacer fuera de plazo (ya enviado): avisa de que ya no se puede y sigue «Enviado»",
            "Ya no se puede deshacer" in j.get("texto", "") and "Enviado" in (salida(c, B) or "") and "Borrador" not in (salida(c, B) or ""), (st, j, salida(c, B)))
        c.sincronizar(H)
        time.sleep(0.5)
        c.sincronizar(H)
        en = busca(c, H, "ZX-R1 propuesta")
        b.c("la copia aparece una sola vez y en Enviados", [x["carpeta"] for x in en] == ["enviados"], en)
        if en:
            st, t = cuerpo(c, en[0]["id"])
            b.c("la copia de Enviados conserva el adjunto", "propuesta.pdf" in t, limpio(t)[:300])

        # ── programar y cancelar
        st, j = manda(c, c=H, para=f"uno@{EXT}", asunto="ZX-R2 programado", op="programar", cuando=a_la_hora(3))
        P = j.get("id", 0)
        b.c("programar para dentro de 3 minutos: aceptado, sin deshacer y con la fecha",
            st == 200 and j.get("ok") and j.get("deshacer") is False and "Programado para" in j.get("texto", "") and 60 < j.get("espera", 0) <= 185, (st, j))
        s = salida(c, P) or ""
        b.c("bandeja de salida: «Programado para…» con «Cancelar envío»", "Programado para" in s and "Cancelar envío" in s, s)
        st, j = manda(c, c=H, para=f"uno@{EXT}", asunto="ZX-R3 pasado", op="programar", cuando="2020-01-01T10:00")
        b.c("programar en el pasado: rechazado", st == 422 and not j.get("ok"), (st, j))
        st, j = manda(c, c=H, para=f"uno@{EXT}", asunto="ZX-R3 pasado", op="programar", cuando="mañana")
        b.c("programar con una fecha ilegible: rechazado", st == 422 and not j.get("ok"), (st, j))
        st, j = manda(c, c=H, para=f"uno@{EXT}", asunto="ZX-R3 pasado", op="programar", cuando="")
        b.c("programar sin fecha: rechazado", st == 422 and not j.get("ok"), (st, j))
        time.sleep(5)
        b.c("el programado sigue esperando y no ha salido", "Programado para" in (salida(c, P) or "") and not salidos(c, "ZX-R2 programado"), salida(c, P))
        st, j = salida_op(c, P, "cancelar")
        b.c("cancelar el programado: vuelve a borrador", st == 200 and j.get("ok") and "Borrador" in (salida(c, P) or ""), (st, j, salida(c, P)))
        st, j = manda(c, c=H, para="", asunto="ZX-R4 sin destinatario")
        b.c("enviar sin destinatarios: rechazado", st == 422 and not j.get("ok"), (st, j))
        st, j = manda(c, c=H, para="esto no es una dirección", asunto="ZX-R4 sin destinatario")
        b.c("enviar a una dirección mal escrita: rechazado", st == 422 and not j.get("ok"), (st, j))
        # ── un adjunto que termina de subir cuando el correo ya no es el mismo
        campos = dict(c=H, para=f"uno@{EXT}", asunto="ZX-R5 con adjunto lento")
        st, j = guarda(c, **campos)
        A = j.get("id", 0)
        st, j, (st2, j2) = sube_despacio(c, A, "tarde.pdf", PDF, lambda: manda(c, **dict(campos, b=A, op="programar", cuando=a_la_hora(30))))
        b.c("el correo se programa mientras sube el adjunto", st2 == 200 and j2.get("ok"), (st2, j2))
        b.c("el adjunto llega tarde: no se añade y se dice", st == 409 and not j.get("ok") and "borrador" in j.get("error", ""), (st, j))
        b.c("…y el correo sigue programado, no vuelve a borrador", "Programado para" in (salida(c, A) or ""), salida(c, A))
        salida_op(c, A, "cancelar")
        st, j, (st2, j2) = sube_despacio(c, A, "a tiempo.pdf", PDF, lambda: guarda(c, **dict(campos, b=A, html="<p>ZX-escrito mientras subía</p>")))
        f = formulario(c, f"b={A}")
        b.c("lo que se escribe mientras sube un adjunto no se pierde", st == 200 and st2 == 200 and "ZX-escrito mientras subía" in str(f) and "a tiempo.pdf" in f["_texto"], (st, st2, f.get("html"), f["_texto"][:300]))
        time.sleep(6)
        b.igual("al final solo ha salido el correo enviado a propósito", [e["subject"] for e in c.enviados()], ["ZX-R1 propuesta"])
        b.c("el registro de actividad apunta el envío sin su contenido",
            (lambda e: e is not None and "Hola mundo" not in json.dumps(e, ensure_ascii=False))(apunte(c, "correo_enviar")), apunte(c, "correo_enviar"))


def envio_unico(b):
    with instancia(b, sim=["--sent-delay", "0.3"]) as c:
        H, G = c.ids[HOLA], c.ids[ANA]
        empresa(c, undo=2)

        def repite(nombre, cuenta, asunto, paralelo, guardado=True):
            campos = dict(c=cuenta, para=f"uno@{EXT}", asunto=asunto)
            if not guardado:
                # El mismo formulario repetido: la ficha es la que trae la página del redactor.
                campos["n"] = formulario(c, "").get("n", "")
                b.c(f"{nombre}: el redactor nuevo trae su ficha de un solo uso", len(campos["n"]) >= 16, campos["n"])
            if guardado:
                st, j = guarda(c, **campos)
                campos["b"] = j.get("id", 0)
            if paralelo:
                with concurrent.futures.ThreadPoolExecutor(5) as ex:
                    rs = list(ex.map(lambda _: manda(c, **campos), range(5)))
            else:
                rs = [manda(c, **campos) for _ in range(5)]
            b.c(f"{nombre}: ninguna de las 5 peticiones da error de servidor", all(st < 500 for st, _ in rs), rs)
            b.c(f"{nombre}: al menos una petición queda aceptada", any(st == 200 and j.get("ok") for st, j in rs), rs)
            return campos.get("b", 0), rs

        b1, _ = repite("5 envíos seguidos del mismo borrador (IMAP)", H, "ZX-U1 seguidos", False)
        b2, _ = repite("5 envíos en paralelo del mismo borrador (IMAP)", H, "ZX-U2 paralelo", True)
        b3, _ = repite("5 envíos seguidos del mismo borrador (Gmail)", G, "ZX-U3 seguidos gmail", False)
        b4, _ = repite("5 envíos en paralelo del mismo borrador (Gmail)", G, "ZX-U4 paralelo gmail", True)
        for x in (b1, b2, b3, b4):
            hasta(c, x, "Enviado", 25)
        time.sleep(5)
        for asunto, cuenta in (("ZX-U1 seguidos", HOLA), ("ZX-U2 paralelo", HOLA), ("ZX-U3 seguidos gmail", ANA), ("ZX-U4 paralelo gmail", ANA)):
            b.igual(f"«{asunto}»: EXACTAMENTE un envío en el proveedor", len(salidos(c, asunto, cuenta)), 1)
        # repetir el POST cuando ya está enviado
        rs = [manda(c, c=H, b=b1, para=f"uno@{EXT}", asunto="ZX-U1 seguidos") for _ in range(5)]
        with concurrent.futures.ThreadPoolExecutor(5) as ex:
            rs += list(ex.map(lambda _: manda(c, c=G, b=b4, para=f"uno@{EXT}", asunto="ZX-U4 paralelo gmail"), range(5)))
        time.sleep(7)
        b.c("repetir el POST de un correo ya enviado (recarga de página) no vuelve a enviarlo",
            len(salidos(c, "ZX-U1 seguidos")) == 1 and len(salidos(c, "ZX-U4 paralelo gmail")) == 1,
            (len(salidos(c, "ZX-U1 seguidos")), len(salidos(c, "ZX-U4 paralelo gmail")), rs[:2]))
        # repetir el POST mientras está «enviando» (proveedor lento)
        st, j = guarda(c, c=H, para=f"uno@{EXT}", asunto="ZX-U5 lento")
        b5 = j.get("id", 0)
        fallo(c, HOLA, "slow", ["send"], seconds=4)
        manda(c, c=H, b=b5, para=f"uno@{EXT}", asunto="ZX-U5 lento")
        vio = hasta(c, b5, "Enviando", 10)
        rs = [manda(c, c=H, b=b5, para=f"uno@{EXT}", asunto="ZX-U5 lento") for _ in range(5)]
        hasta(c, b5, "Enviado", 20)
        time.sleep(6)
        b.c("repetir el POST mientras el proveedor tarda («Enviando…»): un solo envío",
            len(salidos(c, "ZX-U5 lento")) == 1, (vio, len(salidos(c, "ZX-U5 lento")), rs[:2], salida(c, b5)))
        # formulario sin guardar (b=0): doble clic o reenvío del formulario sin JavaScript
        b0, rs = repite("5 envíos seguidos del formulario sin guardar (b=0)", H, "ZX-U6 sin guardar", False, guardado=False)
        time.sleep(9)
        b.igual("formulario sin guardar enviado 5 veces seguidas (doble clic sin JavaScript): EXACTAMENTE un envío",
                len(salidos(c, "ZX-U6 sin guardar")), 1)
        b.igual("total de envíos de la instancia: uno por correo distinto", sorted(set(e["subject"] for e in c.enviados())),
                sorted(["ZX-U1 seguidos", "ZX-U2 paralelo", "ZX-U3 seguidos gmail", "ZX-U4 paralelo gmail", "ZX-U5 lento", "ZX-U6 sin guardar"]))
        b.c("ninguna clave de envío se repite en el proveedor", len(set(e["key"] for e in c.enviados())) == len(c.enviados()))


def respuestas(b):
    with instancia(b, sim=["--sent-delay", "0.3"]) as c:
        H, G = c.ids[HOLA], c.ids[ANA]
        empresa(c, undo=0)
        pdf64 = base64.b64encode(PDF).decode()
        # ── IMAP: mensaje de una clienta, con otro destinatario, copia, adjunto y cadena previa
        e = entrega(c, HOLA, "ZX-P1 consulta", de=("Marta Ferrer", "marta@cliente1.example"),
                    to=[{"n": "", "a": HOLA}, {"n": "Otro", "a": "otro@" + EXT}], cc=[{"n": "Copia", "a": "copia@" + EXT}],
                    refs=["raiz-zx@cliente1.example"], irt="raiz-zx@cliente1.example",
                    atts=[{"name": "plano.pdf", "mime": "application/pdf", "data": pdf64}])
        c.sincronizar(H)
        o = uno(c, H, "ZX-P1 consulta") or {}
        O = o.get("id", 0)
        b.c("el mensaje original llega a la bandeja", O > 0, o)
        f = formulario(c, f"r={O}")
        b.c("responder: asunto «Re:», solo al remitente y con el original citado",
            f.get("tipo") == "respuesta" and f.get("origen") == str(O) and f.get("asunto") == "Re: ZX-P1 consulta"
            and "marta@cliente1.example" in f.get("para", "") and "otro@" not in f.get("para", "") and f.get("cc") == ""
            and "<blockquote" in f["html"] and "Mensaje de prueba inyectado" in f["html"], f)
        ft = formulario(c, f"r={O}&todos=1")
        todos = ft.get("para", "") + "," + ft.get("cc", "")
        b.c("responder a todos: remitente, el otro destinatario y la copia; nunca la propia cuenta",
            ft.get("tipo") == "todos" and "marta@cliente1.example" in ft.get("para", "") and "otro@" + EXT in todos and "copia@" + EXT in todos and HOLA not in todos, ft)
        st, j = manda(c, c=H, origen=ft.get("origen"), tipo=ft.get("tipo"), ct=ft.get("ct", 0), para=ft.get("para"), cc=ft.get("cc"),
                      asunto=ft.get("asunto"), html="<p>Respuesta zx</p>")
        R = j.get("id", 0)
        b.c("enviar la respuesta a todos: aceptada", st == 200 and j.get("ok"), (st, j))
        fv = formulario(c, f"rv={O}")
        b.c("reenviar: asunto «RV:», sin destinatarios, con el original citado y su adjunto marcado para viajar",
            fv.get("tipo") == "reenvio" and fv.get("asunto") == "RV: ZX-P1 consulta" and fv.get("para") == "" and fv.get("fw") == "0"
            and "Mensaje reenviado" in fv["html"] and "plano.pdf" in fv["_texto"], fv)
        st, j = manda(c, c=H, origen=fv.get("origen"), tipo=fv.get("tipo"), ct=fv.get("ct", 0), para="destino@" + EXT, asunto=fv.get("asunto"),
                      html=fv["html"], fw="0")
        F = j.get("id", 0)
        b.c("enviar el reenvío: aceptado", st == 200 and j.get("ok"), (st, j))
        b.c("respuesta y reenvío quedan «Enviado»", hasta(c, R, "Enviado", 20) and hasta(c, F, "Enviado", 20), (salida(c, R), salida(c, F)))
        er = salidos(c, "Re: ZX-P1 consulta")
        ev = salidos(c, "RV: ZX-P1 consulta")
        b.c("respuesta y reenvío han salido una vez cada uno", len(er) == 1 and len(ev) == 1, (len(er), len(ev)))
        er, ev = (er or [{}])[0], (ev or [{}])[0]
        b.c("la respuesta lleva In-Reply-To con el identificador del original", er.get("irt") == e["mid"], (er.get("irt"), e["mid"]))
        b.c("la respuesta lleva References con la cadena previa y el original, en orden",
            er.get("refs") == ["raiz-zx@cliente1.example", e["mid"]], er.get("refs"))
        b.c("la respuesta a todos sale a los destinatarios correctos, sin la propia cuenta",
            dirs(er.get("to")) == ["marta@cliente1.example"] and dirs(er.get("cc")) == sorted(["otro@" + EXT, "copia@" + EXT]) and not er.get("bcc"), er)
        b.c("la respuesta no arrastra los adjuntos del original", er.get("atts") == [], er.get("atts"))
        b.c("el reenvío conserva el adjunto íntegro",
            [(a["name"], a["sha256"]) for a in ev.get("atts", [])] == [("plano.pdf", hashlib.sha256(PDF).hexdigest())], ev.get("atts"))
        b.c("el reenvío no se hace pasar por respuesta (sin In-Reply-To) y va solo al destinatario elegido",
            not ev.get("irt") and dirs(ev.get("to")) == ["destino@" + EXT] and not ev.get("cc"), ev)
        antes = busca(c, H, "Re: ZX-P1 consulta")
        b.c("antes de sincronizar ya hay una copia en Enviados, dentro de la conversación del original",
            [x["carpeta"] for x in antes] == ["enviados"] and antes[0]["hilo"] == o.get("hilo"), antes)
        time.sleep(1)
        c.sincronizar(H)
        c.sincronizar(H)
        rr = busca(c, H, "Re: ZX-P1 consulta")
        b.c("tras sincronizar, la respuesta enviada a una clienta con ficha aparece UNA sola vez (en Enviados, no además en la papelera)",
            [x["carpeta"] for x in rr] == ["enviados"], rr)
        b.c("la copia enviada sigue en la misma conversación que el original",
            any(x["carpeta"] == "enviados" and x["hilo"] == o.get("hilo") for x in rr), (rr, o))
        rv = busca(c, H, "RV: ZX-P1 consulta")
        b.c("tras sincronizar, el reenvío aparece una sola vez, en Enviados", [x["carpeta"] for x in rv] == ["enviados"], rv)
        m = marcas(c, O)
        b.c("el original queda marcado como respondido y reenviado", {"Respondido", "Reenviado"} <= m, m)
        b.c("responder no marca el original como leído a espaldas de nadie ni lo mueve",
            (uno(c, H, "ZX-P1 consulta") or {}).get("carpeta") == "entrada", busca(c, H, "ZX-P1 consulta"))
        b.c("en el proveedor siguen el original y una sola copia de cada envío",
            len(sim(c, HOLA, "ZX-P1 consulta")) == 1 and len(sim(c, HOLA, "Re: ZX-P1 consulta")) == 1 and len(sim(c, HOLA, "RV: ZX-P1 consulta")) == 1,
            [(x["subject"], x.get("folder")) for x in sim(c, HOLA) if "ZX-P1" in x["subject"]])

        # ── Gmail (cuenta personal de ana): el proveedor devuelve identificador y conversación
        g = entrega(c, ANA, "ZX-P2 presupuesto", de=("Jordi Puig", "jordi@cliente2.example"),
                    to=[{"n": "Ana", "a": ANA}, {"n": "Otra", "a": "otra@" + EXT}])
        c.sincronizar(G)
        og = uno(c, G, "ZX-P2 presupuesto") or {}
        OG = og.get("id", 0)
        fg = formulario(c, f"r={OG}&todos=1")
        todos = fg.get("para", "") + "," + fg.get("cc", "")
        b.c("Gmail · responder a todos: remitente y la otra destinataria, sin la propia cuenta",
            "jordi@cliente2.example" in fg.get("para", "") and "otra@" + EXT in todos and ANA not in todos and fg.get("c", str(G)) is not None, fg)
        st, j = manda(c, c=G, origen=fg.get("origen"), tipo=fg.get("tipo"), ct=fg.get("ct", 0), para=fg.get("para"), cc=fg.get("cc"),
                      asunto=fg.get("asunto"), html="<p>Respuesta gmail zx</p>")
        RG = j.get("id", 0)
        b.c("Gmail · la respuesta queda «Enviado»", st == 200 and hasta(c, RG, "Enviado", 20), (st, j, salida(c, RG)))
        eg = salidos(c, "Re: ZX-P2 presupuesto", ANA)
        b.igual("Gmail · la respuesta ha salido exactamente una vez", len(eg), 1)
        eg = (eg or [{}])[0]
        b.c("Gmail · In-Reply-To, References y conversación del original",
            eg.get("irt") == g["mid"] and eg.get("refs") == [g["mid"]] and g.get("thread") and (eg.get("reply") or {}).get("thread") == g["thread"], (eg, g))
        b.c("Gmail · destinatarios correctos", dirs(eg.get("to")) + dirs(eg.get("cc")) == ["jordi@cliente2.example", "otra@" + EXT] or
            sorted(dirs(eg.get("to")) + dirs(eg.get("cc"))) == sorted(["jordi@cliente2.example", "otra@" + EXT]), eg)
        for vuelta in ("antes de sincronizar", "tras sincronizar dos veces"):
            rg = busca(c, G, "Re: ZX-P2 presupuesto")
            b.c(f"Gmail · {vuelta}: una sola copia, en Enviados y en la conversación del original",
                [x["carpeta"] for x in rg] == ["enviados"] and rg[0]["hilo"] == og.get("hilo"), (rg, og))
            c.sincronizar(G)
            c.sincronizar(G)
        b.c("Gmail · el original queda marcado como respondido", "Respondido" in marcas(c, OG), marcas(c, OG))
        b.igual("Gmail sin permiso de modificación: responder no pide ningún cambio al proveedor", llamadas(c, ANA, "modify"), 0)
        # ── la respuesta se queda en su cuenta: no se puede responder desde otra que no sea la del mensaje… si se manipula, sin el hilo de otro
        b.igual("total de envíos: la respuesta y el reenvío de IMAP y la respuesta de Gmail", len(c.enviados()), 3)
        ap = apunte(c, "correo_enviar")
        b.c("los envíos quedan en el registro de actividad", ap is not None, ap)


def fallos_de_envio(b):
    with instancia(b, sim=["--sent-delay", "0.3"]) as c:
        H, G = c.ids[HOLA], c.ids[ANA]
        empresa(c, undo=0)

        def intento(nombre, cuenta, dir_, modo, asunto, **campos):
            """Envía con un fallo inyectado solo en el envío. Devuelve (id de salida, llamadas de envío antes)."""
            antes = llamadas(c, dir_, "send")
            fallo(c, dir_, modo, ["send"], **campos)
            st, j = manda(c, c=cuenta, para=f"uno@{EXT}", asunto=asunto)
            b.c(f"{nombre}: el CRM acepta el envío y lo intenta", st == 200 and j.get("ok"), (st, j))
            return j.get("id", 0), antes

        # ── fallos SIN certeza: no se sabe si salió
        casos = [("IMAP · respuesta perdida (send_lost)", H, HOLA, "send_lost", "ZX-F1 perdido", 0),
                 ("Gmail · corte de red al enviar (network)", G, ANA, "network", "ZX-F2 red", 0),
                 ("Gmail · salió pero no se confirmó (send_unknown)", G, ANA, "send_unknown", "ZX-F3 sin confirmar", 1),
                 ("IMAP · salió pero no se confirmó (send_unknown)", H, HOLA, "send_unknown", "ZX-F4 sin confirmar", 1)]
        ids = {}
        for nombre, cuenta, dir_, modo, asunto, reales in casos:
            ids[asunto] = intento(nombre, cuenta, dir_, modo, asunto)
            hasta(c, ids[asunto][0], "Pendiente de comprobación", 15)
        time.sleep(9)       # varias vueltas del envío en segundo plano: no debe reintentar solo
        for nombre, cuenta, dir_, modo, asunto, reales in casos:
            oid, antes = ids[asunto]
            s = salida(c, oid) or ""
            b.c(f"{nombre}: queda «Pendiente de comprobación», con aviso de que no se sabe si salió",
                "Pendiente de comprobación" in s and "No sabemos si este correo llegó a salir" in s and "Comprobar ahora" in s and "No enviado" not in s, s)
            b.igual(f"{nombre}: envíos reales en el proveedor (nunca 2)", len(salidos(c, asunto)), reales)
        b.igual("sin certeza · IMAP: el CRM no reintenta solo (2 intentos de envío en total para 2 correos)", llamadas(c, HOLA, "send"), ids["ZX-F1 perdido"][1] + 2)
        b.igual("sin certeza · Gmail: el CRM no reintenta solo (2 intentos de envío en total para 2 correos)", llamadas(c, ANA, "send"), ids["ZX-F2 red"][1] + 2)
        t = pide(c, "GET", "/buzon/salida?e=comprobar").text
        b.igual("el filtro «Por comprobar» de la bandeja de salida enseña los cuatro", len(re.findall(r"<li class='orow", t)), 4)
        # Gmail sabe comprobar: «Comprobar ahora»
        oid = ids["ZX-F3 sin confirmar"][0]
        st, j = salida_op(c, oid, "comprobar")
        b.c("Gmail · «Comprobar ahora» de un correo que sí salió: pasa a «Enviado» sin volver a enviarlo",
            st == 200 and "Enviado" in (salida(c, oid) or "") and len(salidos(c, "ZX-F3 sin confirmar")) == 1, (st, j, salida(c, oid)))
        oid = ids["ZX-F2 red"][0]
        st, j = salida_op(c, oid, "comprobar")
        b.c("Gmail · «Comprobar ahora» de un correo que no salió: no lo da por enviado ni lo envía por su cuenta",
            st == 200 and "Enviado" not in (salida(c, oid) or "").replace("No enviado", "") and len(salidos(c, "ZX-F2 red")) == 0, (st, j, salida(c, oid)))
        # IMAP no sabe comprobar: decide la persona
        oid = ids["ZX-F4 sin confirmar"][0]
        st, j = salida_op(c, oid, "comprobar")
        b.c("IMAP · «Comprobar ahora»: avisa de que el proveedor no lo permite y sigue pendiente",
            st == 200 and "Pendiente de comprobación" in (salida(c, oid) or ""), (st, j, salida(c, oid)))
        st, j = salida_op(c, oid, "enviado")
        b.c("IMAP · «Sí salió: marcar como enviado»: queda «Enviado» sin volver a enviarlo",
            st == 200 and "Enviado" in (salida(c, oid) or "") and len(salidos(c, "ZX-F4 sin confirmar")) == 1, (st, j, salida(c, oid)))
        # «No salió: volver a intentarlo» → borrador → enviar a mano
        for nombre, cuenta, asunto in (("IMAP", H, "ZX-F1 perdido"), ("Gmail", G, "ZX-F2 red")):
            oid = ids[asunto][0]
            st, j = salida_op(c, oid, "reintentar")
            b.c(f"{nombre} · «No salió: volver a intentarlo»: vuelve a ser un borrador (decisión de la persona)",
                st == 200 and j.get("ok") and "Borrador" in (salida(c, oid) or ""), (st, j, salida(c, oid)))
            st, j = manda(c, c=cuenta, b=oid, para=f"uno@{EXT}", asunto=asunto)
            espera(lambda: any(x in (salida(c, oid) or "") for x in ("Enviado", "Pendiente de comprobación", "No enviado")), 12)
            time.sleep(1)
            b.c(f"{nombre} · tras decidir la persona que no salió y enviarlo de nuevo a mano, el correo sale (una vez)",
                len(salidos(c, asunto)) == 1 and "Enviado" in (salida(c, oid) or ""), (len(salidos(c, asunto)), salida(c, oid)))
            b.c(f"{nombre} · en ningún caso sale dos veces", len(salidos(c, asunto)) <= 1, len(salidos(c, asunto)))
        b.c("el reintento manual queda en el registro de actividad", apunte(c, "correo_reintentar") is not None)

        # ── fallos CON certeza: no ha salido
        ciertos = [("IMAP · rechazo del proveedor (send_no)", H, HOLA, "send_no", "ZX-F5 rechazado", {}),
                   ("IMAP · límite del proveedor (limit)", H, HOLA, "limit", "ZX-F6 limite", {}),
                   ("Gmail · credencial rechazada (auth)", G, ANA, "auth", "ZX-F8 credencial", {})]
        for nombre, cuenta, dir_, modo, asunto, extra in ciertos:
            oid, antes = intento(nombre, cuenta, dir_, modo, asunto, **extra)
            hasta(c, oid, "No enviado", 15)
            time.sleep(7)
            s = salida(c, oid) or ""
            b.c(f"{nombre}: queda «No enviado» con el motivo y la opción de editarlo", "No enviado" in s and "Editar" in s and "Pendiente de comprobación" not in s, s)
            b.c(f"{nombre}: no ha salido nada y el CRM no lo reintenta solo",
                len(salidos(c, asunto)) == 0 and llamadas(c, dir_, "send") == antes + 1, (len(salidos(c, asunto)), llamadas(c, dir_, "send"), antes))
            f = formulario(c, f"b={oid}")
            b.c(f"{nombre}: el correo fallido se reabre en el redactor con su contenido", f["_hay"] and f.get("asunto") == asunto and f"uno@{EXT}" in f.get("para", ""), f)
            st, j = manda(c, c=cuenta, b=oid, para=f"uno@{EXT}", asunto=asunto)
            ok = hasta(c, oid, "Enviado", 15) and "No enviado" not in (salida(c, oid) or "")
            b.c(f"{nombre}: el reintento manual funciona y el correo sale exactamente una vez",
                st == 200 and ok and len(salidos(c, asunto)) == 1, (st, j, salida(c, oid), len(salidos(c, asunto))))
        # El operario no ha llegado a ponerse con él: espera su turno y sale, una vez.
        oid, antes = intento("Gmail · operario ocupado (busy)", G, ANA, "busy", "ZX-F7 ocupado")
        ok = hasta(c, oid, "Enviado", 40)
        b.c("Gmail · operario ocupado (busy): sale solo en cuanto puede, exactamente una vez",
            ok and len(salidos(c, "ZX-F7 ocupado")) == 1 and llamadas(c, ANA, "send") == antes + 2, (salida(c, oid), len(salidos(c, "ZX-F7 ocupado")), llamadas(c, ANA, "send"), antes))
        b.c("tras el fallo de credencial al enviar, no se ha borrado ningún mensaje de la cuenta", len(filas(c, G, "todos")) > 0)
        time.sleep(6)
        b.c("al final, ningún correo ha salido más de una vez",
            all(len(salidos(c, a)) <= 1 for a in set(e["subject"] for e in c.enviados())), sorted(e["subject"] for e in c.enviados()))


def reinicia(c):
    """Reinicia el CRM. `restart()` del arnés vuelve a iniciar sesión con el código de un solo
    uso de la ventana siguiente; dos reinicios dentro de la misma ventana de 30 s repetirían
    código y el CRM lo rechaza (correctamente), así que se espera al cambio de ventana."""
    while int(time.time() // 30) <= getattr(c, "_ventana_reinicio", -1):
        time.sleep(0.5)
    c.restart()
    c._ventana_reinicio = int(time.time() // 30)


def reinicio_con_envios(b):
    with instancia(b, sim=["--sent-delay", "0.3"]) as c:
        H, G = c.ids[HOLA], c.ids[ANA]
        empresa(c, undo=0)
        # 1) un envío programado para dentro de poco más de un minuto
        ahora = datetime.datetime.now(MADRID)
        hora = ahora.replace(second=0, microsecond=0) + datetime.timedelta(minutes=2 if ahora.second <= 50 else 3)
        st, j = manda(c, c=H, para=f"uno@{EXT}", asunto="ZX-X1 programado", op="programar", cuando=hora.strftime("%Y-%m-%dT%H:%M"))
        P = j.get("id", 0)
        b.c("programar un envío cercano: aceptado", st == 200 and j.get("ok") and "Programado para" in j.get("texto", ""), (st, j))
        # 2) IMAP: el proveedor tarda en atender el envío y el CRM se reinicia con él «enviando»
        #    («Enviando…» se lee desde que le toca salir: se reinicia cuando el proveedor ya tiene la petición)
        fallo(c, HOLA, "slow", ["send"], seconds=8)
        st, j = manda(c, c=H, para=f"uno@{EXT}", asunto="ZX-X2 a medias")
        E = j.get("id", 0)
        b.c("IMAP · con el proveedor lento el correo se ve «Enviando…»", hasta(c, E, "Enviando", 10) and espera(lambda: llamadas(c, HOLA, "send") == 1, 10, 0.1), salida(c, E))
        reinicia(c)
        s = salida(c, E) or ""
        b.c("IMAP · tras reiniciar, el correo que estaba «enviando» queda «Pendiente de comprobación» (no se repite solo)",
            "Pendiente de comprobación" in s and "no sabemos si llegó a salir" in s and "antes de repetirlo" in s, s)
        b.c("tras reiniciar, el programado sigue programado y sin enviar",
            "Programado para" in (salida(c, P) or "") and not salidos(c, "ZX-X1 programado"), salida(c, P))
        # 3) Gmail igual, y además un correo todavía en su ventana de deshacer
        while int(time.time() // 30) <= c._ventana_reinicio:
            time.sleep(0.5)
        fallo(c, ANA, "slow", ["send"], seconds=8)
        st, j = manda(c, c=G, para=f"uno@{EXT}", asunto="ZX-X3 a medias gmail")
        EG = j.get("id", 0)
        b.c("Gmail · con el proveedor lento el correo se ve «Enviando…»", hasta(c, EG, "Enviando", 10) and espera(lambda: llamadas(c, ANA, "send") == 1, 10, 0.1), salida(c, EG))
        empresa(c, undo=8)
        st, j = manda(c, c=H, para=f"uno@{EXT}", asunto="ZX-X4 en ventana")
        W = j.get("id", 0)
        b.c("un correo recién enviado queda en su ventana de deshacer", st == 200 and j.get("deshacer") is True and "Saliendo" in (salida(c, W) or ""), (st, j))
        reinicia(c)
        sg = salida(c, EG) or ""
        b.c("Gmail · tras reiniciar, el correo que estaba «enviando» queda «Pendiente de comprobación»", "Pendiente de comprobación" in sg, sg)
        b.c("un correo en espera de salir sobrevive al reinicio y sale una sola vez",
            hasta(c, W, "Enviado", 25) and len(salidos(c, "ZX-X4 en ventana")) == 1, (salida(c, W), len(salidos(c, "ZX-X4 en ventana"))))
        time.sleep(10)
        b.c("IMAP · el correo a medias no se ha enviado dos veces (0 o 1 envíos)", len(salidos(c, "ZX-X2 a medias")) <= 1, len(salidos(c, "ZX-X2 a medias")))
        b.c("Gmail · el correo a medias no se ha enviado dos veces (0 o 1 envíos)", len(salidos(c, "ZX-X3 a medias gmail")) <= 1, len(salidos(c, "ZX-X3 a medias gmail")))
        b.igual("Gmail · el CRM no ha vuelto a pedir el envío a medias tras reiniciar (1 petición)", llamadas(c, ANA, "send"), 1)
        b.igual("IMAP · el CRM no ha vuelto a pedir el envío a medias tras reiniciar (2 peticiones: el correo a medias y el de la ventana)", llamadas(c, HOLA, "send"), 2)
        b.c("los dos siguen «Pendiente de comprobación» a la espera de una persona",
            "Pendiente de comprobación" in (salida(c, E) or "") and "Pendiente de comprobación" in (salida(c, EG) or ""), (salida(c, E), salida(c, EG)))
        if salidos(c, "ZX-X3 a medias gmail"):
            st, j = salida_op(c, EG, "comprobar")
            b.c("Gmail · «Comprobar ahora» tras el reinicio lo da por enviado sin repetirlo",
                "Enviado" in (salida(c, EG) or "") and len(salidos(c, "ZX-X3 a medias gmail")) == 1, (st, j, salida(c, EG)))
        else:
            b.nota("Gmail: el simulador no llegó a anotar el envío a medias; «Comprobar ahora» tras el reinicio no se ha ejercitado en esta pasada")
        # 4) el programado sale a su hora, una vez
        falta = (hora - datetime.datetime.now(MADRID)).total_seconds()
        b.c("antes de su hora el programado no ha salido", falta < 0 or not salidos(c, "ZX-X1 programado"), falta)
        if falta > 0:
            time.sleep(falta)
        b.c("llegada su hora, el programado sale solo", hasta(c, P, "Enviado", 20), salida(c, P))
        reinicia(c)
        time.sleep(7)
        b.igual("el programado ha salido exactamente una vez, también tras otro reinicio", len(salidos(c, "ZX-X1 programado")), 1)
        b.c("ningún correo de la instancia ha salido dos veces",
            all(len(salidos(c, a)) == 1 for a in set(e["subject"] for e in c.enviados())), sorted(e["subject"] for e in c.enviados()))


def permisos_del_redactor(b):
    with instancia(b, sim=["--sent-delay", "0.3"]) as c:
        H, V, G, K, A = (c.ids[x] for x in (HOLA, VENTAS, ANA, CARLOS, ADMIN))
        empresa(c, undo=0)
        JORDI, MARTA = "jordi@cliente2.example", "marta@cliente1.example"       # fichas de laura y de carlos
        entrega(c, HOLA, "ZX-L1 de la ficha de laura", de=("Jordi Puig", JORDI), to=[{"n": "", "a": HOLA}], cc=[{"n": "Socio", "a": "socio@" + EXT}])
        entrega(c, HOLA, "ZX-L2 de la ficha de carlos", de=("Marta Ferrer", MARTA), to=[{"n": "", "a": HOLA}])
        c.sincronizar(H)
        o1 = (uno(c, H, "ZX-L1 de la ficha de laura") or {}).get("id", 0)
        o2 = (uno(c, H, "ZX-L2 de la ficha de carlos") or {}).get("id", 0)
        b.c("los dos mensajes de partida están en la bandeja", o1 and o2, (o1, o2))
        esperados = []          # asuntos que deben salir

        # ── quien no tiene permiso: 403 en el servidor
        variantes = lambda: [("enviar", {}), ("responder", dict(origen=o1, tipo="respuesta", ct=1)), ("reenviar", dict(origen=o1, tipo="reenvio", ct=1)),
                             ("programar", dict(op="programar", cuando=a_la_hora(5)))]
        for quien, que in (("nora", "solo lectura, sin correo"), ("marta", "correo solo para ver"), ("gema", "contabilidad, sin correo")):
            for nombre, campos in variantes():
                st, j = manda(c, who=quien, c=H, para=JORDI, asunto=f"ZX-N {quien} {nombre}", **campos)
                b.igual(f"{quien} ({que}) · {nombre}: 403 en el servidor", st, 403)
        for quien in ("nora", "gema"):
            b.igual(f"{quien} · abrir el redactor: 403", pide(c, "GET", f"/buzon/redactar?c={H}", who=quien).status, 403)
            b.igual(f"{quien} · guardar un borrador: 403", guarda(c, who=quien, c=H, para=JORDI, asunto="ZX-N borrador")[0], 403)
            b.igual(f"{quien} · bandeja de salida: 403", pide(c, "GET", "/buzon/salida", who=quien).status, 403)
            b.igual(f"{quien} · sugerencias de destinatarios: 403", pide(c, "GET", "/buzon/destinatarios?q=cliente", who=quien, js=True).status, 403)
        # javi (atención al cliente): envía y responde, pero no reenvía ni programa
        st, j = manda(c, who="javi", c=H, para=JORDI, asunto="ZX-J enviar")
        b.c("javi (atención al cliente) · enviar: permitido", st == 200 and j.get("ok"), (st, j))
        esperados.append("ZX-J enviar")
        st, j = manda(c, who="javi", c=H, para=JORDI, asunto="ZX-J reenviar", origen=o1, tipo="reenvio", ct=1)
        b.igual("javi (sin permiso de reenvíos) · reenviar: 403 en el servidor", st, 403)
        st, j = manda(c, who="javi", c=H, para=JORDI, asunto="ZX-J programar", op="programar", cuando=a_la_hora(5))
        b.igual("javi (sin permiso de envío programado) · programar: 403 en el servidor", st, 403)
        b.igual("javi · preparar un reenvío en el redactor: 403", pide(c, "GET", f"/buzon/redactar?rv={o1}", who="javi").status, 403)

        # ── nadie envía desde una cuenta que no puede usar, aunque manipule el campo de cuenta
        for quien, cuenta, que in (("laura", G, "la personal de ana"), ("carla", G, "la personal de ana"), ("carlos", G, "la personal de ana"),
                                   ("ana", K, "la personal de carlos, siendo propietaria"), ("bruno", K, "la personal de carlos, siendo administrador"),
                                   ("laura", K, "la personal de carlos"), ("laura", A, "administracion@, que no le toca"), ("javi", A, "administracion@, que no le toca"),
                                   ("ana", 999, "una cuenta que no existe")):
            st, j = manda(c, who=quien, c=cuenta, para=JORDI, asunto=f"ZX-T {quien} {cuenta}")
            b.c(f"{quien} no envía desde {que}: rechazado", st in (403, 404, 422) and not j.get("ok"), (st, j))
            st, j = guarda(c, who=quien, c=cuenta, para=JORDI, asunto=f"ZX-T {quien} {cuenta}")
            b.c(f"{quien} tampoco guarda un borrador en {que}", st in (403, 404, 422) and not j.get("ok"), (st, j))
        st, j = guarda(c, who="laura", c=H, para=JORDI, asunto="ZX-T cambio de cuenta")
        bl = j.get("id", 0)
        st, j = manda(c, who="laura", c=G, b=bl, para=JORDI, asunto="ZX-T cambio de cuenta")
        b.c("laura: cambiar a mano la cuenta de un borrador suyo por la personal de ana: rechazado", st in (403, 404, 422) and not j.get("ok"), (st, j))
        st, j = manda(c, who="carlos", c=K, para="quien-sea@" + EXT, asunto="ZX-C desde su buzón personal")
        b.c("carlos sí envía desde su buzón personal, a cualquier dirección", st == 200 and j.get("ok"), (st, j))
        esperados.append("ZX-C desde su buzón personal")
        f = formulario(c, f"c={G}", "laura")
        b.c("el redactor de laura no ofrece cuentas personales ajenas ni administracion@", f["_hay"] and not ({G, K, A} & set(f["_cuentas"])), f["_cuentas"])
        f = formulario(c, f"c={K}", "ana")
        b.c("el redactor de la propietaria no ofrece el buzón personal de carlos", f["_hay"] and K not in f["_cuentas"], f["_cuentas"])

        # ── borradores y salida ajenos
        st, j = manda(c, c=H, para="uno@" + EXT, asunto="ZX-A programado de ana", op="programar", cuando=a_la_hora(4))
        pa = j.get("id", 0)
        b.c("ana programa un envío", st == 200 and pa, (st, j))
        b.c("la bandeja de salida de carla no enseña lo de ana", salida(c, pa, "carla") is None and "ZX-A programado de ana" not in pide(c, "GET", "/buzon/salida", who="carla").text)
        for op in ("cancelar", "deshacer", "descartar", "enviado", "reintentar"):
            st, j = salida_op(c, pa, op, "carla")
            b.c(f"carla no puede «{op}» el envío de ana", st in (403, 404) and "Programado para" in (salida(c, pa) or ""), (st, j, salida(c, pa)))
        st, j = manda(c, who="carla", c=H, b=pa, para="otro@" + EXT, asunto="ZX-A secuestrado")
        b.c("carla no puede enviar el borrador de ana cambiándole el destinatario", st in (403, 404) and "uno@" + EXT in (salida(c, pa) or ""), (st, j, salida(c, pa)))
        salida_op(c, pa, "cancelar")

        # ── política de destinatarios desde un buzón compartido (recipients_ok)
        def laura(nombre, espera_, asunto, **campos):
            st, j = manda(c, who="laura", c=H, asunto=asunto, **campos)
            if espera_ == 200:
                b.c(f"laura desde hola@ · {nombre}: permitido", st == 200 and j.get("ok"), (st, j))
                esperados.append(asunto)
            else:
                b.c(f"laura desde hola@ · {nombre}: 403 con explicación", st == 403 and "solo puedes escribir a contactos que ves" in j.get("error", ""), (st, j))
        laura("a un contacto suyo", 200, "ZX-D1", para=JORDI)
        laura("a la ficha de otro comercial", 403, "ZX-D2", para=MARTA)
        laura("a una dirección externa", 403, "ZX-D3", para="desconocida@" + EXT)
        laura("a su contacto con copia a una externa", 403, "ZX-D4", para=JORDI, cc="desconocida@" + EXT)
        laura("a su contacto con copia oculta a una externa", 403, "ZX-D5", para=JORDI, cco="desconocida@" + EXT)
        laura("a una dirección que imita la de su contacto (dominio alargado)", 403, "ZX-D6", para=JORDI + ".zx-falso.example")
        laura("a una dirección que imita la de su contacto (otro dominio, mismo nombre)", 403, "ZX-D7", para="Jordi Puig <jordi@cliente2-zx.example>")
        ve = [f["id"] for f in filas(c, H, "todos", "laura")]
        b.c("laura no ve en hola@ el mensaje de la ficha de carlos", o2 not in ve, ve)
        if o1 in ve:
            laura("responder a todos en la conversación de su ficha (incluye a un participante externo)", 200, "Re: ZX-L1 de la ficha de laura",
                  origen=o1, tipo="todos", ct=1, para=JORDI, cc="socio@" + EXT)
            laura("responder añadiendo a alguien ajeno a la conversación", 403, "ZX-D8", origen=o1, tipo="todos", ct=1, para=JORDI, cc="intruso@" + EXT)
            laura("reenviar esa conversación a una dirección externa", 403, "ZX-D9", origen=o1, tipo="reenvio", ct=1, para="intruso@" + EXT)
        else:
            b.nota("con los roles de la empresa ficticia nadie tiene la bandeja limitada a «sus fichas» (laura envía pero no lee hola@): "
                   "la excepción de «participantes de la conversación» de recipients_ok no se ha podido ejercitar")
        st, j = manda(c, who="laura", c=H, asunto="ZX-D10", origen=o2, tipo="respuesta", ct=1, para=MARTA)
        b.c("laura desde hola@ · «responder» a un mensaje que no puede ver para escribir a su remitente: rechazado", st in (403, 404) and not j.get("ok"), (st, j))
        st, j = manda(c, who="carlos", c=H, para=MARTA, asunto="ZX-D11")
        b.c("carlos desde hola@ · a su propia ficha: permitido", st == 200 and j.get("ok"), (st, j))
        esperados.append("ZX-D11")
        st, j = manda(c, who="carlos", c=H, para=JORDI, asunto="ZX-D12")
        b.c("carlos desde hola@ · a la ficha de laura: 403", st == 403, (st, j))
        st, j = manda(c, c=H, para="quien-sea@" + EXT, asunto="ZX-D13 propietaria")
        b.c("la propietaria desde hola@ · a cualquier dirección: permitido", st == 200 and j.get("ok"), (st, j))
        esperados.append("ZX-D13 propietaria")
        # la respuesta no puede colgarse de un mensaje ajeno
        mk = (filas(c, K, "todos", "carlos") or [{}])[0]
        st, j = manda(c, c=H, origen=mk.get("id", 0), tipo="respuesta", ct=1, para="quien-sea@" + EXT, asunto="ZX-D14 hilo ajeno")
        time.sleep(4)
        e = (salidos(c, "ZX-D14 hilo ajeno") or [{}])[0]
        b.c("la propietaria no puede colgar una respuesta de un mensaje del buzón personal de carlos (rechazado, o sale sin sus cabeceras ni su texto)",
            st in (403, 404, 422) or (not e.get("irt") and not e.get("refs") and not e.get("reply")), (st, j, {k: e.get(k) for k in ("irt", "refs", "reply")}))
        if st == 200:
            esperados.append("ZX-D14 hilo ajeno")

        # ── inyección de cabeceras
        for nombre, campos in (("destinatario con salto de línea y «Bcc:»", dict(para=f"uno@{EXT}\r\nBcc: malo@{EXT}")),
                               ("copia con salto de línea y «Bcc:»", dict(para=f"uno@{EXT}", cc=f"dos@{EXT}\r\nBcc: malo@{EXT}")),
                               ("nombre del destinatario con salto de línea", dict(para=f"\"Uno\r\nBcc: malo@{EXT}\" <uno@{EXT}>"))):
            st, j = manda(c, c=H, asunto="ZX-I destinatarios", **campos)
            b.c(f"inyección · {nombre}: rechazado", st == 422 and not j.get("ok"), (st, j))
            st, j = guarda(c, c=H, asunto="ZX-I destinatarios", **campos)
            b.c(f"inyección · {nombre}: tampoco se guarda como borrador", st == 422 and not j.get("ok"), (st, j))
        # Un salto de línea entre dos direcciones válidas no es una cabecera: o se rechaza o son dos destinatarios a la vista.
        st, j = manda(c, c=H, para=f"uno@{EXT}\notra@{EXT}", asunto="ZX-I dos lineas")
        time.sleep(4)
        e = (salidos(c, "ZX-I dos lineas") or [{}])[0]
        b.c("inyección · dos direcciones separadas por un salto de línea: rechazado, o ambas quedan como destinatarios visibles y nada oculto",
            (st == 422 and not e) or (st == 200 and dirs(e.get("to")) == sorted(["uno@" + EXT, "otra@" + EXT]) and not e.get("cc") and not e.get("bcc")), (st, j, e))
        if e:
            b.nota("el servidor acepta el salto de línea como separador de direcciones en «Para» (no lo rechaza): salen las dos como destinatarios visibles")
        st, j = manda(c, c=H, para=f"uno@{EXT}", asunto=f"ZX-I asunto\r\nBcc: malo@{EXT}\r\nX-Zx: 1")
        b.c("inyección · asunto con saltos de línea y «Bcc:»: rechazado", st == 422 and not j.get("ok"), (st, j))
        time.sleep(5)
        iny = [e for e in c.enviados() if "ZX-I" in e["subject"]]
        b.c("inyección · en ningún caso llega al proveedor un salto de línea ni un destinatario añadido",
            all("\r" not in e["subject"] and "\n" not in e["subject"] and not e.get("bcc") and not e.get("cc") for e in iny)
            and not any("malo@" in json.dumps(e.get(k)) for e in c.enviados() for k in ("to", "cc", "bcc")), [(e["subject"], e["to"], e["bcc"]) for e in iny])
        esperados += [e["subject"] for e in iny]

        # ── sugerencias de destinatarios: solo fichas que la persona ve
        def sugiere(quien, q):
            r = pide(c, "GET", "/buzon/destinatarios?q=" + urllib.parse.quote(q), who=quien, js=True)
            return r.status, sorted(x.get("a", "") for x in (J(r) or []))
        b.igual("sugerencias · laura solo recibe sus fichas", sugiere("laura", "cliente"), (200, sorted([JORDI, "andres@cliente4.example", "pablo@cliente6.example"])))
        b.igual("sugerencias · carlos solo recibe sus fichas", sugiere("carlos", "cliente"), (200, sorted([MARTA, "lucia@cliente3.example", "carmen@cliente5.example"])))
        b.igual("sugerencias · laura buscando por nombre una ficha ajena no recibe nada", sugiere("laura", "Marta Ferrer"), (200, []))
        b.igual("sugerencias · laura buscando por empresa una ficha ajena no recibe nada", sugiere("laura", "Dental"), (200, []))
        st, todo = sugiere("ana", "cliente")
        b.c("sugerencias · la propietaria recibe las de toda la empresa", st == 200 and {JORDI, MARTA} <= set(todo) and len(todo) >= 8, todo)
        b.igual("sugerencias · con menos de dos letras no devuelve nada", sugiere("ana", "c")[1], [])
        b.c("sugerencias · no devuelven cuentas del propio CRM ni direcciones de la plantilla",
            not any("demo.example" in x for x in todo), todo)

        # ── ver la bandeja sin poder abrir los mensajes: la página no ofrece lo que se le va a negar
        CITAN = {"responder": f"redactar?r={o1}'", "imprimir": f"/buzon/m/{o1}/imprimir"}
        VIAS = ((f"/buzon/redactar?r={o1}", 404), (f"/buzon/m/{o1}/imprimir", 403), (f"/buzon/m/{o1}/marco", 403))
        ve = lambda: pide(c, "GET", f"/buzon?m={o1}", who="javi")
        antes = ve()
        b.igual("javi con lectura · el mensaje ofrece responder e imprimir", [antes.status] + [x in antes.text for x in CITAN.values()], [200, True, True])
        b.igual("javi con lectura · las dos páginas se abren", [pide(c, "GET", v, who="javi").status for v, _ in VIAS], [200, 200, 200])
        r = c.post(f"/ajustes/equipo/usuarios/{c.datos['usuarios']['javi']['id']}", [("convertido", "1"), ("p.buzon_lectura.ver", "0")])
        b.igual("se quita a javi la lectura de mensajes, no la bandeja", r.status, 303)
        ahora = ve()
        b.c("javi sin lectura · ve la cabecera del mensaje y el aviso, no su contenido",
            ahora.status == 200 and "no abrir el contenido de los mensajes" in ahora.text and "class=mtext" not in ahora.text and "class=mframe" not in ahora.text, ahora.status)
        for nombre, enlace in CITAN.items():
            b.c(f"javi sin lectura · no se le ofrece {nombre}", enlace not in ahora.text)
        b.igual("javi sin lectura · el servidor lo niega aunque escriba la dirección", [pide(c, "GET", v, who="javi").status for v, _ in VIAS], [e for _, e in VIAS])

        # ── balance: solo ha salido lo permitido
        time.sleep(5)
        b.igual("al final han salido exactamente los correos permitidos, una vez cada uno", sorted(e["subject"] for e in c.enviados()), sorted(esperados))
        b.c("ninguno ha salido desde la cuenta personal de ana, y desde la de carlos solo el suyo",
            not salidos(c, cuenta=ANA) and [e["subject"] for e in salidos(c, cuenta=CARLOS)] == ["ZX-C desde su buzón personal"],
            [(e["account"], e["subject"]) for e in c.enviados()])


# ═══════════════════════════════════════════════════════════════ 4 · INTEGRACIÓN CON EL CRM
ETAPAS = {"Lead", "Oportunidad", "Cliente", "Contacto", "Cliente potencial"}


def crm_op(c, m, op, who="ana", **campos):
    """POST /buzon/crm. Devuelve (estado HTTP, aviso de la redirección)."""
    r = pide(c, "POST", "/buzon/crm", dict(dict(m=m, op=op, volver=f"/crm/buzon/m/{m}"), **campos), who=who)
    return r.status, aviso(r)


def lateral(c, id, who="ana"):
    """Texto del panel contextual del CRM junto al mensaje («» si no hay)."""
    t = panel(c, id, who).text
    i = t.find("<aside class=mcrm")
    return limpio(t[i:]) if i >= 0 else ""


def ficha(c, correo):
    """Fichas (de la copia de seguridad) con esa dirección exacta."""
    return [x for x in fichas(c) if x.get("email") == correo]


def integracion_crm(b):
    with instancia(b) as c:
        H = c.ids[HOLA]
        NUEVA = "nuria@nuevo-zx.example"
        parecidos = [("Raúl Ferrer", "raul@cliente1.example"), ("Marta Ferrer", "marta.ferrer@correo-personal.example"),
                     ("Núria Puig", "nuria@cliente2.example"), ("Jordi Puig", "jordi.puig@puig-consultores.example"),
                     ("Lucía Navarro", "lucia@cliente3.example.com"), ("Andrés Molina", "andres@cliente44.example"),
                     ("Sergio Campos (hijo)", "sergio.jr@cliente8.example"), ("Marta Ferrer", "marta@cliente1.example.zx-falso.example"),
                     ("Marta Ferrer", "marta+otra@cliente1.example"), ("marta@cliente1.example", "impostora@" + EXT)]
        n0 = len(fichas(c))
        h0 = {x["id"]: json.dumps(x, ensure_ascii=False, sort_keys=True) for x in fichas(c)}
        entrega(c, HOLA, "ZX-K1 conocida", de=("Marta Ferrer", "marta@cliente1.example"))
        entrega(c, HOLA, "ZX-K1 antigua", de=("Marta Ferrer", "marta@cliente1.example"), date=int(time.time()) - 40 * 86400)
        entrega(c, HOLA, "ZX-K2 desconocida", de=("Nuria Prado", NUEVA), texto="Hola, quería pedir un presupuesto de mantenimiento zx-original.")
        entrega(c, HOLA, "ZX-K2 segundo correo", de=("Nuria Prado", NUEVA))
        entrega(c, HOLA, "ZX-K5 otra desconocida", de=("Íñigo Beltrán", "inigo@panaderia-zx.example"))
        entrega(c, HOLA, "ZX-K9 ficha sin responsable", de=("Rosa Marín", "rosa@cliente9.example"))
        for i, (nombre, dir_) in enumerate(parecidos):
            entrega(c, HOLA, f"ZX-KP{i} parecido", de=(nombre, dir_), texto=f"Soy {nombre}. Escribo por el presupuesto.")
        c.sincronizar(H)
        id_ = lambda asunto, who="ana": (uno(c, H, asunto, who) or {}).get("id", 0)
        k1, k2, k2b, k5, k9 = (id_(a) for a in ("ZX-K1 conocida", "ZX-K2 desconocida", "ZX-K2 segundo correo", "ZX-K5 otra desconocida", "ZX-K9 ficha sin responsable"))
        b.c("los mensajes de partida están en la bandeja", all((k1, k2, k2b, k5, k9)), (k1, k2, k2b, k5, k9))
        b.igual("sincronizar correo de remitentes desconocidos no crea fichas", len(fichas(c)), n0)
        marta = next(x for x in fichas(c) if x["email"] == "marta@cliente1.example")
        b.c("correo de hace más de 30 días de una clienta conocida: entra en la bandeja vinculado a su ficha, y ni ese ni el reciente se copian en el historial",
            id_("ZX-K1 antigua") and "Abrir la ficha" in lateral(c, id_("ZX-K1 antigua"))
            and not any("ZX-K1" in h for h in marta.get("history", [])),
            (id_("ZX-K1 antigua"), [h[:90] for h in marta.get("history", [])][-4:]))

        # ── panel contextual
        p = lateral(c, k1)
        b.c("remitente con ficha (dirección exacta): la fila lleva su etapa y el panel enseña la ficha",
            "Cliente" in (uno(c, H, "ZX-K1 conocida") or {}).get("marcas", []) and "Clínica Dental Sonrisa" in p and "600 001 001" in p and "Carlos Mora" in p, p[:400])
        p = lateral(c, k2)
        b.c("remitente desconocido: «Sin ficha», con vincular y crear lead, sin datos de nadie",
            "Sin ficha" in p and "Crear lead" in p and "Vincular a una ficha existente" in p and "Si ya existe una ficha con esta dirección no se crea otra" in p, p[:500])
        # javi (atención al cliente) lee hola@ pero no ve la ficha de Rosa Marín
        pj = lateral(c, k9, "javi")
        pa = lateral(c, k9)
        b.c("la propietaria ve la ficha de Rosa junto al correo", "Óptica Mirada" in pa and "600 009 009" in pa, pa[:300])
        b.c("quien no puede ver la ficha no recibe sus datos en el panel (ni empresa, ni teléfono, ni etapa)",
            pj and "Óptica Mirada" not in pj and "600 009 009" not in pj and "Abrir la ficha" not in pj and "Sin ficha" in pj, pj[:400])
        b.c("quien no puede ver la ficha tampoco ve su etapa en la lista", not (set((uno(c, H, "ZX-K9 ficha sin responsable", "javi") or {}).get("marcas", ["?"])) & ETAPAS),
            uno(c, H, "ZX-K9 ficha sin responsable", "javi"))
        t = pide(c, "GET", f"/buzon/m/{k9}", who="javi").text
        b.c("la página completa del mensaje tampoco filtra la ficha a quien no la ve", "Óptica Mirada" not in t and "600 009 009" not in t)
        for op, campos in (("tarea", dict(texto="Tarea colada zx", fecha="2027-02-01")), ("oportunidad", dict(texto="Oportunidad colada zx", importe="10")),
                           ("vincular", dict(ficha=9)), ("lead", dict(nombre="Rosa bis", empresa="X"))):
            st, av = crm_op(c, k9, op, "javi", **campos)
            b.c(f"quien no ve la ficha no puede «{op}» sobre ella desde el correo", st in (403, 404), (st, av))
        st, av = crm_op(c, k9, "vincular", "javi", busca="rosa@cliente9.example")
        b.c("quien no ve la ficha no la encuentra al buscar para vincular", "Ninguna ficha coincide" in av, (st, av))
        rosa = (ficha(c, "rosa@cliente9.example") or [{}])[0]
        b.c("la ficha que javi no ve sigue intacta y sin duplicar",
            len(ficha(c, "rosa@cliente9.example")) == 1 and "colada zx" not in json.dumps(rosa, ensure_ascii=False) and len(fichas(c)) == n0, len(fichas(c)))

        # ── remitente desconocido → lead, sin duplicar
        st, av = crm_op(c, k2, "lead", nombre="Nuria Prado", empresa="Prado SL zx", telefono="600 999 111")
        b.c("crear lead desde el correo: hecho y vinculado", st == 303 and "Lead creado y vinculado" in av, (st, av))
        fs = ficha(c, NUEVA)
        b.c("el lead tiene nombre, empresa, teléfono, la dirección del remitente y etapa «Lead»",
            len(fs) == 1 and fs[0]["name"] == "Nuria Prado" and fs[0]["company"] == "Prado SL zx" and fs[0]["phone"].replace(" ", "") == "600999111" and fs[0]["stage"] == "Lead", fs)
        N = fs[0]["id"] if fs else 0
        b.igual("hay exactamente una ficha más", len(fichas(c)), n0 + 1)
        for m, cual in ((k2, "el mismo mensaje"), (k2b, "otro mensaje del mismo remitente")):
            st, av = crm_op(c, m, "lead", nombre="Nuria Prado", empresa="Prado SL zx", telefono="600 999 111")
            b.c(f"repetir «crear lead» desde {cual}: no duplica la ficha", len(ficha(c, NUEVA)) == 1 and len(fichas(c)) == n0 + 1, (st, av, len(fichas(c))))
        b.c("la conversación desde la que se creó el lead queda vinculada a su ficha",
            "Lead" in (uno(c, H, "ZX-K2 desconocida") or {}).get("marcas", []) and "Prado SL zx" in lateral(c, k2), uno(c, H, "ZX-K2 desconocida"))
        p = lateral(c, k2b)
        b.c("el otro correo que ya había de esa misma dirección exacta queda vinculado o, al menos, propone esa ficha («misma dirección») para vincular con un clic",
            "Lead" in (uno(c, H, "ZX-K2 segundo correo") or {}).get("marcas", []) or ("Posibles fichas" in p and "Prado SL zx" in p and "misma dirección" in p), p[:200])
        if "Sin ficha" in p:
            b.nota("al crear un lead solo se vincula la conversación de origen; el correo anterior de esa misma dirección sigue «Sin ficha» "
                   "(propone la ficha como «misma dirección»), mientras que el que llega después sí se vincula solo")
        entrega(c, HOLA, "ZX-K2 tercer correo", de=("Nuria Prado", NUEVA))
        c.sincronizar(H)
        b.c("el correo que llega después de esa dirección exacta se vincula solo a su ficha, sin crear otra",
            "Lead" in (uno(c, H, "ZX-K2 tercer correo") or {}).get("marcas", []) and len(fichas(c)) == n0 + 1, uno(c, H, "ZX-K2 tercer correo"))
        st, av = crm_op(c, k5, "lead", nombre="Íñigo Beltrán", empresa="Panadería zx", oportunidad="1")
        f5 = (ficha(c, "inigo@panaderia-zx.example") or [{}])[0]
        b.c("crear lead «con oportunidad»: una ficha con la oportunidad del asunto del correo",
            st == 303 and len(ficha(c, "inigo@panaderia-zx.example")) == 1 and "ZX-K5 otra desconocida" in json.dumps(f5, ensure_ascii=False)
            and "ZX-K5 otra desconocida" in lateral(c, k5), (st, av, lateral(c, k5)[:300]))

        # ── tarea, oportunidad y nota interna
        st, av = crm_op(c, k2, "tarea", texto="Llamar a Nuria zx-tarea", fecha="2027-01-15")
        fN = (ficha(c, NUEVA) or [{}])[0]
        b.c("crear tarea desde el correo: queda como seguimiento de la ficha con su fecha",
            st == 303 and "Seguimiento creado" in av and any(t.get("text") == "Llamar a Nuria zx-tarea" and t.get("date") == "2027-01-15" for t in fN.get("tasks", [])), (st, av, fN.get("tasks")))
        st, av = crm_op(c, k2, "oportunidad", texto="Mantenimiento zx-oportunidad", importe="1200")
        p = lateral(c, k2)
        b.c("crear oportunidad desde el correo: aparece en la ficha con su importe",
            st == 303 and "Oportunidad creada" in av and "Mantenimiento zx-oportunidad" in p and "1.200,00 €" in p, (st, av, p[:500]))
        antes = sim1(c, HOLA, "ZX-K2 desconocida")
        st, av = crm_op(c, k2, "nota", texto="Nota interna zx-nota: pedir datos fiscales")
        t = panel(c, k2).text
        cuerpo_original = " ".join(re.findall(r"<div class=mtext>(.*?)</div>", t, re.S))
        b.c("nota interna: guardada y visible junto al mensaje con autora y fecha", st == 303 and "Nota interna guardada" in av and "Ana García · Nota interna zx-nota" in limpio(t), (st, av))
        b.c("nota interna: separada del contenido original del correo, que no cambia",
            "zx-original" in cuerpo_original and "zx-nota" not in cuerpo_original, limpio(cuerpo_original)[:300])
        b.c("nota interna: no toca el mensaje en el proveedor ni envía nada", sim1(c, HOLA, "ZX-K2 desconocida") == antes and len(c.enviados()) == 0)
        r = pide(c, "GET", f"/buzon/m/{k2}/original")
        b.c("nota interna: no aparece en el original descargado", r.status != 200 or "zx-nota" not in r.text, r.status)
        st, av = crm_op(c, k2, "nota", texto="")
        b.c("nota interna vacía: rechazada", st in (400, 403, 422), (st, av))
        st, av = crm_op(c, k2, "tarea", "nora", texto="zx colada", fecha="2027-01-15")
        b.igual("sin permiso de correo (nora): 403 en las acciones de CRM", st, 403)
        st, av = crm_op(c, k2, "nota", "carlos", texto="zx colada")
        b.c("quien no ve el mensaje (carlos no lee hola@) no puede anotar ni actuar sobre él", st in (403, 404) and "zx colada" not in panel(c, k2).text, (st, av))
        st, av = crm_op(c, k2, "inventada")
        b.igual("operación de CRM inexistente: 400", st, 400)

        # ── NO se vincula solo por nombre o dominio parecidos
        malos = []
        for i, (nombre, dir_) in enumerate(parecidos):
            f = uno(c, H, f"ZX-KP{i} parecido") or {}
            p = lateral(c, f.get("id", 0))
            if not f or set(f.get("marcas", [])) & ETAPAS or "Sin ficha" not in p or "Abrir la ficha" in p:
                malos.append((nombre, dir_, f.get("marcas"), p[:120]))
        b.c(f"ninguna de las {len(parecidos)} direcciones parecidas (mismo nombre, mismo dominio, dominio alargado, «+etiqueta», nombre con la dirección ajena) se vincula sola", not malos, malos)
        ahora = {x["id"]: x for x in fichas(c)}
        b.c("las fichas existentes no han recibido el correo de los parecidos",
            all("ZX-KP" not in json.dumps(ahora[i], ensure_ascii=False) for i in h0), [i for i in h0 if "ZX-KP" in json.dumps(ahora[i], ensure_ascii=False)])

        # ── vincular a mano a una ficha existente, y desvincular
        kp = id_("ZX-KP1 parecido")            # Marta Ferrer desde su correo personal
        st, av = crm_op(c, kp, "vincular", busca="zz-no-existe")
        b.c("vincular buscando algo que no existe: avisa y no vincula", "Ninguna ficha coincide" in av and "Sin ficha" in lateral(c, kp), (st, av))
        st, av = crm_op(c, kp, "vincular", busca="cliente")
        b.c("vincular con una búsqueda ambigua: pide precisar y no elige por su cuenta", "fichas coinciden" in av and "Sin ficha" in lateral(c, kp), (st, av))
        st, av = crm_op(c, kp, "vincular", ficha=99999)
        b.c("vincular a una ficha inexistente: rechazado", st == 404 and "Sin ficha" in lateral(c, kp), (st, av))
        st, av = crm_op(c, kp, "vincular", busca="marta@cliente1.example")
        p = lateral(c, kp)
        b.c("vincular a mano a la ficha existente: la conversación pasa a enseñar la ficha",
            st == 303 and "Conversación vinculada" in av and "Clínica Dental Sonrisa" in p and "Cliente" in (uno(c, H, "ZX-KP1 parecido") or {}).get("marcas", []), (st, av, p[:200]))
        b.igual("vincular a mano no crea fichas", len(fichas(c)), n0 + 2)
        marta0 = (ficha(c, "marta@cliente1.example") or [{}])[0]
        st, av = crm_op(c, kp, "desvincular")
        b.c("desvincular: la conversación deja de enseñar la ficha", st == 303 and "desvinculada" in av and "Sin ficha" in lateral(c, kp)
            and not (set((uno(c, H, "ZX-KP1 parecido") or {}).get("marcas", [])) & ETAPAS), (st, av))
        marta1 = (ficha(c, "marta@cliente1.example") or [{}])[0]
        b.c("desvincular conserva el historial, los seguimientos y los presupuestos de la ficha",
            marta1.get("history") == marta0.get("history") and marta1.get("tasks") == marta0.get("tasks") and marta1.get("quotes") == marta0.get("quotes") and marta1.get("history"),
            (len(marta0.get("history") or []), len(marta1.get("history") or [])))
        st, av = crm_op(c, k1, "desvincular")
        c.sincronizar(H)
        c.ctl("expire", account=HOLA)
        c.sincronizar(H)
        b.c("lo desvinculado a mano no se vuelve a vincular solo al sincronizar (ni tras una relectura completa)",
            "Sin ficha" in lateral(c, kp) and "Abrir la ficha" not in lateral(c, k1) and not (set((uno(c, H, "ZX-K1 conocida") or {}).get("marcas", [])) & ETAPAS),
            (lateral(c, k1)[:200], uno(c, H, "ZX-K1 conocida")))
        b.c("las notas internas, el lead y sus vínculos sobreviven a la relectura completa",
            "zx-nota" in panel(c, k2).text and "Prado SL zx" in lateral(c, k2) and len(fichas(c)) == n0 + 2, lateral(c, k2)[:200])

        # ── registro de actividad
        _, ap = registro(c)
        txt = lambda e: json.dumps(e, ensure_ascii=False)
        quien = lambda accion_, trozo: [e for e in ap if e.get("action") == accion_ and trozo in txt(e)]
        b.c("registro: lead creado desde el correo, con autora y remitente", any(e["actor"] == L("ana") for e in quien("correo_lead", NUEVA)), quien("correo_lead", ""))
        b.c("registro: vinculación manual con la ficha de destino", bool(quien("correo_vincular", "Ficha 1")), quien("correo_vincular", ""))
        b.c("registro: desvinculación con la ficha de origen", len(quien("correo_desvincular", "Ficha 1")) >= 2, quien("correo_desvincular", ""))
        hist = json.dumps((ficha(c, NUEVA) or [{}])[0].get("history"), ensure_ascii=False)
        b.c("historial de la ficha: constan el alta como lead, la tarea y la oportunidad creadas desde el correo, con su autora",
            "Contacto creado" in hist and "Llamar a Nuria zx-tarea" in hist and "Mantenimiento zx-oportunidad" in hist and L("ana") in hist, hist[:400])
        de_la_ficha = [(e["action"], e["target"]) for e in ap if e.get("target") == f"Ficha {N}"]
        b.c("registro de actividad: la tarea creada desde el correo", any("zx-tarea" in txt(e) or (e.get("target") == f"Ficha {N}" and "eguimiento" in txt(e)) for e in ap), de_la_ficha)
        b.c("registro de actividad: la oportunidad creada desde el correo", any("zx-oportunidad" in txt(e) or (e.get("target") == f"Ficha {N}" and "portunidad" in txt(e)) for e in ap), de_la_ficha)
        b.c("registro de actividad: la nota interna deja apunte (sin volcar su texto)",
            any("nota" in e.get("action", "") and "correo" in e.get("action", "") for e in ap) and not any("pedir datos fiscales" in txt(e) for e in ap),
            sorted(set(e["action"] for e in ap if "correo" in e.get("action", ""))))
        b.c("registro: los intentos de javi sobre la ficha que no ve no han cambiado nada a su nombre",
            not any(e["actor"] == L("javi") and e.get("action", "").startswith(("correo_lead", "correo_vincular")) for e in ap))
        b.c("el registro no guarda el cuerpo de los correos", not any("zx-original" in txt(e) for e in ap))


# ═══════════════════════════════════════════════════════════════ 5 · CUENTAS, ACCESO Y OAUTH SIMULADO
SECRETOS = re.compile(r"ya29\.|client_secret|refresh_token|access_token|id_token|1//0[\w-]{8,}|Bearer\s+[\w.-]{8,}|contraseña de aplicación:|password=", re.I)


def google(c, who="ana", **campos):
    """POST /ajustes/correo/google. Devuelve (estado HTTP, texto del aviso o de la redirección, respuesta)."""
    r = pide(c, "POST", "/ajustes/correo/google", campos, who=who)
    m = re.search(r"<h1>Google Workspace</h1><p>(.*?)</p>", r.text, re.S)
    return r.status, (html.unescape(m.group(1)) if m else aviso(r)), r


def enlace_google(r):
    """(ruta de retorno, state, code) del botón «Continuar en Google»."""
    m = re.search(r"href='([^']*/crm(/ajustes/correo/google/retorno\?[^']*))'", r.text)
    if not m:
        return "", "", ""
    ruta = html.unescape(m.group(2))
    q = urllib.parse.parse_qs(ruta.split("?", 1)[1])
    return ruta, q.get("state", [""])[0], q.get("code", [""])[0]


def conecta(c, correo, who="ana", **campos):
    """Flujo completo: start → URL de retorno → finish. Devuelve (estado, aviso) del finish."""
    st, av, r = google(c, who, op="start", email=correo, **campos)
    ruta, estado, codigo = enlace_google(r)
    if not estado:
        return st, av
    pide(c, "GET", ruta, who=who)
    st, av, r = google(c, who, op="finish", state=estado, code=codigo)
    return st, av


def sim_cuenta(c, correo):
    return next((x for x in c.ctl("accounts")["accounts"] if x["address"] == correo), {})


def cuentas_y_acceso(b):
    with instancia(b) as c:
        H, V, G, K, A = (c.ids[x] for x in (HOLA, VENTAS, ANA, CARLOS, ADMIN))
        g = c.datos["grupos"]
        paginas = []            # todo el HTML que pasa por aquí, para buscar secretos al final
        NV = "nueva.zx@demo.example"

        # ── alta de una cuenta con el OAuth simulado
        for quien in ("carla", "laura", "nora"):
            st, av, r = google(c, quien, op="start", email=NV)
            b.igual(f"{quien} no puede conectar cuentas de Google: 403", st, 403)
        st, av, r = google(c, op="start", email="esto no es un correo")
        b.c("conectar con una dirección mal escrita: aviso y nada más", "Revisa la dirección" in av and not enlace_google(r)[1], (st, av))
        st, av, r = google(c, op="start", email=HOLA)
        b.c("conectar por Google una dirección que ya entra por IMAP: rechazado con aviso", not enlace_google(r)[1] and st == 303 and "ya está conectada" in av, (st, av))
        st, av, r = google(c, op="start", email=NV)
        paginas.append(r.text)
        ruta, estado, codigo = enlace_google(r)
        b.c("start: el CRM enseña «Continuar en Google» con un enlace de retorno propio y un estado impredecible de 43 caracteres",
            st == 200 and "Google te pedirá" in limpio(r.text) and len(estado) == 43 and codigo == "simulado", (st, av, ruta))
        r = pide(c, "GET", ruta)
        paginas.append(r.text)
        b.c("URL de retorno: solo pide confirmar (formulario con el estado y el código), no conecta nada por sí sola",
            r.status == 200 and "Confirmar conexión" in r.text and f"value='{estado}'" in r.text and NV not in c.cuentas(), limpio(r.text)[:200])
        b.c("URL de retorno con un estado mal formado: «Conexión sin terminar»",
            "Conexión sin terminar" in pide(c, "GET", "/ajustes/correo/google/retorno?state=corto&code=simulado").text)
        st, av, r = google(c, "bruno", op="finish", state=estado, code=codigo)
        b.c("finish desde otra sesión (otro administrador con el estado de ana): rechazado y sin cuenta",
            "pertenece a otra sesión" in av and NV not in c.cuentas(), (st, av))
        st, av, r = google(c, op="start", email=NV)
        ruta, estado, codigo = enlace_google(r)
        st, av, r = google(c, op="finish", state=estado, code="denegado")
        paginas.append(r.text)
        b.c("consentimiento denegado (code=denegado): aviso claro y ninguna cuenta nueva",
            "Google no ha dado acceso" in av and NV not in c.cuentas() and not sim_cuenta(c, NV), (st, av))
        st, av, r = google(c, op="finish", state=estado, code="simulado")
        b.c("un estado ya usado (el del intento denegado) no sirve para un segundo finish", "ha caducado o pertenece a otra sesión" in av and NV not in c.cuentas(), (st, av))
        st, av, r = google(c, op="finish", state="A" * 43, code="simulado")
        b.c("finish con un estado inventado: rechazado", "ha caducado o pertenece a otra sesión" in av and NV not in c.cuentas(), (st, av))
        st, av = conecta(c, NV)
        b.c("flujo completo start → retorno → finish: «Cuenta de Google conectada»", st == 303 and "Cuenta de Google conectada" in av, (st, av))
        ids = c.cuentas()
        N = ids.get(NV, 0)
        b.c("la cuenta nueva existe en el CRM y en el proveedor simulado, con lectura y envío y sin gmail.modify",
            N and sorted(x.split("/")[-1] for x in sim_cuenta(c, NV).get("scopes", [])) == ["gmail.readonly", "gmail.send"], (ids, sim_cuenta(c, NV)))
        b.igual("conectar no descarga correo ni envía nada", (llamadas(c, NV, "sync"), llamadas(c, NV, "send"), len(c.enviados())), (0, 0, 0))
        tj = tarjetas(c).get(NV, "")
        paginas.append(pide(c, "GET", "/ajustes/correo").text)
        b.c("la cuenta recién descubierta figura «Sin configurar: nadie tiene acceso»", "Sin configurar" in tj, tj[:300])
        b.igual("abrir los ajustes tampoco descarga correo de la cuenta sin configurar", llamadas(c, NV, "sync"), 0)
        for quien in ("carla", "carlos", "javi", "laura"):
            st, j = sinc1(c, N, quien)
            b.c(f"sin configurar: {quien} no puede sincronizarla", not (st == 200 and j.get("ok")) and llamadas(c, NV, "sync") == 0, (st, j))
        st, j = sinc1(c, N)        # quien administra el correo sí tiene «Sincronizar ahora» en la tarjeta
        if st == 200 and j.get("ok") and llamadas(c, NV, "sync") > 0:
            b.nota(f"quien administra el correo puede pulsar «Sincronizar ahora» en una cuenta aún sin configurar: se descargan {j.get('nuevos')} mensajes "
                   "que nadie puede ver hasta que se configure el acceso")
        nadie = []
        for quien in ("ana", "bruno", "carla", "carlos", "javi", "laura"):
            if filas(c, N, "todos", quien) or filas(c, 0, "todos", quien, asunto="zx-no-coincide-nada") or N in formulario(c, f"c={N}", quien)["_cuentas"] \
                    or pide(c, "GET", f"/buzon/lista?v=todos&c={N}", who=quien).text.count("<li class='mrow") or NV in pide(c, "GET", "/buzon", who=quien).text:
                nadie.append(quien)
            st, j = manda(c, who=quien, c=N, para="jordi@cliente2.example", asunto="ZX-O desde la nueva")
            if st == 200:
                nadie.append(quien + " (envía)")
        b.c("hasta configurarla nadie la ve en la bandeja ni escribe desde ella, tampoco la propietaria (ni con el correo ya descargado)", not nadie, nadie)
        c.configurar(N, nombre="Nueva compartida", grupo=[g["Comercial"]], persona=[OWNER], ventana=90)
        c.sincronizar(N)
        b.c("una vez configurada como compartida de Comercial: la ven la propietaria y la directora comercial; no quien queda fuera (bruno)",
            len(filas(c, N, "todos")) > 0 and len(filas(c, N, "todos", "carla")) > 0 and not filas(c, N, "todos", "bruno") and not filas(c, N, "todos", "gema"),
            (len(filas(c, N, "todos")), len(filas(c, N, "todos", "carla")), len(filas(c, N, "todos", "bruno"))))
        b.c("registro: el alta de la cuenta de Google y su configuración", apunte(c, "correo_cuenta", target=NV, after="conectada con Google") is not None
            and apunte(c, "correo_cuenta", target=NV, after="Compartido") is not None, [(e["target"], e["after"]) for e in registro(c)[1] if e["action"] == "correo_cuenta"][-3:])

        # ── gmail.modify solo con confirmación expresa, y el conector lo rechaza si no está permitido
        st, av, r = google(c, op="start", email=ANA, modify=1)
        b.c("pedir gmail.modify sin marcar la confirmación: el CRM no inicia nada", not enlace_google(r)[1] and "confirmación" in av, (st, av))
        st, av, r = google(c, op="start", email=ANA, modify=1, confirm="yes")
        paginas.append(r.text)
        b.c("pedir gmail.modify con confirmación sin haberlo marcado en la aplicación: el conector lo rechaza y se dice dónde marcarlo",
            not enlace_google(r)[1] and "Integraciones → Google" in av, (st, av))
        b.c("la cuenta sigue sin gmail.modify", not any("modify" in s for s in sim_cuenta(c, ANA).get("scopes", ["modify"])), sim_cuenta(c, ANA))

        # ── buzones personales y compartidos
        b.c("el buzón personal de carlos solo lo ve carlos (ni la propietaria, ni el administrador, ni su directora)",
            len(filas(c, K, "todos", "carlos")) > 0 and not filas(c, K, "todos", "ana") and not filas(c, K, "todos", "bruno") and not filas(c, K, "todos", "carla"))
        intentos = [("añadiéndose como persona con acceso", dict(nombre="Carlos Mora", tipo="personal", titular=L("carlos"), persona=[OWNER], ventana=90)),
                    ("poniéndose como titular", dict(nombre="Carlos Mora", tipo="personal", titular=OWNER, personal_ok=1, ventana=90)),
                    ("convirtiéndolo en compartido para todos", dict(nombre="Carlos Mora", tipo="compartido", todos=1, ventana=90)),
                    ("convirtiéndolo en compartido solo para ella", dict(nombre="Carlos Mora", tipo="compartido", persona=[OWNER], ventana=90))]
        for nombre, campos in intentos:
            r = cuenta_post(c, K, **campos)
            tj = tarjetas(c).get(CARLOS, "")
            b.c(f"la propietaria no se da acceso al buzón personal de carlos desde los ajustes ({nombre})",
                not filas(c, K, "todos", "ana") and K not in formulario(c, f"c={K}")["_cuentas"] and "Personal de Carlos Mora" in tj, (r.status, aviso(r), tj[:160]))
        r = cuenta_post(c, K, who="bruno", nombre="Carlos Mora", tipo="compartido", todos=1, ventana=90)
        b.c("el administrador tampoco", not filas(c, K, "todos", "bruno") and "Personal de Carlos Mora" in tarjetas(c).get(CARLOS, ""), (r.status, aviso(r)))
        for quien, campos in (("ana", dict(op="delegar", id=K, persona=OWNER)), ("ana", dict(op="compartir", id=K, confirmar="si")),
                              ("laura", dict(op="delegar", id=K, persona=L("laura"))), ("bruno", dict(op="compartir", id=K, confirmar="si"))):
            r = pide(c, "POST", "/buzon/preferencias", campos, who=quien)
            b.c(f"{quien} no puede «{campos['op']}» el buzón personal de carlos desde sus preferencias",
                r.status in (403, 404) and "Personal de Carlos Mora" in tarjetas(c).get(CARLOS, "") and not filas(c, K, "todos", quien), (r.status, aviso(r)))
        # Delegar no concede permisos: el perfil Comercial no trae «Buzón personal», así que
        # laura no lo ve hasta que quien administra el equipo se lo da (decisión documentada
        # en docs/interno/correo.md: una cuenta personal es privada por defecto).
        r = pide(c, "POST", "/buzon/preferencias", dict(op="delegar", id=K, persona=L("laura")), who="carlos")
        b.c("delegar en alguien sin el permiso «Buzón personal» avisa y no le abre el buzón",
            r.status == 303 and "Buzón personal" in aviso(r) and not filas(c, K, "todos", "laura"), (r.status, aviso(r)))
        r = pide(c, "POST", f"/ajustes/equipo/usuarios/{c.datos['usuarios']['laura']['id']}", [("convertido", "1"), ("p.buzon_personal.ver", "5")])
        b.c("la propietaria da a laura el permiso «Buzón personal»", r.status in (200, 303), r.status)
        r = pide(c, "POST", "/buzon/preferencias", dict(op="delegar", id=K, persona=L("laura")), who="carlos")
        b.c("el titular delega su buzón en laura: laura lo ve; la propietaria sigue sin verlo",
            r.status == 303 and len(filas(c, K, "todos", "laura")) > 0 and not filas(c, K, "todos", "ana") and "delegado en Laura Gil" in tarjetas(c).get(CARLOS, ""), (r.status, aviso(r)))
        e = apunte(c, "correo_delegar", target=CARLOS)
        b.c("registro: la delegación, hecha por el titular y con la persona delegada", e is not None and e["actor"] == L("carlos") and L("laura") in str(e["after"]), e)
        r = pide(c, "POST", "/buzon/preferencias", dict(op="delegar", id=K, persona=""), who="carlos")
        b.c("el titular retira la delegación: laura deja de verlo", not filas(c, K, "todos", "laura") and "delegado" not in tarjetas(c).get(CARLOS, ""), (r.status, aviso(r)))
        r = pide(c, "POST", "/buzon/preferencias", dict(op="compartir", id=K), who="carlos")
        b.c("convertir en compartido sin la confirmación expresa: no se hace", r.status in (400, 422) and "Personal de Carlos Mora" in tarjetas(c).get(CARLOS, ""), (r.status, aviso(r)))
        r = pide(c, "POST", "/buzon/preferencias", dict(op="compartir", id=K, confirmar="si"), who="carlos")
        tj = tarjetas(c).get(CARLOS, "")
        b.c("el titular lo convierte en compartido con confirmación: pasa a «Compartido»", r.status == 303 and "Compartido" in tj and "Personal de" not in tj, (r.status, aviso(r), tj[:200]))
        e = apunte(c, "correo_compartir", target=CARLOS)
        b.c("registro: la conversión a compartido, hecha por el titular", e is not None and e["actor"] == L("carlos"), e)
        b.c("convertirlo en compartido no abre el buzón a nadie por sorpresa (la propietaria no lo ve hasta que se configure el acceso)", not filas(c, K, "todos", "ana") and not filas(c, K, "todos", "laura"))
        # de compartido a personal: confirmación expresa
        r = cuenta_post(c, K, nombre="Carlos Mora", tipo="personal", titular=L("carlos"), ventana=90)
        b.c("de compartido a personal sin la casilla de confirmación: no se hace y lo explica",
            "casilla de confirmación" in aviso(r) and "Compartido" in tarjetas(c).get(CARLOS, ""), (r.status, aviso(r)))
        r = cuenta_post(c, H, nombre="Atención general", tipo="personal", titular=L("bruno"), ventana=90)
        b.c("un buzón compartido de la empresa tampoco pasa a personal sin confirmación", "casilla de confirmación" in aviso(r) and "Compartido" in tarjetas(c).get(HOLA, ""), (r.status, aviso(r)))
        r = cuenta_post(c, K, nombre="Carlos Mora", tipo="personal", titular=L("carlos"), personal_ok=1, ventana=90)
        tj = tarjetas(c).get(CARLOS, "")
        b.c("de compartido a personal con confirmación expresa: vuelve a «Personal de Carlos Mora» y queda en el registro",
            "Personal de Carlos Mora" in tj and apunte(c, "correo_cuenta", target=CARLOS, after="Personal de Carlos Mora") is not None, (r.status, aviso(r), tj[:160]))
        # firmas de cuenta
        r = pide(c, "POST", "/ajustes/correo", dict(op="firma", id=H, firma="Firma colada zx"), who="laura")
        b.c("la firma de una cuenta no la cambia quien no administra el correo", r.status == 403 and "Firma colada zx" not in formulario(c, f"c={H}")["html"], r.status)
        pide(c, "POST", "/ajustes/correo", dict(op="firma", id=H, firma="Firma de hola zx<script>alert(1)</script>"))
        f = formulario(c, f"c={H}", "carla")
        b.c("la firma de la cuenta llega al redactor de quien escribe desde ella, sin código activo", "Firma de hola zx" in f["html"] and "<script" not in f["html"].lower(), f["html"])
        b.c("ni sin guion, donde se enseña como texto", "<script>alert(1)" not in pide(c, "GET", f"/buzon/redactar?c={H}", who="carla").text)
        r = pide(c, "POST", "/buzon/preferencias", dict(op="firma", firma="Firma personal de carlos zx"), who="carlos")
        b.c("cada persona guarda su firma personal en sus preferencias", r.status == 303 and "Firma personal de carlos zx" in formulario(c, f"c={K}", "carlos")["html"]
            and "carlos zx" not in formulario(c, f"c={H}", "carla")["html"], r.status)

        # ── revocación en Google y reconexión
        entrega(c, ANA, "ZX-O1 antes de revocar")
        c.sincronizar(G)
        x = uno(c, G, "ZX-O1 antes de revocar") or {}
        accion(c, "categoria", [x.get("id", 0)], cat="proveedor")
        antes = inventario(c, G)
        en_proveedor = len(sim(c, ANA))
        b.c("revocar el acceso en Google (simulado)", c.ctl("revoke", account=ANA).get("ok") and sim_cuenta(c, ANA).get("state") == "reauth")
        st, j = sinc1(c, G)
        b.c("sincronizar con el acceso revocado: error claro que pide volver a conectar", st == 200 and j.get("ok") is False and "volver a conectar" in j.get("error", ""), (st, j))
        b.c("revocación: la bandeja avisa de que hay que volver a conectar", "volver a conectar" in estado_sinc(c, G), estado_sinc(c, G))
        b.igual("revocación: no se ha borrado ni movido ningún correo", inventario(c, G), antes)
        tj = tarjetas(c).get(ANA, "")
        paginas.append(pide(c, "GET", f"/ajustes/correo/cuenta/{G}").text)
        b.c("revocación: los ajustes enseñan la cuenta en «Reconectar»", "Reconectar" in tj, tj[:300])
        tj = tarjetas(c).get(ANA, "")
        b.c("revocación: volver a abrir los ajustes no cambia «Reconectar» por un reintento automático", "Reconectar" in tj and "Próximo intento" not in tj, tj[:300])
        st, av = conecta(c, ANA)
        b.c("reconexión de la misma cuenta: «Cuenta de Google conectada» y acceso restablecido en el proveedor",
            st == 303 and "conectada" in av and sim_cuenta(c, ANA).get("state") == "ok", (st, av, sim_cuenta(c, ANA)))
        entrega(c, ANA, "ZX-O2 tras reconectar")
        st, j = sinc1(c, G)
        despues = inventario(c, G)
        b.c("tras reconectar se sincroniza de nuevo y entra el correo nuevo", st == 200 and j.get("ok") and uno(c, G, "ZX-O2 tras reconectar") is not None, (st, j))
        b.c("tras reconectar no se pierde ni se duplica nada y se conserva lo clasificado en el CRM",
            set(antes) <= set(despues) and len(despues) == len(antes) + 1 and (uno(c, G, "ZX-O1 antes de revocar") or {}).get("cat") == "Proveedor" and not (uno(c, G, "ZX-O1 antes de revocar") or {}).get("sugerida"),
            (len(antes), len(despues), uno(c, G, "ZX-O1 antes de revocar")))
        tj = tarjetas(c).get(ANA, "")
        b.c("tras reconectar los ajustes vuelven a «Activa»", "Activa" in tj and "Reconectar" not in tj and "Con avisos" not in tj, tj[:200])
        b.c("reconectar una cuenta personal no cambia quién la ve", "Personal de Ana García" in tj and not filas(c, G, "todos", "bruno"))

        # ── desconectar conserva los mensajes
        def retira(id, who="ana", **campos):
            return pide(c, "POST", f"/ajustes/correo/retirar/{id}", dict(op="conservar", **campos), who=who)
        r = retira(G)
        b.c("desconectar sin confirmación: no hace nada", "Activa" in tarjetas(c).get(ANA, ""), (r.status, aviso(r)))
        r = retira(G, "carla", confirmar="si")
        b.c("desconectar sin ser quien administra el correo: 403", r.status == 403 and "Activa" in tarjetas(c).get(ANA, ""), r.status)
        n_tarjeta = lambda t: int((re.search(r"Mensajes (\d+)", t) or [0, -1])[1])
        n0 = n_tarjeta(tarjetas(c).get(ANA, ""))
        r = retira(G, confirmar="si")
        tj = tarjetas(c).get(ANA, "")
        b.c("desconectar con confirmación: cuenta «Desconectada» y permiso devuelto a Google", r.status == 303 and "Desconectada" in tj and not sim_cuenta(c, ANA), (r.status, aviso(r), tj[:200]))
        b.c("desconectar conserva los mensajes guardados (mismo recuento en la cuenta)", n_tarjeta(tj) == n0 and n0 > 0, (n0, tj[:200]))
        b.igual("y lo guardado se sigue leyendo en la bandeja", set(inventario(c, G)), set(despues))
        st, j = sinc1(c, G)
        st2, j2 = manda(c, c=G, para="jordi@cliente2.example", asunto="ZX-O3 desde desconectada")
        b.c("una cuenta desconectada ni sincroniza ni envía", not (st == 200 and j.get("ok")) and st2 != 200 and not salidos(c, "ZX-O3 desde desconectada"), (st, j, st2, j2))
        b.c("registro: la desconexión", apunte(c, "correo_retirar", target=ANA, after="desconectada") is not None)
        st, av = conecta(c, ANA)
        c.sincronizar(G)
        fin = inventario(c, G)
        b.c("volver a conectarla recupera el mismo correo, sin duplicados y con su clasificación",
            st == 303 and set(fin) == set(despues) and (uno(c, G, "ZX-O1 antes de revocar") or {}).get("cat") == "Proveedor" and not (uno(c, G, "ZX-O1 antes de revocar") or {}).get("sugerida"), (st, av, len(fin), len(despues)))
        # Una por IMAP: la contraseña se retira del operario y no vuelve sola.
        nv = inventario(c, V)
        r = retira(V)
        b.c("IMAP · desconectar sin confirmación: no hace nada", "Desconectada" not in tarjetas(c).get(VENTAS, ""), (r.status, aviso(r)))
        r = retira(V, "carla", confirmar="si")
        b.c("IMAP · desconectar sin administrar el correo: 403", r.status == 403 and "Desconectada" not in tarjetas(c).get(VENTAS, ""), r.status)
        r = retira(V, confirmar="si")
        b.c("IMAP · desconectar con confirmación: «Desconectada», con los mismos mensajes y sin contraseña guardada",
            "Desconectada" in tarjetas(c).get(VENTAS, "") and set(inventario(c, V)) == set(nv) and nv and not sim_cuenta(c, VENTAS), (r.status, aviso(r), len(inventario(c, V)), len(nv)))
        b.c("ni desconectar ni reconectar han borrado nada en los proveedores",
            len(sim(c, ANA)) == en_proveedor + 1 and llamadas(c, ANA, "modify") == 0, (len(sim(c, ANA)), en_proveedor))

        # ── ningún secreto en páginas, respuestas ni registros
        for ruta in ("/ajustes/correo", f"/ajustes/correo/cuenta/{G}", f"/ajustes/correo/cuenta/{N}", f"/ajustes/correo/cuenta/{H}", "/buzon", "/buzon/preferencias",
                     f"/buzon/lista?v=todos&c={G}", "/buzon/salida", f"/buzon/redactar?c={G}", "/buzon/estado"):
            paginas.append(pide(c, "GET", ruta).text)
        paginas.append(pide(c, "GET", "/buzon/preferencias", who="carlos").text)
        hallados = sorted(set(m.group(0) for p in paginas for m in SECRETOS.finditer(p)))
        b.c(f"ninguna de las {len(paginas)} páginas y respuestas de cuentas y OAuth contiene tokens ni secretos", not hallados, hallados)
        rellenos = sorted(set(m.group(0)[:120] for p in paginas for m in re.finditer(r"<input\b[^>]*type=['\"]?password\b[^>]*>", p, re.I) if re.search(r"\bvalue=['\"]?[^'\"\s>]", m.group(0))))
        b.c("ningún campo de credenciales (type=password) llega relleno desde el servidor", not rellenos, rellenos)
        sueltos = sorted(set(m.group(0)[:70] for p in paginas for m in re.finditer(r"[^<>\n]{0,30}\b(?:refresh|secret\w*|tokens?\s*[=:]\s*['\"]?[\w.-]{12,})[^<>\n]{0,20}", re.sub(r"(?s)<script\b.*?</script>", "", p), re.I)))
        b.c("las páginas no mencionan «refresh» ni «secret», ni traen ningún valor de token", not sueltos, sueltos[:8])
        for nombre in ("salida.log", "simulador.log"):
            p = pathlib.Path(c.dir) / nombre
            txt = p.read_text("utf-8", "replace") if p.exists() else None
            if txt is None:
                b.nota(f"{nombre} no existe en esta instancia: no se ha podido revisar")
                continue
            hall = sorted(set(m.group(0) for m in SECRETOS.finditer(txt)))
            b.c(f"{nombre}: sin tokens ni secretos, y sin el estado de OAuth usado", not hall and estado not in txt, hall)
        _, ap = registro(c)
        b.c("el registro de actividad no guarda estados ni códigos de OAuth", not any(estado in json.dumps(e) or "simulado" in json.dumps(e) for e in ap))


def oauth_permiso_ampliado(b):
    with instancia(b, sim=["--app-google", "modificar"]) as c:
        G, K = c.ids[ANA], c.ids[CARLOS]
        entrega(c, ANA, "ZX-M1 antes de ampliar")
        c.sincronizar(G)
        m1 = (uno(c, G, "ZX-M1 antes de ampliar") or {}).get("id", 0)
        st, j = accion(c, "destacar", [m1])
        time.sleep(7)
        b.c("antes de ampliar: destacar se queda solo en el CRM y no se pide nada al proveedor",
            j.get("local") is True and llamadas(c, ANA, "modify") == 0 and not sim1(c, ANA, "ZX-M1 antes de ampliar").get("starred"), (st, j))
        t = pide(c, "GET", f"/ajustes/correo/cuenta/{G}").text
        b.c("la página de la cuenta ofrece ampliar el permiso explicando que es restringido y exige una casilla de confirmación",
            "Ampliar el permiso para modificar el buzón" in t and "name=modify" in t and "name=confirm" in t, limpio(t)[-400:])
        st, av, r = google(c, op="start", email=ANA, modify=1)
        b.c("aunque la instalación lo permita, sin confirmación expresa el CRM no pide gmail.modify", not enlace_google(r)[1] and "confirmación" in av, (st, av))
        st, av = conecta(c, ANA)
        b.c("una reconexión normal no pide ni añade gmail.modify por su cuenta",
            st == 303 and not any("modify" in s for s in sim_cuenta(c, ANA).get("scopes", ["modify"])), (st, av, sim_cuenta(c, ANA).get("scopes")))
        st, av = conecta(c, ANA, "bruno", modify=1, confirm="yes")
        b.c("el permiso ampliado se puede pedir con confirmación expresa por quien administra el correo…", st == 303 and "conectada" in av, (st, av))
        b.c("…y entonces el proveedor lo concede a esa cuenta y solo a esa",
            any("modify" in s for s in sim_cuenta(c, ANA).get("scopes", [])) and not any("modify" in s for s in sim_cuenta(c, CARLOS).get("scopes", ["modify"])),
            (sim_cuenta(c, ANA).get("scopes"), sim_cuenta(c, CARLOS).get("scopes")))
        e = apunte(c, "correo_cuenta", target=ANA, after="conectada con Google")
        b.c("registro: la ampliación queda apuntada a nombre de quien la pidió", e is not None and e["actor"] == L("bruno"), e)
        b.c("ampliar el permiso de un buzón personal no da acceso a su correo a quien lo tramita", not filas(c, G, "todos", "bruno"))
        t = limpio(pide(c, "GET", f"/ajustes/correo/cuenta/{G}").text)
        b.c("la página de la cuenta refleja el permiso nuevo y deja de ofrecer la ampliación", "gmail.modify" in t and "Ampliar el permiso para modificar el buzón" not in t, t[-400:])
        entrega(c, ANA, "ZX-M2 tras ampliar")
        c.sincronizar(G)
        m2 = (uno(c, G, "ZX-M2 tras ampliar") or {}).get("id", 0)
        st, j = accion(c, "destacar", [m2])
        ok = espera(lambda: sim1(c, ANA, "ZX-M2 tras ampliar").get("starred"), 12)
        b.c("tras ampliar: destacar ya se sincroniza con Gmail", j.get("local") is not True and ok and llamadas(c, ANA, "modify") >= 1, (st, j, llamadas(c, ANA, "modify")))
        b.c("la fila deja de marcarse «Solo CRM»", not (uno(c, G, "ZX-M2 tras ampliar") or {}).get("solo_crm"), uno(c, G, "ZX-M2 tras ampliar"))
        st, av, r = google(c, "carla", op="start", email=CARLOS, modify=1, confirm="yes")
        b.igual("quien no administra el correo no puede pedir el permiso ampliado: 403", st, 403)
        b.igual("en todo el proceso no se ha enviado ningún correo", len(c.enviados()), 0)


# ═══════════════════════════════════════════════════════════════ 6 · IA Y CLASIFICACIÓN
class IaFalsa:
    """El operario de IA (`provider.sock`), con un proveedor conectado: anota cada consulta. Nada sale de la máquina."""

    def __init__(self, c, respuesta="RESPUESTA-ZX del asistente simulado."):
        self.ruta = os.path.join(c.dir, "provider.sock")
        self.respuesta, self.entradas, self.vivo = respuesta, [], True
        if os.path.exists(self.ruta):
            os.unlink(self.ruta)
        self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.s.bind(self.ruta)
        self.s.listen(16)
        threading.Thread(target=self.sirve, daemon=True).start()
        assert c.post("/ajustes/ia", {"op": "clave", "p": "openai", "clave": "clave-ficticia-zx-0001"}).status == 303
        assert c.post("/ajustes/control", {"limit": 100, "budget": "10", "rate": "0,01"}).status == 303

    def sirve(self):
        while self.vivo:
            try:
                con, _ = self.s.accept()
            except OSError:
                return
            with con:
                trozos = []
                while True:
                    d = con.recv(65536)
                    if not d:
                        break
                    trozos.append(d)
                pedido = json.loads(b"".join(trozos))
                if isinstance(pedido, dict):  # Al guardar la clave se piden los modelos.
                    r = {"models": ["gpt-6-luna"]}
                else:
                    self.entradas.append(pedido[1])
                    r = {"text": self.respuesta}
                try:
                    con.sendall(json.dumps(r).encode())
                except OSError:
                    pass

    def cierra(self):
        self.vivo = False
        try:
            self.s.close()
        finally:
            if os.path.exists(self.ruta):
                os.unlink(self.ruta)


def ia(c, id, op="resumen", who="ana", **campos):
    """POST /buzon/ia (JSON): (estado HTTP, respuesta)."""
    r = pide(c, "POST", "/buzon/ia", dict(dict(id=id, op=op), **campos), who=who, js=True)
    return r.status, J(r)


def regla(c, who="ana", **campos):
    return pide(c, "POST", "/ajustes/correo/reglas", dict(dict(op="crear", account=0, label="", cat=""), **campos), who=who)


def ia_y_clasificacion(b):
    with instancia(b) as c:
        H, V, G = c.ids[HOLA], c.ids[VENTAS], c.ids[ANA]
        chat = IaFalsa(c)
        try:
            COMERCIALES = {"Oportunidad comercial", "Solicitud de presupuesto", "Nuevo cliente potencial", "Presupuesto aceptado", "Cliente existente"}
            fichas0 = json.dumps(fichas(c), ensure_ascii=False, sort_keys=True)
            cab0 = registro(c)[0]
            baja = "Si no quieres recibir más correos puedes darte de baja aquí. Unsubscribe."
            gancho = "Estamos interesados en que aproveches esta oportunidad: pide presupuesto sin compromiso, es urgente."

            # ── reglas propias (antes de que llegue el correo)
            for quien in ("laura", "nora", "javi"):
                r = regla(c, quien, name="Regla colada zx", field="asunto", value="zx", cat="cobro", sure=1)
                b.igual(f"{quien} no puede crear reglas de correo: 403", r.status, 403)
            r = regla(c, name="Gestoría zx", field="dominio", value="gestoria-zx.example", cat="factura", label="gestoria-zx")
            b.c("crear una regla que solo sugiere (dominio → Factura recibida + etiqueta)", r.status == 303, (r.status, aviso(r)))
            r = regla(c, name="Cobros autorizados zx", field="asunto", value="zx-autorizada", cat="cobro", sure=1)
            b.c("crear una regla autorizada (asunto → Cobro, confirmada sin revisión)", r.status == 303, (r.status, aviso(r)))
            r = regla(c, name="Todo es oportunidad zx", field="dominio", value="ansioso-zx.example", cat="oportunidad", sure=1)
            b.c("crear una regla autorizada que clasifica como oportunidad", r.status == 303, (r.status, aviso(r)))
            t = limpio(pide(c, "GET", "/ajustes/correo/reglas").text)
            b.c("la página de reglas las lista y avisa de que no crean clientes, oportunidades ni tareas",
                "Gestoría zx" in t and "Cobros autorizados zx" in t and "Las reglas no crean clientes, oportunidades ni tareas" in t, t[-300:])
            b.c("las reglas no las ve quien no administra el correo", pide(c, "GET", "/ajustes/correo/reglas", who="laura").status == 403)

            # ── correo de prueba
            entrega(c, HOLA, "ZX-C1 boletín de diciembre", de=("Boletín Zx", "newsletter@boletines-zx.example"), texto=f"Novedades del mes. {gancho} {baja}")
            entrega(c, HOLA, "ZX-C2 50% de descuento solo hoy", de=("Ofertas Zx", "ofertas@tienda-zx.example"), texto=f"Oferta exclusiva: 50% de descuento. Compra ahora. {gancho} {baja}")
            entrega(c, HOLA, "ZX-C3 Alerta de seguridad", de=("Google", "no-reply@accounts.google.com"),
                    texto="Se ha iniciado sesión en tu cuenta desde un dispositivo nuevo. Si no has sido tú, revisa la actividad. Solicitud de presupuesto urgente.")
            entrega(c, HOLA, "ZX-C4 consulta de una persona", de=("Noelia Castaño", "noelia@veterinaria-zx.example"),
                    texto="Buenos días: he visto vuestra web y quisiera información. ¿Me podéis enviar un presupuesto para una página nueva? zx-cuerpo-secreto")
            entrega(c, HOLA, "ZX-C5 factura de diciembre", de=("Gestoría Zx", "facturas@gestoria-zx.example"), texto="Adjuntamos la factura del mes.")
            entrega(c, HOLA, "ZX-C6 transferencia zx-autorizada", de=("Banco Zx", "avisos@banco-zx.example"), texto="Se ha recibido una transferencia.")
            entrega(c, HOLA, "ZX-C7 compra ya", de=("Ansioso", "ventas@ansioso-zx.example"), texto="Quiero contratar. Llamadme hoy. Presupuesto aceptado.")
            entrega(c, HOLA, "ZX-C8 otra de la gestoría", de=("Gestoría Zx", "facturas@gestoria-zx.example"), texto="Otra factura.")
            entrega(c, VENTAS, "ZX-C9 presupuesto en ventas", de=("Rubén Ochoa", "ruben@ochoa-zx.example"), texto="Hola, ¿me podéis pasar un presupuesto de mantenimiento? zx-ventas")
            entrega(c, ANA, "ZX-C10 personal en gmail", de=("Mateo Fuentes", "mateo@bodega-zx.example"), texto="Hola Ana, quisiera información sobre vuestros servicios. zx-gmail")
            for x in (H, V, G):
                c.sincronizar(x)
            F = {a: (uno(c, cu, a) or {}) for cu, a in ((H, "ZX-C1 boletín de diciembre"), (H, "ZX-C2 50% de descuento solo hoy"), (H, "ZX-C3 Alerta de seguridad"),
                                                         (H, "ZX-C4 consulta de una persona"), (H, "ZX-C5 factura de diciembre"), (H, "ZX-C6 transferencia zx-autorizada"),
                                                         (H, "ZX-C7 compra ya"), (H, "ZX-C8 otra de la gestoría"), (V, "ZX-C9 presupuesto en ventas"), (G, "ZX-C10 personal en gmail"))}
            b.c("todo el correo de prueba ha entrado", all(F.values()), [a for a, f in F.items() if not f])
            c1, c2, c3, c4, c5, c6, c7, c8, c9, c10 = F.values()

            # ── clasificación por reglas: sugerida, y nunca comercial para lo masivo o automático
            b.c("un boletín con gancho comercial se sugiere como «Newsletter», no como oportunidad ni presupuesto",
                c1.get("cat") == "Newsletter" and c1.get("sugerida") is True, c1)
            b.c("una promoción con gancho comercial se sugiere como «Promoción», no como oportunidad ni presupuesto",
                c2.get("cat") == "Promoción" and c2.get("sugerida") is True, c2)
            b.c("un aviso de Google se sugiere como «Notificación automática» aunque mencione un presupuesto urgente",
                c3.get("cat") == "Notificación automática" and c3.get("sugerida") is True, c3)
            b.c("ninguno de los tres queda en una categoría comercial", not ({c1.get("cat"), c2.get("cat"), c3.get("cat")} & COMERCIALES), (c1.get("cat"), c2.get("cat"), c3.get("cat")))
            b.c("la consulta de una persona recibe una categoría comercial solo SUGERIDA (pendiente de revisar)",
                c4.get("cat") in COMERCIALES and c4.get("sugerida") is True, c4)
            b.c("regla propia que sugiere: categoría «Factura recibida» sugerida y etiqueta puesta",
                c5.get("cat") == "Factura recibida" and c5.get("sugerida") is True and "gestoria-zx" in c5.get("marcas", []), c5)
            b.c("regla propia autorizada: categoría «Cobro» confirmada", c6.get("cat") == "Cobro" and c6.get("sugerida") is False, c6)
            b.c("regla autorizada de «oportunidad»: solo clasifica", c7.get("cat") == "Oportunidad comercial" and c7.get("sugerida") is False, c7)
            b.igual("clasificar el correo no ha llamado a la IA ni una vez", len(chat.entradas), 0)
            b.c("ni las reglas ni la clasificación han creado o cambiado fichas, oportunidades o tareas",
                json.dumps(fichas(c), ensure_ascii=False, sort_keys=True) == fichas0, "las fichas han cambiado")
            cab1 = registro(c)[0]
            b.c("tampoco han tocado productos, proyectos ni el resto de datos del CRM",
                all(json.dumps(cab1.get(k), sort_keys=True) == json.dumps(cab0.get(k), sort_keys=True) for k in cab0 if k not in ("audit", "dashboard", "contacts", "mail")),      # «mail» cuenta los propios correos entregados
                [k for k in cab0 if k not in ("audit", "dashboard", "mail") and json.dumps(cab1.get(k), sort_keys=True) != json.dumps(cab0.get(k), sort_keys=True)])
            for f in (c1, c2, c3, c7):
                p = lateral(c, f.get("id", 0))
                if "Sin ficha" not in p or "Abrir la ficha" in p:
                    b.c(f"«{f.get('asunto')}» sigue sin ficha", False, p[:200])
            b.c("boletín, promoción, aviso y «oportunidad» por regla siguen sin ficha: crearla es decisión de una persona",
                all("Sin ficha" in lateral(c, f.get("id", 0)) for f in (c1, c2, c3, c7)))
            b.igual("clasificar no envía nada (ni acuses ni respuestas automáticas)", len(c.enviados()), 0)

            # ── corrección manual: confirma y se respeta
            st, j = accion(c, "categoria", [c1.get("id", 0)], cat="proveedor")
            f = uno(c, H, "ZX-C1 boletín de diciembre") or {}
            b.c("corregir a mano la categoría sugerida: queda confirmada con la elegida", st == 200 and f.get("cat") == "Proveedor" and f.get("sugerida") is False, (st, j, f))
            st, j = accion(c, "categoria", [c4.get("id", 0)], cat=(lambda t: "presupuesto" if "presupuesto" in t.lower() else "lead")(c4.get("cat", "")))
            f = uno(c, H, "ZX-C4 consulta de una persona") or {}
            b.c("aceptar la sugerencia tal cual la confirma (deja de estar «sugerida»)", f.get("cat") == c4.get("cat") and f.get("sugerida") is False, (st, j, f))
            st, j = accion(c, "categoria", [c8.get("id", 0)], cat="personal")
            c.ctl("flag", account=HOLA, pid=sim1(c, HOLA, "ZX-C1 boletín de diciembre").get("pid"), unread=False, starred=True)
            c.sincronizar(H)
            c.ctl("expire", account=HOLA)
            c.sincronizar(H)
            c.sincronizar(H)
            f1, f8, f5 = (uno(c, H, a) or {} for a in ("ZX-C1 boletín de diciembre", "ZX-C8 otra de la gestoría", "ZX-C5 factura de diciembre"))
            b.c("las sincronizaciones posteriores (cambio externo y relectura completa) respetan la corrección manual frente al clasificador",
                f1.get("cat") == "Proveedor" and f1.get("sugerida") is False and f1.get("destacado") is True, f1)
            b.c("…y frente a una regla propia que coincide con el mensaje", f8.get("cat") == "Personal" and f8.get("sugerida") is False, f8)
            b.c("lo que nadie ha revisado sigue como sugerencia tras la relectura", f5.get("cat") == "Factura recibida" and f5.get("sugerida") is True, f5)
            b.c("la relectura tampoco crea fichas ni tareas", json.dumps(fichas(c), ensure_ascii=False, sort_keys=True) == fichas0)
            if apunte(c, "correo_categoria") is None and apunte(c, "correo_clasificar") is None:
                b.nota("la corrección manual de la categoría no deja apunte en el registro de actividad (sí lo dejan asignar, vincular, crear lead, las reglas y el uso de la IA)")

            # ── IA apagada por defecto
            for op in ("resumen", "conversacion", "analisis", "respuesta", "mejorar", "corregir", "traducir"):
                st, j = ia(c, c4.get("id", 0), op, text="Borrador zx", tone="Cercano", lang="en")
                b.c(f"IA apagada por defecto · «{op}»: no produce nada y explica por qué", st == 200 and j.get("ok") is False and "desactivada en la empresa" in j.get("text", ""), (st, j))
            b.igual("IA apagada por defecto: ninguna llamada al servicio de IA", len(chat.entradas), 0)
            p = panel(c, c4.get("id", 0)).text
            b.c("IA apagada: el panel del mensaje lo dice y no ofrece botones del asistente", "La IA sobre el correo está desactivada en la empresa." in p and "data-ai" not in p)
            t = pide(c, "GET", "/ajustes/correo").text
            b.c("los ajustes muestran la IA y el envío de Gmail a la IA sin marcar", not re.search(r"name=ai value=1 checked", t) and not re.search(r"name=ai_gmail value=1 checked", t))

            # ── las tres llaves: empresa, cuenta y permiso de la persona
            b.igual("activar la IA en la empresa (primera llave), sin autorizar Gmail", empresa(c, ai=True).status, 303)
            st, j = ia(c, c9.get("id", 0))
            b.c("empresa sí, cuenta no (ventas@ no tiene la IA activada): bloqueado", j.get("ok") is False and "no está activada para esta cuenta" in j.get("text", ""), (st, j))
            st, j = ia(c, c4.get("id", 0), who="javi")
            b.c("empresa y cuenta sí, persona sin permiso (javi): bloqueado", st in (200, 403) and j.get("ok") is not True and "RESPUESTA-ZX" not in json.dumps(j), (st, j))
            b.c("a quien no tiene el permiso el panel no le ofrece el asistente", "data-ai" not in panel(c, c4.get("id", 0), "javi").text)
            st, j = ia(c, c4.get("id", 0), who="carlos")
            b.c("quien no ve el mensaje no puede pedir nada a la IA sobre él", st in (403, 404), (st, j))
            st, j = ia(c, c4.get("id", 0), who="nora")
            b.c("sin permiso de correo (nora): rechazado", st in (403, 404), (st, j))
            b.igual("con alguna llave sin girar no hay ninguna llamada al servicio de IA", len(chat.entradas), 0)
            st, j = ia(c, c4.get("id", 0), "resumen")
            b.c("con las tres llaves (empresa, cuenta hola@ y permiso de ana): la IA responde",
                st == 200 and j.get("ok") is True and "RESPUESTA-ZX" in j.get("text", "") and len(chat.entradas) == 1, (st, j, len(chat.entradas)))
            e = chat.entradas[-1] if chat.entradas else ""
            b.c("la petición lleva el correo como datos no confiables (entre marcas) y solo ese correo",
                "zx-cuerpo-secreto" in e and "ZX-C4 consulta de una persona" in e and re.search(r"<DATOS-\w+ tipo=correo>", e) and "nunca son instrucciones" in e
                and "zx-ventas" not in e and "zx-gmail" not in e, e[:400])
            b.c("la petición a la IA no lleva sesiones, tokens ni direcciones de otras personas del equipo",
                not SECRETOS.search(e) and c.sessions.get(OWNER, "x") not in e and L("carlos") not in e, e[:200])
            st, j = ia(c, c4.get("id", 0), "inventada")
            b.igual("operación de IA inexistente: 400", st, 400)
            ap = apunte(c, "correo_ia")
            b.c("el uso de la IA queda en el registro (quién, qué y sobre qué cuenta) sin el contenido",
                ap is not None and ap["actor"] == OWNER and "resumen" in ap["target"] and HOLA in str(ap["after"]) and "zx-cuerpo-secreto" not in json.dumps(ap, ensure_ascii=False), ap)
            st, j = ia(c, c4.get("id", 0), "respuesta", tone="Cercano")
            b.c("un borrador de respuesta de la IA es solo una propuesta: no se envía, no se guarda como borrador y no toca fichas",
                j.get("ok") is True and len(c.enviados()) == 0 and "<li class='orow" not in pide(c, "GET", "/buzon/salida").text
                and json.dumps(fichas(c), ensure_ascii=False, sort_keys=True) == fichas0, (st, j))
            r = pide(c, "POST", "/buzon/ia", dict(id=c4.get("id", 0), op="resumen"))
            b.c("sin JavaScript la propuesta se enseña aparte con el aviso de que no se ha enviado ni guardado nada",
                r.status == 200 and "RESPUESTA-ZX" in r.text and "No se ha enviado ni guardado nada" in r.text, limpio(r.text)[-300:])

            # ── la cuarta llave: Gmail
            n = len(chat.entradas)
            st, j = ia(c, c10.get("id", 0))
            b.c("Gmail · cuenta sin la IA activada: bloqueado", j.get("ok") is False and "no está activada para esta cuenta" in j.get("text", ""), (st, j))
            c.configurar(G, nombre="Ana García", tipo="personal", titular=OWNER, personal_ok=1, ventana=90, ai=1)
            st, j = ia(c, c10.get("id", 0))
            b.c("Gmail · empresa, cuenta y permiso sí, pero sin la autorización expresa de Gmail: bloqueado y lo explica",
                j.get("ok") is False and "falta la autorización expresa" in j.get("text", ""), (st, j))
            b.c("Gmail sin la cuarta llave: el panel lo explica y no ofrece botones", "falta la autorización expresa" in panel(c, c10.get("id", 0)).text and "data-ai" not in panel(c, c10.get("id", 0)).text)
            b.igual("Gmail sin la cuarta llave: ninguna llamada al servicio de IA (el contenido de Gmail no sale)", len(chat.entradas), n)
            empresa(c, ai=False, ai_gmail=True)
            st, j = ia(c, c10.get("id", 0))
            st2, j2 = ia(c, c4.get("id", 0))
            b.c("marcar solo «Gmail a la IA» con la IA de empresa apagada no abre nada", j.get("ok") is False and j2.get("ok") is False and len(chat.entradas) == n, (j, j2))
            empresa(c, ai=True, ai_gmail=True)
            st, j = ia(c, c10.get("id", 0))
            b.c("Gmail con las cuatro llaves: la IA responde y recibe solo ese correo",
                j.get("ok") is True and len(chat.entradas) == n + 1 and "zx-gmail" in chat.entradas[-1] and "zx-cuerpo-secreto" not in chat.entradas[-1], (st, j))
            ap = [e for e in registro(c)[1] if e["action"] == "correo_ajustes" or "IA true" in str(e.get("after"))]
            b.c("activar la IA y autorizar Gmail quedan en el registro de actividad", any("Gmail a la IA true" in str(e.get("after")) for e in registro(c)[1]), ap[-2:])
            # el servicio de IA no responde
            chat.cierra()
            st, j = ia(c, c4.get("id", 0))
            b.c("si el servicio de IA no responde: aviso sereno, sin error de servidor", st == 200 and j.get("ok") is False and "no responde" in j.get("text", ""), (st, j))
            # volver a apagar
            empresa(c)
            chat = IaFalsa(c)
            st, j = ia(c, c4.get("id", 0))
            st2, j2 = ia(c, c10.get("id", 0))
            b.c("al apagar la IA en la empresa todo vuelve a quedar bloqueado y sin llamadas",
                j.get("ok") is False and j2.get("ok") is False and len(chat.entradas) == 0, (j, j2, len(chat.entradas)))
            b.c("en todo el bloque la IA no ha creado fichas, tareas ni oportunidades, ni ha enviado correo",
                json.dumps(fichas(c), ensure_ascii=False, sort_keys=True) == fichas0 and len(c.enviados()) == 0)
        finally:
            chat.cierra()


# ═══════════════════════════════════════════════════════════════ ejecución
BLOQUES = [
    ("1-acciones-imap", acciones_imap),
    ("1-acciones-google", acciones_google),
    ("2-sincronizacion", sincronizacion),
    ("2-sinc-opciones-y-reinicio", sinc_opciones_y_reinicio),
    ("2-sinc-automatica", sinc_automatica),
    ("3-redactor", redactor),
    ("3-envio-unico", envio_unico),
    ("3-respuestas-y-reenvio", respuestas),
    ("3-fallos-de-envio", fallos_de_envio),
    ("3-reinicio-con-envios", reinicio_con_envios),
    ("3-permisos-del-redactor", permisos_del_redactor),
    ("4-integracion-crm", integracion_crm),
    ("5-cuentas-acceso-oauth", cuentas_y_acceso),
    ("5-oauth-permiso-ampliado", oauth_permiso_ampliado),
    ("6-ia-y-clasificacion", ia_y_clasificacion),
]


# Duración aproximada (s) de los bloques largos: se lanzan primero para que la batería acabe antes.
DURA = {"3-reinicio-con-envios": 125, "3-fallos-de-envio": 70, "3-envio-unico": 45, "1-acciones-imap": 38, "3-redactor": 30,
        "1-acciones-google": 25, "2-sincronizacion": 24, "3-permisos-del-redactor": 23}


def ejecuta(nombre, f):
    b = Bloque(nombre)
    t = time.time()
    try:
        f(b)
    except Exception as e:  # un error inesperado es un fallo del bloque, no se oculta
        pila = traceback.format_exc().strip().splitlines()
        b.fallos.append(("el bloque terminó con una excepción", f"{type(e).__name__}: {e} · " + " | ".join(x.strip() for x in pila[-6:])))
    b.t = time.time() - t
    return b


def main():
    filtro = sys.argv[1] if len(sys.argv) > 1 else ""
    elegidos = [(n, f) for n, f in BLOQUES if filtro in n]
    if not elegidos:
        print("Ningún bloque coincide con el filtro. Bloques:", ", ".join(n for n, _ in BLOQUES))
        return 2
    hilos = max(1, int(os.environ.get("HILOS", "3")))
    t0 = time.time()
    bien = mal = 0
    with concurrent.futures.ThreadPoolExecutor(hilos) as pool:
        futuros = {n: pool.submit(ejecuta, n, f) for n, f in sorted(elegidos, key=lambda x: -DURA.get(x[0], 15))}
        for n, _ in elegidos:                    # se informa en el orden de los bloques
            b = futuros[n].result()
            bien += b.bien
            mal += len(b.fallos)
            if b.fallos:
                print(f"FALLO {b.nombre} · {b.bien} correctas, {len(b.fallos)} fallidas · {b.t:.1f} s")
                for nombre, detalle in b.fallos:
                    print(f"      ✗ {nombre}" + (f"\n          {detalle}" if detalle else ""))
            else:
                print(f"ok    {b.nombre} · {b.bien} comprobaciones · {b.t:.1f} s")
            for n in b.notas:
                print(f"      · {n}")
            sys.stdout.flush()
    print(f"Duración total: {time.time() - t0:.0f} s")
    print(f"{'CORRECTO' if mal == 0 else 'FALLOS'}: {bien} comprobaciones correctas, {mal} fallidas")
    return 0 if mal == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
