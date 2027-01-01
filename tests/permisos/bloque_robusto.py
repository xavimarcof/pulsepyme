"""Bloque 34 · Lo que pasa cuando las cosas no van como se espera.

Dos toques seguidos, dos pestañas con la misma ficha, una conexión que se corta a mitad, una importación que se
deshace cuando ya han escrito, una cita que se arrastra al cabo de un mes. En todos los casos se mira lo mismo:
que no se pierda nada, que no se repita y que nadie acabe viendo lo de otro."""
import datetime
import email

import bloque_google as google
from crm import Asistente
from marco import *
from meta_falso import CLAVE, CUENTA, SECRETO, TELEFONO, Meta, firma

GR = EQ + "/grupos"
HOOK = "/crm/hooks/whatsapp"


def campos(pagina, op):
    """Lo que lleva escrito el formulario de esa operación, tal como lo mandaría el navegador."""
    for f in re.findall(r"<form method=post action=/crm/guardar>.*?</form>", pagina, re.S):
        if f"name=op value={op}>" not in f:
            continue
        d = {}
        for n, a, b_, c_ in re.findall(r"<input[^>]*?name=(\w+)[^>]*?value=(?:\"([^\"]*)\"|'([^']*)'|([^\s\"'>]+))", f):
            d[n] = html.unescape(a or b_ or c_)
        for n, v in re.findall(r"<textarea name=(\w+)[^>]*>(.*?)</textarea>", f, re.S):
            d[n] = html.unescape(v)
        return d
    raise AssertionError(f"no está el formulario «{op}»")


def dos_veces(b, c, ana):
    """Dos toques, y dos pestañas."""
    pon = lambda **d: ana.post("/guardar", d)
    r = [pon(op="alta", name="Rosa Doble", email="", phone="", company="") for _ in range(2)]
    n = int(re.search(r"/f/(\d+)", r[0].location)[1])
    b.igual("Dos toques en «Guardar» dan de alta a una persona, y los dos acaban en su ficha", (r[0].location, sum(f["name"] == "Rosa Doble" for f in c.estado()["contacts"])), (r[1].location, 1))
    ficha = lambda: c.ficha(n)
    r = [pon(op="presupuesto", id=n, text="Web", qty=1, price="10,01", rate=21) for _ in range(2)]
    b.igual("Dos toques al crear un presupuesto hacen uno", ([x.location for x in r], len(ficha()["quotes"])), ([f"/p/{n}/0"] * 2, 1))
    for _ in range(2):
        pon(op="tarea", id=n, text="Llamar", date=dia(1), tipo="Seguimiento", aviso="auto")
    b.igual("y al apuntar un seguimiento, uno", len(ficha()["tasks"]), 1)
    for t in ("B", "C", "D"):
        pon(op="linea", id=n, index=0, text=t, qty=1, price="10,01", rate=21)
    pagina = ana.get(f"/p/{n}/0").text
    quita = dict(campos(pagina, "quitar"), row=1)
    pon(**quita)
    ana.get(f"/p/{n}/0")
    r = pon(**dict(quita, row=1, otra=1))
    q = ficha()["quotes"][0]
    b.igual("«Quitar» dos veces no quita también el concepto siguiente", (r.status, [q["item"]] + [x["item"] for x in q["extra"]]), (400, ["Web", "C", "D"]))
    b.contiene("y dice por qué", r, "Los conceptos han cambiado")

    pagina = ana.get(f"/f/{n}").text
    una, otra = campos(pagina, "perfil"), campos(pagina, "perfil")
    b.estado("(una pestaña guarda la ciudad)", pon(**dict(una, city="Sevilla")), 303)
    r = pon(**dict(otra, notes="Llamar solo tardes"))
    b.ok("La otra pestaña no la borra sin avisar", r.status == 400 and ficha()["profile"].get("city") == "Sevilla", (r.status, ficha()["profile"]))
    b.contiene("Dice qué ha cambiado, y lo escrito sigue ahí", r, "La ficha ha cambiado", "Ciudad: Sevilla", "Llamar solo tardes")
    r = pon(**dict(campos(r.text, "perfil"), notes="Llamar solo tardes", city="Sevilla"))
    b.igual("y desde ahí se guarda", (r.status, ficha()["profile"].get("city"), ficha()["profile"].get("notes")), (303, "Sevilla", "Llamar solo tardes"))
    una, otra = (campos(ana.get(f"/f/{n}").text, "editar") for _ in range(2))
    pon(**dict(una, phone="600111222"))
    r = pon(**dict(otra, email="rosa@example.org"))
    b.igual("Lo mismo con el nombre, el teléfono y el correo", (r.status, ficha()["phone"], ficha()["email"]), (400, "600111222", ""))
    b.estado("Un seguimiento para el año 26 no se guarda", pon(op="tarea", id=n, text="Mal", date="0026-01-02", tipo="Seguimiento", aviso="auto"), 400)
    b.estado("ni para el 9999", pon(op="tarea", id=n, text="Mal", date="9999-01-02", tipo="Seguimiento", aviso="auto"), 400)
    return n


