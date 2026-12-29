"""Bloque 26 · Los avisos en el móvil son de cada persona, y solo dicen que hay algo de lo que ya ve.

Cada perfil activa, cambia, prueba y retira su dispositivo, y no ve ni toca los de otra persona. El
operario que manda los avisos es de mentira: apunta qué se le pide, para qué dispositivo y de qué clase.
El CRM mira si hay novedades cada 90 segundos; aquí se adelanta su reloj.
"""
import hashlib, threading

from marco import *

RUTA = "/ajustes/iphone"
APPLE, GOOGLE, MOZILLA = "https://web.push.apple.com/", "https://fcm.googleapis.com/fcm/send/", "https://updates.push.services.mozilla.com/wpush/v2/"
CONTACTOS, CORREO, SEGUIMIENTOS = 0, 1, 2
# Cualquier dirección que no sea de un servicio de avisos permitiría usar el servidor para llamar a otro sitio.
CLAVE = "dEmO_123-abc:APA91bExample"
TRAMPAS = [
    "http://fcm.googleapis.com/fcm/send/" + CLAVE, "https://fcm.googleapis.com:443/fcm/send/" + CLAVE, "https://fcm.googleapis.com:22/wp/" + CLAVE, "https://ana@fcm.googleapis.com/fcm/send/" + CLAVE, "https://ana:x@web.push.apple.com/" + CLAVE,
    "https://fcm.googleapis.com@127.0.0.1/fcm/send/" + CLAVE, "https://fcm.googleapis.com.example.com/fcm/send/" + CLAVE, "https://otro.fcm.googleapis.com/fcm/send/" + CLAVE, "https://storage.googleapis.com/fcm/send/" + CLAVE, "https://FCM.googleapis.com/fcm/send/" + CLAVE,
    "https://fcm.googleapis.com/v1/projects/demo/messages:send", "https://fcm.googleapis.com/fcm/send/", "https://fcm.googleapis.com/fcm/send/../../v1/" + CLAVE, "https://fcm.googleapis.com/fcm/send/" + CLAVE + "?url=https://example.com", "https://fcm.googleapis.com/fcm/send/" + CLAVE + "#a", "https://fcm.googleapis.com/fcm/send/" + CLAVE + "\\@example.com",
    "https://updates.push.services.mozilla.com/wpush/v3/" + CLAVE, "https://updates.push.services.mozilla.com:8443/wpush/v2/" + CLAVE, "https://push.services.mozilla.com/wpush/v2/" + CLAVE, "https://updates.push.services.mozilla.com.example.com/wpush/v2/" + CLAVE, "https://web.push.apple.com.example.com/" + CLAVE, "https://web.push.apple.com:443/" + CLAVE,
    "https://127.0.0.1/fcm/send/" + CLAVE, "https://localhost/" + CLAVE, "https://[::1]/wp/" + CLAVE, "https://169.254.169.254/latest/meta-data/", "file:///etc/passwd", "//fcm.googleapis.com/wp/" + CLAVE, "fcm.googleapis.com/wp/" + CLAVE, " https://web.push.apple.com/" + CLAVE, "", None, 7, ["https://web.push.apple.com/" + CLAVE],
]


def suscripcion(nombre, servicio=APPLE, endpoint=None):
    """Lo que da el navegador al activar los avisos: adónde mandarlos y con qué claves."""
    enc = lambda n: base64.urlsafe_b64encode((hashlib.sha256(nombre.encode()).digest() * 3)[:n]).decode().rstrip("=")
    return dict(endpoint=servicio + "dispositivo-de-prueba-" + nombre if endpoint is None else endpoint, keys=dict(auth=enc(16), p256dh=enc(65)))


