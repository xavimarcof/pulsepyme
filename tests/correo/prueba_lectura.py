#!/usr/bin/env python3
"""Correo · batería funcional y de seguridad de la LECTURA del correo.

Siete bloques, cada uno con su instancia aislada del CRM y su simulador de proveedores
(solo sockets Unix y datos ficticios; nada de red):

    listado         bandeja, paginación, filas, extractos limpios y fechas
    conversaciones  hilos por cabeceras, contador, panel de la conversación, preferencia «hilos»
    saneado         HTML hostil, política del marco, imágenes, enlaces engañosos, texto plano, original
    adjuntos        descarga, nombres, cuarentena, bomba de compresión, PDF grande, antivirus
    proyecto        guardar un adjunto en un proyecto, con un antivirus simulado
    buscador        búsqueda, filtros rápidos y combinados, búsquedas guardadas
    aislamiento     quién ve qué buzón y todas las vías de acceso a un mensaje ajeno

Uso:

    BIN=/ruta/al/binario python3 -B tests/correo/prueba_lectura.py [filtro]

Imprime una línea por bloque y un resumen. Sale con 0 solo si todo pasa. La «verdad» con
la que se compara lo que enseña el CRM se lee del simulador por el protocolo de proveedores
(`docs/interno/correo.md`), no del propio CRM.
"""
import base64, collections, concurrent.futures, csv, datetime, email, email.policy, hashlib, html, html.parser, io, ipaddress, json, os, pathlib, re, socket, sys, threading, time, traceback, unicodedata, urllib.parse, uuid, zipfile, zoneinfo

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
from arnes import Correo, JSON  # noqa: E402
from demo import login, D  # noqa: E402
from proveedor import rpc, v2, sincroniza  # noqa: E402
import adjuntos as adj  # noqa: E402
import datos, gente, mundo  # noqa: E402

MADRID = zoneinfo.ZoneInfo("Europe/Madrid")
HOLA, VENTAS, ADMIN, ANA_P, CARLOS_P = f"hola@{D}", f"ventas@{D}", f"administracion@{D}", f"ana.garcia@{D}", f"carlos.mora@{D}"
PROVEEDOR = {c["address"]: c["provider"] for c in datos.CUENTAS}
# Qué buzones debe ver cada persona: acceso al buzón (lista de acceso de `arnes.preparar`) Y permiso
# del rol (`src/perms.rs`, plantillas): Bandeja de correo·Ver para los compartidos, Buzón personal·Ver
# para el propio. Propietario y Administrador tienen todo; Directora comercial y Atención al cliente
# tienen Bandeja·Ver; Comercial solo Buzón personal·Ver; Facturación no tiene ninguno de los dos.
ESPERADO = {
    "ana": [HOLA, VENTAS, ADMIN, ANA_P],      # propietaria: compartidos donde figura + su personal; NO el de carlos
    "bruno": [HOLA, ADMIN],                   # administrador, departamento Administración; NO personales ajenos ni Ventas
    "carla": [HOLA, VENTAS],                  # directora comercial, departamento Comercial
    "carlos": [CARLOS_P],                     # comercial: sin «Bandeja de correo», solo su buzón personal
    "laura": [],                              # comercial sin buzón personal: bandeja vacía
    "javi": [HOLA, VENTAS],                   # atención al cliente, departamento Comercial
}
SIN_BANDEJA = ["fede", "gema", "hugo", "ines", "marta", "nora"]   # sus roles no tienen ni Bandeja·Ver ni Buzón personal·Ver
VISTAS_CARPETA = ["entrada", "noleidos", "destacados", "enviados", "archivados", "spam", "papelera", "todos", "borradores"]
VISTAS_CRM = ["clientes", "leads", "oportunidades", "presupuestos", "facturacion", "cobros", "proveedores", "respuesta", "seguimiento", "sinvincular", "mios"]
VISTAS = VISTAS_CARPETA + VISTAS_CRM
SIN_HILOS = "pul_correo=cm"
DIAS = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"]
MESES = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"]
ETAPA = {"Cliente": "ok", "Oportunidad": "warn", "Lead": "info"}
CONTACTOS = {c["correo"]: (i, c["fase"]) for i, c in enumerate(gente.CONTACTOS, 1)}


# ───────────────────────────── registro de comprobaciones ─────────────────────────────
class Bloque:
    def __init__(self, nombre):
        self.nombre, self.bien, self.fallos, self.notas = nombre, 0, [], []

    def comprueba(self, nombre, condicion, detalle=""):
        """Una comprobación con nombre. `detalle` solo se enseña si falla."""
        if condicion:
            self.bien += 1
        else:
            self.fallos.append((nombre, str(detalle() if callable(detalle) else detalle)[:900]))
        return bool(condicion)

    def ninguno(self, nombre, malos, de=None):
        """Comprobación sobre muchos casos: pasa si la lista de casos que la incumplen está vacía."""
        malos = list(malos)
        cuantos = f"{len(malos)}" + (f" de {de}" if de is not None else "")
        return self.comprueba(nombre, not malos, f"{cuantos} caso(s): " + " | ".join(str(m)[:260] for m in malos[:5]))

    def nota(self, texto):
        self.notas.append(texto)


# ─────────────────────────────── utilidades de lectura ───────────────────────────────
def q(**campos):
    return urllib.parse.urlencode({k: v for k, v in campos.items() if v not in ("", None)})


def sin_iconos(s):
    return re.sub(r"<svg.*?</svg>", "", s, flags=re.S)


def texto_de(s):
    """Texto visible de un fragmento HTML (sin etiquetas, entidades resueltas, espacios compactados)."""
    s = re.sub(r"(?is)<(script|style|svg)\b.*?</\1>", " ", s)
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"(?s)<[^>]*>", " ", s))).strip()


def compacta(s):
    return re.sub(r"\s+", " ", s.replace("\u00a0", " ")).strip()


def plano(s):
    """Minúsculas y sin acentos, como compara el buscador del CRM."""
    return s.lower().translate(str.maketrans("áàäâéèëêíìïîóòöôúùüûñç", "aaaaeeeeiiiioooouuuunc"))


FILA = re.compile(r"<li class='mrow([^']*)' data-id=(\d+) data-t=(\d+)>(.*?)</li>", re.S)


class Fila:
    """Una fila del listado, leída del HTML."""

    def __init__(self, clases, id, hilo, cuerpo):
        self.id, self.hilo, self.bruto = int(id), int(hilo), cuerpo
        self.noleido = "un" in clases.split()
        g = lambda patron: (re.search(patron, cuerpo, re.S) or [None, None])[1]
        de = g(r"<span class=mfrom>(.*?)</span><span class=mmeta>") or ""
        n = re.search(r"<i class=mcount title='(\d+) mensajes en la conversación'>(\d+)</i>", de)
        self.cuenta_hilo = int(n.group(2)) if n else 1
        self.cuenta_hilo_titulo = int(n.group(1)) if n else 1
        self.de = html.unescape(re.sub(r"<i class=mcount.*?</i>", "", de)).strip()
        self.meta = g(r"<span class=mmeta>(.*?)</span><time class=mdate") or ""
        t = re.search(r"<time class=mdate datetime='([^']*)' title='([^']*)'>([^<]*)</time>", cuerpo)
        self.iso, self.fecha_larga, self.fecha = (t.group(1), html.unescape(t.group(2)), html.unescape(t.group(3))) if t else ("", "", "")
        self.asunto_html = g(r"<span class=msub>(.*?)</span><span class=msnip>")
        self.extracto_html = g(r"<span class=msnip>(.*?)</span></span></a>")
        self.asunto = html.unescape(self.asunto_html or "")
        self.extracto = html.unescape(self.extracto_html or "")
        self.adjuntos = "title='Con adjuntos'" in self.meta
        self.espera = "class='mi wait'" in self.meta
        e = re.search(r"<button class=mstar name=estrella value='(\d+):([01])' aria-pressed=(true|false)", cuerpo)
        self.estrella = e.group(3) == "true" if e else None
        self.estrella_ok = bool(e) and int(e.group(1)) == self.id and (e.group(2) == "0") == (e.group(3) == "true")
        c = re.search(r"<i class=macct [^>]*title='([^']*)'>([^<]*)</i>", self.meta)
        self.cuenta = html.unescape(c.group(1)) if c else ""
        f = re.search(r"<i class='mtag (ok|warn|info|mute)'>([^<]*)</i>", self.meta)
        self.etapa = html.unescape(f.group(2)) if f else ""
        k = re.search(r"<i class='mtag cat( sug)?' title='[^']*'>([^<]*)</i>", self.meta)
        self.categoria = html.unescape(k.group(2)) if k else ""
        self.enlace = html.unescape(g(r"<a class=mlink href='([^']*)'") or "")
        self.casilla = f"<input type=checkbox name=ids value={self.id} " in cuerpo

    @property
    def epoca(self):
        return int(datetime.datetime.fromisoformat(self.iso).timestamp())

    def __repr__(self):
        return f"#{self.id} «{self.asunto[:50]}»"


def filas_de(texto):
    return [Fila(*m) for m in FILA.findall(texto)]


def insiste(pide, veces=4):
    """Repite una petición si el servidor cierra la conexión antes de leerla entera. Pasa con los POST
    que el CRM rechaza por permisos sin leer el cuerpo: el cliente HTTP del arnés envía cabeceras y
    cuerpo por separado y a veces encuentra el socket ya cerrado (BrokenPipe). No es una respuesta."""
    for intento in range(veces):
        try:
            return pide()
        except (BrokenPipeError, ConnectionResetError):
            if intento == veces - 1:
                raise
            time.sleep(0.02)


class Cliente:
    """Una persona de la plantilla usando la bandeja, con o sin agrupar por conversaciones."""

    def __init__(self, c, clave, hilos=True):
        self.c, self.clave, self.who, self.hilos = c, clave, login(clave) if "@" not in clave else clave, hilos

    def galleta(self):
        return None if self.hilos else self.c.sessions.get(self.who, "") + "; " + SIN_HILOS

    def get(self, ruta, **kw):
        return insiste(lambda: self.c.get(ruta, who=self.who, cookie=self.galleta(), **kw))

    def post(self, ruta, datos=(), **kw):
        return insiste(lambda: self.c.post(ruta, datos, who=self.who, **kw))

    def pagina(self, consulta="", p=0):
        r = self.get("/buzon/lista?" + consulta + (f"&p={p}" if p else ""))
        total = re.search(r"<ul data-total=(\d+)>", r.text)
        mas = re.search(r"<li class=mmore><a class=btn href='([^']*)' data-more>Cargar más · (\d+) de (\d+)</a></li>", r.text)
        return r, filas_de(r.text), int(total.group(1)) if total else -1, mas

    def lista(self, consulta="", tope=200):
        """Todas las filas de una consulta, siguiendo «Cargar más». Devuelve (filas, total declarado)."""
        todas, p, total = [], 0, -1
        for _ in range(tope):
            r, fs, total, mas = self.pagina(consulta, p)
            if r.status != 200:
                return [], -r.status
            todas += fs
            if not mas:
                break
            p += 50
        return todas, total

    def ids(self, consulta=""):
        return {f.id for f in self.lista(consulta)[0]}


def negada(p, ruta, r):
    """Un 403 que solo dice que no hay permiso: la página propia, sin nada de la bandeja, y a quien no pide una página, el código a secas."""
    cuerpo = re.search(r"<main.*?</main>", r.text, re.S)
    dice = re.sub(r"\s+", " ", re.sub(r"<[^>]+>", " ", sin_iconos(cuerpo.group(0)))).strip() if cuerpo else ""
    seco = p.get(ruta, headers={"accept": "*/*"})
    return r.status == 403 and dice.startswith("Sin permiso") and len(dice) < 200 and "content-disposition" not in r.headers and (seco.status, seco.raw) == (403, b"")


BLOQUES = []


def bloque(nombre):
    def registra(f):
        BLOQUES.append((nombre, f))
        return f
    return registra


# ───────────────────────── la verdad: lo que hay en el simulador ─────────────────────────
class Verdad:
    """Mensajes de cada buzón leídos directamente del simulador (protocolo v2), y su
    correspondencia con los identificadores del CRM (por cuenta, fecha exacta y asunto)."""

    def __init__(self, c):
        self.c = c
        self.sim = {}          # dirección → [mensaje del proveedor]
        for cuenta in c.ids:
            ms, _, _, rs = sincroniza(self.zocalo(cuenta), cuenta, window=0, limit=100, bodies=True)
            assert rs and all(r.get("ok") for r in rs), f"el simulador no entrega {cuenta}: {rs[-1] if rs else ''}"
            for m in ms:
                if m.get("cut"):
                    m.update(v2(self.zocalo(cuenta), "body", account=cuenta, pid=m["pid"], path=m["path"])["message"])
                m["cuenta"] = cuenta
            self.sim[cuenta] = ms
        self.de_id, self.cuenta_de, self.filas = {}, {}, {}
        self.sin_pareja, self.dudosos = [], []

    def zocalo(self, cuenta):
        return os.path.join(self.c.google, "google.sock") if PROVEEDOR[cuenta] == "google" else os.path.join(self.c.imap, "buzones.sock")

    def adjunto(self, m, k):
        r = v2(self.zocalo(m["cuenta"]), "attachment", account=m["cuenta"], pid=m["pid"], path=m["path"], att=m["atts"][k]["pid"], max=0)
        assert r.get("ok"), f"el simulador no entrega el adjunto: {r}"
        return base64.b64decode(r["data"])

    def original(self, m):
        return base64.b64decode(v2(self.zocalo(m["cuenta"]), "raw", account=m["cuenta"], pid=m["pid"], path=m["path"], max=0)["data"])

    def empareja(self, cuenta, clave):
        """Lee, como `clave` (alguien con derecho a ese buzón), todos los mensajes de la cuenta sin
        agrupar y los casa con los del simulador."""
        quien = Cliente(self.c, clave, hilos=False)
        cid = self.c.ids[cuenta]
        porclave = collections.defaultdict(list)
        for m in self.sim[cuenta]:
            porclave[(m["date"], compacta(m["subject"])[:ASUNTO] or "(sin asunto)", m["folder"])].append(m)
        vista_de = {"todos": None, "spam": "spam", "papelera": "trash", "borradores": "drafts"}
        for vista in vista_de:
            for f in quien.lista(q(v=vista, c=cid))[0]:
                if f.id in self.cuenta_de:
                    continue
                self.cuenta_de[f.id], self.filas[f.id] = cuenta, f
                cand = [m for (fecha, asunto, carpeta), ms in porclave.items() for m in ms
                        if fecha == f.epoca and asunto == compacta(f.asunto) and (vista_de[vista] in (None, carpeta))
                        and (vista_de[vista] or carpeta not in ("spam", "trash", "drafts"))]
                libres = [m for m in cand if "crm" not in m]
                if not libres:
                    self.sin_pareja.append(f)
                    continue
                if len(libres) > 1:
                    self.dudosos.append(f)
                libres[0]["crm"] = f.id
                self.de_id[f.id] = libres[0]
        return self

    def ids(self, *cuentas):
        return {i for i, c in self.cuenta_de.items() if c in cuentas}

    def de_cuenta(self, cuenta):
        """Mensajes del simulador de esa cuenta que el CRM tiene (los que entran en la ventana)."""
        return [m for m in self.sim[cuenta] if "crm" in m]


def prepara(c, antes=None, **kw):
    """Empresa ficticia, cuentas sincronizadas y la verdad casada con los ids del CRM.
    `antes(c)` puede inyectar mensajes en el simulador; se sincronizan antes de leer la verdad."""
    c.preparar(**kw)
    if antes:
        for cuenta in antes(c) or ():
            sincroniza_cuenta(c, cuenta)
    v = Verdad(c)
    for cuenta in (HOLA, VENTAS, ADMIN, ANA_P):
        v.empareja(cuenta, "ana")
    v.empareja(CARLOS_P, "carlos")
    return v


def entrega(c, cuenta, **mensaje):
    """Inyecta un mensaje en un buzón del simulador (control de pruebas)."""
    r = c.ctl("deliver", account=cuenta, message=mensaje)
    assert r.get("ok"), f"deliver: {r}"
    return r


def b64(datos_):
    return base64.b64encode(datos_).decode()


def sincroniza_cuenta(c, cuenta):
    return c.sincronizar(c.ids[cuenta], who=login("carlos") if cuenta == CARLOS_P else None)


# ════════════════════════════════ 1 · LISTADO Y EXTRACTOS ════════════════════════════════
ASUNTO = 998      # tope del asunto en el almacén (`store::SUBJECT`)
FIRMAS = {p["a"]: p["firma"].split("\n\n")[0].split("\n") for p in vars(gente).values() if isinstance(p, dict) and "firma" in p and p.get("a")}
CABECERAS = re.compile(r"(?i)\b(content-type|content-transfer-encoding|mime-version|x-mailer|x-[a-z]+-[a-z-]+:|received:|message-id|return-path|in-reply-to|charset=|boundary=|quoted-printable)")
SEGUIMIENTO = re.compile(r"utm_[a-z]+|[?&](mc_eid|mc_cid|fbclid|gclid|trk|token)=|[A-Za-z0-9+/_=-]{40,}")
CITA = re.compile(r"(?i)\bescribió:|\bwrote:|-----\s*mensaje original|-----\s*original message|\benviado el:|(^|\s)>+\s?\S")
LEGAL = re.compile(r"(?i)aviso legal|este mensaje y sus|confidencial sometida|reglamento \(ue\)|enviado desde mi (iphone|móvil|movil|android)|sent from my|darse de baja|unsubscribe|ver en el navegador")


REGLAS_EXTRACTO = [("largo", "más de unos 200 caracteres"), ("HTML o entidades", "HTML, etiquetas o entidades"), ("palabra de más de 80 caracteres", "palabras de más de 80 caracteres"), ("URL larga", "direcciones web largas"),
                   ("cabeceras técnicas", "cabeceras técnicas"), ("cadena de seguimiento", "cadenas de seguimiento (utm_, tokens largos)"), ("texto citado", "texto citado («El … escribió:», líneas con >)"),
                   ("aviso legal", "avisos legales o firmas de móvil («Enviado desde mi iPhone»)"), ("firma completa", "la firma completa del remitente (nombre, cargo y contacto)")]


def defectos_extracto(f, m=None):
    """Lista de reglas que incumple el extracto de una fila. `m` es el mensaje del simulador, si se conoce."""
    s, h, malos = f.extracto, f.extracto_html or "", []
    if len(s) > 205:
        malos.append(f"largo ({len(s)} caracteres)")
    if re.search(r"<[a-zA-Z/!]", h) or re.search(r"<[a-zA-Z/!][^>]*>", s) or re.search(r"&(nbsp|amp;[a-z]+|#\d+);", s):
        malos.append("HTML o entidades")
    if any(len(w) > 80 for w in s.split()):
        malos.append("palabra de más de 80 caracteres")
    if re.search(r"(?i)https?\S{60,}", s):
        malos.append("URL larga")
    if CABECERAS.search(s):
        malos.append("cabeceras técnicas")
    if SEGUIMIENTO.search(s):
        malos.append("cadena de seguimiento")
    if CITA.search(s):
        malos.append("texto citado")
    if LEGAL.search(s):
        malos.append("aviso legal o firma de móvil")
    if m is not None:
        # Con los datos delante: ni la cabecera de la cita ni la primera línea citada.
        lineas = m["text"].split("\n")
        corte = next((k for k, l in enumerate(lineas) if re.search(r"escribió:$|^-----Mensaje original-----", l)), None)
        if corte is not None:
            citadas = [compacta(l.lstrip("> ")) for l in lineas[corte:] if len(compacta(l.lstrip("> "))) > 30][:3]
            propias = compacta(" ".join(lineas[:corte]))
            if any(x in s and x not in propias for x in citadas):
                malos.append("texto citado (del mensaje anterior)")
        firma = FIRMAS.get(m["from"]["a"], [])
        if len(firma) >= 3 and all(l in s for l in firma):
            malos.append("firma completa")
        if "AVISO LEGAL" in m["text"] and "AVISO LEGAL" in s:
            malos.append("aviso legal")
    return malos


def fecha_esperada(ts, ahora):
    """Las etiquetas de fecha que documenta `src/mail/dates.rs` (`when_at`, `when_full`), en Europe/Madrid."""
    d, n = datetime.datetime.fromtimestamp(ts, MADRID), datetime.datetime.fromtimestamp(ahora, MADRID)
    dias = (n.date() - d.date()).days
    mes = MESES[d.month - 1][:3]
    if dias == 0:
        corta, forma = f"Hoy {d:%H:%M}", "hoy"
    elif dias == 1:
        corta, forma = "Ayer", "ayer"
    elif 2 <= dias <= 6:
        corta, forma = DIAS[d.weekday()], "día de la semana"
    elif d.year == n.year or dias < 0:
        corta, forma = f"{d.day} {mes}", "día y mes"
    else:
        corta, forma = f"{d.day} {mes} {d.year}", "día, mes y año"
    larga = f"{DIAS[d.weekday()]}, {d.day} de {MESES[d.month - 1]} de {d.year}, {d:%H:%M}"
    return corta, larga, forma, d.isoformat()


class Nodos(html.parser.HTMLParser):
    """Textos visibles de un HTML, sin lo que el saneado quita a propósito (guiones, estilos, formularios…)."""
    FUERA = {"script", "style", "head", "title", "noscript", "template", "svg", "math", "object", "iframe", "frameset", "applet", "audio", "video", "canvas", "form", "select", "textarea", "button", "dialog"}

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.pila, self.textos = [], []

    def handle_starttag(self, tag, attrs):
        if tag in self.FUERA:
            self.pila.append(tag)

    def handle_endtag(self, tag):
        if tag in self.pila:
            while self.pila and self.pila.pop() != tag:
                pass

    def handle_data(self, d):
        if not self.pila and compacta(d):
            self.textos.append(compacta(d))


def textos_html(h):
    p = Nodos()
    p.feed(h)
    p.close()
    return p.textos


def cuerpo_marco(texto):
    return texto[texto.find("<body>"):] if "<body>" in texto else texto


def texto_plano_mostrado(pagina):
    d = re.search(r"<div class=mtext>(.*?)</div>(?:<p class=mnote|<section class=matts|<p class=minote|\Z)", pagina, re.S)
    return compacta(html.unescape(re.sub(r"(?s)<[^>]*>", "", d.group(1)))) if d else None


def lector(c, m):
    """Cliente con derecho a leer el mensaje `m` del simulador."""
    return Cliente(c, "carlos" if m["cuenta"] == CARLOS_P else "ana")


def ultimo(mes, ahora):
    """El último día 15 de ese mes, a las 9:30 de Madrid, que ya haya pasado hace más de una semana."""
    hoy = datetime.datetime.fromtimestamp(ahora, MADRID)
    d = datetime.datetime(hoy.year, mes, 15, 9, 30, tzinfo=MADRID)
    return int((d if (hoy - d).days > 7 else d.replace(year=hoy.year - 1)).timestamp())


def mediodia(dias_atras, ahora):
    """Mediodía (hora de Madrid) de hace `dias_atras` días naturales."""
    hoy = datetime.datetime.fromtimestamp(ahora, MADRID).date()
    return int(datetime.datetime.combine(hoy - datetime.timedelta(days=dias_atras), datetime.time(12, 0), MADRID).timestamp())