def dinero(b, c, ana, n):
    """Lo que dice la factura de verdad, y lo que se puede deshacer."""
    pon = lambda **d: ana.post("/guardar", d)
    pon(op="linea", id=n, index=0, text="E", qty=1, price="10,01", rate=21)
    pon(op="editar", id=n, name="Rosa Doble", email="rosa.nueva@example.org", phone="", company="")
    m = email.message_from_bytes(ana.get(f"/correo/{n}/0").raw)
    texto = m.get_payload(0).get_payload(decode=True).decode()
    b.ok("El correo que se descarga con el presupuesto va a la dirección de ahora y lo firma la empresa", m["to"] == "rosa.nueva@example.org" and m["subject"].startswith("Presupuesto ") and "PulsePyme" not in texto, (m["to"], m["subject"], texto))
    for s in ("Enviado", "Aceptado"):
        pon(op="estado", id=n, index=0, status=s)
    q = c.ficha(n)["quotes"][0]
    k = q["number"]
    ruta = f"/facturas/{k}"
    rev = lambda: re.search(r"name=rev value='([^']*)'", ana.get(ruta).text)[1]
    base = 4 * 1001
    suya = base + (base * 21 + 50) // 100
    b.ok("(el programa de facturas redondea el IVA de otra manera)", suya != q["total"], (suya, q["total"]))
    b.estado("(se preparan los datos)", ana.post(ruta, dict(rev=rev(), op="draft", name="Rosa", tax="12345678Z", address="Calle 1", operation=dia(0), withheld="0")), 303)
    euros = lambda x: f"{x / 100:.2f}".replace(".", ",")
    alta = lambda x: ana.post(ruta, dict(rev=rev(), op="register", reference="F-900", date=dia(0), due=dia(30), amount=euros(x), confirm="yes"))
    b.estado("Con un importe que no es, no se registra", alta(suya + 50), 400)
    b.estado("Con el de la factura, aunque baile algún céntimo, sí", alta(suya), 303)
    b.igual("y se guarda el de la factura", c.estado()["dashboard"]["invoices"][k]["total"], suya)
    b.contiene("La ficha explica la diferencia", ana.get(ruta), "Redondeo del IVA")

    pon(op="presupuesto", id=n, text="Suelto", qty=1, price="100", rate=21)
    for s in ("Enviado", "Aceptado"):
        pon(op="estado", id=n, index=1, status=s)
    k2 = c.ficha(n)["quotes"][1]["number"]
    mando = lambda **d: ana.post("/mando", d)
    b.estado("(una factura apuntada sin preparar)", mando(op="invoice", key=k2, value="F-901", date=dia(0)), 303)
    pon(op="perfil", id=n, tax="12345678Z", address="Calle 1")
    csv = ana.get("/datos/exportar/archivo?tipo=facturas&formato=csv").text
    fila = next(x for x in csv.splitlines() if "F-901" in x)
    b.ok("En el archivo de facturas salen su cliente, su NIF, la base y el IVA", all(x in fila for x in ("Rosa Doble", "12345678Z", "100,00", "21,00")), fila)
    b.estado("(se marca como cobrada)", mando(op="payment", key=k2, value="F-901", payment="Cobrada", due=""), 303)
    guardada = lambda: c.estado()["dashboard"]["invoices"][k2]
    b.igual("y se guarda el día", guardada().get("paid_on"), dia(0))
    b.estado("(se cambia solo el vencimiento)", mando(op="payment", key=k2, value="F-901", payment="Cobrada", due=dia(9)), 303)
    b.igual("y el día sigue", (guardada().get("paid_on"), guardada()["due"]), (dia(0), dia(9)))
    r = mando(op="undo", key=k2, value="F-901", confirm="yes")
    b.ok("Una factura cobrada no se retira de un toque", r.status == 400 and k2 in c.estado()["dashboard"]["invoices"], r.status)
    mando(op="payment", key=k2, value="F-901", payment="Pendiente", due="")
    b.ok("Si deja de estar cobrada, el día se quita", "paid_on" not in guardada(), guardada())
    b.estado("Si no lo estaba, se corrige y entonces sí", mando(op="undo", key=k2, value="F-901", confirm="yes"), 303)