class Moviles:
    """Los dispositivos de la empresa y el operario de mentira que les manda los avisos."""

    def __init__(self, c):
        self.c, self.recibido, self.contesta = c, [], {}
        ruta = c.dir + "/push.sock"
        pathlib.Path(ruta).unlink(missing_ok=True)
        s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        s.bind(ruta)
        s.listen(16)

        def atiende():
            while True:
                x, _ = s.accept()
                datos = b""
                while trozo := x.recv(65536):
                    datos += trozo
                sub, clase = json.loads(datos)
                nombre = sub["endpoint"].split("dispositivo-de-prueba-")[-1]
                self.recibido.append((nombre, clase, datos))
                x.sendall(str(self.contesta.get(nombre, 201)).encode())
                x.close()

        threading.Thread(target=atiende, daemon=True).start()

    def pide(self, who, op, nombre=None, temas=(True, True, True), mio=None, sub=None, **kw):
        cuerpo = dict(op=op, topics=list(temas), sub=sub or suscripcion(nombre or who))
        if mio is not None:
            cuerpo["mine"] = mio
        return self.c.req("POST", RUTA, body=json.dumps(cuerpo), ctype="application/json", who=login(who) if "@" not in who else who, **kw)

    def activo(self, who, nombre=None):
        """Los temas que tiene activados y si son solo de lo suyo. Nada, si no está activado.
        El cuarto, WhatsApp, se prueba en su bloque."""
        r = self.pide(who, "status", nombre)
        assert r.status == 200, (who, r.status)
        d = json.loads(r.text)
        return (d["topics"][:3], d["mine"]) if d["active"] else None

    def pasa(self, despertar=lambda c: c.como("ana").get("/")):
        """Pasan los 90 segundos. Devuelve qué aviso le ha llegado a cada dispositivo."""
        self.recibido.clear()
        self.c.adelantar(sesiones=95)
        # El programa dormía: una petición hace que mire la hora.
        for _ in range(4):
            despertar(self.c)
            time.sleep(0.4)
        return {n: [k for m, k, _ in self.recibido if m == n] for n, *_ in self.recibido}


def ofrecidos(pagina):
    """Las casillas que tiene la pantalla y si deja elegir entre lo suyo y todo."""
    return [int(x) for x in re.findall(r"name=tema value=(\d)", pagina)], "name=alcance value=mio" in pagina


def pantalla(b, c, cat):
    """Cada perfil llega, y solo se le ofrece lo que ve."""
    mal, sin_enlace, propios = [], [], {}
    for quien, *_, rol, _, _, _ in EQUIPO:
        celdas = cat.rol("comercial" if rol.startswith("@") else rol)
        ve = lambda m: celdas.get((m, "ver"), 0)
        fichas = ve("leads") or ve("contactos")
        bandeja = ve(cat.modulos["Buzon"]) or ve(cat.modulos["BuzonPersonal"])
        envia = any(cat.puede(celdas, cat.modulos[x], "enviar") for x in ("Correo", "CorreoRespuestas", "CorreoReenvios"))
        espera = [n for n, si in enumerate((fichas, bandeja or envia, fichas and ve("seguimientos"))) if si]
        ancho = max(ve(m) for m in ("leads", "contactos", "seguimientos", "buzon")) > cat.niveles["SHARED"]
        r = c.como(quien).get(RUTA)
        propios[quien] = ofrecidos(r.text)
        # Sin bandeja, el único correo del que se le habla es el que ha enviado y no llega.
        dice = ["Correo recibido y correos tuyos que no llegan" in r.text, "> Correos tuyos que no llegan" in r.text]
        if r.status != 200 or propios[quien] != (espera, ancho and bool(espera)) or dice != [bool(bandeja), bool(envia and not bandeja)]:
            mal.append((quien, r.status, propios[quien], (espera, ancho), dice))
        for donde in ("/", "/cuenta"):
            t = c.como(quien).get("" if donde == "/" else donde).text
            lateral, movil = t.split("<main")[0], t.split("</main>")[-1]
            sitios = [lateral, movil] + ([re.search(r"<main.*?</main>", t, re.S)[0]] if donde == "/cuenta" else [])
            if not all("href='/crm/ajustes/iphone'" in x for x in sitios):
                sin_enlace.append((quien, donde))
    b.igual("Los trece perfiles abren «App y avisos», y cada uno ve solo las casillas de lo que alcanza", mal, [])
    b.igual("Se llega desde el menú del ordenador, el del móvil y «Mi cuenta» con cualquier perfil", sin_enlace, [])
    b.igual("Un comercial no elige entre lo suyo y todo, porque solo ve lo suyo; una directora comercial, sí", (propios["carlos"][1], propios["carla"][1]), (False, True))
    t = principal(c.como("ines").get(RUTA).text)
    b.contiene("A quien no ve contactos, seguimientos ni correo se le dice que no hay nada de lo que avisarle", t, "no hay nada de lo que avisarte")
    t = principal(c.como("carlos").get(RUTA).text)
    b.contiene("Explica cómo se instala en cada sitio", t, "En un iPhone o un iPad", "En un móvil Android", "En un ordenador", "la conexión a tu CRM activa")
    b.sin("sin pedir un programa concreto para conectarse", t, "Tailscale")