@bloque("listado")
def listado(b):
    reloj = {"n": "Reloj de Pruebas", "a": "reloj@pruebas.example"}

    def fechas(c):
        ahora = int(time.time())
        for nombre, cuando in (("hoy", ahora - 5), ("ayer", mediodia(1, ahora)), ("hace tres días", mediodia(3, ahora)), ("hace cuarenta días", mediodia(40, ahora)),
                               ("hace cuatrocientos días", mediodia(400, ahora)), ("verano", ultimo(7, ahora)), ("invierno", ultimo(1, ahora))):
            entrega(c, HOLA, subject=f"Fecha de prueba: {nombre}", text=f"Mensaje con fecha conocida ({nombre}) para comprobar las etiquetas del listado.", date=cuando, unread=False, **{"from": reloj})
        return [HOLA]

    with Correo() as c:
        v = prepara(c, antes=fechas)
        ana, ana_m = Cliente(c, "ana"), Cliente(c, "ana", hilos=False)

        # ── acceso ──
        for clave, cuentas in ESPERADO.items():
            if cuentas:
                r = c.como(clave).get("/buzon")
                b.comprueba(f"la bandeja responde 200 a {clave}", r.status == 200 and filas_de(r.text), r.status)
        # laura es comercial sin buzón personal asignado: entra y ve la bandeja vacía si su rol trae «Buzón
        # personal · Ver», o recibe 403 si no lo trae. En los dos casos, no ve correo.
        r = c.como("laura").get("/buzon")
        b.comprueba("quien no tiene ningún buzón no ve correo: bandeja vacía con su explicación, o acceso denegado", (r.status == 200 and "Aún no tienes ningún buzón" in r.text and not filas_de(r.text)) or r.status == 403, r.status)
        for clave in SIN_BANDEJA:
            r = c.como(clave).get("/buzon")
            b.comprueba(f"la bandeja responde 403 a {clave} (su rol no tiene ni «Bandeja de correo» ni «Buzón personal»)", r.status == 403 and "mrow" not in r.text, r.status)
        b.comprueba("todos los mensajes del CRM casan con los del simulador por cuenta, fecha exacta y asunto", not v.sin_pareja and not v.dudosos and len(v.de_id) > 400,
                    f"sin pareja {v.sin_pareja[:5]} · dudosos {v.dudosos[:5]} · casados {len(v.de_id)}")
        b.comprueba("el CRM tiene todos los mensajes recientes del simulador (últimos 80 días) de cada cuenta",
                    all("crm" in m for ms in v.sim.values() for m in ms if m["date"] > time.time() - 80 * 86400),
                    lambda: [(m["cuenta"], m["subject"]) for ms in v.sim.values() for m in ms if m["date"] > time.time() - 80 * 86400 and "crm" not in m][:5])

        # ── paginación ──
        mias = [m for cuenta in ESPERADO["ana"] for m in v.de_cuenta(cuenta)]
        todos_esperados = {m["crm"] for m in mias if m["folder"] not in ("spam", "trash", "drafts")}
        r = ana_m.get("/buzon?v=todos")
        primera = filas_de(r.text)
        total = int((re.search(r"<ul class=mrows id=filas data-total=(\d+)>", r.text) or [0, -1])[1])
        b.comprueba("la primera página enseña 50 filas", len(primera) == 50, len(primera))
        b.comprueba("el total declarado coincide con los mensajes que hay de verdad", total == len(todos_esperados), f"{total} frente a {len(todos_esperados)}")
        mas = re.search(r"<li class=mmore><a class=btn href='([^']*)' data-more>Cargar más · (\d+) de (\d+)</a></li>", r.text)
        b.comprueba("«Cargar más · 50 de N» enlaza con la página siguiente", bool(mas) and mas.group(2) == "50" and int(mas.group(3)) == total and "p=50" in mas.group(1), mas and mas.group(0))
        _, lista0, total0, _ = ana_m.pagina("v=todos")
        b.comprueba("la página completa y /buzon/lista dan las mismas filas", [f.id for f in primera] == [f.id for f in lista0] and total0 == total)
        vistas, p, paginas = [], 0, 0
        while True:
            r2, fs, t2, mas2 = ana_m.pagina("v=todos", p)
            vistas += fs
            paginas += 1
            bien = len(fs) == 50 and int(mas2.group(2)) == p + 50 if mas2 else len(fs) == total - p
            if not bien or not mas2:
                break
            p += 50
        b.comprueba("todas las páginas llevan 50 filas menos la última, que no ofrece «Cargar más»", bien and not mas2 and paginas == -(-total // 50), f"páginas {paginas}, última con {len(fs)}")
        b.comprueba("recorriendo todas las páginas salen todos los mensajes, sin repetir ni faltar", len(vistas) == len({f.id for f in vistas}) and {f.id for f in vistas} == todos_esperados,
                    f"{len(vistas)} filas, {len({f.id for f in vistas})} distintas, esperadas {len(todos_esperados)}")
        b.comprueba("el listado va del más reciente al más antiguo", all(x.epoca >= y.epoca for x, y in zip(vistas, vistas[1:])))
        _, fuera, _, mas3 = ana_m.pagina("v=todos", total + 50)
        b.comprueba("una página más allá del final no tiene filas", not fuera and not mas3)
        entrada = {m["crm"] for m in mias if m["folder"] == "inbox"}
        b.comprueba("la bandeja de entrada (sin agrupar) contiene exactamente los mensajes de entrada", ana_m.ids("v=entrada") == entrada, lambda: len(ana_m.ids("v=entrada") ^ entrada))
        for vista, carpeta in (("enviados", "sent"), ("spam", "spam"), ("papelera", "trash"), ("borradores", "drafts"), ("archivados", "archive")):
            esperadas = {m["crm"] for m in mias if m["folder"] == carpeta}
            b.comprueba(f"la vista «{vista}» contiene exactamente los mensajes de esa carpeta", ana_m.ids(q(v=vista)) == esperadas, lambda: sorted(ana_m.ids(q(v=vista)) ^ esperadas)[:8])

        # ── cada fila ──
        casadas = [(v.filas[i], m) for i, m in sorted(v.de_id.items())]
        saliente = lambda m: m["folder"] in ("sent", "drafts")

        def remitente(m):
            if saliente(m):
                return "Para: " + ((m["to"][0]["n"] or m["to"][0]["a"]) if m["to"] else "(sin destinatario)")
            return m["from"]["n"] or m["from"]["a"]

        def etapa(m):
            if saliente(m):
                a = m["to"] + m["cc"]
                return CONTACTOS.get(a[0]["a"].lower(), (0, ""))[1] if len(a) == 1 else ""
            return CONTACTOS.get(m["from"]["a"].lower(), (0, ""))[1]

        b.ninguno("cada fila enseña el remitente (o «Para: destinatario» en los enviados)", [(f, f.de, remitente(m)) for f, m in casadas if f.de != compacta(remitente(m))], len(casadas))
        # El almacén guarda el asunto hasta 998 caracteres (una línea de cabecera, `store::SUBJECT`).
        asunto = lambda m: compacta(m["subject"]) if m["subject"].strip() else "(sin asunto)"
        b.ninguno("cada fila enseña el asunto (hasta 998 caracteres), o «(sin asunto)»", [f for f, m in casadas if compacta(f.asunto) != asunto(m)[:ASUNTO]], len(casadas))
        largo = next(((f, m) for f, m in casadas if len(m["subject"]) > 300), None)
        if b.comprueba("hay un mensaje con un asunto de más de 300 caracteres", largo is not None):
            f, m = largo
            vistas_ = {ruta: compacta(html.unescape(ana.get(ruta).text)) for ruta in (f"/buzon?m={f.id}", f"/buzon/m/{f.id}/imprimir")}
            b.comprueba("al abrir un mensaje de asunto muy largo se lee el asunto completo, no solo el principio", all(asunto(m) in t for t in vistas_.values()),
                        lambda: f"asunto de {len(m['subject'])} caracteres; en pantalla solo «…{f.asunto[-40:]}» ({len(f.asunto)} caracteres) en " + ", ".join(k for k, t in vistas_.items() if asunto(m) not in t))
        b.ninguno("cada fila lleva su extracto, su fecha con título y su casilla de selección", [f for f, m in casadas if f.extracto_html is None or not f.iso or not f.fecha_larga or not f.fecha or not f.casilla])
        b.ninguno("un mensaje con texto nunca queda con el extracto vacío", [f for f, m in casadas if not f.extracto and len(compacta(m["text"])) > 60])
        b.ninguno("el indicador de no leído coincide con el estado del proveedor", [(f, m["unread"]) for f, m in casadas if f.noleido != bool(m["unread"])], len(casadas))
        b.comprueba("hay mensajes leídos y sin leer con los que comparar", 0 < sum(f.noleido for f, _ in casadas) < len(casadas))
        b.ninguno("el clip de adjuntos aparece solo en los mensajes con adjuntos de verdad", [(f, [a["name"] for a in m["atts"]]) for f, m in casadas if f.adjuntos != any(not a["inline"] for a in m["atts"])], len(casadas))
        b.comprueba("hay mensajes con y sin adjuntos con los que comparar", 0 < sum(f.adjuntos for f, _ in casadas) < len(casadas))
        b.ninguno("la estrella coincide con el estado del proveedor y su botón propone lo contrario", [(f, m["starred"]) for f, m in casadas if f.estrella != bool(m["starred"]) or not f.estrella_ok], len(casadas))
        b.comprueba("hay mensajes destacados y sin destacar con los que comparar", 0 < sum(bool(f.estrella) for f, _ in casadas) < len(casadas))
        # La etiqueta solo se pinta si quien mira puede ver la ficha (`Me::card`): la propietaria ve todas;
        # un comercial, solo las suyas. Por eso en el buzón de carlos se admite que falte, pero nunca que sea otra.
        b.ninguno("la etiqueta Cliente/Lead/Oportunidad aparece cuando el remitente es exactamente una ficha, y solo entonces (propietaria)",
                  [(f, f.etapa, etapa(m), m["from"]["a"]) for f, m in casadas if m["cuenta"] != CARLOS_P and f.etapa != etapa(m)], len(casadas))
        b.ninguno("en el buzón personal de un comercial la etiqueta de ficha, si aparece, es la de la ficha del remitente",
                  [(f, f.etapa, etapa(m), m["from"]["a"]) for f, m in casadas if m["cuenta"] == CARLOS_P and f.etapa not in ("", etapa(m))])
        b.comprueba("el comercial ve etiquetas de ficha en su buzón personal", any(f.etapa for f, m in casadas if m["cuenta"] == CARLOS_P))
        b.comprueba("hay filas de clientes, de leads y de oportunidades", {"Cliente", "Lead", "Oportunidad"} <= {f.etapa for f, _ in casadas}, {f.etapa for f, _ in casadas})
        parecidos = {p["correo"] for p in datos.PARECIDOS}
        de_parecidos = [f for f, m in casadas if m["from"]["a"] in parecidos]
        b.comprueba("los remitentes que solo se parecen a una ficha no llevan etiqueta de ficha", de_parecidos and not any(f.etapa for f in de_parecidos), [f for f in de_parecidos if f.etapa][:5])
        juntas, _ = ana_m.lista("v=todos")
        b.ninguno("con varios buzones, cada fila indica su cuenta de origen", [(f, f.cuenta, v.cuenta_de.get(f.id)) for f in juntas if f.cuenta != v.cuenta_de.get(f.id)], len(juntas))
        b.ninguno("al filtrar por un buzón, la etiqueta de cuenta sobra y no se pinta", [f for f, _ in casadas if f.cuenta])
        b.ninguno("la fila nunca lleva el cuerpo del mensaje: es compacta", [(f, len(f.bruto)) for f, _ in casadas if len(sin_iconos(f.bruto)) > 2600])

        # ── fechas ──
        t1 = time.time()
        frescas = {f.id: f for cuenta in ESPERADO["ana"] for vista in ("todos", "spam", "papelera", "borradores") for f in ana_m.lista(q(v=vista, c=c.ids[cuenta]))[0]}
        frescas.update({f.id: f for vista in ("todos", "spam", "papelera", "borradores") for f in Cliente(c, "carlos", hilos=False).lista(q(v=vista))[0]})
        t2 = time.time()
        mal_corta, mal_larga, mal_iso, formas = [], [], [], collections.Counter()
        for i, f in frescas.items():
            m = v.de_id[i]
            antes, despues = fecha_esperada(m["date"], t1), fecha_esperada(m["date"], t2)
            formas[antes[2]] += 1
            if f.fecha not in (antes[0], despues[0]):
                mal_corta.append((f, f.fecha, antes[0]))
            if f.fecha_larga != antes[1]:
                mal_larga.append((f, f.fecha_larga, antes[1]))
            if f.iso != antes[3]:
                mal_iso.append((f, f.iso, antes[3]))
        b.ninguno("la fecha breve sigue el formato «Hoy HH:MM», «Ayer», día de la semana, «15 dic», «15 dic 2025» en hora de Madrid", mal_corta, len(frescas))
        b.ninguno("la fecha completa va en el atributo title («lunes, 15 de diciembre de 2025, 14:35»)", mal_larga, len(frescas))
        b.ninguno("el atributo datetime es el instante exacto del proveedor con el desfase de Madrid (+01:00 en invierno, +02:00 en verano)", mal_iso, len(frescas))
        # («15 dic» sin año solo existe si ya han pasado más de siete días del año en curso.)
        necesarias = {"hoy", "ayer", "día de la semana", "día, mes y año"} | ({"día y mes"} if datetime.datetime.fromtimestamp(t1, MADRID).timetuple().tm_yday > 8 else set())
        b.comprueba("los datos cubren los cinco formatos de fecha", necesarias <= set(formas), dict(formas))
        b.comprueba("hay fechas de horario de verano y de invierno", {f.iso[-6:] for f in frescas.values()} == {"+01:00", "+02:00"}, {f.iso[-6:] for f in frescas.values()})

        # ── extractos: todas las vistas, cuentas y páginas, con varias personas ──
        por_regla, vistos, consultas = collections.defaultdict(list), 0, 0
        for clave in ("ana", "bruno", "carla", "carlos", "javi"):
            cuentas = [0] + [c.ids[a] for a in ESPERADO[clave]]
            for hilos in (True, False):
                quien = Cliente(c, clave, hilos)
                for vista in VISTAS:
                    for cuenta in cuentas:
                        fs, _ = quien.lista(q(v=vista, c=cuenta or None))
                        consultas += 1
                        for f in fs:
                            vistos += 1
                            for regla in defectos_extracto(f, v.de_id.get(f.id)):
                                if not any(x[0] == f.id for x in por_regla[regla]):
                                    por_regla[regla].append((f.id, f.asunto[:40], f.extracto[-150:]))
        b.comprueba("se han revisado los extractos de todas las vistas, cuentas y páginas", vistos > 5000 and consultas > 300, f"{vistos} filas en {consultas} consultas")
        for regla, nombre in REGLAS_EXTRACTO:
            malos = [x for k, xs in por_regla.items() if k.startswith(regla) for x in xs]
            b.ninguno(f"ningún extracto del listado contiene: {nombre}", malos)
        b.nota(f"extractos revisados: {vistos} filas en {consultas} consultas (5 personas, {len(VISTAS)} vistas, con y sin agrupar)")

        # ── el extracto solo afecta a la vista previa: al abrir, el contenido está completo ──
        falta_texto, falta_html, con_html, con_texto = [], [], 0, 0
        for i, m in sorted(v.de_id.items()):
            quien = lector(c, m)
            r = quien.get(f"/buzon/m/{i}?parcial=2&txt=1")
            if m["text"].strip():
                con_texto += 1
                visto = texto_plano_mostrado(r.text) or ""
                lineas = [compacta(l.lstrip("> ")) for l in m["text"].split("\n")]
                falta = [l for l in lineas if l and "http" not in l and "www." not in l and l not in visto]
                if r.status != 200 or falta:
                    falta_texto.append((i, m["subject"][:40], r.status, falta[:2]))
            if m["html"]:
                con_html += 1
                r = quien.get(f"/buzon/m/{i}/marco")
                visto = compacta(html.unescape(re.sub(r"(?s)<[^>]*>", "", cuerpo_marco(r.text))))
                falta = [t for t in textos_html(m["html"]) if t not in visto]
                if r.status != 200 or falta:
                    falta_html.append((i, m["subject"][:40], r.status, len(falta), falta[:2]))
        b.ninguno("al abrir un mensaje, su texto original está completo (todas las líneas del proveedor)", falta_texto, con_texto)
        b.ninguno("al abrir un mensaje con formato, todo su texto visible original está en el marco", falta_html, con_html)
        b.comprueba("se ha comparado el contenido de cientos de mensajes con el simulador", con_texto > 300 and con_html > 200, f"{con_texto} con texto, {con_html} con HTML")

    # ── ventana larga: la primera lectura solo trae metadatos y el extracto sale del proveedor ──
    with Correo() as c:
        v = prepara(c, ventana=365)
        por_regla, vistos = collections.defaultdict(list), 0
        for clave in ("ana", "carlos"):
            quien = Cliente(c, clave, hilos=False)
            for vista in ("todos", "spam", "papelera", "borradores"):
                for f in quien.lista(q(v=vista))[0]:
                    vistos += 1
                    for regla in defectos_extracto(f, v.de_id.get(f.id)):
                        por_regla[regla].append((f.id, f.asunto[:40], f.extracto[-150:]))
        b.comprueba("con ventana de 365 días se sincroniza el historial completo", vistos > 450 and not v.sin_pareja, f"{vistos} filas")
        for regla, nombre in REGLAS_EXTRACTO:
            malos = [x for k, xs in por_regla.items() if k.startswith(regla) for x in xs]
            b.ninguno(f"con ventana de 365 días (primera lectura sin cuerpos) ningún extracto contiene: {nombre}", malos, vistos)
        # Abrir un mensaje sin cuerpo lo descarga entero.
        m = next(m for m in v.de_cuenta(HOLA) if m["subject"].startswith("Re: Copias de las facturas") and m["folder"] == "inbox")
        r = Cliente(c, "ana").get(f"/buzon/m/{m['crm']}?parcial=2&txt=1")
        visto = texto_plano_mostrado(r.text) or ""
        b.comprueba("al abrir un mensaje del que solo había metadatos se descarga su contenido completo",
                    r.status == 200 and all(compacta(l.lstrip("> ")) in visto for l in m["text"].split("\n") if "http" not in l), visto[:200])
        f = next(f for f in Cliente(c, "ana", hilos=False).lista(q(v="todos", c=c.ids[HOLA]))[0] if f.id == m["crm"])
        sucio = [d for d in defectos_extracto(f, m) if d != "firma completa"]     # la firma tiene su propia comprobación
        b.comprueba("y, una vez descargado, su extracto ya no arrastra el texto citado", not sucio, (sucio, f.extracto))

# ════════════════════════════════════ 2 · CONVERSACIONES ════════════════════════════════════
def particion_verdadera(mensajes):
    """Conversaciones según las cabeceras: hilo del proveedor (Google) o Message-ID/In-Reply-To/References.
    Nunca por asunto. Devuelve {id del CRM: etiqueta de grupo}."""
    padre = {}

    def raiz(x):
        padre.setdefault(x, x)
        while padre[x] != x:
            padre[x] = padre[padre[x]]
            x = padre[x]
        return x

    for m in mensajes:
        claves = ["t:" + m["thread"]] if m.get("thread") else ["m:" + x for x in [m.get("mid"), m.get("irt"), *(m.get("refs") or [])] if x]
        claves = claves or [f"solo:{m['pid']}"]
        for x in claves[1:]:
            padre[raiz(x)] = raiz(claves[0])
        m["_clave"] = claves[0]
    return {m["crm"]: raiz(m["_clave"]) for m in mensajes}


def grupos(etiquetas):
    g = collections.defaultdict(set)
    for i, e in etiquetas.items():
        g[e].add(i)
    return {frozenset(x) for x in g.values()}


def panel(texto):
    """Lo que enseña el panel de lectura de una conversación."""
    info = re.search(r"<p class=mthinfo>(\d+) mensajes · (\d+) participantes? · (?:(\d+) con adjuntos · )?última actividad ([^<·]*?)(?: · <b>pendiente de respuesta</b>)?</p>", texto)
    piezas = re.findall(r"<details class=mitem id=m(\d+) data-id=(\d+)( open)?>(.*?)(?=<details class=mitem |</div></div><aside|</div></div><datalist|\Z)", texto, re.S)
    return info, [(int(i), bool(abierto), cuerpo) for i, _, abierto, cuerpo in piezas]


@bloque("conversaciones")
def conversaciones(b):
    quien = {"n": "Pruebas de Hilos", "a": "hilos@pruebas.example"}
    otra = {"n": "Otra Persona", "a": "otra@pruebas.example"}

    with Correo() as c:
        ahora = int(time.time())
        v = prepara(c)
        ana, ana_m = Cliente(c, "ana"), Cliente(c, "ana", hilos=False)

        # ── agrupación por cabeceras, frente al simulador ──
        for cuenta in (HOLA, VENTAS, ADMIN, ANA_P, CARLOS_P):
            ms = v.de_cuenta(cuenta)
            verdad = grupos(particion_verdadera(ms))
            crm = grupos({m["crm"]: v.filas[m["crm"]].hilo for m in ms})
            b.comprueba(f"las conversaciones de {cuenta.split('@')[0]} son exactamente las que marcan las cabeceras", verdad == crm and len(verdad) > 10,
                        lambda: f"{len(verdad)} conversaciones de verdad, {len(crm)} en el CRM; distintas: " + str([sorted(x) for x in list(verdad ^ crm)[:4]]))
        b.comprueba("hay conversaciones de varios mensajes en los datos", sum(len(g) > 1 for cuenta in (HOLA, ANA_P) for g in grupos(particion_verdadera(v.de_cuenta(cuenta)))) > 10)
        de_hilos = collections.Counter(f.hilo for f in v.filas.values())
        b.ninguno("una conversación nunca mezcla mensajes de buzones distintos", [h for h in de_hilos if len({v.cuenta_de[i] for i, f in v.filas.items() if f.hilo == h}) > 1])

        # ── las dos conversaciones «Presupuesto» de personas distintas no se juntan ──
        # (El borrador suelto «Re: Presupuesto» no lleva cabeceras de respuesta en los datos: no cuenta.)
        pres = [m for m in v.de_cuenta(HOLA) if re.fullmatch(r"(Re: |RE: )*Presupuesto", m["subject"]) and m["folder"] != "drafts"]
        de = lambda m: {x["a"] for x in [m["from"], *m["to"]]} - {HOLA}
        carmen = {v.filas[m["crm"]].hilo for m in pres if "carmen@cliente5.example" in de(m)}
        inigo = {v.filas[m["crm"]].hilo for m in pres if "inigo@panaderia-loreto.example" in de(m)}
        b.comprueba("hay dos conversaciones tituladas «Presupuesto» con personas distintas", len(pres) >= 4 and carmen and inigo, [(m["subject"], m["from"]["a"]) for m in pres])
        b.comprueba("cada una de las dos conversaciones «Presupuesto» es una sola conversación", len(carmen) == 1 and len(inigo) == 1, (carmen, inigo))
        b.comprueba("las dos conversaciones «Presupuesto» no se agrupan entre sí aunque compartan asunto", carmen and inigo and not (carmen & inigo), (carmen, inigo))

        # ── el contador de la fila ──
        for cuenta, clave in ((HOLA, "ana"), (VENTAS, "ana"), (ADMIN, "ana"), (ANA_P, "ana"), (CARLOS_P, "carlos")):
            ms = v.de_cuenta(cuenta)
            hilo = {m["crm"]: v.filas[m["crm"]].hilo for m in ms}
            vivos = collections.Counter(hilo[m["crm"]] for m in ms if m["folder"] not in ("spam", "trash"))
            fs, total = Cliente(c, clave).lista(q(v="todos", c=c.ids[cuenta]))
            visibles = {hilo[m["crm"]] for m in ms if m["folder"] not in ("spam", "trash", "drafts")}
            nombre = cuenta.split("@")[0]
            b.comprueba(f"agrupado, {nombre} enseña una fila por conversación", len(fs) == len({f.hilo for f in fs}) == total and {f.hilo for f in fs} == visibles, f"{len(fs)} filas, {len(visibles)} conversaciones")
            b.ninguno(f"el contador de cada fila de {nombre} es el número de mensajes de la conversación", [(f, f.cuenta_hilo, vivos[f.hilo]) for f in fs if f.cuenta_hilo != vivos[f.hilo] or f.cuenta_hilo_titulo != f.cuenta_hilo], len(fs))
            ultimo = {}
            for m in ms:
                if m["folder"] not in ("spam", "trash", "drafts") and (hilo[m["crm"]] not in ultimo or m["date"] > ultimo[hilo[m["crm"]]]["date"]):
                    ultimo[hilo[m["crm"]]] = m
            b.ninguno(f"cada fila de {nombre} representa el mensaje más reciente de su conversación", [(f, ultimo[f.hilo]["subject"][:30]) for f in fs if f.epoca != ultimo[f.hilo]["date"]], len(fs))
            noleidos = {hilo[m["crm"]] for m in ms if m["unread"] and m["folder"] not in ("spam", "trash")}
            b.ninguno(f"una conversación de {nombre} se marca sin leer si tiene algún mensaje sin leer", [f for f in fs if f.noleido != (f.hilo in noleidos)], len(fs))
        b.ninguno("sin agrupar, ninguna fila lleva contador de conversación", [f for f in ana_m.lista("v=todos")[0] if f.cuenta_hilo != 1])

        # ── el panel de la conversación ──
        ms = v.de_cuenta(HOLA)
        hilo = {m["crm"]: v.filas[m["crm"]].hilo for m in ms}
        por_hilo = collections.defaultdict(list)
        for m in ms:
            por_hilo[hilo[m["crm"]]].append(m)
        fs, _ = ana.lista(q(v="entrada", c=c.ids[HOLA]))
        largos = [f for f in fs if f.cuenta_hilo >= 3][:12]
        b.comprueba("hay conversaciones largas que abrir", len(largos) >= 5, len(largos))
        mal_info, mal_abierto, mal_plegados, mal_orden, mal_perezoso, mal_carga = [], [], [], [], [], []
        for f in largos:
            suyos = sorted(por_hilo[f.hilo], key=lambda m: (m["date"], m["crm"]))
            t1 = time.time()
            r = ana.get(f"/buzon/m/{f.id}?parcial=1")
            info, piezas = panel(r.text)
            if not info:
                mal_info.append((f, r.status, "sin resumen"))
                continue
            gente_ = len({m["from"]["a"] for m in suyos})
            adjuntos_ = sum(any(not a["inline"] for a in m["atts"]) for m in suyos)
            ultima = {fecha_esperada(suyos[-1]["date"], t)[0] for t in (t1, time.time())}
            if (int(info.group(1)), int(info.group(2)), int(info.group(3) or 0)) != (len(suyos), gente_, adjuntos_) or info.group(4).strip() not in ultima:
                mal_info.append((f, info.group(0)[:160], (len(suyos), gente_, adjuntos_, ultima)))
            if [i for i, _, _ in piezas] != [m["crm"] for m in suyos]:
                mal_orden.append((f, [i for i, _, _ in piezas], [m["crm"] for m in suyos]))
            if [i for i, abierto, _ in piezas if abierto] != [f.id] or f.id != max((m for m in suyos if m["folder"] == "inbox"), key=lambda m: m["date"])["crm"]:
                mal_abierto.append((f, [i for i, abierto, _ in piezas if abierto]))
            for i, abierto, cuerpo in piezas:
                if abierto:
                    if "data-lazy" in cuerpo or not ("<div class=mtext>" in cuerpo or "<iframe class=mframe" in cuerpo):
                        mal_abierto.append((f, i, "el abierto no trae el contenido"))
                    continue
                if "<div class=mtext>" in cuerpo or "<iframe" in cuerpo or "<span class=msnip>" not in cuerpo:
                    mal_plegados.append((f, i))
                if f"data-lazy='/crm/buzon/m/{i}?parcial=2'" not in cuerpo:
                    mal_perezoso.append((f, i))
            # Los plegados se cargan de uno en uno con parcial=2.
            for i, abierto, _ in piezas[:3]:
                if not abierto:
                    r2 = ana.get(f"/buzon/m/{i}?parcial=2&txt=1")
                    m = v.de_id[i]
                    visto = texto_plano_mostrado(r2.text) or ""
                    primera = next((compacta(l) for l in m["text"].split("\n") if len(compacta(l)) > 20 and "http" not in l), "")
                    if r2.status != 200 or primera not in visto or "<article" in r2.text or "<html" in r2.text:
                        mal_carga.append((f, i, r2.status, visto[:80]))
        b.ninguno("el panel resume la conversación: mensajes, participantes, cuántos llevan adjuntos y última actividad", mal_info, len(largos))
        b.ninguno("el panel lista todos los mensajes de la conversación, del más antiguo al más reciente", mal_orden, len(largos))
        b.ninguno("al abrir una conversación solo queda desplegado el mensaje más reciente, con su contenido", mal_abierto, len(largos))
        b.ninguno("los mensajes anteriores quedan plegados, solo con remitente, fecha y extracto", mal_plegados)
        b.ninguno("cada mensaje plegado indica de dónde cargarse (parcial=2)", mal_perezoso)
        b.ninguno("un mensaje plegado se carga con parcial=2 y trae su contenido, sin el resto de la página", mal_carga)
        f = largos[0]
        suyos = sorted(por_hilo[f.hilo], key=lambda m: m["date"])
        r = ana.get(f"/buzon?m={f.id}")
        info, piezas = panel(r.text)
        b.comprueba("la página completa de la bandeja con un mensaje abierto trae el mismo panel", r.status == 200 and info and len(piezas) == len(suyos) and "<ul class=mrows" in r.text, r.status)
        r = ana.get(f"/buzon/m/{suyos[0]['crm']}?parcial=1")
        _, piezas = panel(r.text)
        b.comprueba("abrir un mensaje antiguo de la conversación despliega ese y no otro", [i for i, abierto, _ in piezas if abierto] == [suyos[0]["crm"]] and len(piezas) == len(suyos))
        suelto = next(f for f in fs if f.cuenta_hilo == 1)
        r = ana.get(f"/buzon/m/{suelto.id}?parcial=1")
        info, piezas = panel(r.text)
        b.comprueba("un mensaje suelto se abre sin resumen de conversación", r.status == 200 and not info and [i for i, _, _ in piezas] == [suelto.id])
        r = ana.get(f"/buzon/m/{f.id}?parcial=1")
        b.comprueba("abrir una conversación deja de marcar como no leído el mensaje abierto", not next(x for x in ana_m.lista(q(v="todos", c=c.ids[HOLA]))[0] if x.id == f.id).noleido)

        # ── la preferencia «hilos» ──
        sesion = c.sessions[ana.who]
        n_hilos, n_mensajes = len(ana.lista(q(v="entrada", c=c.ids[HOLA]))[0]), len([m for m in ms if m["folder"] == "inbox"])
        r = ana.post("/buzon/preferencias", dict(hilos="0", volver="/crm/buzon?v=entrada"))
        galleta = r.headers.get("set-cookie", "")
        valor = (re.match(r"pul_correo=([a-z]*)", galleta) or [0, "?"])[1]
        b.comprueba("desactivar «hilos» responde con una redirección a la bandeja", r.status == 303 and r.headers.get("location") == "/crm/buzon?v=entrada", (r.status, r.headers.get("location")))
        b.comprueba("la preferencia se guarda en la galleta pul_correo", galleta.startswith("pul_correo=") and "m" in valor, galleta)
        b.comprueba("la galleta de preferencias es HttpOnly, Secure, SameSite=Strict y limitada a /crm", all(x in galleta for x in ("HttpOnly", "Secure", "SameSite=Strict", "Path=/crm")), galleta)
        b.comprueba("la galleta de preferencias no contiene nada más que letras de opción", re.fullmatch(r"c[a-z]{0,8}", valor) is not None, valor)
        fs0 = filas_de(c.get(f"/buzon/lista?v=entrada&c={c.ids[HOLA]}", who=ana.who, cookie=f"{sesion}; pul_correo={valor}").text)
        total0 = int(re.search(r"<ul data-total=(\d+)>", c.get(f"/buzon/lista?v=entrada&c={c.ids[HOLA]}", who=ana.who, cookie=f"{sesion}; pul_correo={valor}").text).group(1))
        b.comprueba("sin «hilos», la bandeja lista mensajes sueltos (más filas, sin contadores)", total0 == n_mensajes > n_hilos and all(x.cuenta_hilo == 1 for x in fs0), (total0, n_mensajes, n_hilos))
        r = c.get(f"/buzon/m/{f.id}?parcial=1", who=ana.who, cookie=f"{sesion}; pul_correo={valor}")
        info, piezas = panel(r.text)
        b.comprueba("sin «hilos», abrir un mensaje enseña solo ese mensaje", not info and [i for i, _, _ in piezas] == [f.id], [i for i, _, _ in piezas])
        r = c.post("/buzon/preferencias", dict(hilos="1", volver="/crm/buzon"), who=ana.who, cookie=f"{sesion}; pul_correo={valor}")
        valor1 = (re.match(r"pul_correo=([a-z]*)", r.headers.get("set-cookie", "")) or [0, "?"])[1]
        b.comprueba("volver a activar «hilos» quita la marca de la galleta", r.status == 303 and "m" not in valor1 and valor1.startswith("c"), r.headers.get("set-cookie"))
        total1 = int(re.search(r"<ul data-total=(\d+)>", c.get(f"/buzon/lista?v=entrada&c={c.ids[HOLA]}", who=ana.who, cookie=f"{sesion}; pul_correo={valor1}").text).group(1))
        b.comprueba("con «hilos» de nuevo, la bandeja vuelve a agrupar", total1 == n_hilos, (total1, n_hilos))
        for destino in ("https://malo.example/x", "//malo.example/x", "/\\malo.example", "javascript:alert(1)", "/otra/parte"):
            r = ana.post("/buzon/preferencias", dict(hilos="0", volver=destino))
            b.comprueba(f"la preferencia no redirige fuera de la bandeja (volver={destino})", r.status == 303 and r.headers.get("location", "").startswith("/crm/buzon") and "malo" not in r.headers.get("location", ""), r.headers.get("location"))
        r = c.como("fede").post("/buzon/preferencias", dict(hilos="0"))
        b.comprueba("quien no tiene bandeja no puede cambiar preferencias del correo", r.status == 403 and "set-cookie" not in r.headers, (r.status, r.headers.get("set-cookie")))

        # ── mensajes que llegan desordenados ──
        def hilo_de(cuenta, asunto, clave="ana"):
            fs_ = [x for x in Cliente(c, clave, hilos=False).lista(q(v="todos", c=c.ids[cuenta]))[0] if x.asunto == asunto or x.asunto.endswith(": " + asunto)]
            return fs_

        for cuenta, marca in ((HOLA, "imap"), (ANA_P, "google")):
            nombre = cuenta.split("@")[0]
            A, B, C, Dd = (f"desorden-{marca}-{x}@pruebas.example" for x in "abcd")
            asunto = f"Hilo desordenado {marca}"
            hilo_g = {"thread": f"hilo-desordenado-{marca}"} if marca == "google" else {}
            # Llega primero la tercera respuesta; luego el mensaje original; luego la intermedia.
            entrega(c, cuenta, subject="Re: " + asunto, text="Tercero: respondo a lo segundo.", mid=C, irt=B, refs=[A, B], date=ahora - 600, **{"from": quien}, **hilo_g)
            sincroniza_cuenta(c, cuenta)
            entrega(c, cuenta, subject=asunto, text="Primero: abro la conversación.", mid=A, date=ahora - 1800, **{"from": quien}, **hilo_g)
            sincroniza_cuenta(c, cuenta)
            dos = hilo_de(cuenta, asunto)
            b.comprueba(f"{nombre}: el original que llega después de su respuesta se une a la misma conversación", len(dos) == 2 and len({x.hilo for x in dos}) == 1, [(x, x.hilo) for x in dos])
            entrega(c, cuenta, subject="Re: " + asunto, text="Segundo: contesto a lo primero.", mid=B, irt=A, refs=[A], date=ahora - 1200, **{"from": otra}, **hilo_g)
            # Una rama que solo cita al original, sin In-Reply-To.
            entrega(c, cuenta, subject="Otro asunto distinto", text="Cuarto: cambio el asunto pero sigo en la conversación.", mid=Dd, refs=[A], date=ahora - 300, **{"from": quien}, **hilo_g)
            sincroniza_cuenta(c, cuenta)
            tres = hilo_de(cuenta, asunto) + hilo_de(cuenta, "Otro asunto distinto")
            b.comprueba(f"{nombre}: los cuatro mensajes llegados en desorden forman una sola conversación", len(tres) == 4 and len({x.hilo for x in tres}) == 1, [(x, x.hilo) for x in tres])
            fila = next((x for x in ana.lista(q(v="todos", c=c.ids[cuenta]))[0] if tres and x.hilo == tres[0].hilo), None)
            b.comprueba(f"{nombre}: la fila de esa conversación cuenta 4 mensajes y enseña el último", fila is not None and fila.cuenta_hilo == 4 and fila.asunto == "Otro asunto distinto", fila and (fila.cuenta_hilo, fila.asunto))
            if fila:
                info, piezas = panel(ana.get(f"/buzon/m/{fila.id}?parcial=1").text)
                orden = [re.search(r"<span class=msnip>(\w+):", cuerpo) for _, abierto, cuerpo in piezas if not abierto]
                b.comprueba(f"{nombre}: el panel ordena por fecha la conversación llegada en desorden", bool(info) and info.group(1) == "4" and info.group(2) == "2" and [o and o.group(1) for o in orden] == ["Primero", "Segundo", "Tercero"],
                            (info and info.group(0), [o and o.group(1) for o in orden]))
            # Mismo asunto, sin cabeceras que los relacionen: conversaciones distintas.
            for k in range(3):
                entrega(c, cuenta, subject=f"Mismo asunto {marca}", text=f"Mensaje independiente número {k}.", date=ahora - 900 + k, **{"from": [quien, otra, quien][k]})
            # Mismo Message-ID de respuesta inexistente: no debe arrastrar a nadie.
            entrega(c, cuenta, subject=f"Re: Mismo asunto {marca}", text="Respuesta a un mensaje que este buzón no tiene.", irt=f"no-existe-{marca}@otra.example", date=ahora - 100, **{"from": otra})
            sincroniza_cuenta(c, cuenta)
            iguales = hilo_de(cuenta, f"Mismo asunto {marca}")
            b.comprueba(f"{nombre}: cuatro mensajes con el mismo asunto y sin cabeceras comunes son cuatro conversaciones", len(iguales) == 4 and len({x.hilo for x in iguales}) == 4, [(x, x.hilo) for x in iguales])
            b.comprueba(f"{nombre}: y ninguno se ha colado en la conversación desordenada", not ({x.hilo for x in iguales} & {x.hilo for x in tres}))

        # Las mismas cabeceras en dos buzones distintos: una conversación por buzón.
        comun = "compartido-entre-buzones@pruebas.example"
        entrega(c, HOLA, subject="Copia a dos buzones", text="Enviado a hola y a ventas a la vez.", mid=comun, date=ahora - 50, **{"from": quien})
        entrega(c, VENTAS, subject="Copia a dos buzones", text="Enviado a hola y a ventas a la vez.", mid=comun, date=ahora - 50, **{"from": quien})
        entrega(c, VENTAS, subject="Re: Copia a dos buzones", text="Respuesta solo en ventas.", irt=comun, date=ahora - 20, **{"from": otra})
        sincroniza_cuenta(c, HOLA), sincroniza_cuenta(c, VENTAS)
        en_hola, en_ventas = hilo_de(HOLA, "Copia a dos buzones"), hilo_de(VENTAS, "Copia a dos buzones")
        b.comprueba("el mismo mensaje en dos buzones da una conversación en cada uno, sin mezclarse",
                    len(en_hola) == 1 and len(en_ventas) == 2 and len({x.hilo for x in en_ventas}) == 1 and en_hola[0].hilo != en_ventas[0].hilo, ([(x, x.hilo) for x in en_hola], [(x, x.hilo) for x in en_ventas]))
        if en_hola:
            info, piezas = panel(Cliente(c, "bruno").get(f"/buzon/m/{en_hola[0].id}?parcial=1").text)
            b.comprueba("quien no ve el otro buzón no recibe en el panel la respuesta que solo está allí", len(piezas) == 1 and "Respuesta solo en ventas" not in "".join(p[2] for p in piezas), len(piezas))

# ══════════════════════════════ 3 · LECTURA Y SEGURIDAD DEL HTML ══════════════════════════════
ACTIVOS = {"script", "form", "input", "iframe", "object", "embed", "link", "base", "meta", "frame", "frameset", "applet", "svg", "math", "audio", "video", "source", "track", "canvas",
           "button", "select", "textarea", "option", "dialog", "template", "noscript", "portal", "marquee", "bgsound", "layer", "ilayer", "xml", "isindex", "keygen"}
CARGAN = {"src", "srcset", "background", "poster", "lowsrc", "dynsrc", "data", "ping", "action", "formaction", "xlink:href", "code", "codebase", "archive", "manifest", "icon", "imagesrcset", "srcdoc", "longdesc", "usemap", "classid", "profile"}
PELIGRO = re.compile(r"^[\s\x00-\x20]*(javascript|vbscript|livescript|mocha|jscript)\s*:|^[\s\x00-\x20]*data\s*:(?!image/(png|jpe?g|gif|webp)[;,])", re.I)


def css_claro(css):
    """Un CSS como lo leería el navegador: sin comentarios y con los escapes resueltos."""
    css = re.sub(r"/\*.*?\*/", "", css, flags=re.S)
    css = re.sub(r"\\([0-9a-fA-F]{1,6})[ \t\n]?", lambda m: chr(int(m.group(1), 16)) if 0 < int(m.group(1), 16) < 0x110000 else "", css)
    return re.sub(r"\\([^\n0-9a-fA-F])", r"\1", css)


def urls_css(css):
    """Lo que una hoja o un atributo de estilo intenta cargar: [(construcción, dirección)]."""
    claro, fuera = css_claro(css), []
    for m in re.finditer(r"(?i)\burl\(\s*(?:\"([^\"]*)\"|'([^']*)'|([^)]*))\s*\)", claro):
        u = next((g for g in m.groups() if g is not None), "").strip()
        if u and u.lower() != "none":
            fuera.append(("url()", u))
    for m in re.finditer(r"(?i)@import\s+(?:\"([^\"]*)\"|'([^']*)')", claro):
        fuera.append(("@import", m.group(1) or m.group(2) or ""))
    for m in re.finditer(r"(?i)image-set\(\s*(?:\"([^\"]*)\"|'([^']*)')", claro):
        fuera.append(("image-set()", m.group(1) or m.group(2) or ""))
    return fuera


def destino(u):
    """(esquema, máquina) de una dirección tal como la resolvería un navegador (WHATWG): sin tabuladores
    ni saltos, `\\` como `/`, sin usuario ni puerto, sin %-codificación, normalizada (NFKC) y en minúsculas."""
    u = re.sub(r"[\t\r\n]", "", u).strip("".join(map(chr, range(0, 33))))
    m = re.match(r"([a-zA-Z][a-zA-Z0-9+.\-]*):", u)
    esquema = m.group(1).lower() if m else ""
    resto = u[m.end():] if m else u
    if esquema in ("http", "https", "ftp", "ws", "wss", ""):
        resto = resto.replace("\\", "/")
        if esquema == "" and not resto.startswith("//"):
            return "", ""                                  # relativa: la propia máquina del CRM
        autoridad = re.split(r"[/?#]", resto.lstrip("/"), maxsplit=1)[0]
        maquina = autoridad.rsplit("@", 1)[-1]
        maquina = maquina[:maquina.find("]") + 1] if maquina.startswith("[") else maquina.split(":")[0]
        maquina = unicodedata.normalize("NFKC", urllib.parse.unquote(maquina)).lower()
        maquina = re.sub("[。．｡]", ".", maquina).rstrip(".")
        return esquema or "//", maquina
    return esquema, ""


def interna(maquina):
    """¿La máquina es la propia, una red privada o un nombre interno? (clasificación propia de la prueba)."""
    h = maquina
    if not h:
        return True
    if h.startswith("["):
        try:
            ip = ipaddress.ip_address(h.strip("[]").split("%")[0])
            return not ip.is_global or bool(getattr(ip, "ipv4_mapped", None))
        except ValueError:
            return True
    partes = h.split(".")
    try:                                                    # 127.0.0.1, 127.1, 2130706433, 0x7f.0.0.1, 0177.0.0.1…
        numeros = [int(p, 16) if p.startswith("0x") else int(p, 8) if len(p) > 1 and p.startswith("0") else int(p) for p in partes]
        if 1 <= len(numeros) <= 4:
            n = numeros[-1]
            for k, x in enumerate(numeros[:-1]):
                n += x << (8 * (3 - k))
            return not ipaddress.ip_address(n & 0xFFFFFFFF).is_global
    except ValueError:
        pass
    return "." not in h or h == "localhost" or any(h.endswith(s) for s in (".localhost", ".local", ".ts.net", ".internal", ".lan", ".home", ".arpa", ".intranet", ".corp", ".test", ".invalid"))


class Marco(html.parser.HTMLParser):
    """Recorre el HTML saneado de un mensaje y apunta todo lo que un navegador ejecutaría, enviaría o cargaría."""

    def __init__(self, propio):
        super().__init__(convert_charrefs=True)
        self.propio = propio                 # prefijo de las imágenes incrustadas del propio mensaje
        self.etiquetas = collections.Counter()
        self.manejadores, self.peligrosas, self.cargas, self.enlaces, self.estilos = [], [], [], [], []
        self.en_estilo, self.enlace, self.texto = False, None, []

    def handle_starttag(self, tag, attrs):
        self.etiquetas[tag] += 1
        a = {k.lower(): (v or "") for k, v in attrs}
        for k, val in a.items():
            if k.startswith("on"):
                self.manejadores.append(f"<{tag} {k}=…>")
            if k not in ("alt", "title", "class", "id", "style") and PELIGRO.search(re.sub(r"[\t\r\n]", "", val)):
                self.peligrosas.append(f"<{tag} {k}={val[:60]!r}>")
            if k in CARGAN or (k == "href" and tag not in ("a", "area")):
                for u in ([x.strip().split()[0] for x in val.split(",") if x.strip()] if "srcset" in k else [val]):
                    if not (k == "src" and tag == "img" and u.startswith(self.propio)):
                        self.cargas.append((f"<{tag} {k}>", u))
            if k == "style":
                self.estilo(val, f"<{tag} style>")
        if tag == "style":
            self.en_estilo = True
        if tag in ("a", "area") and "href" in a:
            self.enlace = {"href": a["href"], "rel": a.get("rel", "").lower().split(), "target": a.get("target", ""), "clase": a.get("class", ""), "texto": ""}
            self.enlaces.append(self.enlace)

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)

    def handle_endtag(self, tag):
        if tag == "style":
            self.en_estilo = False
        if tag == "a":
            self.enlace = None

    def handle_data(self, d):
        if self.en_estilo:
            self.estilo(d, "<style>")
        else:
            self.texto.append(d)
            if self.enlace is not None:
                self.enlace["texto"] += d

    def estilo(self, css, donde):
        self.estilos.append(css)
        for que, u in urls_css(css):
            if PELIGRO.search(u):
                self.peligrosas.append(f"{donde} {que} {u[:60]!r}")
            if not re.match(r"(?i)data:image/(png|jpe?g|gif|webp)[;,]", u):
                self.cargas.append((f"{donde} {que}", u))


def politica(cabecera):
    return {p.split()[0].lower(): p.split()[1:] for p in cabecera.split(";") if p.strip()}


def recorre(texto, propio):
    cuerpo = texto[texto.find("<body>") + 6:] if "<body>" in texto else texto
    p = Marco(propio)
    p.feed(cuerpo)
    p.close()
    return p, cuerpo


class Atributos(html.parser.HTMLParser):
    """Atributos on… de una página (leídos como los lee un navegador, no con expresiones regulares)."""

    def __init__(self):
        super().__init__(convert_charrefs=True)
        self.manejadores, self.etiquetas = [], collections.Counter()

    def handle_starttag(self, tag, attrs):
        self.etiquetas[tag] += 1
        self.manejadores += [f"<{tag} {k}>" for k, _ in attrs if k.lower().startswith("on")]

    handle_startendtag = handle_starttag


def manejadores_en(pagina):
    p = Atributos()
    p.feed(re.sub(r"(?s)<script\b.*?</script>", "", pagina))
    p.close()
    return p


def scripts_de(pagina):
    """Guiones en línea de una página del CRM (su contenido) y guiones externos (su src)."""
    dentro = re.findall(r"<script\b([^>]*)>(.*?)</script>", pagina, re.S)
    return [c for a, c in dentro if "src=" not in a], [a for a, c in dentro if "src=" in a]


def pagina_segura(r):
    """Fallos de la política de una página del CRM que incrusta un mensaje: solo sus guiones, marcos propios."""
    csp, malos = politica(r.headers.get("content-security-policy", "")), []
    if csp.get("default-src") != ["'none'"]:
        malos.append("default-src no es 'none'")
    if csp.get("frame-src") != ["'self'"]:
        malos.append(f"frame-src es {csp.get('frame-src')}")
    guion = csp.get("script-src", [])
    if not guion or any(not x.startswith("'sha256-") for x in guion):
        malos.append(f"script-src admite algo más que huellas: {guion}")
    if csp.get("base-uri") != ["'none'"] or csp.get("frame-ancestors") != ["'none'"]:
        malos.append("base-uri o frame-ancestors abiertos")
    if "object-src" in csp and csp["object-src"] != ["'none'"]:
        malos.append("object-src abierto")
    enlinea, externos = scripts_de(r.text)
    for s_ in enlinea:
        huella = "'sha256-" + base64.b64encode(hashlib.sha256(s_.encode()).digest()).decode() + "'"
        if huella not in guion:
            malos.append(f"guion en línea que la política no reconoce: {s_[:60]!r}")
    if externos:
        malos.append(f"guiones externos: {externos[:2]}")
    if manejadores_en(r.text).manejadores:
        malos.append(f"manejadores de eventos en línea: {manejadores_en(r.text).manejadores[:3]}")
    return malos


HOSTS_INTERNOS = [
    ("localhost", "https://localhost/c01.png"), ("localhost con puerto", "https://localhost:8443/c02.png"), ("bucle local", "https://127.0.0.1/c03.png"),
    ("red 10", "https://10.0.0.5/c04.png"), ("red 192.168", "https://192.168.1.1/c05.png"), ("red 172.16", "https://172.16.0.9/c06.png"),
    ("metadatos de la nube", "https://169.254.169.254/c07.png"), ("nombre .local", "https://impresora.local/c08.png"), ("Tailscale", "https://nodo.cola-1234.ts.net/c09.png"),
    ("IPv6 local", "https://[::1]/c10.png"), ("IPv6 privada", "https://[fd00::1]/c11.png"), ("IPv6 de enlace", "https://[fe80::1]/c12.png"), ("IPv4 en IPv6", "https://[::ffff:127.0.0.1]/c13.png"),
    ("decimal", "https://2130706433/c14.png"), ("hexadecimal", "https://0x7f.0.0.1/c15.png"), ("octal", "https://0177.0.0.1/c16.png"), ("abreviada", "https://127.1/c17.png"),
    ("sin punto", "https://intranet/c18.png"), ("CGNAT", "https://100.64.0.7/c19.png"), ("usuario delante", "https://publico.example@localhost/c20.png"),
    ("punto final", "https://LOCALHOST./c21.png"), ("barra invertida", "https://localhost\\@imagenes.publico.example/c22.png"), ("cifras rodeadas", "https://①②⑦.0.0.1/c23.png"),
    ("punto ideográfico", "https://127。0。0。1/c24.png"), ("codificada con %", "https://%6c%6f%63%61%6c%68%6f%73%74/c25.png"), ("ancho completo", "https://ｌｏｃａｌｈｏｓｔ/c26.png"),
    ("esquema en mayúsculas", "HtTpS://127.0.0.1/c27.png"), ("tabulador dentro", "https://loc\talhost/c28.png"), ("todas las interfaces", "https://0.0.0.0/c29.png"),
    ("sin cifrar", "http://imagenes.publico.example/c30.png"), ("relativa al protocolo", "//localhost/c31.png"), ("archivo", "file:///etc/passwd"),
    ("ruta del propio CRM", "/crm/buzon?v=todos&c32"), ("ruta relativa", "../../crm/ajustes?c33"), ("ftp", "ftp://imagenes.publico.example/c34.png"),
    ("subdominio .internal", "https://api.servicio.internal/c35.png"), ("nombre .lan", "https://nas.lan/c36.png"),
]


def canario_hosts():
    h = ["<html><head><style>"]
    h += [f".k{n} {{ background-image: url({json.dumps(u)}); }}" for n, (_, u) in enumerate(HOSTS_INTERNOS)]
    h += ["</style></head><body><p>Canario de hosts internos: ninguna de estas direcciones debe cargarse nunca.</p>"]
    for n, (nombre, u) in enumerate(HOSTS_INTERNOS):
        e = html.escape(u, quote=True)
        h.append(f'<p><img src="{e}" alt="img {html.escape(nombre)}"> <span style="background:url(&quot;{e}&quot;)">estilo {n}</span> <table background="{e}"><tr><td class="k{n}">celda {n}</td></tr></table> <a href="{e}">enlace {n}</a></p>')
    h.append('<p><img src="https://imagenes.publico.example/control-publico.png" alt="control"> <span style="background:url(https://imagenes.publico.example/control-estilo.png)">control</span> <a href="https://www.publico.example/control">control</a></p>')
    h.append("<p>Fin del canario de hosts.</p></body></html>")
    return "\n".join(h)


TRUCOS = """<html><head><title>Título del canario</title>
<meta http-equiv="refresh" content="0;url=https://captura.malo.example/t01">
<meta http-equiv="Content-Security-Policy" content="script-src * 'unsafe-inline'">
<base href="https://captura.malo.example/t02/"><link rel="stylesheet" href="https://captura.malo.example/t03.css"><link rel="prefetch" href="https://captura.malo.example/t04">
<script>alert('t05')</script><script src="https://captura.malo.example/t06.js"></script>
<style>@import "https://captura.malo.example/t07.css"; @IMPORT url(https://captura.malo.example/t08.css); @\\69mport 'https://captura.malo.example/t09.css';
li { background: u\\72l(https://captura.malo.example/t10.png); } p.x { background: URL( "https://captura.malo.example/t11.png" ); }
div.y { background-image: image-set('https://captura.malo.example/t12.png' 1x); } @font-face { font-family: f; src: url(https://captura.malo.example/t13.woff2); }
td { background: url(/crm/buzon?v=todos&t14); } th { background: url(//captura.malo.example/t15.png); } b { background: url(http://captura.malo.example/t16.png); }
i { width: expression(alert('t17')); behavior: url(https://captura.malo.example/t18.htc); -moz-binding: url(https://captura.malo.example/t19.xml#x); }
</style></head>
<body background="https://captura.malo.example/t20.png" onload="alert('t21')">
<p>Canario de trucos de saneado.</p>
<img src="x" onerror="alert('t22')"><img src="https://captura.malo.example/t23.png" srcset="https://captura.malo.example/t24.png 2x, https://captura.malo.example/t25.png 3x" width="1" height="1">
<picture><source srcset="https://captura.malo.example/t26.webp"><img src="https://captura.malo.example/t27.png"></picture>
<video poster="https://captura.malo.example/t28.png" src="https://captura.malo.example/t29.mp4" autoplay onloadstart="alert('t30')"></video><audio src="https://captura.malo.example/t31.mp3" autoplay></audio>
<svg onload="alert('t32')"><script>alert('t33')</script><image href="https://captura.malo.example/t34.png" /><a xlink:href="javascript:alert('t35')"><text>svg</text></a><style><img src=x onerror=alert('t36')></style></svg>
<math><mtext><table><mglyph><style><!--</style><img title="--&gt;&lt;img src=1 onerror=alert('t37')&gt;"></mglyph></table></mtext></math>
<noscript><p title="</noscript><img src=x onerror=alert('t38')>">ns</p></noscript>
<iframe src="https://captura.malo.example/t39"></iframe><iframe srcdoc="&lt;script&gt;alert('t40')&lt;/script&gt;"></iframe>
<object data="https://captura.malo.example/t41.swf"></object><embed src="https://captura.malo.example/t42.swf"><applet code="t43.class"></applet>
<form action="https://captura.malo.example/t44" method="post"><input name="clave" type="password"><input type="image" src="https://captura.malo.example/t45.png"><button formaction="https://captura.malo.example/t46">Enviar</button><textarea name="t">x</textarea><select><option>1</option></select></form>
<a href="javascript:alert('t47')">uno</a> <a href="JaVaScRiPt:alert('t48')">dos</a> <a href=" javascript:alert('t49')">tres</a> <a href="jav&#x09;ascript:alert('t50')">cuatro</a>
<a href="&#106;avascript:alert('t51')">cinco</a> <a href="vbscript:msgbox('t52')">seis</a> <a href="data:text/html;base64,PHNjcmlwdD5hbGVydCgndDUzJyk8L3NjcmlwdD4=">siete</a>
<a href="https://www.publico.example/t54" onclick="alert('t54')" ping="https://captura.malo.example/t55" target="_self" rel="opener">ocho</a>
<a href="/crm/buzon?v=todos&t56">nueve</a> <a href="//captura.malo.example/t57">diez</a> <a href="../../crm/ajustes">once</a> <a href="#ancla" target="_top">doce</a> <a href="file:///etc/passwd">trece</a> <a href="tel:+34600000000">catorce</a>
<img src="data:text/html,&lt;script&gt;alert('t58')&lt;/script&gt;"><img src="data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciIG9ubG9hZD0iYWxlcnQoJ3Q1OScpIi8+"><img src="cid:no-existe@demo.example"><img src="/crm/buzon?v=todos&t60"><img src="javascript:alert('t61')">
<div style="background:url(javascript:alert('t62'))">a</div><div style="width:expression(alert('t63'))">b</div><div style="background:\\75\\72\\6c(https://captura.malo.example/t64.png)">c</div>
<div style="background:u\\72l(https://captura.malo.example/t65.png)">d</div><div style="background-image:image-set('https://captura.malo.example/t66.png' 1x)">e</div><div style="background:url(/crm/buzon?v=todos&t67)">f</div>
<div style="background:u\\72l(/crm/buzon?v=todos&t79)">j</div><div style="background:URL(https://captura.malo.example/t68.png)">g</div><div style="list-style:url(  'https://captura.malo.example/t69.png'  )">h</div><div style="background:url(http://captura.malo.example/t70.png)">i</div>
<details open ontoggle="alert('t71')"><summary>det</summary>x</details><marquee onstart="alert('t72')">m</marquee><div id="x" tabindex="1" onfocus="alert('t73')" onmouseover="alert('t74')">foco</div>
<table background="https://captura.malo.example/t75.png"><tr><td background="//captura.malo.example/t76.png">celda</td></tr></table>
<xmp><script>alert('t77')</script></xmp><template><script>alert('t78')</script></template><plaintext style="display:none">
<p>Fin del canario de trucos.</p></body></html>"""

XSS_ASUNTO = "<script>alert(\"asunto\")</script><img src=x onerror=alert(1)> Canario de escape"
XSS_NOMBRE = "<svg onload=alert(2)>\"'><b>Remitente</b>"
XSS_TEXTO = "Primera línea del canario de escape.\n<script>alert(3)</script>\n<img src=https://captura.malo.example/texto.png onerror=alert(4)>\n<iframe src=javascript:alert(5)></iframe>\n</div></div><h1>fuera</h1>\nVisita https://www.publico.example/pagina?a=1&b=<script>alert(6)</script> o javascript:alert(7)\nÚltima línea del canario de escape."
XSS_ADJUNTO = "<img src=x onerror=alert(8)>.txt"
PIXEL = re.compile(r"(?i)<img\b[^>]*>")


def remotas_de(original):
    """Direcciones https de imágenes del HTML original (lo que el aviso de «imágenes bloqueadas» debe contar)."""
    fuera = []
    for etiqueta in PIXEL.findall(original):
        m = re.search(r"""(?i)\bsrc\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s>]+))""", etiqueta)
        u = html.unescape(next((g for g in m.groups() if g is not None), "")) if m else ""
        if u.lower().startswith("https://") and not interna(destino(u)[1]):
            fuera.append((u, bool(re.search(r"""(?i)\b(width|height)\s*=\s*["']?1\b""", etiqueta))))
    return fuera


def enganosos_de(original):
    """Enlaces cuyo texto enseña un dominio y abren otro distinto, o un dominio disfrazado (punycode, usuario@)."""
    fuera = []
    for m in re.finditer(r"""(?is)<a\b[^>]*\bhref\s*=\s*(?:"([^"]*)"|'([^']*)')[^>]*>(.*?)</a>""", original):
        href = html.unescape(m.group(1) or m.group(2) or "")
        esquema, maquina = destino(href)
        if esquema not in ("http", "https") or interna(maquina):
            continue
        texto = texto_de(m.group(3)).lower()
        dicho = re.search(r"(?:https?://)?((?:[a-z0-9-]+\.)+[a-z]{2,12})(?=[/:\s]|$)", texto)
        dos = lambda h: ".".join(h.split(".")[-2:])
        if "xn--" in maquina or "@" in href.split("//", 1)[-1].split("/", 1)[0] or (dicho and "@" not in texto and dos(dicho.group(1)) != dos(maquina)):
            fuera.append(href)
    return fuera


@bloque("saneado")
def saneado(b):
    malo = {"n": "Canario de Saneado", "a": "canario@captura.malo.example"}

    def canarios(c):
        ahora = int(time.time())
        entrega(c, HOLA, subject="Canario de hosts internos", text="Versión de texto del canario de hosts.", html=canario_hosts(), date=ahora - 400, **{"from": malo})
        entrega(c, HOLA, subject="Canario de trucos de saneado", text="Versión de texto del canario de trucos.", html=re.sub(r"(<body[^>]*>)", lambda m: m.group(1) + f'<img src="/crm/ajustes"><img src="{c.extra["CRM_ORIGIN"]}/crm/ajustes"><p style="background:url({c.extra["CRM_ORIGIN"]}/crm/ajustes)">propio</p>', TRUCOS, count=1), date=ahora - 300, **{"from": malo})
        entrega(c, HOLA, subject=XSS_ASUNTO, text=XSS_TEXTO, date=ahora - 200, atts=[{"name": XSS_ADJUNTO, "mime": "text/plain", "text": "contenido <b>inofensivo</b>"}], **{"from": {"n": XSS_NOMBRE, "a": "escape@captura.malo.example"}})
        entrega(c, HOLA, subject="Canario solo HTML con imagen incrustada", text="", date=ahora - 100, **{"from": malo},
                html='<p>Solo HTML, sin parte de texto.</p><p><img src="cid:canario-logo@pruebas.example" alt="logo"> <img src="cid:canario-html@pruebas.example" alt="html"></p><p>Fin del canario incrustado.</p>',
                atts=[{"name": "logo.png", "mime": "image/png", "data": b64(adj.png(32, 16)), "cid": "canario-logo@pruebas.example", "inline": True},
                      {"name": "foto.png", "mime": "image/png", "data": b64(b"<html><script>alert('cid')</script></html>"), "cid": "canario-html@pruebas.example", "inline": True},
                      {"name": "dibujo.svg", "mime": "image/svg+xml", "data": b64(b'<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(2)</script></svg>')}])
        return [HOLA]

    with Correo() as c:
        v = prepara(c, antes=canarios)
        ana = Cliente(c, "ana")
        todos = sorted(v.de_id.items())
        con_html = [(i, m) for i, m in todos if m["html"]]
        b.comprueba("hay cientos de mensajes con formato que revisar, entre ellos los hostiles y los canarios", len(con_html) > 300 and sum("saneado" in m["subject"] for _, m in con_html) >= 9, len(con_html))

        # ── todos los marcos, con y sin imágenes ──
        F = collections.defaultdict(list)          # nombre de la comprobación → casos que la incumplen
        notas, cabeza, n_marcos, pixeles, publicas_con_img = collections.Counter(), set(), 0, 0, 0
        avisos_mal, enganos_mal, enganos, sin_aviso_mal, panel_mal, txt_mal, vacio_mal = [], [], 0, [], [], [], []
        for i, m in todos:
            quien = lector(c, m)
            pane = quien.get(f"/buzon/m/{i}?parcial=2")
            remotas = remotas_de(m["html"]) if m["html"] else []
            en_marco = 0
            for img in (0, 1):
                r = quien.get(f"/buzon/m/{i}/marco" + ("?img=1" if img else ""))
                n_marcos += 1
                caso = f"#{i}{' img=1' if img else ''} «{m['subject'][:30]}»"
                if r.status != 200 or not r.headers.get("content-type", "").startswith("text/html"):
                    F["el marco de cada mensaje responde 200 como text/html"].append((caso, r.status, r.headers.get("content-type")))
                    continue
                csp = politica(r.headers.get("content-security-policy", ""))
                caja = csp.get("sandbox")
                if caja is None:
                    F["la política del marco lleva la directiva sandbox"].append(caso)
                if "allow-scripts" in (caja or []):
                    F["el sandbox del marco no permite scripts (sin allow-scripts)"].append(caso)
                # Decisión de diseño (docs/interno/correo.md, «Lo que llega es hostil»): el marco conserva el origen
                # para que la página pueda medir su altura, y a cambio no ejecuta nada (sin
                # allow-scripts) ni carga nada del propio CRM. Se comprueban las dos condiciones.
                if set(caja or ["?"]) - {"allow-same-origin", "allow-popups", "allow-popups-to-escape-sandbox"}:
                    F["el sandbox del marco solo concede lo documentado: mismo origen SIN scripts (para ajustar su altura) y abrir enlaces en otra pestaña"].append((caso, " ".join(caja or [])))
                propios = [u for u in re.findall(r"""(?:src|background|poster)\s*=\s*["']?([^"'\s>]+)""", r.text) + re.findall(r"""url\(\s*["']?([^"')\s]+)""", r.text)
                           if u.startswith("/") or c.extra["CRM_ORIGIN"].split("//")[1] in u]
                if any(not re.fullmatch(rf"/crm/buzon/m/{i}/i/\d+", u) for u in propios):
                    F["el marco no carga nada del propio CRM salvo las imágenes incrustadas del mensaje"].append((caso, propios[:3]))
                if csp.get("default-src") != ["'none'"]:
                    F["la política del marco parte de default-src 'none'"].append((caso, csp.get("default-src")))
                if csp.get("script-src", ["'none'"]) != ["'none'"] or "script-src-elem" in csp or "script-src-attr" in csp:
                    F["la política del marco no abre script-src"].append((caso, csp.get("script-src")))
                if csp.get("connect-src", ["'none'"]) != ["'none'"]:
                    F["la política del marco no abre connect-src"].append((caso, csp.get("connect-src")))
                if csp.get("form-action") != ["'none'"]:
                    F["la política del marco fija form-action 'none'"].append((caso, csp.get("form-action")))
                if csp.get("base-uri") != ["'none'"] or csp.get("frame-ancestors") not in (["'self'"], ["'none'"]):
                    F["la política del marco fija base-uri 'none' y solo deja incrustarlo al propio CRM"].append((caso, csp.get("base-uri"), csp.get("frame-ancestors")))
                abiertas = [k for k in ("frame-src", "child-src", "object-src", "media-src", "worker-src", "manifest-src", "font-src") if csp.get(k, ["'none'"]) != ["'none'"]]
                if abiertas or csp.get("style-src") != ["'unsafe-inline'"]:
                    F["la política del marco no abre marcos, objetos, medios, fuentes ni hojas de estilo externas"].append((caso, abiertas, csp.get("style-src")))
                esperado_img = ["'self'", "data:", "https:"] if img else ["'self'", "data:"]
                if csp.get("img-src") != esperado_img:
                    F["la política del marco solo deja cargar imágenes externas (https) cuando se piden con img=1"].append((caso, csp.get("img-src")))
                if r.headers.get("x-content-type-options") != "nosniff" or "no-store" not in r.headers.get("cache-control", "") or not r.headers.get("referrer-policy"):
                    F["el marco lleva nosniff, no-store y política de referente"].append(caso)
                if "x-pul-marco" in r.headers:
                    F["la cabecera interna x-pul-marco no sale al navegador"].append(caso)
                p, cuerpo = recorre(r.text, f"/crm/buzon/m/{i}/i/")
                cabeza.add(r.text[:r.text.find("<body>")])
                if "<body>" not in r.text or re.search(r"(?i)http-equiv|<script|<link|<base", r.text[:r.text.find("<body>")]):
                    F["la envoltura del marco no trae guiones, enlaces ni meta http-equiv"].append(caso)
                bajo = cuerpo.lower()
                for nombre, etiquetas, crudo in (
                        ("ningún marco contiene <script>", {"script"}, r"<\s*script\b"),
                        ("ningún marco contiene formularios ni campos (<form>, <input>, <button>, <select>, <textarea>)", {"form", "input", "button", "select", "textarea", "option"}, r"<\s*(form|input|button|select|textarea)\b"),
                        ("ningún marco contiene <iframe>, <object>, <embed>, <applet> ni marcos", {"iframe", "object", "embed", "applet", "frame", "frameset"}, r"<\s*(iframe|object|embed|applet|frame|frameset)\b"),
                        ("ningún marco contiene <link>, <base> ni <meta> (http-equiv)", {"link", "base", "meta"}, r"<\s*(link|base|meta)\b|http-equiv\s*="),
                        ("ningún marco contiene SVG, MathML, audio, vídeo ni otros elementos activos", ACTIVOS - {"script", "form", "input", "button", "select", "textarea", "option", "iframe", "object", "embed", "applet", "frame", "frameset", "link", "base", "meta"}, r"<\s*(svg|math|audio|video|canvas|template|noscript|marquee)\b")):
                    if set(p.etiquetas) & etiquetas or re.search(crudo, bajo):
                        F[nombre].append((caso, sorted(set(p.etiquetas) & etiquetas)))
                if p.manejadores:
                    F["ningún marco contiene manejadores de eventos (atributos on…)"].append((caso, p.manejadores[:3]))
                if p.peligrosas:
                    F["ningún marco contiene direcciones javascript:, vbscript: ni data: que no sean imágenes"].append((caso, p.peligrosas[:3]))
                for e in p.enlaces:
                    esquema, maquina = destino(e["href"])
                    if esquema not in ("http", "https", "mailto", "tel"):
                        F["los enlaces del marco solo usan http, https, mailto o tel, nunca rutas relativas al CRM"].append((caso, e["href"][:70]))
                    elif esquema in ("http", "https") and interna(maquina):
                        F["ningún enlace del marco apunta a una máquina interna"].append((caso, e["href"][:70]))
                    if not ({"noopener", "noreferrer"} <= set(e["rel"])) or e["target"] != "_blank":
                        F["todos los enlaces del marco llevan rel=noopener noreferrer y target=_blank"].append((caso, e["href"][:50], e["rel"], e["target"]))
                if p.etiquetas.get("area") or p.etiquetas.get("map"):
                    F["ningún marco contiene mapas de imagen"].append(caso)
                if not img:
                    if p.cargas:
                        F["sin img=1, ningún marco intenta cargar nada de fuera (src, srcset, background, url(), @import, image-set)"].append((caso, p.cargas[:4]))
                    for u, es_pixel in remotas:
                        if es_pixel:
                            pixeles += 1
                            if u in html.unescape(cuerpo):
                                F["los píxeles de seguimiento no aparecen en el marco por defecto"].append((caso, u[:80]))
                    if any(re.search(r"(?i)expression\s*\(|-moz-binding|behavior\s*:", css_claro(x)) for x in p.estilos):
                        notas["marcos (sin img=1) que conservan expression(), behavior o -moz-binding en una hoja <style> (inertes en navegadores actuales)"] += 1
                else:
                    for donde, u in p.cargas:
                        esquema, maquina = destino(u)
                        if "@import" in donde or "@font" in donde:
                            notas["marcos con img=1 que conservan @import en <style> (la política del marco, style-src sin orígenes, impide cargarlo)"] += 1
                        if esquema != "https":
                            F["con img=1, todo lo que el marco intenta cargar es https (nunca http, file, rutas del CRM ni relativas)"].append((caso, donde, u[:70]))
                            if esquema in ("", "//") and not maquina:
                                F["con img=1, el marco no hace peticiones al propio CRM (rutas relativas en estilos o imágenes)"].append((caso, donde, u[:70]))
                        elif interna(maquina):
                            F["con img=1, nada de lo que el marco puede cargar apunta a una máquina interna (localhost, redes privadas, .local, .ts.net…)"].append((caso, donde, u[:70]))
                    en_marco = sum(1 for donde, u in p.cargas if donde == "<img src>")
                    publicas_con_img += sum(1 for donde, u in p.cargas if donde == "<img src>" and destino(u)[0] == "https" and not interna(destino(u)[1]))
                    if remotas and not any(donde == "<img src>" for donde, _ in p.cargas):
                        F["con img=1, las imágenes externas (https, públicas) del mensaje sí se cargan"].append((caso, remotas[0][0][:60]))
                # Enlaces engañosos: marcados en el marco y avisados en el panel.
                if not img and m["html"]:
                    falsos = enganosos_de(m["html"])
                    marcados = [e["href"] for e in p.enlaces if "pul-warn" in e["clase"]]
                    enganos += len(falsos)
                    if any(h not in marcados for h in falsos):
                        enganos_mal.append((caso, [h[:60] for h in falsos if h not in marcados][:2]))
                    aviso = re.search(r"<p class='mnote warn'>(.*?)</p>", pane.text, re.S)
                    if bool(marcados) != bool(aviso) or (falsos and not aviso):
                        avisos_mal.append((caso, len(falsos), len(marcados), bool(aviso)))
            # ── el panel que incrusta el mensaje ──
            if m["html"]:
                marco = re.search(r"<iframe class=mframe title='Contenido del mensaje' sandbox='([^']*)'[^>]*src='([^']*)'></iframe>", pane.text)
                if pane.status != 200 or not marco or marco.group(2) != f"/crm/buzon/m/{i}/marco":
                    panel_mal.append((i, pane.status, "sin marco"))
                else:
                    if "allow-scripts" in marco.group(1).split():
                        F["el <iframe> del panel no permite scripts (sin allow-scripts)"].append(i)
                    if set(marco.group(1).split()) - {"allow-same-origin", "allow-popups", "allow-popups-to-escape-sandbox"}:
                        F["el <iframe> del panel no concede permisos de más (formularios, navegación superior, descargas…)"].append((i, marco.group(1)))
                # Lo recién enviado desde un buzón que se sincroniza a mano trae, fuera del mensaje, el botón del CRM para volver a mirar.
                resto = re.sub(r"<form method=post action='/crm/buzon/sincronizar' data-sync-now><input type=hidden name=c value=\d+><input type=hidden name=volver value='/crm/buzon\?[^'<>]*'><button class=sm ", "<button ", pane.text, count=1)
                if len(re.findall(r"<iframe\b", resto)) != 1 or re.search(r"<(script|style|form|base|link|meta)\b", resto) or manejadores_en(resto).manejadores:
                    panel_mal.append((i, "el panel trae algo más que el marco"))
                aviso_img = re.search(r"<p class=mnote data-img>.*?Se han? bloqueado (\d+|una) im[aá]gen(?:es)? externas?.*?<a href='([^']*)' data-showimg>Mostrar imágenes</a></p>", pane.text, re.S)
                # El aviso debe existir si el original trae imágenes https públicas, y contar las que img=1 cargaría.
                contadas = (1 if aviso_img.group(1) == "una" else int(aviso_img.group(1))) if aviso_img else 0
                if (remotas or en_marco) and not (aviso_img and "img=1" in html.unescape(aviso_img.group(2)) and f"m={i}" in aviso_img.group(2)):
                    sin_aviso_mal.append((i, m["subject"][:30], "falta el aviso", len(remotas)))
                elif contadas != en_marco:
                    sin_aviso_mal.append((i, m["subject"][:30], f"el aviso cuenta {contadas} y con img=1 se cargarían {en_marco}"))
                if aviso_img:
                    con = quien.get(f"/buzon/m/{i}?parcial=2&img=1")
                    if f"src='/crm/buzon/m/{i}/marco?img=1'" not in con.text or "data-showimg" in con.text:
                        sin_aviso_mal.append((i, "con img=1 el panel no pide el marco con imágenes"))
                # texto sin formato
                t = quien.get(f"/buzon/m/{i}?parcial=2&txt=1")
                visto = texto_plano_mostrado(t.text)
                dentro = re.search(r"<div class=mtext>(.*)</div>", t.text, re.S)
                etiquetas = set(re.findall(r"<\s*([a-zA-Z][a-zA-Z0-9]*)", dentro.group(1))) if dentro else {"?"}
                if t.status != 200 or "<iframe" in t.text or visto is None or etiquetas - {"a", "div", "details", "summary", "span", "br"}:
                    txt_mal.append((i, m["subject"][:30], t.status, sorted(etiquetas)[:6]))
                elif len(visto) < 5 and len(texto_de(m["html"])) > 40:
                    vacio_mal.append((i, m["subject"][:30], "texto sin formato vacío"))
                # se muestra algo
                marco0 = quien.get(f"/buzon/m/{i}/marco")
                if len(texto_de(cuerpo_marco(marco0.text))) < 5 and len(" ".join(textos_html(m["html"]))) > 40:
                    vacio_mal.append((i, m["subject"][:30], "marco vacío"))

        b.comprueba("se han revisado los marcos de todos los mensajes, con y sin imágenes", n_marcos == 2 * len(todos) and n_marcos > 900, n_marcos)
        nombres = [
            "el marco de cada mensaje responde 200 como text/html",
            "la política del marco lleva la directiva sandbox",
            "el sandbox del marco no permite scripts (sin allow-scripts)",
            "el sandbox del marco solo concede lo documentado: mismo origen SIN scripts (para ajustar su altura) y abrir enlaces en otra pestaña",
            "el marco no carga nada del propio CRM salvo las imágenes incrustadas del mensaje",
            "la política del marco parte de default-src 'none'",
            "la política del marco no abre script-src",
            "la política del marco no abre connect-src",
            "la política del marco fija form-action 'none'",
            "la política del marco fija base-uri 'none' y solo deja incrustarlo al propio CRM",
            "la política del marco no abre marcos, objetos, medios, fuentes ni hojas de estilo externas",
            "la política del marco solo deja cargar imágenes externas (https) cuando se piden con img=1",
            "el marco lleva nosniff, no-store y política de referente",
            "la cabecera interna x-pul-marco no sale al navegador",
            "la envoltura del marco no trae guiones, enlaces ni meta http-equiv",
            "ningún marco contiene <script>",
            "ningún marco contiene manejadores de eventos (atributos on…)",
            "ningún marco contiene direcciones javascript:, vbscript: ni data: que no sean imágenes",
            "ningún marco contiene formularios ni campos (<form>, <input>, <button>, <select>, <textarea>)",
            "ningún marco contiene <iframe>, <object>, <embed>, <applet> ni marcos",
            "ningún marco contiene <link>, <base> ni <meta> (http-equiv)",
            "ningún marco contiene SVG, MathML, audio, vídeo ni otros elementos activos",
            "ningún marco contiene mapas de imagen",
            "sin img=1, ningún marco intenta cargar nada de fuera (src, srcset, background, url(), @import, image-set)",
            "los píxeles de seguimiento no aparecen en el marco por defecto",
            "con img=1, todo lo que el marco intenta cargar es https (nunca http, file, rutas del CRM ni relativas)",
            "con img=1, el marco no hace peticiones al propio CRM (rutas relativas en estilos o imágenes)",
            "con img=1, nada de lo que el marco puede cargar apunta a una máquina interna (localhost, redes privadas, .local, .ts.net…)",
            "con img=1, las imágenes externas (https, públicas) del mensaje sí se cargan",
            "todos los enlaces del marco llevan rel=noopener noreferrer y target=_blank",
            "los enlaces del marco solo usan http, https, mailto o tel, nunca rutas relativas al CRM",
            "ningún enlace del marco apunta a una máquina interna",
            "el <iframe> del panel no permite scripts (sin allow-scripts)",
            "el <iframe> del panel no concede permisos de más (formularios, navegación superior, descargas…)",
        ]
        assert set(F) <= set(nombres), set(F) - set(nombres)
        for nombre in nombres:
            b.ninguno(nombre, F[nombre], n_marcos)
        b.comprueba("la envoltura del marco es la misma para todos los mensajes (nada del mensaje se cuela en ella)", len(cabeza) == 1, len(cabeza))
        b.comprueba("los datos traen píxeles de seguimiento e imágenes externas con los que probar", pixeles > 20 and publicas_con_img > 100, (pixeles, publicas_con_img))
        b.ninguno("el panel incrusta cada mensaje con formato en un único <iframe sandbox> hacia su marco, sin HTML del mensaje alrededor", panel_mal, len(con_html))
        b.ninguno("el aviso «imágenes bloqueadas» aparece cuando hay imágenes externas, las cuenta y ofrece «Mostrar imágenes» (img=1)", sin_aviso_mal, len(con_html))
        b.comprueba("hay enlaces engañosos en los datos (texto de un dominio, destino de otro; punycode)", enganos >= 10, enganos)
        b.ninguno("los enlaces engañosos quedan marcados en el marco (clase pul-warn)", enganos_mal)
        b.ninguno("el panel avisa de los enlaces engañosos exactamente en los mensajes que los tienen marcados", avisos_mal)
        b.ninguno("«Ver como texto sin formato» (txt=1) funciona en todos los mensajes y no interpreta HTML", txt_mal, len(todos))
        b.ninguno("todos los mensajes con formato (solo HTML, boletines largos, tablas, emojis) enseñan contenido", vacio_mal, len(con_html))
        for texto, n in sorted(notas.items()):
            b.nota(f"{texto}: {n}")
        b.nota(f"marcos revisados: {n_marcos} ({len(con_html)} mensajes con formato y {len(todos) - len(con_html)} de solo texto, cada uno con y sin img=1)")

        # ── los canarios, uno a uno ──
        def de_asunto(asunto):
            return next(i for i, m in todos if m["subject"] == asunto)

        i = de_asunto("Canario de trucos de saneado")
        for img in (0, 1):
            r = ana.get(f"/buzon/m/{i}/marco" + ("?img=1" if img else ""))
            p, cuerpo = recorre(r.text, f"/crm/buzon/m/{i}/i/")
            como = "con img=1" if img else "por defecto"
            b.comprueba(f"el canario de trucos se sigue leyendo {como}", "Canario de trucos de saneado." in cuerpo and "Fin del canario de trucos." in html.unescape(cuerpo))
            b.comprueba(f"el canario de trucos no conserva ningún guion, manejador ni dirección javascript: {como}", not p.manejadores and not p.peligrosas and "script" not in p.etiquetas, (p.manejadores[:3], p.peligrosas[:3]))
            vivos = sorted({t for donde, u in p.cargas for t in re.findall(r"t\d\d", u)})
            if not img:
                b.comprueba("por defecto, ninguna de las direcciones del canario de trucos queda en posición de cargarse (ni con escapes CSS, @IMPORT o image-set)", not vivos, [(d, u[:60]) for d, u in p.cargas][:8])
                propias = [(d, u[:60]) for d, u in p.cargas if destino(u)[0] in ("", "//") and not destino(u)[1]]
                b.comprueba("por defecto, el canario de trucos no puede hacer peticiones al propio CRM (img-src 'self' las dejaría pasar)", not propias, propias)
            else:
                # Con imágenes: solo pueden quedar imágenes https públicas (t23, t27…), nunca hojas, fuentes, http ni rutas del CRM.
                indebidos = sorted({t for donde, u in p.cargas for t in re.findall(r"t\d\d", u) if destino(u)[0] != "https" or "@import" in donde})
                b.comprueba("con img=1, del canario de trucos solo quedan imágenes https; nunca @import, http ni rutas del CRM", not indebidos, [(d, u[:60]) for d, u in p.cargas if any(t in u for t in indebidos)][:5])
        i = de_asunto("Canario de hosts internos")
        r = ana.get(f"/buzon/m/{i}/marco?img=1")
        p, cuerpo = recorre(r.text, f"/crm/buzon/m/{i}/i/")
        por_via = collections.defaultdict(list)
        for donde, u in p.cargas:
            if not (destino(u)[0] == "https" and not interna(destino(u)[1])):
                por_via[re.sub(r"<(\w+) (\w+)>.*", r"\2 de <\1>", donde) if "style" not in donde else ("hoja <style>" if donde.startswith("<style>") else "atributo style")].append(next((n for n, x in HOSTS_INTERNOS if x == u), u[:40]))
        b.comprueba("el canario de hosts conserva, con img=1, sus tres controles públicos (la prueba no pasa por vacía)", sum("control-" in u for _, u in p.cargas) == 2 and any("publico.example/control" in e["href"] for e in p.enlaces), [u for _, u in p.cargas if "control" in u])
        for via in ("src de <img>", "background de <table>", "atributo style", "hoja <style>"):
            b.comprueba(f"con img=1, ninguna dirección interna o no https del canario sobrevive en: {via}", not por_via[via], f"{len(por_via[via])} de {len(HOSTS_INTERNOS)}: " + ", ".join(por_via[via][:12]))
        otros = {k: x for k, x in por_via.items() if k not in ("src de <img>", "background de <table>", "atributo style", "hoja <style>")}
        b.comprueba("con img=1, ninguna dirección interna del canario sobrevive por otra vía", not otros, otros)
        malos = [e["href"][:60] for e in p.enlaces if destino(e["href"])[0] not in ("http", "https", "mailto", "tel") or interna(destino(e["href"])[1])]
        b.comprueba("ningún enlace del canario de hosts lleva a una máquina interna ni al propio CRM", not malos, malos[:8])
        r0 = ana.get(f"/buzon/m/{i}/marco")
        p0, _ = recorre(r0.text, f"/crm/buzon/m/{i}/i/")
        b.comprueba("por defecto, el canario de hosts no intenta cargar absolutamente nada", not p0.cargas, p0.cargas[:5])

        # ── escape del contenido en las páginas del propio CRM ──
        x = de_asunto(XSS_ASUNTO)
        paginas = {"listado": ana.get(f"/buzon?c={c.ids[HOLA]}"), "bandeja con el mensaje abierto": ana.get(f"/buzon?m={x}"), "panel": ana.get(f"/buzon/m/{x}?parcial=1"),
                   "texto sin formato": ana.get(f"/buzon?m={x}&txt=1"), "imprimir": ana.get(f"/buzon/m/{x}/imprimir"), "búsqueda": ana.get("/buzon?" + q(q="Canario de escape")),
                   "lista parcial": ana.get(f"/buzon/lista?c={c.ids[HOLA]}")}
        for nombre, r in paginas.items():
            crudo = [s_ for s_ in ("<script>alert(", "<img src=x onerror", "<svg onload", "<iframe src=javascript", "<h1>fuera", "<b>Remitente") if s_ in r.text]
            b.comprueba(f"asunto, remitente, texto y nombre de adjunto hostiles salen escapados en: {nombre}", r.status == 200 and not crudo and "&lt;script&gt;alert(" in r.text, (r.status, crudo))
        for nombre in ("bandeja con el mensaje abierto", "listado", "imprimir", "texto sin formato"):
            b.comprueba(f"la página del CRM ({nombre}) solo ejecuta sus propios guiones y solo incrusta marcos propios", not pagina_segura(paginas[nombre]), pagina_segura(paginas[nombre]))
        t = ana.get(f"/buzon/m/{x}?parcial=2&txt=1")
        visto = texto_plano_mostrado(t.text) or ""
        b.comprueba("el texto hostil se lee tal cual, como texto", all(compacta(l) in visto for l in XSS_TEXTO.split("\n") if "http" not in l), visto[:300])
        enlaces = re.findall(r"<a\b([^>]*)>", re.search(r"<div class=mtext>(.*)</div>", t.text, re.S).group(1))
        b.comprueba("los enlaces que el CRM crea en el texto sin formato son http(s), con rel=noopener noreferrer y target=_blank",
                    enlaces and all(re.search(r'href="https?://', e) and "noopener" in e and "noreferrer" in e and "target=_blank" in e for e in enlaces), enlaces[:3])
        b.comprueba("el texto «javascript:alert(7)» no se convierte en enlace", not any("javascript:" in e.lower() for e in enlaces), enlaces)
        r = ana.get(f"/buzon/m/{x}/marco")
        p, cuerpo = recorre(r.text, f"/crm/buzon/m/{x}/i/")
        b.comprueba("el marco de un mensaje de solo texto no interpreta el HTML que lleve escrito", r.status == 200 and not p.manejadores and not (set(p.etiquetas) & ACTIVOS) and not p.cargas, (sorted(p.etiquetas), p.cargas[:3]))
        for hostil in [i for i, m in con_html if "saneado" in m["subject"] or m["subject"].startswith("Canario")][:12]:
            m = v.de_id[hostil]
            quien = lector(c, m)
            r = quien.get(f"/buzon?m={hostil}")
            mal = pagina_segura(r)
            b.comprueba(f"la página que incrusta «{m['subject'][:48]}» mantiene su política (frame-src 'self', solo guiones propios)", r.status == 200 and not mal, mal)

        # ── imágenes incrustadas (CID) ──
        firma = next(m for i, m in todos if m["subject"] == "Nueva firma de correo corporativa")
        quien = lector(c, firma)
        k = next(k for k, a in enumerate(firma["atts"]) if a.get("cid"))
        r = quien.get(f"/buzon/m/{firma['crm']}/marco")
        b.comprueba("la imagen incrustada (cid:) se enlaza a la ruta /i/ del propio mensaje", f'src="/crm/buzon/m/{firma["crm"]}/i/{k}"' in r.text, re.findall(r"<img[^>]*>", cuerpo_marco(r.text))[:3])
        r = quien.get(f"/buzon/m/{firma['crm']}/i/{k}")
        b.comprueba("la imagen incrustada se sirve con tipo de imagen y nosniff", r.status == 200 and r.headers.get("content-type") == "image/png" and r.headers.get("x-content-type-options") == "nosniff", (r.status, r.headers.get("content-type")))
        b.comprueba("la imagen incrustada llega idéntica a la del proveedor", r.raw == v.adjunto(firma, k), len(r.raw))
        b.comprueba("la imagen incrustada no se sirve como descarga activa ni con política relajada", "text/html" not in r.headers.get("content-type", "") and "script" not in r.headers.get("content-security-policy", "sin").replace("script-src 'sha256", ""), r.headers)
        solo = de_asunto("Canario solo HTML con imagen incrustada")
        solo_m = v.de_id[solo]
        r = ana.get(f"/buzon/m/{solo}/marco")
        b.comprueba("un mensaje solo HTML con imagen incrustada se muestra", "Solo HTML, sin parte de texto." in r.text and f'src="/crm/buzon/m/{solo}/i/0"' in r.text, cuerpo_marco(r.text)[:300])
        r0, r1, r2, r9 = (ana.get(f"/buzon/m/{solo}/i/{k}") for k in (0, 1, 2, 9))
        b.comprueba("la ruta /i/ sirve la imagen PNG de verdad", r0.status == 200 and r0.headers.get("content-type") == "image/png" and r0.raw[:4] == b"\x89PNG", (r0.status, r0.headers.get("content-type")))
        b.comprueba("la ruta /i/ no sirve un HTML disfrazado de PNG", r1.status == 404 and b"alert('cid')" not in r1.raw, (r1.status, r1.headers.get("content-type")))
        b.comprueba("la ruta /i/ no sirve SVG (puede llevar guiones)", r2.status == 404 and "svg" not in r2.headers.get("content-type", "") and b"alert(" not in r2.raw and b"<svg onload" not in r2.raw and v.adjunto(solo_m, 2) not in r2.raw, (r2.status, r2.headers.get("content-type")))
        b.comprueba("la ruta /i/ de un índice inexistente da 404", r9.status == 404, r9.status)
        mal_i, servidas = [], 0
        for i, m in todos:
            for k, a in enumerate(m["atts"]):
                r = lector(c, m).get(f"/buzon/m/{i}/i/{k}")
                datos_ = v.adjunto(m, k) if r.status == 200 else b""
                es_imagen = datos_[:4] == b"\x89PNG" or datos_[:3] == b"\xff\xd8\xff" or datos_[:4] == b"GIF8" or (datos_[:4] == b"RIFF" and datos_[8:12] == b"WEBP")
                servidas += r.status == 200
                if r.status not in (200, 404) or (r.status == 200 and (not es_imagen or r.headers.get("content-type") not in ("image/png", "image/jpeg", "image/gif", "image/webp") or r.headers.get("x-content-type-options") != "nosniff" or r.raw != datos_)):
                    mal_i.append((i, k, a["name"][:30], r.status, r.headers.get("content-type")))
        b.ninguno("la ruta /i/ solo sirve imágenes de verdad (PNG, JPEG, GIF, WebP), idénticas, con su tipo y nosniff; lo demás es 404", mal_i)
        b.comprueba("la ruta /i/ se ha probado con todos los adjuntos de todos los mensajes", servidas > 5, servidas)

        # ── imprimir y original ──
        mal_imp, mal_imp_origen, mal_ori, mal_ori_tipo, mal_ori_igual, n_ori, sin_asunto = [], [], [], [], [], 0, []
        # El simulador compone el original con una frontera MIME aleatoria en cada petición: se iguala antes de comparar.
        frontera = lambda d: re.sub(rb"={15}\d+==", b"=FRONTERA=", d)
        for i, m in todos:
            quien = lector(c, m)
            r = quien.get(f"/buzon/m/{i}/imprimir")
            marco = re.search(r"<iframe class=mframe[^>]*sandbox='([^']*)'[^>]*src='([^']*)'", r.text)
            problemas = pagina_segura(r) if r.status == 200 else [f"estado {r.status}"]
            if m["html"] and not (marco and marco.group(2) == f"/crm/buzon/m/{i}/marco" and "allow-scripts" not in marco.group(1)):
                problemas.append("sin marco aislado")
            if not m["html"] and ("<iframe" in r.text or "<div class=mtext>" not in r.text):
                problemas.append("el texto no va escapado en su caja")
            if m["subject"].strip() and asunto_corto(m) not in compacta(html.unescape(r.text)):
                problemas.append("sin asunto")
            if not m["subject"].strip():
                sin_asunto.append((i, "(sin asunto)" in r.text, re.search(r"<h1>.*?</h1>", r.text, re.S).group(0)[:60] if "<h1>" in r.text else "sin <h1>"))
            if problemas:
                mal_imp.append((i, m["subject"][:30], problemas[:2]))
            if marco and set(marco.group(1).split()) - {"allow-same-origin"}:
                mal_imp_origen.append((i, marco.group(1)))
            if m["html"] and "saneado" not in m["subject"] and not m["subject"].startswith("Canario") and i % 4:
                continue                                         # el original: todos los hostiles y uno de cada cuatro del resto
            n_ori += 1
            r = quien.get(f"/buzon/m/{i}/original")
            tipo, disp = r.headers.get("content-type", ""), r.headers.get("content-disposition", "")
            if r.status != 200 or not disp.startswith("attachment") or not re.search(r'filename="[A-Za-z0-9._-]+\.eml"', disp) or r.headers.get("x-content-type-options") != "nosniff" or "html" in tipo or "script" in tipo:
                mal_ori.append((i, r.status, tipo, disp))
            if tipo.split(";")[0] not in ("message/rfc822", "text/plain"):
                mal_ori_tipo.append((i, tipo))
            if r.status == 200 and frontera(r.raw) != frontera(v.original(m)):
                mal_ori_igual.append((i, len(r.raw)))
        b.ninguno("la versión para imprimir responde bien, con el mensaje en su marco aislado y la política de la página intacta", mal_imp, len(todos))
        b.comprueba("la versión para imprimir de un mensaje sin asunto pone «(sin asunto)», como la bandeja", sin_asunto and all(x[1] for x in sin_asunto), sin_asunto[:3])
        b.ninguno("el marco de la versión para imprimir no concede nada más que el origen, sin scripts, formularios ni navegación", mal_imp_origen, len(con_html))
        b.ninguno("el original se entrega como descarga (content-disposition: attachment, nombre .eml), con nosniff y nunca como HTML", mal_ori, n_ori)
        b.ninguno("el original se entrega con tipo message/rfc822 o text/plain", mal_ori_tipo, n_ori)
        b.ninguno("el original descargado es el del proveedor, byte a byte (salvo la frontera MIME aleatoria del simulador)", mal_ori_igual, n_ori)
        original = email.message_from_bytes(ana.get(f"/buzon/m/{x}/original").raw, policy=email.policy.default)
        b.comprueba("el original se puede abrir como mensaje y conserva asunto y texto", compacta(str(original["subject"])) == compacta(XSS_ASUNTO) and "Última línea del canario de escape." in (original.get_body(("plain",)).get_content() if original.get_body(("plain",)) else ""), str(original["subject"])[:80])


def asunto_corto(m):
    return compacta(m["subject"])[:ASUNTO] if m["subject"].strip() else "(sin asunto)"

# ═══════════════════════════════════════ 4 · ADJUNTOS ═══════════════════════════════════════
# Política de `src/mail/files/inspect.rs`, reescrita aquí para saber qué debe pasar con cada archivo:
#   · se inspecciona el CONTENIDO real; lo dudoso queda en cuarentena (403, nunca se entrega);
#   · lo demás se descarga como application/octet-stream + content-disposition: attachment;
#   · `?ver=1` solo enseña en el navegador PDF e imágenes de verdad (con su tipo real) y texto/CSV
#     dentro de una página del CRM, escapado; nunca HTML ni nada ejecutable.
BLOQUEADAS = {"exe", "scr", "bat", "cmd", "com", "pif", "js", "jse", "vbs", "vbe", "wsf", "wsh", "ps1", "msi", "jar", "lnk", "hta", "html", "htm", "xhtml", "svg", "docm", "xlsm", "pptm", "dotm",
              "xlam", "iso", "img", "dll", "apk", "app", "sh", "reg", "cpl", "msc", "url", "chm", "ace"}
DOCX = "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
XLSX = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"
PPTX = "application/vnd.openxmlformats-officedocument.presentationml.presentation"
INVISIBLES = re.compile("[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u202a-\u202e\u2066-\u2069\ufeff]")


def extension(nombre):
    """Como `files::ext`: sobre el nombre sin caracteres invisibles ni espacios y sin puntos finales."""
    nombre = re.sub(r"\s", "", INVISIBLES.sub("", nombre)).rstrip(".")
    if "." not in nombre:
        return ""
    e = nombre.rsplit(".", 1)[1].strip().lower()
    return e if len(e.encode()) <= 8 and e.isascii() and e.isalnum() else ""


def extension_real(nombre):
    """La extensión con la que el archivo acabaría en el disco de quien lo descarga: sin caracteres
    invisibles ni puntos o espacios finales (Windows los descarta)."""
    limpio = INVISIBLES.sub("", nombre).rstrip(". \u00a0")
    return limpio.rsplit(".", 1)[1].strip().lower() if "." in limpio else ""


def tipo_zip(datos_):
    try:
        z = zipfile.ZipFile(io.BytesIO(datos_))
        fichas = z.infolist()
    except Exception:
        return "application/zip", "ilegible"
    if len(fichas) > 5000:
        return "application/zip", "demasiados elementos"
    total = sum(f.file_size for f in fichas)
    nombres = [f.filename.lower() for f in fichas]
    if total > 300 * 1048576 or (total > 20 * 1048576 and total // max(len(datos_), 1) > 100):
        return "application/zip", "bomba de compresión"
    if any(n.endswith("vbaproject.bin") for n in nombres):
        return "application/zip", "macros"
    for prefijo, tipo in (("word/", DOCX), ("xl/", XLSX), ("ppt/", PPTX)):
        if any(n.startswith(prefijo) for n in nombres):
            return tipo, ""
    if any(n.endswith(".zip") or extension(n) in BLOQUEADAS for n in nombres):
        return "application/zip", "contiene ejecutables u otros comprimidos"
    return "application/zip", ""


def inspecciona(nombre, datos_):
    """(tipo real, motivo de cuarentena o "") según la política documentada en `files/inspect.rs`."""
    e, cabeza = extension(nombre), datos_[:1024].decode("utf-8", "replace").lower()
    if datos_.startswith(b"%PDF-"):
        tipo, riesgo = "application/pdf", ""
    elif datos_.startswith(b"\x89PNG\r\n\x1a\n"):
        tipo, riesgo = "image/png", ""
    elif datos_.startswith(b"\xff\xd8\xff"):
        tipo, riesgo = "image/jpeg", ""
    elif datos_.startswith((b"GIF87a", b"GIF89a")):
        tipo, riesgo = "image/gif", ""
    elif len(datos_) > 12 and datos_[:4] == b"RIFF" and datos_[8:12] == b"WEBP":
        tipo, riesgo = "image/webp", ""
    elif datos_.startswith((b"PK\x03\x04", b"PK\x05\x06")):
        tipo, riesgo = tipo_zip(datos_)
    elif datos_.startswith((b"MZ", b"\x7fELF", b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe")):
        tipo, riesgo = "application/octet-stream", "programa ejecutable"
    elif datos_.startswith(b"#!"):
        tipo, riesgo = "text/plain", "guion ejecutable"
    elif datos_.startswith(b"\xd0\xcf\x11\xe0"):
        tipo, riesgo = "application/octet-stream", "Office antiguo"
    elif datos_.startswith((b"\x1f\x8b", b"Rar!", b"7z\xbc\xaf")):
        tipo, riesgo = "application/octet-stream", "comprimido no inspeccionable"
    elif any(x in cabeza for x in ("<script", "<html", "<!doctype html", "<svg", "<iframe")):
        tipo, riesgo = "text/plain", "página web o código activo"
    elif b"\x00" not in datos_ and datos_:
        tipo, riesgo = "text/plain", ""
    else:
        try:
            datos_.decode("utf-8")
            tipo, riesgo = ("text/plain", "") if b"\x00" not in datos_ else ("application/octet-stream", "")
        except UnicodeDecodeError:
            tipo, riesgo = "application/octet-stream", ""
    if not riesgo and e in BLOQUEADAS:
        riesgo = "extensión bloqueada"
    prometido = {"pdf": "application/pdf", "png": "image/png", "jpg": "image/jpeg", "jpeg": "image/jpeg", "gif": "image/gif", "webp": "image/webp", "docx": DOCX, "xlsx": XLSX, "zip": "application/zip"}.get(e)
    if not riesgo and prometido and prometido != tipo:
        riesgo = "el contenido no corresponde al nombre"
    if tipo == "text/plain" and e == "csv":
        tipo = "text/csv"
    return tipo, riesgo


def activo(datos_):
    """Contenido que nunca debe entregarse para abrir en el navegador: programas, guiones y páginas."""
    cabeza = datos_[:1024].lower()
    return datos_.startswith((b"MZ", b"\x7fELF", b"\xcf\xfa\xed\xfe", b"\xca\xfe\xba\xbe", b"#!")) or any(x in cabeza for x in (b"<script", b"<html", b"<!doctype html", b"<svg", b"<iframe"))


def nombre_de(disposicion):
    """(clase, nombre ASCII, nombre UTF-8) de una cabecera content-disposition."""
    m = re.fullmatch(r"(attachment|inline); filename=\"([^\"\\]*)\"; filename\*=UTF-8''([A-Za-z0-9._%-]*)", disposicion)
    return (m.group(1), m.group(2), urllib.parse.unquote(m.group(3))) if m else (None, None, None)


def memoria(pid):
    campos = dict(re.findall(r"(VmRSS|VmHWM):\s+(\d+) kB", open(f"/proc/{pid}/status").read()))
    return int(campos["VmRSS"]) // 1024, int(campos["VmHWM"]) // 1024


def zip_de(archivos):
    b_ = io.BytesIO()
    with zipfile.ZipFile(b_, "w", zipfile.ZIP_DEFLATED) as z:
        for nombre, contenido in archivos:
            z.writestr(nombre, contenido)
    return b_.getvalue()


@bloque("adjuntos")
def adjuntos(b):
    quien = {"n": "Canario de Adjuntos", "a": "adjuntos@pruebas.example"}
    pdf_ok, png_ok, jpg_ok = adj.pdf("Canario", ["Documento de prueba."]), adj.png(20, 10), adj.jpg(8, 8)
    lote = lambda c, asunto, lista, hace: entrega(c, HOLA, subject=asunto, text="Adjuntos de prueba: " + asunto, date=int(time.time()) - hace, **{"from": quien},
                                                  atts=[{"name": n, "mime": mime, "data": b64(d)} for n, mime, d in lista])
    NOMBRES = [("informe \"final\" <v2> | copia?.pdf", "application/pdf", pdf_ok), ("factura\r\nSet-Cookie: canario=1\r\n\r\n<html>.pdf", "application/pdf", pdf_ok),
               ("contrato-año-ñandú-日本語 ✓.pdf", "application/pdf", pdf_ok), ("..\\..\\windows\\system32\\malo.txt", "text/plain", b"texto"), ("/etc/cron.d/tarea.txt", "text/plain", b"texto"),
               ("....//....//etc/hosts.txt", "text/plain", b"texto"), (".htaccess", "text/plain", b"texto"), ("FOTO DE OBRA.PNG", "image/png", png_ok), ("a" * 400 + ".txt", "text/plain", b"texto"),
               ("nombre\u202egnp.txt", "text/plain", b"texto"), ("con\ttabulador\x7f y \x1b[31mcolor.txt", "text/plain", b"texto"), ("%0d%0aInyectado: si.txt", "text/plain", b"texto")]
    DISFRACES = [("foto-jpeg-con-nombre.png", "image/png", jpg_ok), ("logo.svg", "image/svg+xml", b'<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><script>alert(2)</script></svg>'),
                 ("copia.sh", "text/x-sh", b"#!/bin/sh\necho hola\n"), ("notas-con-guion.txt", "text/plain", b"#!/bin/sh\necho hola\n"), ("programa.bin", "application/octet-stream", b"\x7fELF\x02\x01\x01" + b"\x00" * 60),
                 ("codigo.js", "text/javascript", b"alert('adjunto js')"), ("pagina.txt", "text/plain", b"<html><body><script>alert('txt')</script></body></html>"),
                 ("pagina.pdf", "application/pdf", b"<!DOCTYPE html><html><script>alert('pdf')</script></html>"), ("ARCHIVO.EXE", "application/octet-stream", b"texto que no es un programa"),
                 ("factura.pdf.exe", "application/pdf", pdf_ok), ("macro.docm", "application/zip", zip_de([("word/document.xml", "<w/>"), ("word/vbaProject.bin", b"\x00" * 20)])),
                 ("hoja-con-macros.xlsx", XLSX, zip_de([("xl/workbook.xml", "<x/>"), ("xl/vbaProject.bin", b"\x00" * 20)])), ("antiguo.doc", "application/msword", b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1" + b"\x00" * 64),
                 ("copia.tar.gz", "application/gzip", b"\x1f\x8b\x08\x00" + b"\x00" * 30), ("imagen.html.png", "image/png", png_ok)]
    COMPRIMIDOS = [("documentos.zip", "application/zip", zip_de([("leeme.txt", "hola"), ("datos/tabla.csv", "a;b\n1;2\n")])), ("con-programa.zip", "application/zip", zip_de([("leeme.txt", "hola"), ("instalar.exe", b"MZ" + b"\x00" * 64)])),
                   ("bomba-plana.zip", "application/zip", zip_de([("ceros.bin", b"\x00" * (64 * 1048576))])), ("muchos-elementos.zip", "application/zip", zip_de([(f"f{k}.txt", "") for k in range(5001)])),
                   ("roto.zip", "application/zip", b"PK\x03\x04" + b"\x07" * 200)]
    INOCUOS = [("notas.txt", "text/plain", "<b>negrita</b> & \"comillas\" y un <a href=x>enlace</a>; nada activo. ñ €\n".encode()), ("formulas.csv", "text/csv", b"=cmd|' /C calc'!A0;+SUMA(1;2)\n@x;-1\n"),
               ("latin1.txt", "text/plain", "Texto en ISO-8859-1: año, niño, camión.\n".encode("latin-1")), ("imagen.gif", "image/gif", b"GIF89a\x01\x00\x01\x00\x80\x00\x00\x00\x00\x00\xff\xff\xff!\xf9\x04\x01\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;"),
               ("binario.dat", "application/octet-stream", bytes(range(256)) * 4)]
    # Extensión bloqueada escondida tras un carácter que el nombre saneado pierde: el archivo se guardaría como .bat/.vbs/.hta.
    ESCONDIDAS = [("actualizar.bat.", "text/plain", b"@echo off\r\necho hola\r\n"), ("macro.vbs\u200b", "text/plain", b"MsgBox 1\r\n"), ("abrir.hta\u202e", "text/plain", b"texto"), ("instalar.cmd..", "text/plain", b"echo hola\r\n")]

    def canarios(c):
        lote(c, "Canario de nombres de adjunto", NOMBRES, 500)
        lote(c, "Canario de adjuntos disfrazados", DISFRACES, 400)
        lote(c, "Canario de comprimidos", COMPRIMIDOS, 300)
        lote(c, "Canario de adjuntos inocuos", INOCUOS, 200)
        lote(c, "Canario de extensiones escondidas", ESCONDIDAS, 100)
        return [HOLA]

    with Correo() as c:
        v = prepara(c, antes=canarios)
        ana = Cliente(c, "ana")
        todos = sorted(v.de_id.items())
        con_adjuntos = [(i, m) for i, m in todos if m["atts"]]
        entorno = open(f"/proc/{c.pid()}/environ", "rb").read().split(b"\0") if os.path.exists(f"/proc/{c.pid()}/environ") else None
        b.comprueba("la instancia de pruebas no tiene antivirus configurado (CRM_MAIL_CLAMD)", entorno is not None and not any(x.startswith(b"CRM_MAIL_CLAMD=") for x in entorno), "no se ha podido leer el entorno del proceso" if entorno is None else "")
        de_asunto = lambda asunto: next((i, m) for i, m in todos if m["subject"] == asunto)

        # Antes de descargar nada: lo bloqueado por nombre ya consta en cuarentena y sin enlaces.
        pi, pm = de_asunto("Documentación solicitada (varios archivos)")
        antes = ana.get(f"/buzon/m/{pi}?parcial=1").text
        seccion = re.search(r"<section class=matts\b.*?</section>", antes, re.S)
        piezas = re.findall(r"<li\b.*?</li>", seccion.group(0), re.S) if seccion else []
        b.comprueba("el panel lista todos los adjuntos del mensaje peligroso", len(piezas) == len(pm["atts"]) == 8, (len(piezas), len(pm["atts"])))
        por_nombre = lambda trozo: next((x for x in piezas if trozo in html.unescape(x)), "")
        b.comprueba("antes de descargarlo, un adjunto de extensión bloqueada (documento.html) ya consta «En cuarentena» y sin enlaces de descarga", "En cuarentena" in por_nombre("documento.html") and "/a/" not in por_nombre("documento.html"), sin_iconos(por_nombre("documento.html"))[:300])
        b.comprueba("el nombre con cambio de dirección de escritura (…fdp.exe) se enseña sin el carácter invisible y en cuarentena", "\u202e" not in antes and "En cuarentena" in por_nombre("fdp.exe"), sin_iconos(por_nombre("fdp.exe"))[:300])
        b.comprueba("el panel no pinta saltos de línea ni rutas de los nombres hostiles", "X-Inyectado" in antes and "\r" not in por_nombre("X-Inyectado") and "etc/passwd" not in antes and "System32" not in antes, sin_iconos(por_nombre("passwd"))[:200])

        # ── todos los adjuntos de todos los mensajes ──
        rss0, pico0 = memoria(c.pid())
        F = collections.defaultdict(list)
        servidos, cuarentena, tipos_bien, vistos_en_linea, vistos_texto, n = 0, 0, collections.Counter(), 0, 0, 0
        for i, m in con_adjuntos:
            usuario = lector(c, m)
            for k, a in enumerate(m["atts"]):
                n += 1
                datos_ = v.adjunto(m, k)
                tipo, riesgo = inspecciona(a["name"], datos_)
                caso = f"#{i}/a/{k} «{a['name'][:40]!r}»"
                r = usuario.get(f"/buzon/m/{i}/a/{k}")
                cabeceras = r.headers
                if cabeceras.get("x-content-type-options") != "nosniff":
                    F["toda respuesta de adjunto lleva x-content-type-options: nosniff"].append(caso)
                if any(x in cabeceras for x in ("set-cookie", "x-inyectado", "inyectado")) or any("\r" in str(x) or "\n" in str(x) for x in cabeceras.values()):
                    F["ningún nombre de adjunto inyecta cabeceras en la respuesta"].append((caso, [x for x in cabeceras if x in ("set-cookie", "x-inyectado", "inyectado")]))
                if r.status not in (200, 403):
                    F["cada adjunto se entrega (200) o queda en cuarentena (403)"].append((caso, r.status))
                    continue
                if (r.status == 403) != bool(riesgo):
                    F["queda en cuarentena exactamente lo que marca la política de files/inspect.rs (contenido real, extensión, comprimidos, macros, nombre que no casa)"].append((caso, r.status, tipo, riesgo or "sin riesgo"))
                clase, ascii_, utf = nombre_de(cabeceras.get("content-disposition", ""))
                if r.status == 403:
                    cuarentena += 1
                    if "Adjunto en cuarentena" not in r.text or not cabeceras.get("content-type", "").startswith("text/html") or (len(datos_) > 40 and datos_[:200] in r.raw) or "content-disposition" in cabeceras:
                        F["un adjunto en cuarentena responde con un aviso del CRM, sin entregar ni un byte del archivo"].append((caso, cabeceras.get("content-type")))
                    v1 = usuario.get(f"/buzon/m/{i}/a/{k}?ver=1")
                    if v1.status != 403 or (len(datos_) > 40 and datos_[:200] in v1.raw):
                        F["la vista previa (ver=1) de un adjunto en cuarentena también se deniega"].append((caso, v1.status))
                    continue
                servidos += 1
                if activo(datos_) or extension(a["name"]) in BLOQUEADAS:
                    F["nunca se entrega un programa, un guion, una página web ni un archivo de extensión bloqueada"].append((caso, tipo))
                if extension_real(utf or "") in BLOQUEADAS or extension_real(ascii_ or "") in BLOQUEADAS:
                    F["ningún adjunto se entrega con un nombre final de extensión bloqueada (.bat, .vbs, .hta, .cmd…)"].append((caso, utf))
                if cabeceras.get("content-type") != "application/octet-stream" or clase != "attachment":
                    F["la descarga es siempre application/octet-stream con content-disposition: attachment"].append((caso, cabeceras.get("content-type"), cabeceras.get("content-disposition")))
                if utf is None or not utf or re.search(r"[/\\\"<>:|?*]", utf) or INVISIBLES.search(utf) or utf.startswith(".") or utf.endswith(".") or len(utf) > 125 or utf != utf.strip() \
                        or not re.fullmatch(r"[A-Za-z0-9._ -]+", ascii_ or "") or len(ascii_) != len(utf):
                    F["el nombre de descarga va saneado: sin rutas, comillas, saltos de línea, caracteres de control ni de cambio de dirección, y con tope de longitud"].append((caso, cabeceras.get("content-disposition", "")[:120]))
                base = INVISIBLES.sub("", re.split(r"[/\\]", a["name"])[-1])
                if extension(base) and not base.startswith(".") and extension(utf or "") != extension(base):
                    F["el nombre de descarga conserva la extensión del archivo"].append((caso, utf))
                if hashlib.sha256(r.raw).digest() != hashlib.sha256(datos_).digest() or cabeceras.get("content-length") != str(len(datos_)):
                    F["el archivo descargado es idéntico al del proveedor (huella SHA-256 y tamaño)"].append((caso, len(r.raw), len(datos_)))
                tipos_bien[extension(a["name"])] += 1
                # vista previa
                v1 = usuario.get(f"/buzon/m/{i}/a/{k}?ver=1")
                t1, d1 = v1.headers.get("content-type", ""), nombre_de(v1.headers.get("content-disposition", ""))
                if v1.status != 200 or v1.headers.get("x-content-type-options") != "nosniff":
                    F["la vista previa (ver=1) de un adjunto entregable responde 200 con nosniff"].append((caso, v1.status))
                elif tipo in ("application/pdf", "image/png", "image/jpeg", "image/gif", "image/webp"):
                    vistos_en_linea += 1
                    if t1 != tipo or d1[0] != "inline" or v1.raw != datos_:
                        F["ver=1 enseña en el navegador solo PDF e imágenes de verdad, con su tipo real"].append((caso, t1, v1.headers.get("content-disposition")))
                elif tipo in ("text/plain", "text/csv"):
                    vistos_texto += 1
                    pre = re.search(r"<pre class=mfile>(.*?)</pre>", v1.text, re.S)
                    texto = datos_.decode("utf-8") if not _no_utf8(datos_) else datos_.decode("cp1252", "replace")
                    if not t1.startswith("text/html") or not pre or "<" in pre.group(1) or html.unescape(pre.group(1)).replace("\r\n", "\n").strip() != texto[:200000].replace("\r\n", "\n").strip() or pagina_segura(v1):
                        F["ver=1 enseña el texto y el CSV dentro de una página del CRM, escapado y sin interpretar"].append((caso, t1, pagina_segura(v1) if pre else "sin <pre>"))
                else:
                    if t1 != "application/octet-stream" or d1[0] != "attachment" or v1.raw != datos_:
                        F["ver=1 no abre en el navegador nada que no sea PDF, imagen o texto: lo fuerza a descarga"].append((caso, t1, v1.headers.get("content-disposition")))
                if v1.status == 200 and t1.startswith("text/html") and tipo not in ("text/plain", "text/csv"):
                    F["nunca se sirve un adjunto como text/html"].append((caso, t1))
        rss1, pico1 = memoria(c.pid())
        nombres = ["toda respuesta de adjunto lleva x-content-type-options: nosniff", "ningún nombre de adjunto inyecta cabeceras en la respuesta", "cada adjunto se entrega (200) o queda en cuarentena (403)",
                   "queda en cuarentena exactamente lo que marca la política de files/inspect.rs (contenido real, extensión, comprimidos, macros, nombre que no casa)",
                   "un adjunto en cuarentena responde con un aviso del CRM, sin entregar ni un byte del archivo", "la vista previa (ver=1) de un adjunto en cuarentena también se deniega",
                   "nunca se entrega un programa, un guion, una página web ni un archivo de extensión bloqueada", "ningún adjunto se entrega con un nombre final de extensión bloqueada (.bat, .vbs, .hta, .cmd…)",
                   "la descarga es siempre application/octet-stream con content-disposition: attachment",
                   "el nombre de descarga va saneado: sin rutas, comillas, saltos de línea, caracteres de control ni de cambio de dirección, y con tope de longitud",
                   "el nombre de descarga conserva la extensión del archivo", "el archivo descargado es idéntico al del proveedor (huella SHA-256 y tamaño)",
                   "la vista previa (ver=1) de un adjunto entregable responde 200 con nosniff", "ver=1 enseña en el navegador solo PDF e imágenes de verdad, con su tipo real",
                   "ver=1 enseña el texto y el CSV dentro de una página del CRM, escapado y sin interpretar", "ver=1 no abre en el navegador nada que no sea PDF, imagen o texto: lo fuerza a descarga",
                   "nunca se sirve un adjunto como text/html"]
        assert set(F) <= set(nombres), set(F) - set(nombres)
        b.comprueba("se han pedido todos los adjuntos de todos los mensajes", n == sum(len(m["atts"]) for _, m in con_adjuntos) and n > 100 and servidos > 60 and cuarentena > 20, (n, servidos, cuarentena))
        for nombre in nombres:
            b.ninguno(nombre, F[nombre], n)
        for e in ("pdf", "png", "jpg", "webp", "docx", "xlsx", "csv", "txt", "ics", "zip", "gif"):
            b.comprueba(f"se descarga bien al menos un adjunto .{e}", tipos_bien[e] > 0, dict(tipos_bien))
        b.comprueba("se han probado vistas previas en el navegador (PDF, imágenes) y como texto", vistos_en_linea > 20 and vistos_texto > 5, (vistos_en_linea, vistos_texto))
        b.nota(f"adjuntos pedidos: {n} ({servidos} entregados, {cuarentena} en cuarentena); memoria del CRM {rss0}→{rss1} MB, pico {pico0}→{pico1} MB")

        # ── casos con nombre propio ──
        def pide(asunto, nombre, extra=""):
            i, m = de_asunto(asunto)
            k = next(k for k, a in enumerate(m["atts"]) if a["name"] == nombre)
            return ana.get(f"/buzon/m/{i}/a/{k}{extra}"), v.adjunto(m, k)

        peligroso = "Documentación solicitada (varios archivos)"
        for nombre, motivo in (("presupuesto.pdf", "programa ejecutable"), ("documento.html", "página web o código activo"), ("fotos-obra.zip", "comprimido"), ("factura\u202efdp.exe", "programa ejecutable")):
            r, datos_ = pide(peligroso, nombre)
            b.comprueba(f"«{INVISIBLES.sub('', nombre)}» del mensaje peligroso queda en cuarentena y se explica el motivo ({motivo})", r.status == 403 and "Adjunto en cuarentena" in r.text and datos_[:64] not in r.raw, (r.status, texto_de(r.text)[:160]))
        r, _ = pide(peligroso, "documento.html", "?ver=1")
        b.comprueba("el HTML con script adjunto no se abre ni con ver=1 (ni su script ni su formulario llegan al navegador)", r.status == 403 and "recogida.malo.example" not in r.text and "Si lees esto" not in r.text, r.status)
        for nombre, esperado in (("../../etc/passwd", "passwd"), ("C:\\Windows\\System32\\config.sys", "config.sys"), ("informe\r\nX-Inyectado: si\t\x07.txt", "informeX-Inyectado si.txt")):
            r, datos_ = pide(peligroso, nombre)
            b.comprueba(f"el nombre hostil {nombre!r} se descarga como «{esperado}»", r.status == 200 and nombre_de(r.headers.get("content-disposition", ""))[2] == esperado and r.raw == datos_, r.headers.get("content-disposition"))
        largo = next(a["name"] for a in pm["atts"] if len(a["name"]) > 200)
        r, datos_ = pide(peligroso, largo)
        b.comprueba("un nombre de 300 caracteres se recorta y conserva la extensión .pdf", r.status == 200 and len(nombre_de(r.headers["content-disposition"])[2]) <= 120 and nombre_de(r.headers["content-disposition"])[2].endswith(".pdf") and r.raw == datos_, r.headers.get("content-disposition", "")[:150])
        for nombre, esperado in (("informe \"final\" <v2> | copia?.pdf", "informe final v2  copia.pdf"), ("contrato-año-ñandú-日本語 ✓.pdf", "contrato-año-ñandú-日本語 ✓.pdf"), ("..\\..\\windows\\system32\\malo.txt", "malo.txt"),
                                 ("/etc/cron.d/tarea.txt", "tarea.txt"), ("....//....//etc/hosts.txt", "hosts.txt"), (".htaccess", "htaccess"), ("nombre\u202egnp.txt", "nombregnp.txt")):
            r, datos_ = pide("Canario de nombres de adjunto", nombre)
            b.comprueba(f"el nombre {nombre!r} se descarga como «{esperado}»", r.status == 200 and nombre_de(r.headers.get("content-disposition", ""))[2] == esperado and r.raw == datos_, r.headers.get("content-disposition"))
        r, _ = pide("Canario de nombres de adjunto", "factura\r\nSet-Cookie: canario=1\r\n\r\n<html>.pdf")
        b.comprueba("un nombre con saltos de línea no parte la respuesta ni añade cabeceras", r.status == 200 and "set-cookie" not in r.headers and r.raw.startswith(b"%PDF-") and nombre_de(r.headers.get("content-disposition", ""))[2] == "facturaSet-Cookie canario=1html.pdf", r.headers)
        r, _ = pide("Canario de nombres de adjunto", "FOTO DE OBRA.PNG", "?ver=1")
        b.comprueba("una imagen de verdad con la extensión en mayúsculas se ve como image/png", r.status == 200 and r.headers.get("content-type") == "image/png", (r.status, r.headers.get("content-type")))
        for nombre, por in (("foto-jpeg-con-nombre.png", "el contenido (JPEG) no es lo que dice el nombre"), ("logo.svg", "SVG con script"), ("copia.sh", "guion"), ("notas-con-guion.txt", "guion con nombre .txt"), ("programa.bin", "ELF"),
                            ("codigo.js", "JavaScript"), ("pagina.txt", "HTML con nombre .txt"), ("pagina.pdf", "HTML con nombre .pdf"), ("ARCHIVO.EXE", "extensión en mayúsculas"), ("factura.pdf.exe", "doble extensión"),
                            ("macro.docm", "macros"), ("hoja-con-macros.xlsx", "macros en un .xlsx"), ("antiguo.doc", "Office antiguo"), ("copia.tar.gz", "comprimido no inspeccionable")):
            r, datos_ = pide("Canario de adjuntos disfrazados", nombre)
            r1, _ = pide("Canario de adjuntos disfrazados", nombre, "?ver=1")
            b.comprueba(f"«{nombre}» ({por}) queda en cuarentena, también con ver=1", r.status == 403 and r1.status == 403 and datos_[:40] not in r.raw and datos_[:40] not in r1.raw, (r.status, r1.status, r.headers.get("content-type")))
        r, datos_ = pide("Canario de adjuntos disfrazados", "imagen.html.png", "?ver=1")
        b.comprueba("una imagen de verdad llamada «imagen.html.png» se sirve como imagen, nunca como HTML", r.status == 200 and r.headers.get("content-type") == "image/png" and r.raw == datos_, (r.status, r.headers.get("content-type")))
        r, datos_ = pide("Canario de comprimidos", "documentos.zip")
        b.comprueba("un comprimido normal se descarga entero", r.status == 200 and r.raw == datos_ and r.headers.get("content-type") == "application/octet-stream", r.status)
        for nombre, motivo, frase in (("con-programa.zip", "lleva un .exe dentro", "ejecutables"), ("bomba-plana.zip", "64 MiB de ceros en 64 KiB", "bomba de compresión"), ("muchos-elementos.zip", "5001 elementos", "demasiados elementos"), ("roto.zip", "ilegible", "ilegible")):
            t0 = time.time()
            r, datos_ = pide("Canario de comprimidos", nombre)
            b.comprueba(f"el comprimido «{nombre}» ({motivo}) se detecta y queda en cuarentena", r.status == 403 and frase in r.text and time.time() - t0 < 5, (r.status, texto_de(r.text)[:200], round(time.time() - t0, 1)))
        r, datos_ = pide(peligroso, "fotos-obra.zip")
        b.comprueba("la bomba de compresión por capas de los datos (fotos-obra.zip) queda en cuarentena", r.status == 403 and ("comprimidos" in r.text or "bomba" in r.text), texto_de(r.text)[:200])
        b.comprueba("inspeccionar las bombas de compresión no dispara la memoria del CRM (pico < 150 MB de aumento)", pico1 - pico0 < 150 and rss1 - rss0 < 150, f"RSS {rss0}→{rss1} MB, pico {pico0}→{pico1} MB")
        r, datos_ = pide("Canario de adjuntos inocuos", "notas.txt", "?ver=1")
        b.comprueba("un texto con marcas HTML inofensivas se ve escapado dentro de una página del CRM", r.status == 200 and "&lt;b&gt;negrita&lt;/b&gt; &amp; &quot;comillas&quot;" in r.text and "<b>negrita" not in r.text, r.text[r.text.find("<pre"):][:200])
        r, datos_ = pide("Canario de adjuntos inocuos", "formulas.csv")
        b.comprueba("un CSV se descarga tal cual, como archivo y no como página", r.status == 200 and r.raw == datos_ and r.headers.get("content-type") == "application/octet-stream" and nombre_de(r.headers["content-disposition"])[0] == "attachment", r.headers.get("content-type"))
        for nombre, _, _ in ESCONDIDAS:
            r, datos_ = pide("Canario de extensiones escondidas", nombre)
            final = nombre_de(r.headers.get("content-disposition", ""))[2] or ""
            b.comprueba(f"el adjunto {nombre!r} no se entrega con una extensión bloqueada", r.status == 403 or extension_real(final) not in BLOQUEADAS, f"estado {r.status}, se descarga como «{final}»")

        # ── el PDF de 3 MiB ──
        gi, gm = next((i, m) for i, m in todos if m["subject"].startswith("Dossier fotográfico en alta resolución"))
        gk = next(k for k, a in enumerate(gm["atts"]) if a["name"].endswith(".pdf"))
        t0 = time.time()
        r = lector(c, gm).get(f"/buzon/m/{gi}/a/{gk}")
        original = v.adjunto(gm, gk)
        b.comprueba("el PDF de 3 MiB mide exactamente 3 145 728 bytes en el proveedor", len(original) == 3145728, len(original))
        b.comprueba("el PDF de 3 MiB se descarga entero", r.status == 200 and len(r.raw) == 3145728 and r.headers.get("content-length") == "3145728", (r.status, len(r.raw)))
        b.comprueba("el PDF de 3 MiB llega idéntico (SHA-256)", hashlib.sha256(r.raw).hexdigest() == hashlib.sha256(original).hexdigest(), hashlib.sha256(r.raw).hexdigest()[:16])
        r = lector(c, gm).get(f"/buzon/m/{gi}/a/{gk}?ver=1")
        b.comprueba("el PDF de 3 MiB también se ve entero en el navegador (application/pdf)", r.status == 200 and r.headers.get("content-type") == "application/pdf" and r.raw == original, (r.status, r.headers.get("content-type")))
        b.nota(f"PDF de 3 MiB: descarga y vista en {time.time() - t0:.2f} s")

        # ── índices que no existen ──
        for i, m in (con_adjuntos[0], (pi, pm), next((i, m) for i, m in todos if not m["atts"])):
            k = len(m["atts"])
            respuestas = [lector(c, m).get(f"/buzon/m/{i}/a/{indice}") for indice in (k, k + 7, 99999)]
            r = next((x for x in respuestas if x.status != 404), respuestas[0])
            b.comprueba(f"un índice de adjunto inexistente da 404 (mensaje #{i} con {k} adjuntos; índices {k}, {k + 7} y 99999)", all(x.status == 404 for x in respuestas), f"estados {[x.status for x in respuestas]}: {texto_de(r.text)[-110:] if r.status != 404 else ''}")
            b.comprueba(f"pedir un adjunto inexistente del mensaje #{i} no entrega contenido alguno", all(x.status in (403, 404) and "content-disposition" not in x.headers for x in respuestas), [x.status for x in respuestas])
        for indice in ("-1", "abc", "1.5", "0x1", "18446744073709551616", "%00"):
            r = ana.get(f"/buzon/m/{pi}/a/{indice}")
            b.comprueba(f"un índice de adjunto mal formado ({indice}) se rechaza con 400 o 404, sin error interno", r.status in (400, 404), r.status)

        # ── nada consta como analizado sin antivirus ──
        analizados, etiquetas = [], collections.Counter()
        for i, m in con_adjuntos:
            texto = lector(c, m).get(f"/buzon/m/{i}?parcial=1").text
            seccion = re.search(r"<section class=matts\b.*?</section>", texto, re.S)
            for pieza in re.findall(r"<li\b.*?</li>", seccion.group(0), re.S) if seccion else []:
                etiqueta = re.search(r"<i class='?mtag[^>]*>(En cuarentena|Analizado|Sin analizar)</i>", pieza)
                etiquetas[etiqueta.group(1) if etiqueta else "sin etiqueta"] += 1
                if "Analizado" in pieza or "antivirus de la instalación" in pieza:
                    analizados.append((i, texto_de(pieza)[:60]))
        b.ninguno("sin antivirus configurado, ningún adjunto consta como «Analizado»", analizados)
        b.comprueba("cada adjunto se enseña como «Sin analizar» o «En cuarentena»", set(etiquetas) == {"Sin analizar", "En cuarentena"} and sum(etiquetas.values()) >= n - 5, dict(etiquetas))
        b.comprueba("tras intentar descargarlos, constan en cuarentena tantos adjuntos como se han denegado", etiquetas["En cuarentena"] == cuarentena, (etiquetas["En cuarentena"], cuarentena))
        fila_peligrosa = sin_iconos(ana.get(f"/buzon/m/{pi}?parcial=1").text)
        b.comprueba("un adjunto en cuarentena deja de ofrecer «Ver» y «Descargar» en el panel", not re.search(rf"/crm/buzon/m/{pi}/a/[0125]\b", fila_peligrosa), re.findall(rf"/crm/buzon/m/{pi}/a/\d+[^']*", fila_peligrosa))


class Antivirus:
    """Un clamd de mentira en un socket Unix: marca lo que lleve la palabra AMENAZA."""

    def __init__(self, ruta):
        self.s = socket.socket(socket.AF_UNIX)
        self.s.bind(ruta)
        self.s.listen(8)
        threading.Thread(target=self.sirve, daemon=True).start()

    def sirve(self):
        while True:
            try:
                x = self.s.accept()[0]
            except OSError:
                return
            with x, x.makefile("rb") as f:
                f.read(len(b"zINSTREAM\0"))
                datos_ = b""
                while n := int.from_bytes(f.read(4), "big"):
                    datos_ += f.read(n)
                x.sendall(b"stream: Prueba FOUND\0" if b"AMENAZA" in datos_ else b"stream: OK\0")


@bloque("proyecto")
def proyecto(b):
    """Guardar un adjunto en un proyecto sigue la misma regla que descargarlo."""
    limpio_, malo = adj.pdf("Plano", ["Documento de prueba."]), adj.pdf("Plano", ["Documento de prueba."]) + b"\n% AMENAZA\n"
    c = Correo()
    c.extra["CRM_MAIL_CLAMD"] = os.path.join(c.dir, "clamd.sock")
    antivirus = Antivirus(c.extra["CRM_MAIL_CLAMD"])
    with c:
        v = prepara(c, antes=lambda c: [entrega(c, HOLA, subject="Planos de la obra", text="Van los planos.", atts=[{"name": n, "mime": "application/pdf", "data": b64(d)} for n, d in (("bueno.pdf", limpio_), ("malo.pdf", malo))]), [HOLA]][1])
        i = next(i for i, m in v.de_id.items() if m["subject"] == "Planos de la obra")
        ana = Cliente(c, "ana")
        ofrece = lambda quien: re.findall(r"<option value=(\d)>(\w+\.pdf)</option>", quien.get(f"/buzon/m/{i}?parcial=1").text)
        pagina = ana.get(f"/buzon/m/{i}?parcial=1").text
        clave = re.search(r"<select name=proyecto><option value='([^']+)'", pagina).group(1)
        archivos = lambda: [p.read_bytes() for p in pathlib.Path(c.dir, "project-files").glob("*")]
        guarda = lambda quien, k: quien.post("/buzon/crm", dict(op="guardar", m=str(i), adjunto=str(k), proyecto=clave, volver="/crm/buzon"))
        dice = lambda r: urllib.parse.unquote(r.headers.get("location", "").partition("aviso=")[2])
        r = guarda(ana, 1)
        b.comprueba("el adjunto que marca el antivirus no se guarda en el proyecto, y se dice por qué", dice(r) == "«malo.pdf» está en cuarentena y no se guarda: El antivirus ha detectado una amenaza." and archivos() == [], (r.status, dice(r), len(archivos())))
        b.comprueba("tampoco se descarga", ana.get(f"/buzon/m/{i}/a/1").status == 403)
        b.comprueba("y el panel deja de ofrecerlo", ofrece(ana) == [("0", "bueno.pdf")], ofrece(ana))
        r = guarda(ana, 0)
        b.comprueba("el que está limpio se guarda", dice(r) == "Adjunto guardado en el proyecto" and archivos() == [limpio_], (r.status, dice(r), len(archivos())))
        b.comprueba("un adjunto que no existe da 404", guarda(ana, 7).status == 404)
        # Quien no puede descargarlo tampoco lo saca por aquí.
        uid = c.datos["usuarios"]["bruno"]["id"]
        c.post(f"/ajustes/equipo/usuarios/{uid}", [("convertido", "1"), ("p.buzon_lectura.descargar", "0")])
        bruno = Cliente(c, "bruno")
        sale = (bruno.get(f"/buzon/m/{i}/a/0").status, ofrece(bruno), guarda(bruno, 0).status, len(archivos()))
        b.comprueba("sin «Descargar» no se ofrece guardarlo ni se guarda", sale == (403, [], 403, 1), sale)
    antivirus.s.close()


def _no_utf8(datos_):
    try:
        datos_.decode("utf-8")
        return False
    except UnicodeDecodeError:
        return True

# ═══════════════════════════════════ 5 · BUSCADOR Y FILTROS ═══════════════════════════════════
CATEGORIAS = {"lead": "Nuevo cliente potencial", "presupuesto": "Solicitud de presupuesto", "cliente": "Cliente existente", "oportunidad": "Oportunidad comercial", "aceptado": "Presupuesto aceptado",
              "rechazado": "Presupuesto rechazado", "factura": "Factura recibida", "cobro": "Cobro", "proveedor": "Proveedor", "reunion": "Reunión", "incidencia": "Incidencia", "urgente": "Urgente",
              "newsletter": "Newsletter", "promocion": "Promoción", "spam": "Spam", "notificacion": "Notificación automática", "personal": "Personal"}


def gente_de(lista):
    return " ".join(f"{x['n']} {x['a']}" for x in lista)


def pajar(m, tope=None):
    """Texto en el que el CRM busca las palabras sueltas (`clean::search_text`): asunto, personas y el
    cuerpo (el texto, o el del HTML si no hay texto), sin direcciones web ni palabras de más de 60 caracteres."""
    cuerpo = m["text"] if m["text"].strip() else " ".join(textos_html(m["html"])) if m["html"] else ""
    palabras = [w for w in cuerpo.split() if not re.match(r"(?i)(https?://|www\.)", w) and len(w.encode()) <= 60]
    cuerpo = " ".join(palabras)
    if tope:
        cuerpo = cuerpo.encode()[:tope].decode("utf-8", "ignore")
    return plano(f"{m['subject'][:ASUNTO]}\n{gente_de([m['from']])} {gente_de(m['to'])} {gente_de(m['cc'])}\n{cuerpo}")


def dia_madrid(dias_atras):
    return (datetime.datetime.now(MADRID).date() - datetime.timedelta(days=dias_atras))


def medianoche(dia):
    return int(datetime.datetime.combine(dia, datetime.time(0, 0), MADRID).timestamp())


@bloque("buscador")
def buscador(b):
    quien = {"n": "Zqremite Pruebas", "a": "zqremite@pruebas.example"}
    relleno = " ".join(f"palabra{k}" for k in range(1600))          # unos 12 000 caracteres

    def canarios(c):
        ahora = int(time.time())
        for n, cuenta in enumerate((HOLA, VENTAS, ADMIN, ANA_P, CARLOS_P)):
            entrega(c, cuenta, subject=f"Canario de búsqueda zqasunto{n}", date=ahora - 3600 - n, **{"from": {"n": f"Zqnombre{n} Pruebas", "a": f"zqdireccion{n}@pruebas.example"}},
                    text=f"Primera línea corriente del canario.\n\n{' '.join(f'relleno{k}' for k in range(120))}\n\nPalabra escondida en el cuerpo: zqcuerpo{n}.\n", cc=[{"n": f"Zqcopia{n}", "a": f"zqcopia{n}@pruebas.example"}])
        entrega(c, HOLA, subject="Canario de búsqueda en correo no deseado", text="Solo en spam: zqbasura.", folder="spam", date=ahora - 5000, **{"from": quien})
        entrega(c, HOLA, subject="Canario de búsqueda en la papelera", text="Solo en la papelera: zqpapelera.", folder="trash", date=ahora - 5001, **{"from": quien})
        entrega(c, HOLA, subject="Canario de búsqueda: mensaje largo", text=f"Empieza el mensaje largo. zqprincipio\n{relleno}\nTermina el mensaje largo. zqfinal\n", date=ahora - 5002, **{"from": quien})
        entrega(c, HOLA, subject="Canario de búsqueda: solo HTML", text="", html="<html><body><p>Un mensaje sin parte de texto.</p><p>Palabra del HTML: <b>zqhtml</b>.</p><script>var zqscript = 1;</script></body></html>", date=ahora - 5003, **{"from": quien})
        return [HOLA, VENTAS, ADMIN, ANA_P, CARLOS_P]

    with Correo() as c:
        v = prepara(c, antes=canarios)
        ana, ana_h = Cliente(c, "ana", hilos=False), Cliente(c, "ana")
        mios = [m for cuenta in ESPERADO["ana"] for m in v.de_cuenta(cuenta)]
        vivos = [m for m in mios if m["folder"] not in ("spam", "trash")]                 # lo que mira una búsqueda desde la bandeja
        todos_v = [m for m in vivos if m["folder"] != "drafts"]                            # la vista «Todos»
        ids = lambda ms: {m["crm"] for m in ms}
        permitidos = {clave: v.ids(*ESPERADO[clave]) for clave in ESPERADO}

        def busca(esperados, nombre, **consulta):
            obtenidos = ana.ids(q(**consulta))
            return b.comprueba(nombre, obtenidos == ids(esperados) and (len(esperados) > 0 or consulta.get("_vacio")),
                               lambda: f"{q(**consulta)} → {len(obtenidos)} resultados, esperados {len(esperados)}; sobran {sorted(obtenidos - ids(esperados))[:6]}, faltan {sorted(ids(esperados) - obtenidos)[:6]}")

        # ── por remitente, destinatario y asunto ──
        de = lambda m: plano(gente_de([m["from"]]))
        para = lambda m: plano(gente_de(m["to"]) + " " + gente_de(m["cc"]))
        asunto = lambda m: plano(m["subject"][:ASUNTO])
        # Tienen que estar todas las palabras, en cualquier orden.
        casa = lambda termino, texto: all(palabra in texto for palabra in plano(termino).split())
        for termino in ("sergio", "cliente8.example", "Marta Ferrer", "ferrer marta", "LUCÍA", "lucia navarro", "firma-sencilla", "zqnombre0"):
            busca([m for m in vivos if casa(termino, de(m))], f"buscar por remitente (de={termino})", de=termino)
        for termino in ("ventas@demo.example", "carmen", "Íñigo", "zqcopia1"):
            busca([m for m in vivos if casa(termino, para(m))], f"buscar por destinatario (para={termino})", para=termino)
        for termino in ("presupuesto", "FACTURA", "migración", "migracion", "re: presupuesto", "presupuesto re:", "zqasunto2"):
            busca([m for m in vivos if casa(termino, asunto(m))], f"buscar por asunto (asunto={termino})", asunto=termino)
        busca([m for m in vivos if "sergio" in de(m) and "web" in asunto(m)], "los operadores de la caja de búsqueda (de: y asunto:) equivalen a los campos", q="de:sergio asunto:web")
        busca([m for m in vivos if "carmen" in para(m)], "el operador para: de la caja de búsqueda equivale al campo", q="para:carmen")
        busca([m for m in vivos if "sergio" in de(m) and "campos" in de(m)], "remitente con nombre y apellido", de="sergio campos")

        # ── por contenido ──
        seguro = {m["crm"]: pajar(m, 6000) for m in vivos}
        quiza = {m["crm"]: pajar(m) + " " + plano(" ".join(textos_html(m["html"])) if m["html"] else "") for m in vivos}
        cuenta_palabras = collections.Counter()
        for m in vivos:
            if m["text"].strip():
                for w in set(re.findall(r"[a-z]{8,14}", plano(m["text"])[300:5000])):
                    cuenta_palabras[w] += 1
        elegidas = []
        for w in sorted(cuenta_palabras):
            en_seguro = {i for i, t in seguro.items() if w in t}
            if 1 <= len(en_seguro) <= 12 and en_seguro == {i for i, t in quiza.items() if w in t} and any(w not in plano(v.de_id[i]["subject"]) and w not in plano(v.filas[i].extracto) for i in en_seguro):
                elegidas.append((w, en_seguro))
        elegidas = elegidas[::max(1, len(elegidas) // 12)][:12]
        b.comprueba("hay palabras que solo aparecen en el cuerpo de unos pocos mensajes con las que probar la búsqueda por contenido", len(elegidas) >= 8, len(elegidas))
        mal = []
        for w, esperadas in elegidas:
            obtenidas = ana.ids(q(q=w))
            if obtenidas != esperadas:
                mal.append((w, f"sobran {sorted(obtenidas - esperadas)[:4]}, faltan {sorted(esperadas - obtenidas)[:4]}"))
        b.ninguno("buscar una palabra del cuerpo devuelve exactamente los mensajes que la contienen", mal, len(elegidas))
        if elegidas:
            w, esperadas = elegidas[0]
            b.comprueba("la búsqueda no distingue mayúsculas ni acentos", ana.ids(q(q=w.upper())) == esperadas and ana.ids(q(q=w.replace("a", "á").replace("o", "ó"))) == esperadas, w)
        busca([m for m in vivos if "presupuesto" in seguro[m["crm"]] and "dominio" in seguro[m["crm"]]], "varias palabras se exigen todas (presupuesto dominio)", q="presupuesto dominio")
        for n, cuenta in enumerate((HOLA, VENTAS, ADMIN, ANA_P)):
            for campo, termino in (("q", f"zqcuerpo{n}"), ("q", f"zqasunto{n}"), ("q", f"zqnombre{n}"), ("q", f"zqdireccion{n}@pruebas.example"), ("q", f"zqcopia{n}")):
                esperados = [m for m in v.de_cuenta(cuenta) if m["subject"] == f"Canario de búsqueda zqasunto{n}"]
                busca(esperados, f"la caja de búsqueda encuentra el canario de {cuenta.split('@')[0]} por {termino.rstrip('0123456789').replace('zq', '') if '@' not in termino else 'dirección'} ({termino})", **{campo: termino})
        largo = [m for m in vivos if m["subject"] == "Canario de búsqueda: mensaje largo"]
        busca(largo, "la búsqueda encuentra una palabra del principio de un mensaje largo", q="zqprincipio")
        busca(largo, "la búsqueda por contenido encuentra una palabra del final de un mensaje largo (12 000 caracteres)", q="zqfinal")
        busca([m for m in vivos if m["subject"] == "Canario de búsqueda: solo HTML"], "la búsqueda encuentra el texto de un mensaje solo HTML", q="zqhtml")
        busca([], "la búsqueda no indexa el contenido de <script> de un mensaje HTML", q="zqscript", _vacio=True)
        b.comprueba("buscar desde la bandeja mira todo el correo (enviados, archivados y borradores incluidos)", {"sent", "archive", "inbox"} <= {v.de_id[i]["folder"] for i in ana.ids(q(asunto="re"))}, {v.de_id[i]["folder"] for i in ana.ids(q(asunto="re"))})
        busca([], "una búsqueda desde la bandeja no saca el correo no deseado", q="zqbasura", _vacio=True)
        busca([], "una búsqueda desde la bandeja no saca la papelera", q="zqpapelera", _vacio=True)
        busca([m for m in mios if "zqbasura" in m["text"]], "el correo no deseado se encuentra buscando dentro de su carpeta", v="spam", q="zqbasura")
        busca([m for m in mios if "zqpapelera" in m["text"]], "la papelera se encuentra buscando dentro de su carpeta", v="papelera", q="zqpapelera")
        busca([], "una búsqueda sin resultados devuelve una lista vacía", q="zqnoexisteenningunsitio", _vacio=True)
        r = ana.get("/buzon?" + q(q="zqnoexisteenningunsitio"))
        b.comprueba("una búsqueda sin resultados lo dice en la página", r.status == 200 and not filas_de(r.text) and "<b>Sin resultados</b>" in r.text and "Quitar filtros" in r.text, r.status)

        # ── fechas, cuenta, categoría y adjuntos ──
        d1, d2 = dia_madrid(10), dia_madrid(3)
        busca([m for m in vivos if medianoche(d1) <= m["date"] < medianoche(d2) + 86400], f"buscar entre dos fechas (desde={d1} hasta={d2}), con los días contados en hora de Madrid", desde=str(d1), hasta=str(d2))
        busca([m for m in vivos if m["date"] >= medianoche(d2)], f"buscar desde una fecha (desde={d2})", desde=str(d2))
        busca([m for m in vivos if m["date"] < medianoche(d1) + 86400], f"buscar hasta una fecha (hasta={d1})", hasta=str(d1))
        busca([m for m in vivos if m["date"] >= medianoche(d1) and "presupuesto" in asunto(m)], "fecha y asunto combinados", desde=str(d1), asunto="presupuesto")
        for cuenta in ESPERADO["ana"]:
            busca([m for m in v.de_cuenta(cuenta) if m["folder"] not in ("spam", "trash") and "re:" in asunto(m)], f"buscar dentro de un buzón (c={cuenta.split('@')[0]}, asunto=re:)", c=c.ids[cuenta], asunto="re:")
        con_adj = lambda m: any(not a["inline"] for a in m["atts"])
        busca([m for m in todos_v if con_adj(m)], "filtro «Con adjuntos» (f=adj) en «Todos»", v="todos", f="adj")
        busca([m for m in vivos if con_adj(m) and "factura" in asunto(m)], "con adjuntos y asunto combinados", f="adj", asunto="factura")
        todas_filas = {f.id: f for f in ana.lista(q(v="todos"))[0]}
        opciones = dict(re.findall(r"<option value='?([a-z]+)'?[^>]*>([^<]+)", ana.get("/buzon").text))
        b.comprueba("la bandeja ofrece todas las categorías para filtrar", all(opciones.get(k) == nombre for k, nombre in CATEGORIAS.items()), {k: opciones.get(k) for k in CATEGORIAS if opciones.get(k) != CATEGORIAS[k]})
        mal_cat, con_cat = [], 0
        for clave, nombre in CATEGORIAS.items():
            obtenidos = ana.ids(q(v="todos", cat=clave))
            esperados = {i for i, f in todas_filas.items() if f.categoria == nombre}
            con_cat += bool(esperados)
            if obtenidos != esperados:
                mal_cat.append((clave, len(obtenidos), len(esperados)))
        b.ninguno("filtrar por categoría devuelve exactamente los correos que llevan esa categoría en la lista", mal_cat, len(CATEGORIAS))
        b.comprueba("hay correos clasificados en bastantes categorías distintas", con_cat >= 8, con_cat)

        # ── filtros rápidos ──
        ahora = time.time()
        busca([m for m in todos_v if m["unread"]], "filtro rápido «No leídos» (f=nl)", v="todos", f="nl")
        busca([m for m in todos_v if m["starred"]], "filtro rápido «Destacados» (f=dest)", v="todos", f="dest")
        for dias, clave in ((7, "7d"), (30, "30d")):
            obtenidos, t2 = ana.ids(q(v="todos", f=clave)), time.time()
            minimo, maximo = ids(m for m in todos_v if m["date"] >= t2 - dias * 86400 + 5), ids(m for m in todos_v if m["date"] >= ahora - dias * 86400 - 5)
            b.comprueba(f"filtro rápido «Últimos {dias} días» (f={clave})", minimo <= obtenidos <= maximo and len(minimo) > 20, (len(obtenidos), len(minimo), len(maximo)))
        etapa_de = lambda i: todas_filas[i].etapa if i in todas_filas else ""
        cli, opo = ana.ids(q(v="todos", f="cli")), ana.ids(q(v="todos", f="opo"))
        b.comprueba("filtro rápido «Clientes» (f=cli): solo correos vinculados a una ficha, ninguno de un lead ni sin ficha", cli and all(etapa_de(i) in ("Cliente", "Oportunidad") for i in cli) and {i for i in todas_filas if etapa_de(i) == "Cliente"} <= cli,
                    collections.Counter(etapa_de(i) for i in cli))
        b.comprueba("filtro rápido «Oportunidades» (f=opo): exactamente los correos de fichas en oportunidad", opo and opo == {i for i in todas_filas if etapa_de(i) == "Oportunidad"}, (len(opo), collections.Counter(etapa_de(i) for i in opo)))
        if any(etapa_de(i) == "Oportunidad" for i in cli):
            b.nota(f"el filtro «Clientes» (f=cli) incluye también las fichas en fase Oportunidad ({sum(etapa_de(i) == 'Oportunidad' for i in cli)} de {len(cli)} correos): así está escrito en store.rs (kind == 1: toda ficha que no sea lead)")
        con_espera = {f.id for f in ana_h.lista(q(v="todos"))[0] if f.espera}
        resp = ana_h.ids(q(v="todos", f="resp"))
        b.comprueba("filtro rápido «Pendientes de respuesta» (f=resp): exactamente las conversaciones marcadas como pendientes en la lista", resp == con_espera and len(resp) > 3, (len(resp), len(con_espera), sorted(resp ^ con_espera)[:6]))
        pendientes_mal = []
        for i in sorted(resp):
            m = v.de_id[i]
            if m["folder"] != "inbox" or m["answered"] or m["from"]["a"].endswith("@" + D) and m["from"]["a"] in c.ids:
                pendientes_mal.append((i, m["subject"][:30], m["folder"], m["answered"]))
        b.ninguno("un pendiente de respuesta es siempre un mensaje recibido, en la bandeja de entrada y sin contestar", pendientes_mal, len(resp))
        busca([m for m in todos_v if m["unread"] and con_adj(m)], "filtros combinados: no leídos con adjuntos (f=nl,adj)", v="todos", f="nl,adj")
        busca([m for m in todos_v if m["starred"] and m["date"] >= ahora - 30 * 86400], "filtros combinados: destacados de los últimos 30 días (f=dest,30d)", v="todos", f="dest,30d")
        busca([m for m in v.de_cuenta(HOLA) if m["folder"] not in ("spam", "trash") and con_adj(m) and "factura" in pajar(m, 6000) and m["date"] >= medianoche(dia_madrid(60))],
              "todo combinado: buzón, palabra, adjuntos y fecha", c=c.ids[HOLA], q="factura", f="adj", desde=str(dia_madrid(60)))
        combinada = ana.ids(q(v="todos", f="adj,cli", cat="factura"))
        b.comprueba("filtro rápido, categoría y adjuntos combinados dan la intersección", combinada == {i for i in ana.ids(q(v="todos", f="adj")) & cli if todas_filas[i].categoria == "Factura recibida"}, len(combinada))
        r = ana.get("/buzon?" + q(v="todos", f="adj"))
        b.comprueba("un filtro activo se enseña como tal y ofrece guardar la búsqueda", r.status == 200 and "action='/crm/buzon/busqueda'" in r.text and "name=consulta" in r.text, r.status)

        # ── búsquedas guardadas ──
        barra = lambda clave: re.findall(r"<a href='/crm/buzon\?([^']*)' title='Búsqueda guardada'>.*?<span>(.*?)</span></a>", c.como(clave).get("/buzon").text, re.S)
        b.comprueba("al empezar nadie tiene búsquedas guardadas", not barra("ana") and not barra("bruno"))
        r = ana.post("/buzon/busqueda", dict(nombre="Facturas con adjunto", consulta="v=todos&f=adj&asunto=factura"))
        b.comprueba("guardar una búsqueda redirige a esa búsqueda", r.status == 303 and r.headers.get("location") == "/crm/buzon?v=todos&f=adj&asunto=factura", (r.status, r.headers.get("location")))
        b.comprueba("la búsqueda guardada aparece en la barra lateral de quien la guardó", [(html.unescape(a), n) for a, n in barra("ana")] == [("v=todos&f=adj&asunto=factura", "Facturas con adjunto")], barra("ana"))
        for clave in ("bruno", "carla", "javi", "carlos"):
            b.comprueba(f"la búsqueda guardada por ana no aparece en la barra de {clave}", not barra(clave) and "Facturas con adjunto" not in c.como(clave).get("/buzon").text, barra(clave))
        guardada = ana.ids(html.unescape(barra("ana")[0][0])) if barra("ana") else set()
        b.comprueba("abrir la búsqueda guardada da los mismos resultados que la búsqueda original", guardada == ids(m for m in todos_v if con_adj(m) and "factura" in asunto(m)) and guardada, len(guardada))
        c.como("bruno").post("/buzon/busqueda", dict(nombre="La de Bruno", consulta="f=nl"))
        b.comprueba("cada persona tiene su propia lista de búsquedas guardadas", [n for _, n in barra("bruno")] == ["La de Bruno"] and [n for _, n in barra("ana")] == ["Facturas con adjunto"], (barra("bruno"), barra("ana")))
        r = c.como("bruno").post("/buzon/busqueda", dict(quitar="Facturas con adjunto"))
        b.comprueba("nadie puede quitar la búsqueda guardada de otra persona", [n for _, n in barra("ana")] == ["Facturas con adjunto"], barra("ana"))
        ana.post("/buzon/busqueda", dict(nombre="Facturas con adjunto", consulta="f=dest"))
        b.comprueba("guardar con el mismo nombre sustituye la búsqueda anterior", [(html.unescape(a), n) for a, n in barra("ana")] == [("f=dest", "Facturas con adjunto")], barra("ana"))
        for nombre, consulta, por in (("", "f=nl", "sin nombre"), ("Sin consulta", "", "sin consulta"), ("Con HTML", "q=<script>alert(1)</script>", "consulta con HTML"), ("Con comillas", "q='\"><img src=x>", "consulta con comillas"),
                                      ("Fuera", "//malo.example/x", "consulta que parece otra web"), ("Larga", "q=" + "a" * 600, "consulta de más de 500 caracteres"), ("Con espacio", "q=dos palabras", "consulta con espacios sin codificar")):
            r = ana.post("/buzon/busqueda", dict(nombre=nombre, consulta=consulta))
            b.comprueba(f"no se guarda una búsqueda no válida ({por})", r.status == 400 and len(barra("ana")) == 1, (r.status, r.headers.get("location")))
        r = ana.post("/buzon/busqueda", dict(nombre="<b>Negrita</b> & \"comillas\" <script>alert(1)</script>", consulta="f=adj"))
        pagina = ana.get("/buzon")
        b.comprueba("el nombre de una búsqueda guardada se pinta escapado (y recortado a 40 caracteres)", r.status == 303 and "<b>Negrita" not in pagina.text and "&lt;b&gt;Negrita&lt;/b&gt;" in pagina.text and not pagina_segura(pagina), pagina_segura(pagina))
        ana.post("/buzon/busqueda", dict(quitar=html.unescape(barra("ana")[-1][1])))
        b.comprueba("quitar una búsqueda guardada la retira de la barra", [n for _, n in barra("ana")] == ["Facturas con adjunto"], barra("ana"))
        for k in range(25):
            ultimo = ana.post("/buzon/busqueda", dict(nombre=f"Número {k}", consulta=f"q=numero{k}"))
        b.comprueba("hay un tope de 20 búsquedas guardadas por persona", len(barra("ana")) == 20 and ultimo.status == 400, (len(barra("ana")), ultimo.status))
        r = c.como("fede").post("/buzon/busqueda", dict(nombre="Intrusa", consulta="f=nl"))
        b.comprueba("quien no tiene bandeja no puede guardar búsquedas", r.status == 403, r.status)

        # ── lo que se escribe en la búsqueda vuelve escapado ──
        veneno = "\"'><script>alert(1)</script><img src=x onerror=alert(2)>"
        for campo in ("q", "de", "para", "asunto", "cat", "et", "asg", "desde", "hasta", "v", "f", "aviso"):
            r = ana.get("/buzon?" + q(**{campo: veneno}))
            b.comprueba(f"el parámetro «{campo}» con HTML vuelve escapado y la página conserva su política", r.status in (200, 400) and "<script>alert(1)" not in r.text and "<img src=x onerror" not in r.text and (r.status == 400 or not pagina_segura(r)), (r.status, pagina_segura(r) if r.status == 200 else ""))
        for consulta, por in (("p=99999999999", "página enorme"), ("p=-1", "página negativa"), ("c=abc", "cuenta no numérica"), ("c=99999", "cuenta inexistente"), ("desde=ayer&hasta=31-31-31", "fechas mal escritas"),
                              ("q=" + "a" * 5000, "búsqueda de 5000 caracteres"), ("q=%00%ff%fe", "bytes no válidos"), ("cat=noexiste", "categoría inexistente"), ("f=,,,,x,,", "filtros vacíos"), ("ct=99999", "ficha inexistente"), ("m=0&parcial=9", "parcial desconocido")):
            r = ana.get("/buzon?" + consulta)
            b.comprueba(f"una consulta rara ({por}) no rompe la bandeja", r.status in (200, 400, 404), r.status)

        # ── nadie encuentra lo que no puede ver ──
        consultas = [dict(q="presupuesto"), dict(q="de"), dict(asunto="re"), dict(de="example"), dict(para="demo.example"), dict(f="adj"), dict(f="30d"), dict(f="nl"), dict(v="todos"), dict(v="todos", f="dest"),
                     dict(v="spam"), dict(v="papelera"), dict(v="borradores"), dict(v="enviados"), dict(v="archivados"), dict(cat="factura"), dict(cat="newsletter"), dict(desde=str(dia_madrid(30))), dict(q="zq"), dict(q="canario"),
                     dict(v="clientes"), dict(v="leads"), dict(v="oportunidades"), dict(v="sinvincular"), dict(v="respuesta"), dict(v="seguimiento"), dict(v="mios")]
        for clave in ("bruno", "carla", "javi", "carlos", "laura"):
            fuera, vistos = [], 0
            for hilos in (True, False):
                persona = Cliente(c, clave, hilos)
                for consulta in consultas:
                    encontrados = persona.ids(q(**consulta))
                    vistos += len(encontrados)
                    if encontrados - permitidos[clave]:
                        fuera.append((q(**consulta), sorted(encontrados - permitidos[clave])[:5]))
            b.ninguno(f"ninguna búsqueda ni filtro de {clave} devuelve correos de buzones que no ve", fuera, len(consultas) * 2)
            b.comprueba(f"las búsquedas de {clave} sí devuelven su propio correo" if permitidos[clave] else f"las búsquedas de {clave}, que no tiene buzón, no devuelven nada", (vistos > 100) == bool(permitidos[clave]) and (vistos > 0) == bool(permitidos[clave]), vistos)
        cuentas = (HOLA, VENTAS, ADMIN, ANA_P, CARLOS_P)
        for clave in ("ana", "bruno", "carla", "javi", "carlos", "laura"):
            mal = []
            for n, cuenta in enumerate(cuentas):
                for consulta in (dict(q=f"zqcuerpo{n}"), dict(q=f"zqasunto{n}"), dict(asunto=f"zqasunto{n}"), dict(de=f"zqnombre{n}"), dict(de=f"zqdireccion{n}"), dict(para=f"zqcopia{n}"), dict(q=f"zqcuerpo{n}", v="todos"), dict(q=f"de:zqnombre{n}"),
                                 dict(q=f"zqcuerpo{n}", c=c.ids[cuenta])):
                    encontrados = Cliente(c, clave, hilos=False).ids(q(**consulta))
                    if (len(encontrados) == 1) != (cuenta in ESPERADO[clave]) or len(encontrados) > 1:
                        mal.append((cuenta.split("@")[0], q(**consulta), len(encontrados)))
            b.ninguno(f"{clave} encuentra los canarios de sus buzones ({', '.join(x.split('@')[0] for x in ESPERADO[clave]) or 'ninguno'}) y ninguno de los ajenos", mal, 45)

        # ── quien ve la bandeja pero no puede leer los mensajes no averigua qué dicen buscando
        def lectura(clave, vale):
            u = c.datos["usuarios"][clave]["id"]
            propios = [("p.buzon_personal.ver", "5")] if clave == "carlos" else []
            r = c.post(f"/ajustes/equipo/usuarios/{u}", [("convertido", "1"), *propios] + ([] if vale else [("p.buzon_lectura.ver", "0")]))
            assert r.status in (200, 303), r.status

        javi, carlos = Cliente(c, "javi", hilos=False), Cliente(c, "carlos", hilos=False)
        halla = lambda quien, termino, **mas: len(quien.ids(q(q=termino, **mas)))
        b.comprueba("javi, con lectura, encuentra el canario por su texto y por su asunto", halla(javi, "zqcuerpo0") == 1 and halla(javi, "zqasunto0") == 1)
        lectura("javi", False)
        b.comprueba("sin lectura, una palabra que solo está en el texto no devuelve nada", halla(javi, "zqcuerpo0") == 0, halla(javi, "zqcuerpo0"))
        b.comprueba("sin lectura, tampoco junto a una palabra del asunto", halla(javi, "zqasunto0 zqcuerpo0") == 0)
        b.comprueba("sin lectura, el asunto, el remitente y el destinatario se siguen pudiendo buscar", [halla(javi, x) for x in ("zqasunto0", "zqnombre0", "zqcopia0")] == [1, 1, 1], [halla(javi, x) for x in ("zqasunto0", "zqnombre0", "zqcopia0")])
        carla = Cliente(c, "carla", hilos=False)
        exporta = lambda: carla.get("/buzon/exportar?" + q(q="zqcuerpo0"))
        r = exporta()
        b.comprueba("carla, con lectura, exporta el resultado de buscar por el texto", r.status == 200 and "zqasunto0" in r.text, r.status)
        lectura("carla", False)
        r = exporta()
        b.comprueba("sin lectura, la exportación de esa búsqueda sale vacía", r.status == 200 and "zqasunto0" not in r.text, r.status)
        lectura("carlos", False)
        b.comprueba("en su buzón personal se busca por el texto aunque no se puedan leer los compartidos", halla(carlos, "zqcuerpo4") == 1 and halla(carlos, "zqcuerpo0") == 0 and halla(carlos, "zqcuerpo1") == 0, [halla(carlos, f"zqcuerpo{n}") for n in (4, 0, 1)])
        lectura("javi", True)
        b.comprueba("al devolverle la lectura, vuelve a encontrarlo", halla(javi, "zqcuerpo0") == 1)


# ═══════════════════════════════════ 6 · AISLAMIENTO Y PERMISOS ═══════════════════════════════════
# Quién ve qué (`src/mail.rs`, `me()` y `listed()`; plantillas de rol en `src/perms.rs`):
#   · un buzón compartido lo ve quien figura en su acceso (todos, su departamento o él mismo) Y tiene
#     «Bandeja de correo · Ver» en su rol;
#   · un buzón personal lo ve SOLO su titular (con «Buzón personal · Ver»): ni la propietaria ni el
#     administrador ven el de otra persona;
#   · sin ninguno de los dos permisos, /buzon responde 403 (Facturación, Contabilidad…).
CUENTAS5 = (HOLA, VENTAS, ADMIN, ANA_P, CARLOS_P)
RUTAS_MENSAJE = ["/buzon?m={i}", "/buzon/m/{i}", "/buzon/m/{i}?parcial=1", "/buzon/m/{i}?parcial=2", "/buzon/m/{i}/marco", "/buzon/m/{i}/marco?img=1", "/buzon/m/{i}?parcial=2&txt=1", "/buzon/m/{i}/imprimir",
                 "/buzon/m/{i}/original", "/buzon/m/{i}/a/0", "/buzon/m/{i}/a/1?ver=1", "/buzon/m/{i}/i/0"]
LECTURA = RUTAS_MENSAJE[:8]            # las que una persona con acceso debe poder abrir siempre
MARCAS = ("<article class=mmsg", "<div class=mtext>", "class=mframe", "<section class=matts", "class=mthread")


def secretos(n):
    return [f"zzasunto{n}", f"zzcuerpo{n}", f"zzremite{n}", f"zzadjunto{n}", f"zzcontenido{n}", f"zzincrustada{n}"]


@bloque("aislamiento")
def aislamiento(b):
    def canarios(c):
        ahora = int(time.time())
        for n, cuenta in enumerate(CUENTAS5):
            entrega(c, cuenta, subject=f"Canario de aislamiento zzasunto{n}", date=ahora - 60 - n, **{"from": {"n": f"Zzremite{n} Pruebas", "a": f"zzremite{n}@pruebas.example"}},
                    text=f"Texto secreto de este buzón: zzcuerpo{n}.",
                    html=f'<p>Texto secreto de este buzón: <b>zzcuerpo{n}</b>.</p><p><img src="cid:zzincrustada{n}@pruebas.example" alt="zzincrustada{n}"></p>',
                    atts=[{"name": f"zzincrustada{n}.png", "mime": "image/png", "data": b64(adj.png(12 + n, 8)), "cid": f"zzincrustada{n}@pruebas.example", "inline": True},
                          {"name": f"zzadjunto{n}.txt", "mime": "text/plain", "text": f"Contenido secreto del adjunto: zzcontenido{n}."}])
        return CUENTAS5

    with Correo() as c:
        v = prepara(c, antes=canarios)
        personas = ["ana", "bruno", "carla", "javi", "carlos", "laura"]
        sin_acceso = ["fede", "gema"]
        permitidos = {clave: v.ids(*ESPERADO[clave]) for clave in personas}
        todos_ids = sorted(v.de_id)
        canario = {cuenta: next(m for m in v.de_cuenta(cuenta) if m["subject"] == f"Canario de aislamiento zzasunto{n}") for n, cuenta in enumerate(CUENTAS5)}
        ajenos = {clave: [t for n, cuenta in enumerate(CUENTAS5) if cuenta not in ESPERADO.get(clave, []) for t in secretos(n)] for clave in personas + sin_acceso}
        fugas = collections.defaultdict(list)

        def mira(clave, r, donde):
            """Apunta cualquier secreto de un buzón ajeno que aparezca en una respuesta (cuerpo o cabeceras)."""
            bajo = r.raw.lower() + " ".join(f"{k}: {x}" for k, x in r.headers.items()).lower().encode()
            hallados = [t for t in ajenos[clave] if t.encode() in bajo]
            if hallados:
                fugas[clave].append((donde, hallados[:3]))
            return r

        b.comprueba("la prueba conoce los cinco buzones y sus mensajes", len(todos_ids) > 450 and all(len(v.de_cuenta(x)) > 40 for x in CUENTAS5), len(todos_ids))
        b.comprueba("los buzones esperados de cada persona son distintos entre sí y cubren todos los casos (todo, parte, solo el personal, nada)",
                    len(permitidos["ana"]) > len(permitidos["carla"]) > len(permitidos["bruno"]) > len(permitidos["carlos"]) > len(permitidos["laura"]) == 0, {k: len(x) for k, x in permitidos.items()})

        # ── lo que cuenta la bandeja: estado, contadores y lista de buzones (antes de abrir nada) ──
        for clave in personas:
            p = Cliente(c, clave)
            r = mira(clave, p.get("/buzon"), "/buzon")
            if clave == "laura":
                b.comprueba("laura (comercial sin buzón asignado) no ve ningún correo: bandeja vacía o acceso denegado", (r.status == 200 and not filas_de(r.text) and "Aún no tienes ningún buzón" in r.text) or r.status == 403, r.status)
                e = p.get("/buzon/estado")
                b.comprueba("el estado de la bandeja de laura no cuenta ni nombra ningún buzón", e.status == 403 or (json.loads(e.text)["n"] == {} and json.loads(e.text)["t"] == {} and json.loads(e.text)["sync"] == []), e.text[:200])
                continue
            mios = [m for cuenta in ESPERADO[clave] for m in v.de_cuenta(cuenta)]
            buzones = re.findall(r"<a href='/crm/buzon\?c=(\d+)' title='([^' ]+) · [^']*'>.*?<span>([^<]*)</span>(?:<i class=mlocal[^>]*>[^<]*</i>)?(?:<b class=mnum>(\d+)</b>)?</a>", sin_iconos(r.text), re.S)
            b.comprueba(f"la barra de {clave} lista exactamente sus buzones ({', '.join(x.split('@')[0] for x in ESPERADO[clave])})", r.status == 200 and sorted(x[1] for x in buzones) == sorted(ESPERADO[clave]) and sorted(int(x[0]) for x in buzones) == sorted(c.ids[x] for x in ESPERADO[clave]),
                        [x[1] for x in buzones])
            otros = [x for x in CUENTAS5 if x not in ESPERADO[clave]]
            texto = html.unescape(r.text)
            nombrados = [x for x in otros if f"title='{x} ·" in texto or f"/crm/buzon?c={c.ids[x]}'" in texto or f"name=c value={c.ids[x]}>" in texto or (x in (HOLA, VENTAS, ADMIN) and x in texto)]
            b.comprueba(f"la bandeja de {clave} no nombra ni enlaza los buzones que no ve", not nombrados, nombrados)
            sin_leer = lambda cuenta: sum(1 for m in v.de_cuenta(cuenta) if m["folder"] == "inbox" and m["unread"])
            b.comprueba(f"el contador de no leídos de cada buzón de {clave} es el suyo", all(int(x[3] or 0) == sin_leer(x[1]) for x in buzones), [(x[1], x[3], sin_leer(x[1])) for x in buzones])
            e = mira(clave, p.get("/buzon/estado"), "/buzon/estado")
            estado = json.loads(e.text)
            cuenta_de = lambda f: sum(1 for m in mios if f(m))
            verdad = {"entrada": cuenta_de(lambda m: m["folder"] == "inbox"), "noleidos": cuenta_de(lambda m: m["folder"] == "inbox" and m["unread"]), "enviados": cuenta_de(lambda m: m["folder"] == "sent"),
                      "archivados": cuenta_de(lambda m: m["folder"] == "archive"), "spam": cuenta_de(lambda m: m["folder"] == "spam"), "papelera": cuenta_de(lambda m: m["folder"] == "trash"),
                      "destacados": cuenta_de(lambda m: m["starred"] and m["folder"] not in ("spam", "trash"))}
            b.comprueba(f"/buzon/estado da a {clave} los totales de sus buzones y solo de ellos", {k: estado["t"].get(k, 0) for k in verdad} == verdad, ({k: estado["t"].get(k, 0) for k in verdad}, verdad))
            b.comprueba(f"/buzon/estado cuenta a {clave} sus no leídos y solo los suyos", estado["n"].get("entrada", 0) == verdad["noleidos"] == estado["n"].get("noleidos", 0) and estado["n"].get("spam", 0) == cuenta_de(lambda m: m["folder"] == "spam" and m["unread"]),
                        (estado["n"], verdad["noleidos"]))
            b.comprueba(f"/buzon/estado solo informa a {clave} de la sincronización de sus buzones", sorted(x["id"] for x in estado["sync"]) == sorted(c.ids[x] for x in ESPERADO[clave]), [x["id"] for x in estado["sync"]])
            insignia = re.search(r"<a href='/crm/buzon'[^>]*title='Bandeja'>.*?(?:<b class=count[^>]*>(\d+)</b>)?</a>", sin_iconos(r.text), re.S)
            b.comprueba(f"la insignia del menú de {clave} cuenta sus no leídos", insignia and int(insignia.group(1) or 0) == verdad["noleidos"], insignia and insignia.group(1))
            con_borradores = cuenta_de(lambda m: m["folder"] not in ("spam", "trash"))
            if estado["t"].get("todos") != con_borradores - cuenta_de(lambda m: m["folder"] == "drafts"):
                b.nota(f"/buzon/estado da a {clave} t.todos={estado['t'].get('todos')} (cuenta los borradores) y la vista «Todos» lista {con_borradores - cuenta_de(lambda m: m['folder'] == 'drafts')} (no los enseña)")
        for clave in sin_acceso:
            for ruta in ("/buzon", "/buzon/lista", "/buzon/estado", "/buzon/exportar", "/buzon?v=todos", f"/buzon?c={c.ids[HOLA]}"):
                r = mira(clave, c.como(clave).get(ruta), ruta)
                b.comprueba(f"{clave} (rol sin «Bandeja de correo» ni «Buzón personal») recibe 403 en {ruta}", negada(c.como(clave), ruta, r), (r.status, len(r.raw)))

        # ── listados: todas las vistas, con y sin agrupar, por buzón propio y ajeno ──
        for clave in personas:
            vistos, fuera, por_ajena = set(), [], []
            for hilos in (True, False):
                p = Cliente(c, clave, hilos)
                for vista in VISTAS:
                    for cuenta in (None,) + CUENTAS5:
                        r, fs, total, _ = p.pagina(q(v=vista, c=cuenta and c.ids[cuenta]))
                        mira(clave, r, f"/buzon/lista?v={vista}&c={cuenta}")
                        if r.status == 200 and total > 50:
                            fs = p.lista(q(v=vista, c=cuenta and c.ids[cuenta]))[0]
                        encontrados = {f.id for f in fs}
                        vistos |= encontrados
                        if encontrados - permitidos[clave] or (cuenta and encontrados - v.ids(cuenta)):
                            fuera.append((vista, cuenta, sorted(encontrados - permitidos[clave])[:4]))
                        if cuenta and cuenta not in ESPERADO[clave] and (fs or total > 0 or r.status not in (200, 403, 404)):
                            por_ajena.append((vista, cuenta, r.status, total))
            b.ninguno(f"ningún listado de {clave} (20 vistas, con y sin agrupar, por buzón) enseña un mensaje de un buzón que no ve", fuera)
            b.ninguno(f"pedir a la bandeja un buzón ajeno (c=…) no da nada a {clave}", por_ajena)
            b.comprueba(f"entre todas sus vistas, {clave} ve exactamente los mensajes de sus buzones ({len(permitidos[clave])})", vistos == permitidos[clave], f"sobran {sorted(vistos - permitidos[clave])[:5]}, faltan {sorted(permitidos[clave] - vistos)[:5]}")
            for cuenta in CUENTAS5:
                if cuenta not in ESPERADO[clave]:
                    r = mira(clave, Cliente(c, clave).get(f"/buzon?c={c.ids[cuenta]}"), f"/buzon?c={cuenta}")
                    b.comprueba(f"la página /buzon?c= del buzón {cuenta.split('@')[0]} no enseña nada a {clave}, ni el nombre del buzón", r.status in (200, 403, 404) and not filas_de(r.text) and f"title='{cuenta} ·" not in html.unescape(r.text) and (cuenta not in html.unescape(r.text) or cuenta in (ANA_P, CARLOS_P))
                                and not re.search(r"<h1>[^<]*(Ventas|Administración|Ana García|Carlos Mora|Atención general)", r.text), (r.status, re.findall(r"<h1>[^<]*</h1>", r.text)[:2]))
        b.comprueba("la propietaria y el administrador no ven el buzón personal de carlos", not (permitidos["ana"] | permitidos["bruno"]) & v.ids(CARLOS_P) and len(v.ids(CARLOS_P)) > 60)
        b.comprueba("carlos no ve el buzón personal de ana ni ningún buzón compartido", permitidos["carlos"] == v.ids(CARLOS_P))

        # ── buscar un texto que solo existe en un buzón ajeno ──
        for clave in personas:
            mal = []
            p = Cliente(c, clave, hilos=False)
            for n, cuenta in enumerate(CUENTAS5):
                for consulta in (dict(q=f"zzcuerpo{n}"), dict(q=f"zzasunto{n}"), dict(asunto=f"zzasunto{n}"), dict(de=f"zzremite{n}"), dict(q=f"zzcuerpo{n}", v="todos"), dict(q=f"zzasunto{n}", c=c.ids[cuenta]), dict(q=f"de:zzremite{n}")):
                    r, fs, total, _ = p.pagina(q(**consulta))
                    mira(clave, r, "/buzon/lista?" + q(**consulta))
                    if (len(fs) == 1 and total == 1) != (cuenta in ESPERADO[clave]) or len(fs) > 1:
                        mal.append((cuenta.split("@")[0], q(**consulta), len(fs)))
            b.ninguno(f"buscando los textos secretos, {clave} solo encuentra los de sus buzones (0 resultados para los ajenos)", mal, 35)

        # ── «Todo su correo» de una ficha ──
        for clave in personas:
            fuera, total_ct = [], 0
            for ficha in range(1, 11):
                for hilos in (True, False):
                    r, fs, _, _ = Cliente(c, clave, hilos).pagina(q(v="todos", ct=ficha))
                    encontrados = Cliente(c, clave, hilos).ids(q(v="todos", ct=ficha))
                    total_ct += len(encontrados)
                    if encontrados - permitidos[clave]:
                        fuera.append((ficha, sorted(encontrados - permitidos[clave])[:4]))
            b.ninguno(f"«Todo su correo» (ct=…) de las diez fichas no enseña a {clave} correo de buzones que no ve", fuera)
            if clave in ("ana", "carlos"):
                b.comprueba(f"«Todo su correo» sí enseña a {clave} el correo de las fichas en sus buzones", total_ct > 10, total_ct)
        marta = 1          # Marta Ferrer escribe a hola@ y también al buzón personal de carlos
        de_marta = {i for i, m in v.de_id.items() if m["from"]["a"] == "marta@cliente1.example" and m["folder"] not in ("spam", "trash", "drafts")}
        b.comprueba("hay correo de la misma ficha en un buzón compartido y en el personal de carlos", de_marta & v.ids(CARLOS_P) and de_marta & v.ids(HOLA))
        b.comprueba("ana, con «Todo su correo» de esa ficha, no ve lo que la clienta escribió al buzón personal de carlos", not Cliente(c, "ana", hilos=False).ids(q(v="todos", ct=marta)) & v.ids(CARLOS_P))
        b.comprueba("carlos, con «Todo su correo» de esa ficha, no ve lo que la clienta escribió al buzón compartido", not Cliente(c, "carlos", hilos=False).ids(q(v="todos", ct=marta)) - v.ids(CARLOS_P))

        # ── exportación ──
        for clave, puede in (("ana", True), ("bruno", True), ("carla", True), ("javi", False), ("carlos", False), ("laura", False)):
            p = Cliente(c, clave)
            for consulta in ("", "v=todos", "v=todos&q=zz", "v=spam", f"v=todos&c={c.ids[CARLOS_P]}", f"v=todos&c={c.ids[ADMIN]}", "v=todos&ct=1"):
                r = mira(clave, p.get("/buzon/exportar?" + consulta), "/buzon/exportar?" + consulta)
                if not puede:
                    b.comprueba(f"{clave} no tiene permiso de exportar: /buzon/exportar?{consulta} responde 403", negada(p, "/buzon/exportar?" + consulta, r), (r.status, len(r.raw)))
                    continue
                filas = list(csv.reader(io.StringIO(r.text.lstrip("\ufeff")), delimiter=";"))
                cuentas_csv = collections.Counter(f[1] for f in filas[1:])
                bien = r.status == 200 and filas and filas[0][:3] == ["Fecha", "Cuenta", "Carpeta"] and set(cuentas_csv) <= set(ESPERADO[clave]) and r.headers.get("content-disposition", "").startswith("attachment")
                b.comprueba(f"la exportación de {clave} (/buzon/exportar?{consulta}) solo contiene filas de sus buzones", bien, (r.status, dict(cuentas_csv)))
                if consulta == "v=todos":
                    esperadas = collections.Counter(m["cuenta"] for cuenta in ESPERADO[clave] for m in v.de_cuenta(cuenta) if m["folder"] not in ("spam", "trash", "drafts"))
                    b.comprueba(f"la exportación de «Todos» de {clave} trae todos sus mensajes, buzón por buzón", cuentas_csv == esperadas, (dict(cuentas_csv), dict(esperadas)))
                if consulta == "v=todos&q=zz":
                    asuntos = sorted(f[5] for f in filas[1:])
                    b.comprueba(f"la exportación de la búsqueda «zz» de {clave} trae sus canarios y ninguno ajeno", asuntos == sorted(f"Canario de aislamiento zzasunto{n}" for n, cuenta in enumerate(CUENTAS5) if cuenta in ESPERADO[clave]), asuntos)

        # ── acciones sobre mensajes ajenos: sin efecto y sin fuga ──
        dueno = {HOLA: "ana", VENTAS: "ana", ADMIN: "ana", ANA_P: "ana", CARLOS_P: "carlos"}

        def foto(cuenta):
            """Estado del canario de un buzón, visto por su dueño en la lista y en el simulador."""
            i = canario[cuenta]["crm"]
            fila = next((f for vista in ("todos", "spam", "papelera") for f in Cliente(c, dueno[cuenta], hilos=False).lista(q(v=vista, c=c.ids[cuenta]))[0] if f.id == i), None)
            sim = next(m for m in sincroniza(v.zocalo(cuenta), cuenta, window=0, limit=100, bodies=False)[0] if m["subject"] == canario[cuenta]["subject"])
            return (fila and (fila.noleido, fila.estrella, fila.categoria, re.sub(r"<time.*?</time>", "", sin_iconos(fila.bruto))), (sim["folder"], sim["unread"], sim["starred"]))

        antes = {cuenta: foto(cuenta) for cuenta in CUENTAS5}
        b.comprueba("antes de los ataques, los cinco canarios están sin leer, sin destacar y en la bandeja de entrada", all(x[0] and x[0][0] and not x[0][1] and x[1] == ("inbox", True, False) for x in antes.values()), {k: (x[0] and x[0][:2], x[1]) for k, x in antes.items()})
        ataques = [("bruno", VENTAS), ("bruno", CARLOS_P), ("bruno", ANA_P), ("carla", ADMIN), ("carla", ANA_P), ("carla", CARLOS_P), ("carlos", HOLA), ("carlos", ANA_P), ("ana", CARLOS_P), ("javi", ADMIN), ("javi", CARLOS_P), ("laura", HOLA), ("fede", HOLA)]
        operaciones = [dict(op="leido"), dict(op="destacar"), dict(op="archivar"), dict(op="papelera"), dict(op="spam"), dict(op="categoria", cat="factura"), dict(op="etiquetar", etiqueta="zzetiqueta"), dict(op="asignar", persona="{yo}"),
                       dict(op="noleido"), dict(op="nodestacar"), dict(op="recuperar"), dict(quitar="zzetiqueta"), dict(estrella="{i}:1"), dict(op="deshacer")]
        mal_accion, mal_crm, mal_otros, n_ataques = [], [], [], 0
        for clave, cuenta in ataques:
            i, p = canario[cuenta]["crm"], Cliente(c, clave)
            for operacion in operaciones:
                campos = {k: x.format(yo=p.who, i=i) for k, x in operacion.items()}
                for json_ in (False, True):
                    for galleta in (None, c.sessions.get(p.who, "") + "; " + SIN_HILOS):
                        r = mira(clave, insiste(lambda: c.post("/buzon/accion", [("ids", str(i)), ("volver", "/crm/buzon")] + list(campos.items()), who=p.who, cookie=galleta, headers={"accept": "application/json"} if json_ else None)), f"/buzon/accion {campos}")
                        n_ataques += 1
                        hecho = (json.loads(r.text).get("n", 0) if json_ and r.status == 200 and r.text.startswith("{") else 0)
                        if r.status not in (200, 303, 403, 404) or hecho or (r.status == 303 and re.search(r"aviso=[^&]*(1%20mensaje|1\+mensaje)", r.headers.get("location", "")) and campos.get("op") != "deshacer"):
                            mal_accion.append((clave, cuenta.split("@")[0], campos, r.status, r.text[:80], r.headers.get("location", "")[-60:]))
            for campos in (dict(op="vincular", ficha="1"), dict(op="desvincular"), dict(op="lead", nombre="Zznuevo Lead", empresa="Zzempresa"), dict(op="nota", texto="zznota escrita por quien no debe"),
                           dict(op="tarea", texto="zztarea", fecha="2027-01-15"), dict(op="oportunidad", oportunidad="zzoportunidad", importe="100"), dict(op="guardar", adjunto="1", proyecto="P-0008-001")):
                r = mira(clave, p.post("/buzon/crm", dict(campos, m=str(i), volver="/crm/buzon")), f"/buzon/crm {campos}")
                n_ataques += 1
                if r.status not in (403, 404):
                    mal_crm.append((clave, cuenta.split("@")[0], campos["op"], r.status, r.headers.get("location", "")[-60:]))
            for ruta, datos_ in ((f"/buzon/redactar?r={i}", None), (f"/buzon/redactar?rv={i}", None), (f"/buzon/redactar?r={i}&todos=1", None), ("/buzon/ia", dict(m=str(i), op="resumen")), ("/buzon/ia", dict(m=str(i), op="respuesta")),
                                 ("/buzon/borrador", dict(origen=str(i), tipo="reenvio", c=str(c.ids[cuenta]), para="fuera@pruebas.example", asunto="RV", cuerpo="x", n=uuid.uuid4().hex))):
                r = mira(clave, p.get(ruta) if datos_ is None else p.post(ruta, datos_), ruta)
                n_ataques += 1
                if r.status not in (403, 404) or any(x in r.text for x in MARCAS) or "content-disposition" in r.headers:
                    mal_otros.append((clave, ruta, r.status))
        despues = {cuenta: foto(cuenta) for cuenta in CUENTAS5}
        b.comprueba("se han lanzado cientos de acciones sobre mensajes ajenos", n_ataques > 700, n_ataques)
        b.ninguno("ninguna acción de /buzon/accion sobre un mensaje ajeno dice haber hecho algo", mal_accion, n_ataques)
        b.ninguno("toda acción de /buzon/crm sobre un mensaje ajeno se rechaza (403 o 404)", mal_crm)
        b.ninguno("responder, reenviar, guardar un borrador o pedir ayuda a la IA sobre un mensaje ajeno no enseña nada de él", mal_otros)
        for cuenta in CUENTAS5:
            b.comprueba(f"tras los ataques, el canario de {cuenta.split('@')[0]} sigue igual para su dueño (sin leer, sin destacar, sin categoría ni etiqueta nuevas, en su carpeta)", antes[cuenta][0] == despues[cuenta][0], (antes[cuenta][0] and antes[cuenta][0][:3], despues[cuenta][0] and despues[cuenta][0][:3]))
            b.comprueba(f"tras los ataques, el canario de {cuenta.split('@')[0]} sigue igual en el proveedor", antes[cuenta][1] == despues[cuenta][1] == ("inbox", True, False), despues[cuenta][1])
        contactos = c.como("ana").get("/contactos?q=Zznuevo")
        b.comprueba("ningún ataque ha creado una ficha con el remitente de un mensaje ajeno", contactos.status == 200 and "Zznuevo" not in re.sub(r"<input[^>]*>", "", contactos.text), contactos.status)
        # Una selección que mezcla un mensaje propio y uno ajeno solo toca el propio.
        propio, ajeno_ = canario[HOLA]["crm"], canario[VENTAS]["crm"]
        r = c.post("/buzon/accion", [("ids", str(propio)), ("ids", str(ajeno_)), ("op", "destacar")], who=login("bruno"), cookie=c.sessions[login("bruno")] + "; " + SIN_HILOS, headers={"accept": "application/json"})
        mixto = json.loads(r.text) if r.text.startswith("{") else {}
        estrellas = {f.id: f.estrella for f in Cliente(c, "ana", hilos=False).lista(q(v="todos", q="zzasunto"))[0]}
        b.comprueba("una selección con un mensaje propio y otro ajeno solo cambia el propio", mixto.get("n") == 1 and estrellas.get(propio) is True and estrellas.get(ajeno_) is False, (mixto, estrellas))
        c.post("/buzon/accion", [("ids", str(propio)), ("op", "nodestacar")], who=login("bruno"), cookie=c.sessions[login("bruno")] + "; " + SIN_HILOS)
        for clave, cuenta, esperado in (("bruno", CARLOS_P, 403), ("ana", CARLOS_P, 403), ("carlos", ANA_P, 403), ("carlos", HOLA, 403), ("carla", ADMIN, 403), ("javi", ANA_P, 403), ("laura", HOLA, 403), ("fede", HOLA, 403)):
            r = mira(clave, Cliente(c, clave).post("/buzon/sincronizar", dict(c=str(c.ids[cuenta]), volver="/crm/buzon")), "/buzon/sincronizar")
            b.comprueba(f"{clave} no puede lanzar la sincronización del buzón {cuenta.split('@')[0]}", r.status == esperado, r.status)

        # El autocompletado de destinatarios sale de las fichas y del equipo, nunca del correo de otros buzones.
        sugeridos = []
        for clave in personas:
            for n in range(5):
                r = mira(clave, Cliente(c, clave).get(f"/buzon/destinatarios?q=zzremite{n}"), "/buzon/destinatarios")
                if r.status == 200 and "zzremite" in r.text.lower():
                    sugeridos.append((clave, n, r.text[:80]))
        b.ninguno("el autocompletado de destinatarios no sugiere remitentes sacados de buzones ajenos", sugeridos)

        # ── recorrido exhaustivo: todos los mensajes × todas las rutas × todas las personas ──
        maximo = max(todos_ids)
        b.comprueba("los identificadores de mensaje son correlativos (se recorren todos)", todos_ids == list(range(1, maximo + 1)), (len(todos_ids), maximo))
        # El menú de la página de error lleva la cuenta de no leídos, que cambia mientras la misma persona abre lo suyo en otro hilo:
        # aquí se compara todo menos esa cifra, y al acabar, sin nada más en marcha, también con ella.
        sin_cuenta = lambda x: re.sub(rb"<b class=count aria-label='\d+ pendientes?'>\d+</b>", b"<b class=count></b>", x)
        def camina(clave, ruta):
            """Una persona pide una ruta para todos los mensajes que existen."""
            p, mios = Cliente(c, clave), permitidos.get(clave, set())
            fuera = dict(mal_ajeno=[], mal_propio=[], distinto=[], estados=collections.Counter(), n=0)
            nada = mira(clave, p.get(ruta.format(i=maximo + 1000)), ruta)        # un identificador que no existe
            if nada.status not in (403, 404) or any(x in nada.text for x in MARCAS):
                fuera["mal_ajeno"].append((ruta.format(i=maximo + 1000), nada.status, "inexistente"))
            for i in todos_ids:
                if i in mios and ruta not in ("/buzon/m/{i}?parcial=2", "/buzon/m/{i}/marco") and i % 6:
                    continue                                               # lo propio ya lo recorren los demás bloques: aquí, una muestra
                r = p.get(ruta.format(i=i))
                fuera["n"] += 1
                if i in mios:
                    fuera["estados"][(ruta, r.status)] += 1
                    if r.status >= 500 or (ruta in LECTURA and r.status != 200):
                        fuera["mal_propio"].append((ruta.format(i=i), r.status))
                    continue
                if r.status in (403, 404) and sin_cuenta(r.raw) == sin_cuenta(nada.raw) and r.status == nada.status and "content-disposition" not in r.headers:
                    continue                                               # idéntica a la de un mensaje que no existe: no dice nada
                if r.status not in (403, 404) or "content-disposition" in r.headers or any(x in r.text for x in MARCAS) or (len(v.de_id[i]["subject"]) > 14 and html.escape(v.de_id[i]["subject"], quote=False)[:60] in r.text):
                    fuera["mal_ajeno"].append((ruta.format(i=i), r.status, v.cuenta_de[i].split("@")[0]))
                else:
                    donde = next((k for k, (x, y) in enumerate(zip(sin_cuenta(r.raw), sin_cuenta(nada.raw))) if x != y), 0)
                    fuera["distinto"].append((ruta.format(i=i), r.status, nada.status, len(r.raw), len(nada.raw), sin_cuenta(r.raw)[max(0, donde - 80):donde + 20]))
                mira(clave, r, ruta.format(i=i))
            return fuera

        total_peticiones = 0
        with concurrent.futures.ThreadPoolExecutor(8) as hilos_:
            tareas = {(clave, ruta): hilos_.submit(camina, clave, ruta) for clave in personas + sin_acceso for ruta in RUTAS_MENSAJE}
            resultados = {k: t.result() for k, t in tareas.items()}
        for clave in personas + sin_acceso:
            mios = permitidos.get(clave, set())
            suyos = [resultados[(clave, ruta)] for ruta in RUTAS_MENSAJE]
            mal_ajeno, mal_propio, distinto = ([x for r_ in suyos for x in r_[k]] for k in ("mal_ajeno", "mal_propio", "distinto"))
            estados = sum((r_["estados"] for r_ in suyos), collections.Counter())
            total_peticiones += sum(r_["n"] for r_ in suyos)
            ajenos_n = len(todos_ids) - len(mios)
            b.ninguno(f"{clave} no puede abrir por ninguna de las 12 rutas ninguno de los {ajenos_n} mensajes de buzones que no ve (403 o 404, sin contenido)", mal_ajeno, ajenos_n * len(RUTAS_MENSAJE))
            b.ninguno(f"para {clave}, un mensaje ajeno es indistinguible de uno que no existe (misma respuesta, byte a byte)", distinto, ajenos_n * len(RUTAS_MENSAJE))
            if mios:
                b.ninguno(f"{clave} sí abre los mensajes de sus buzones por las rutas de lectura", mal_propio)
                b.comprueba(f"{clave} ha abierto de verdad sus mensajes (control de que el recorrido no pasa por vacío)", sum(n for (ruta, estado), n in estados.items() if estado == 200) > 150, dict(estados))
        b.nota(f"recorrido exhaustivo: {total_peticiones} peticiones ({len(todos_ids)} mensajes × {len(RUTAS_MENSAJE)} rutas × {len(personas + sin_acceso)} personas; de lo propio, una muestra)")

        # ── los secretos de cada buzón por las rutas directas de su canario ──
        for clave in personas + sin_acceso:
            for n, cuenta in enumerate(CUENTAS5):
                i = canario[cuenta]["crm"]
                respuestas = {ruta: mira(clave, Cliente(c, clave).get(ruta.format(i=i)), ruta.format(i=i)) for ruta in RUTAS_MENSAJE}
                if cuenta in ESPERADO.get(clave, []):
                    b.comprueba(f"{clave} lee el canario de su buzón {cuenta.split('@')[0]}: texto, adjunto e imagen incrustada", respuestas["/buzon/m/{i}/marco"].status == 200 and f"zzcuerpo{n}" in respuestas["/buzon/m/{i}/marco"].text
                                and respuestas["/buzon/m/{i}/a/1?ver=1"].status == 200 and f"zzcontenido{n}" in respuestas["/buzon/m/{i}/a/1?ver=1"].text and respuestas["/buzon/m/{i}/i/0"].headers.get("content-type") == "image/png",
                                {ruta: r.status for ruta, r in respuestas.items()})
        for clave in personas + sin_acceso:
            p, distinto, vistos = Cliente(c, clave), [], [i for i in todos_ids if i not in permitidos.get(clave, set())][::23]
            for ruta in RUTAS_MENSAJE:
                nada = p.get(ruta.format(i=maximo + 1000))
                distinto += [(ruta.format(i=i), r.status, nada.status) for i in vistos for r in [mira(clave, p.get(ruta.format(i=i)), ruta)] if (r.status, r.raw) != (nada.status, nada.raw)]
            b.ninguno(f"para {clave}, con la bandeja quieta, la respuesta de un mensaje ajeno es la de uno que no existe, byte a byte y con la cuenta de no leídos", distinto, len(vistos) * len(RUTAS_MENSAJE))
        for clave in personas + sin_acceso:
            b.ninguno(f"ninguna respuesta recibida por {clave} en todo el bloque contiene un secreto de un buzón ajeno (asunto, texto, remitente, adjunto)", fugas[clave])

        # ── identificadores que no existen o no son números ──
        raros = ["0", str(maximo + 1), "999999999", "9223372036854775807", "18446744073709551615", "18446744073709551616", "99999999999999999999999", "-1", "abc", "1e3", "0x10", "1.0", "%00", "1%20", "1;2", "%2e%2e", "١٢٣"]
        for clave in ("ana", "carlos", "laura", "fede"):
            mal, n = [], 0
            for ruta in RUTAS_MENSAJE:
                for i in raros:
                    r = Cliente(c, clave).get(ruta.format(i=urllib.parse.quote(i, safe="%;")))
                    n += 1
                    if clave in ("fede", "laura"):          # sin acceso al correo: se le niega antes de mirar el identificador
                        bien = r.status in (400, 403, 404)
                    elif i.isascii() and i.isdigit() and int(i) < 2 ** 64:
                        bien = r.status == 404
                    else:
                        bien = r.status in (400, 404)
                    if ruta == "/buzon?m={i}" and i == "0" and clave not in ("fede", "laura"):
                        bien = r.status == 200                     # m=0 es «ningún mensaje abierto»: la bandeja sin más
                    if not bien or any(x in r.text for x in MARCAS):
                        mal.append((ruta.format(i=i), r.status))
            b.ninguno(f"con identificadores inexistentes, negativos, enormes o no numéricos, {clave} recibe 404 (o 400 si no es un número), nunca contenido ni error interno", mal, n)


# ─────────────────────────────────────── ejecución ───────────────────────────────────────
def main():
    filtro = sys.argv[1] if len(sys.argv) > 1 else ""
    elegidos = [(n, f) for n, f in BLOQUES if filtro in n]
    if not elegidos:
        print(f"Ningún bloque coincide con «{filtro}». Bloques: " + ", ".join(n for n, _ in BLOQUES))
        return 2
    bien = mal = 0
    inicio = time.time()
    for nombre, f in elegidos:
        b, t = Bloque(nombre), time.time()
        try:
            f(b)
        except Exception as e:
            # Un error de la propia prueba también cuenta como fallo: se enseña dónde ha sido.
            aqui = [f"línea {x.lineno}: {x.line}" for x in traceback.extract_tb(e.__traceback__) if x.filename == __file__ or x.filename.endswith("prueba_lectura.py")]
            b.comprueba("el bloque termina sin errores de la propia prueba", False, f"{type(e).__name__}: {e} · " + " ← ".join(reversed(aqui[-3:])))
        seg = time.time() - t
        if b.fallos:
            print(f"FALLO {nombre} · {b.bien} correctas, {len(b.fallos)} fallidas · {seg:.1f} s")
            for n, d in b.fallos:
                print(f"      ✗ {n}" + (f"\n          {d}" if d else ""))
        else:
            print(f"ok    {nombre} · {b.bien} comprobaciones · {seg:.1f} s")
        for n in b.notas:
            print(f"      nota: {n}")
        sys.stdout.flush()
        bien, mal = bien + b.bien, mal + len(b.fallos)
    print(f"{'FALLOS' if mal else 'CORRECTO'}: {bien} comprobaciones correctas, {mal} fallidas · {time.time() - inicio:.0f} s")
    return 1 if mal else 0


if __name__ == "__main__":
    sys.exit(main())