def quien_ve(b, c, ana):
    """Equipos que se amplían con un rodeo, y salir mientras se mira como otra persona."""
    carlos = c.como("carlos")
    carlos.get("/cuenta")
    ana.get("/cuenta")
    ses = c.sessions[OWNER]
    como = f"{ses}; pul_vista=u{c.ids['carlos']}"
    b.estado("Mirando como Carlos no se ve la dirección secreta de su calendario", c.get("/agenda/calendario", who=OWNER, cookie=como), 403)
    b.estado("ni lo suyo de Google", c.get("/agenda/google", who=OWNER, cookie=como), 403, 404)
    r = c.post("/salir", {}, who=OWNER, cookie=como)
    b.ok("«Salir» mientras se mira como él deja a Carlos dentro", c.get("/contactos", who=login("carlos"), cookie=c.sessions[login("carlos")]).status == 200)
    b.ok("y saca a quien miraba", c.get("/contactos", who=OWNER, cookie=ses).status in (302, 303, 401), r.status)
    c.sessions.pop(OWNER)

    r = ana.post(EQ + "/roles", dict(op="rol_duplicar", id="comercial", nombre="Jefa de zona", descripcion="x"))
    rol = re.search(r"/(r\d+)", r.location)[1]
    guardar_rol(c, "ana", rol, "Jefa de zona", poner=["equipos.ver", "equipos.editar", "usuarios.ver"], alcance={"v.contactos": 4, "w.contactos": 4, "v.leads": 4, "w.leads": 4, "v.equipos": 5}, codigo=c.codigo())
    ana.post(US, dict(op="rol", id=c.ids["hugo"], rol=rol, codigo=c.codigo()))
    hugo = c.como("hugo")
    ve = lambda: hugo.get("/contactos").text
    antes = ve()
    grupo = lambda n: next(x for x in c.estado()["org"]["groups"] if x["name"] == n)
    r = hugo.post(GR, dict(op="grupo_guardar", id=c.grupos["Comercial"], nombre="Comercial", responsable=c.ids["carla"], padre=c.grupos["Producción"]))
    b.ok("Quien edita equipos no cuelga otro departamento del suyo para ver a su gente", r.status == 403 or "ampliaría lo que ves" in seguir(c, r, who=login("hugo")).text, r.status)
    b.igual("y nada cambia", (grupo("Comercial")["parent"], "Marta Ferrer" in antes, "Marta Ferrer" in ve()), (0, False, False))
    hugo.post(GR, dict(op="grupo_guardar", id=c.grupos["Comercial"], nombre="Comercial y ventas", responsable=c.ids["carla"]))
    b.ok("Lo que no amplía nada, sí puede", any(g["name"] == "Comercial y ventas" for g in c.estado()["org"]["groups"]))


def whatsapp(b, c, ana):
    """Deshacer una importación cuando ya han escrito, y un móvil que se desconecta mientras se manda."""
    meta = Meta()
    meta.operario(BIN, c.dir)
    datos = dict(op="guardar", phone=TELEFONO, waba=CUENTA, token=CLAVE, secret=SECRETO)
    b.estado("(se conecta WhatsApp)", ana.post("/ajustes/whatsapp", datos), 303)
    a = Asistente(c, OWNER)
    a.hasta_revisar("clientes", "zoe.csv", raw="Nombre;Email;Teléfono\r\nZoe Uno;zoe1@example.org;600900901\r\nZoe Dos;zoe2@example.org;600900902\r\n".encode())
    lote = re.search(r"/datos/lote/(\d+)", a.confirmar().path)[1]
    zoe = next(f["id"] for f in c.estado()["contacts"] if f["name"] == "Zoe Uno")

    def llega(aviso):
        cuerpo = json.dumps(aviso).encode()
        return pedir(c.sock, "POST", HOOK, {"content-type": "application/json", "x-hub-signature-256": firma(cuerpo)}, cuerpo)[0]

    llega(meta.aviso(**meta.mensaje("34600900901", "Zoe", reloj=c.real, texto="Mi dato privado")))
    b.contiene("(ha escrito)", ana.get(f"/f/{zoe}"), "Mi dato privado")
    b.contiene("Al deshacer se avisa de que esa ficha se queda", ana.get(f"/datos/lote/{lote}/deshacer"), "conversaciones de WhatsApp")
    ana.post(f"/datos/lote/{lote}/deshacer", dict(confirmo="1", confirm="1"))
    nombres = lambda: [f["name"] for f in c.estado()["contacts"] if not f.get("erased")]
    b.igual("y se queda, con lo hablado; la otra se va", ("Zoe Uno" in nombres(), "Zoe Dos" in nombres(), "Mi dato privado" in ana.get(f"/f/{zoe}").text), (True, False, True))
    r = ana.post("/guardar", dict(op="alta", name="Pedro Otro", email="pedro@example.org", phone="611222333", company=""))
    pedro = int(re.search(r"/f/(\d+)", r.location)[1])
    b.ok("Una ficha nueva no hereda el número de una que se quitó", pedro > zoe + 1, (zoe, pedro))

    hilo = re.search(r"/crm/whatsapp/(\d+)#", ana.get("/whatsapp").text)[1]
    ana.get(f"/whatsapp/{hilo}")
    clase = meta.http.RequestHandlerClass
    era = clase.do_POST
    clase.do_POST = lambda self: (time.sleep(2), era(self))[1]
    cuerpo = urllib.parse.urlencode(dict(op="escribir", text="Quedamos a las 9", key="z1")).encode()
    s = socket.socket(socket.AF_UNIX)
    s.connect(str(c.sock))
    cab = {"host": "localhost", "accept": "text/html", "tailscale-user-login": OWNER, "cookie": c.sessions[OWNER], "origin": c.origen, "content-type": "application/x-www-form-urlencoded", "content-length": len(cuerpo)}
    s.sendall((f"POST /crm/whatsapp/{hilo} HTTP/1.1\r\n" + "".join(f"{k}: {v}\r\n" for k, v in cab.items()) + "\r\n").encode() + cuerpo)
    time.sleep(0.7)
    s.close()
    time.sleep(4)
    clase.do_POST = era
    c.adelantar(fechas=600)
    c.sessions.clear()
    pagina = visible(ana.get(f"/whatsapp/{hilo}").text)
    b.ok("Si el móvil se desconecta mientras sale un mensaje, queda apuntado como enviado", "Quedamos a las 9" in pagina and "No se sabe" not in pagina and "Enviando" not in pagina, pagina[-400:])