def lo_suyo(b, c, m):
    """Activar, cambiar, probar y retirar el dispositivo propio, sin llegar a los demás."""
    b.estado("Un comercial activa los avisos en su móvil", m.pide("carlos", "save"), 200)
    b.igual("y queda activado", m.activo("carlos"), ([True] * 3, False))
    b.estado("Facturación, que no lleva seguimientos, los activa pidiéndolo todo", m.pide("fede", "save"), 200)
    b.igual("y se guarda sin lo que no ve", m.activo("fede"), ([n in ofrecidos(c.como("fede").get(RUTA).text)[0] for n in range(3)], False))
    m.pide("fede", "remove")
    b.estado("Cambia lo que quiere recibir", m.pide("carlos", "save", temas=(False, False, True), mio=True), 200)
    b.igual("y queda cambiado; «solo lo mío» no se guarda a quien no ve más que lo suyo", m.activo("carlos"), ([False, False, True], False))
    m.recibido.clear()
    b.estado("Prueba el aviso", m.pide("carlos", "test"), 200)
    b.igual("y sale uno, para su móvil", [(n, k) for n, k, _ in m.recibido], [("carlos", "test")])
    b.ok("Al operario solo le llega el dispositivo y la clase de aviso", json.loads(m.recibido[0][2]) == [suscripcion("carlos"), "test"], m.recibido)
    m.contesta["carlos"] = 500
    b.estado("Si el servicio de avisos falla, se le dice", m.pide("carlos", "test"), 502)
    m.contesta["carlos"] = 410
    b.estado("y si ya no reconoce el móvil, también", m.pide("carlos", "test"), 410)
    m.contesta.clear()
    b.igual("Dejar todas las casillas vacías, o solo la de algo que no ve, no vale", [m.pide(q, "save", temas=t).status for q, t in (("carlos", (False,) * 3), ("fede", (False, False, True)))], [400, 400])
    b.igual("Quien no ve nada de lo que se avisa no puede activarlos", (m.pide("ines", "save").status, m.activo("ines")), (400, None))

    # Lo de otra persona.
    cuenta = lambda quien: re.search(r"Tus dispositivos registrados · (\d+)", principal(c.como(quien).get(RUTA).text))[1]
    b.igual("Laura no ve el móvil de Carlos: ni en la pantalla ni preguntando por él", (cuenta("carlos"), cuenta("laura"), m.activo("laura", "carlos")), ("1", "0", None))
    m.recibido.clear()
    b.igual("ni puede probarlo", (m.pide("laura", "test", "carlos").status, m.recibido), (400, []))
    b.estado("Retirarlo no hace nada", m.pide("laura", "remove", "carlos"), 200)
    b.igual("y Carlos lo conserva", m.activo("carlos"), ([False, False, True], False))
    falso = dict(suscripcion("carlos"), keys=suscripcion("otras-claves")["keys"])
    b.igual("Quien solo sabe la dirección del móvil no se lo quita: no tiene sus claves", (m.pide("laura", "save", sub=falso).status, m.activo("carlos")), (200, ([False, False, True], False)))
    m.pide("laura", "remove", sub=falso)
    b.estado("Un móvil compartido avisa a quien lo activó el último", m.pide("laura", "save", "carlos"), 200)
    b.igual("y a nadie más", (m.activo("carlos"), m.activo("laura", "carlos")), (None, ([True] * 3, False)))
    b.estado("Laura lo retira", m.pide("laura", "remove", "carlos"), 200)
    b.igual("y ya no está", (m.activo("laura", "carlos"), cuenta("laura")), (None, "0"))
    b.igual("Hasta ocho dispositivos por persona", [m.pide("oscar", "save", f"oscar{i}").status for i in range(9)], [200] * 8 + [409])
    for i in range(8):
        m.pide("oscar", "remove", f"oscar{i}")


def servicios(b, c, m):
    b.igual("Se admiten los servicios de Apple, de Google y de Mozilla", [m.pide("nora", "save", sub=suscripcion("nora", s)).status for s in (APPLE, GOOGLE, GOOGLE.replace("fcm/send", "wp"), MOZILLA, MOZILLA.replace("v2", "v1"))], [200] * 5)
    for s in (APPLE, GOOGLE, GOOGLE.replace("fcm/send", "wp"), MOZILLA, MOZILLA.replace("v2", "v1")):
        m.pide("nora", "remove", sub=suscripcion("nora", s))
    m.recibido.clear()
    coladas = [(op, t) for t in TRAMPAS for op in ("save", "test", "status") if m.pide("nora", op, sub=suscripcion("nora", endpoint=t) | {"endpoint": t}).status != 400]
    b.ok(f"Ninguna de las {len(TRAMPAS)} direcciones trampa vale, ni para guardar ni para probar", not coladas and not m.recibido, (coladas, m.recibido))
    buena = suscripcion("nora", GOOGLE)
    malas = [dict(buena, keys=k) for k in ({}, dict(auth="corta", p256dh=buena["keys"]["p256dh"]), dict(auth=buena["keys"]["auth"], p256dh="x" * 200))]
    b.igual("ni unas claves mal hechas", [m.pide("nora", "save", sub=s).status for s in malas], [400] * 3)


def quien_no(b, c, m):
    """Sin sesión, sin cuenta activa o con los ojos de otra persona."""
    b.ok("Sin sesión no se entra", c.get(RUTA, who=login("carlos"), cookie="").status in (303, 401, 403) and m.pide("carlos", "save", cookie="").status in (303, 401, 403))
    b.igual("Quien no es del equipo, tampoco", (c.get(RUTA, who="nadie@otra.example").status, m.pide("nadie@otra.example", "save").status), (403, 403))
    b.estado("Desde otra web no se puede activar", m.pide("carlos", "save", origin="https://otra.example"), 403)
    vista = {"cookie": c.sessions[OWNER] + f"; pul_vista=u{c.ids['carlos']}"}
    b.igual("En la vista previa no se ven ni se cambian los avisos de esa persona", (c.get(RUTA, who=OWNER, headers=vista).status, m.pide("ana", "save", "vista", headers=vista).status, m.activo("carlos", "vista"), m.activo("ana", "vista")), (403, 403, None, None))
    b.sin("ni se ofrece el enlace", c.get("", who=OWNER, headers=vista), "/crm/ajustes/iphone")