def calendario(b):
    """Una visita atrasada que se arrastra en Google, y un título que no cabe."""
    try:
        import cryptography  # noqa: F401
    except ImportError:
        return b.omitir("Citas atrasadas en Google Calendar", "falta el módulo «cryptography» de Python")
    carpeta = tempfile.mkdtemp(prefix="g")
    with Empresa(env={"CRM_GOOGLE_DIR": carpeta + "/google"}) as c:
        c.espera = lambda f, n=60: next((True for _ in range(n) if f() or time.sleep(0.1)), False)
        guarda, c.dir = c.dir, carpeta
        g, _, alta = google.servir(c)
        c.dir = guarda
        alta()
        carlos = c.como("carlos")
        ahora = lambda: carlos.post(google.SITIO, dict(op="ahora"))
        suya = next(f["id"] for f in c.estado()["contacts"] if f.get("assigned") == login("carlos") and f["stage"] != "Archivado")
        largo = "Preparar la reforma.\n" + "bla ñandú " * 95 + " FIN DEL MENSAJE"
        for t in ("Llamar por el tejado", largo):
            b.estado("(se apunta)", carlos.post("/guardar", dict(op="tarea", id=suya, text=t, date=dia(1), tipo="Seguimiento", aviso="auto")), 303)
        texto = c.ficha(suya)["tasks"][-1]["text"]
        r = carlos.post(google.SITIO, dict(op="conectar"))
        url = html.unescape(re.search(r"https://accounts\.google\.com/[^'\"<>\s]+", r.text)[0])
        estado, codigo = g.consent(url, google.CORREO)
        carlos.get(f"/ajustes/correo/google/retorno?state={estado}&code={codigo}")
        b.estado("(se conecta)", carlos.post(google.SITIO, dict(op="terminar", state=estado, code=codigo)), 303)
        tarea = lambda que: next(t for t in c.ficha(suya)["tasks"] if que in t["text"])
        g.move(google.CORREO, "reforma", start=dict(date=dia(5)), end=dict(date=dia(6)))
        ahora()
        b.igual("Mover de día una cita con un texto muy largo no lo recorta", (tarea("reforma")["date"], tarea("reforma")["text"] == texto), (dia(5), True))
        c.adelantar(fechas=40 * 86400)
        c.sessions.clear()
        ahora()
        hoy = datetime.date.today() + datetime.timedelta(days=43)
        g.move(google.CORREO, "tejado", start=dict(date=str(hoy)), end=dict(date=str(hoy + datetime.timedelta(days=1))))
        for _ in range(2):
            ahora()
        b.igual("Una que lleva más de un mes atrasada, si se arrastra en Google, se mueve también aquí", (tarea("tejado")["date"], [e["start"].get("date") for e in g.live(google.CORREO) if "tejado" in e["summary"]]), (str(hoy), [str(hoy)]))
    shutil.rmtree(carpeta, ignore_errors=True)


def ejecutar(b):
    with Empresa() as c:
        ana = c.como("ana")
        c.doble = True
        n = dos_veces(b, c, ana)
        c.doble = False
        dinero(b, c, ana, n)
        whatsapp(b, c, ana)
    with Empresa() as c:
        quien_ve(b, c, c.como("ana"))
    calendario(b)