def llegan(b, c, m):
    """Qué le llega a cada uno."""
    # Los avisos sin hora salen a las 09:00: de madrugada, los de los datos de muestra llegarían a media prueba.
    c.adelantar(fechas=max(0, 10 * 3600 - (time.localtime().tm_hour * 3600)))
    ana = c.como("ana")
    alta = lambda quien, nombre: int(c.como(quien).post("/guardar", dict(op="alta", id=0, name=nombre, email=nombre.lower() + "@secreto.example")).location.split("/")[-1])
    for quien, nombre, mio in (("ana", "ana-todo", False), ("ana", "ana-mio", True), ("carla", "carla", None), ("carlos", "carlos", None), ("laura", "laura", None), ("javi", "javi", None), ("nora", "nora", None)):
        b.estado(f"Se activa «{nombre}»", m.pide(quien, "save", nombre, mio=mio), 200)
    b.igual("Lo elegido se conserva; quien no elige recibe todo lo que ve", [m.activo("ana", x)[1] for x in ("ana-todo", "ana-mio")] + [m.activo("carla")[1]], [False, True, False])
    b.igual("Nada más activarlos no llega nada: solo cuenta lo que pase después", m.pasa(), {})

    # Un lead de Laura, y un seguimiento de hoy en un cliente de Carlos. Javi no ve los leads.
    lead = alta("laura", "Reservadisimo")
    b.estado("Se programa un seguimiento", ana.post("/guardar", dict(op="tarea", id=1, text="Llamar a Reservadisimo", date=dia(0))), 303)
    r = m.pasa()
    todos = {"ana-todo": ["mixed"], "carla": ["mixed"], "nora": ["mixed"]}
    b.igual("El lead de Laura avisa a Laura y a quien ve toda la empresa; el seguimiento, a Carlos y a quien ve los de los clientes", r, todos | {"laura": ["contact"], "carlos": ["task"], "javi": ["task"]})
    b.ok("Ningún aviso lleva datos", not any(x in d for *_, d in m.recibido for x in (b"eservad", b"secreto", b"Llamar", D.encode())), m.recibido)
    b.igual("Avisado una vez, no se repite", m.pasa(), {})

    # Cambia de manos y de fase.
    ana.post("/guardar", dict(op="asignar", id=lead, name=login("carlos")))
    b.igual("Al pasarle la ficha a Carlos se entera Carlos, y Laura no sabe más de ella", m.pasa(), {"carlos": ["contact"]})
    ana.post("/guardar", dict(op="fase", id=lead, stage="Cliente"))
    b.igual("Ya es cliente: lo saben quien lo lleva y quien ve los clientes", m.pasa(), {"carlos": ["contact"], "ana-todo": ["contact"], "carla": ["contact"], "javi": ["contact"], "nora": ["contact"]})
    ana.post("/guardar", dict(op="asignar", id=lead, name=OWNER))
    b.igual("Con «solo lo mío», a la propietaria se le avisa cuando pasa a llevarlo ella", m.pasa(), {"ana-mio": ["contact"]})
    m.pide("carla", "save", mio=True)
    alta("ana", "Otra")
    b.igual("Quien cambia a «solo lo mío» deja de recibir lo de los demás", m.pasa(), {k: ["contact"] for k in ("ana-todo", "nora")})

    # Un fallo es de quien lo tiene.
    m.contesta["laura"] = 500
    alta("laura", "Tercera")
    m.pasa()
    falla = lambda quien: "No se pudo enviar el último aviso" in c.como(quien).get(RUTA).text
    b.igual("Si a Laura no le llega, se le dice a ella y a nadie más", {q: falla(q) for q in ("laura", "ana", "carlos")}, {"laura": True, "ana": False, "carlos": False})
    m.contesta.clear()
    b.igual("y se vuelve a intentar", m.pasa(), {"laura": ["contact"]})
    b.ok("Entonces deja de decirse", not falla("laura"))
    m.contesta["nora"] = 410
    alta("ana", "Cuarta")
    m.pasa()
    b.igual("Un dispositivo que el servicio ya no reconoce se olvida", (m.activo("nora"), bool(m.activo("ana", "ana-todo"))), (None, True))
    m.contesta.clear()

    # Quien pierde el acceso.
    ana.post(US, dict(op="suspender", id=c.ids["laura"]))
    b.igual("Suspendida, Laura no puede abrir la pantalla ni activar nada", (c.como("laura").get(RUTA).status, m.pide("laura", "save").status), (403, 403))
    ana.post("/guardar", dict(op="nota", id=2, text="Nada"))
    ana.post("/guardar", dict(op="tarea", id=2, text="Avisar", date=dia(0)))
    b.ok("y a su móvil no le llega nada", "laura" not in m.pasa())
    ana.post(US, dict(op="reactivar", id=c.ids["laura"], codigo=c.codigo("ana")))
    # Su móvil se olvidó al suspenderla: que al volver hay que activarlo otra vez lo mira el bloque 7.
    b.igual("Mientras no acepta su enlace nuevo, tampoco puede: se le manda a la pantalla de entrada", (c.usuario("laura")["status"], c.get(RUTA, who=login("laura"), cookie="").status, m.pide("laura", "save").status), ("pending", 303, 403))
    # Con otro perfil llega lo que ve ahora.
    r = personales(c, "ana", "javi", [("p.contactos.ver", "0"), ("codigo", c.codigo("ana"))])
    b.igual("Javi pasa a un perfil sin clientes", (r.status, c.como("javi").get("/contactos").status), (303, 403))
    ana.post("/guardar", dict(op="fase", id=alta("ana", "Quinta"), stage="Cliente"))
    r = m.pasa()
    b.ok("y deja de recibir avisos de clientes, sin tocar nada", "ana-todo" in r and "javi" not in r and m.activo("javi") is not None, (r, m.activo("javi")))

    # Un seguimiento que se pasa.
    if c.archivo_reloj:
        m.pasa()
        manana = time.localtime(time.time() + c.real + 86400)
        c.adelantar(fechas=86400 - manana.tm_hour * 3600 + 10 * 3600)
        r = m.pasa()
        b.igual("Al día siguiente se avisa a quien no lo hizo", r.get("carlos"), ["task"])
        b.igual("una vez", m.pasa().get("carlos"), None)


def correo(b):
    """Con la bandeja en marcha: el buzón compartido lo ven Ana y Javi; Carlos solo tiene el suyo y Laura, ninguno."""
    from bloque_correo_ajeno import HOLA, Buzones
    from prueba_envio import entrega, pide

    with Buzones() as c:
        c.preparar()
        cuentas, c.ids = c.ids, {k: v["id"] for k, v in c.datos["usuarios"].items()}
        m = Moviles(c)
        m.pasa = lambda: (m.recibido.clear(), time.sleep(100), {n: [k for x, k, _ in m.recibido if x == n] for n, *_ in m.recibido})[2]
        def cifras():
            menu = {q: pide(c, "GET", "/buzon", who=q).text for q in ("ana", "javi")}
            una = lambda t, v: int(m[1]) if (m := re.search(rf"<span>{v}</span>\s*<b class=mnum>(\d+)<", t)) else 0
            return {q: (una(t, "Sin vincular"), una(t, "Pendientes de respuesta")) for q, t in menu.items()}

        t = lambda quien: ofrecidos(pide(c, "GET", RUTA, who=quien).text)[0]
        b.igual("La casilla del correo, a quien tiene bandeja y a quien envía desde las fichas", (t("ana"), t("javi"), t("carlos"), t("laura"), t("ines")), ([0, 1, 2],) * 4 + ([],))
        textos = [principal(pide(c, "GET", RUTA, who=q).text) for q in ("ana", "laura")]
        b.ok("Al que solo envía se le dice que son los suyos que no llegan", "Correo recibido" in textos[0] and "Correo recibido" not in textos[1] and "Correos tuyos que no llegan" in textos[1], textos[1])
        lead = c.como("ana").post("/guardar", dict(op="alta", name="Lead Oculto", email="lead@oculto.example")).status
        for quien, nombre, mio in (("ana", "ana-todo", False), ("ana", "ana-mio", True), ("javi", "javi", False), ("carlos", "carlos", False)):
            m.pide(quien, "save", nombre, temas=(False, True, False), mio=mio)
        # Javi ve el buzón entero, pero no los leads. Solo quiere saber de quien tiene ficha.
        pide(c, "POST", "/buzon/preferencias", [("op", "avisos"), ("aviso", "clientes")], who="javi")
        entrega(c, HOLA, "ZQ del lead", ("Lead Oculto", "lead@oculto.example"), texto="Hola, os escribo por lo del otro día.")
        c.sincronizar(cuentas[HOLA])
        enlazado = c.mensaje("ZQ del lead").get("contact")
        r = m.pasa()
        b.ok("El correo de un lead avisa a quien ve el lead, no a quien solo ve el buzón: sería decirle que tiene ficha", lead == 303 and bool(enlazado) and r.get("ana-todo") == ["mail"] and "javi" not in r and "carlos" not in r, (enlazado, r))
        entrega(c, HOLA, "ZQ del cliente", ("Marta", "marta@cliente1.example"), texto="Hola, una pregunta.")
        c.sincronizar(cuentas[HOLA])
        r = m.pasa()
        b.igual("El de un cliente, a los dos; ni a quien pidió solo lo suyo ni a quien no entra en ese buzón", {k: v for k, v in r.items()}, {"ana-todo": ["mail"], "javi": ["mail"]})
        b.ok("y no lleva remitente ni asunto", not any(x in d for *_, d in m.recibido for x in (b"ZQ", b"Marta", b"cliente1")), m.recibido)
        # Los filtros de la bandeja, igual: para quien no ve la ficha, ese correo es de alguien sin ficha.
        vistas = ("leads", "clientes", "sinvincular", "respuesta")
        sale = lambda quien, asunto: {v for v in vistas if asunto in pide(c, "GET", "/buzon?v=" + v, who=quien).text}
        b.igual("En la bandeja, el correo de un lead está entre los leads para quien lo ve y sin vincular para quien no", (sale("ana", "ZQ del lead"), sale("javi", "ZQ del lead")), ({"leads", "respuesta"}, {"sinvincular"}))
        b.igual("y el de un cliente que ven los dos, en el mismo sitio", (sale("ana", "ZQ del cliente"), sale("javi", "ZQ del cliente")), ({"clientes", "respuesta"},) * 2)
        antes = cifras()
        entrega(c, HOLA, "ZQ otra vez el lead", ("Lead Oculto", "lead@oculto.example"), texto="Hola de nuevo.")
        c.sincronizar(cuentas[HOLA])
        suben = {q: tuple(y - x for x, y in zip(antes[q], n)) for q, n in cifras().items()}
        b.igual("Las cifras del menú dicen lo mismo: sin vincular y pendientes de respuesta", suben, {"ana": (0, 1), "javi": (1, 0)})


def ejecutar(b):
    with Empresa() as c:
        m = Moviles(c)
        pantalla(b, c, Catalogo())
        lo_suyo(b, c, m)
        servicios(b, c, m)
        quien_no(b, c, m)
        if hay_reloj():
            llegan(b, c, m)
        else:
            b.omitir("Qué avisos le llegan a cada persona", "no hay compilador de C para el reloj de pruebas")
    correo(b)
