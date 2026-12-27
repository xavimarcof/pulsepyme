"""Bloque 28 · Borrar a un contacto del todo, lo archivado al buscar y lo que se apunta desde la agenda.

Borrar solo lo puede quien tiene la propiedad y escribiendo la palabra. Con facturas se quedan ellas y sus
datos fiscales, y todo lo que las enseña sigue abriéndose; del resto no queda rastro en ninguna pantalla,
en ninguna exportación ni en la copia, y restaurar la copia lo deja igual."""
from marco import *
from bloque_copias import restaurar
from demo import ORIGIN


def enlaza(pagina, i):
    """¿Lleva a esa ficha algún enlace de la página?"""
    return bool(re.search(rf"/crm/f/{i}\b", re.search(r"<main[^>]*>(.*)</main>", pagina, re.S)[1]))


def ejecutar(b):
    with Empresa() as c:
        ana, bruno, carlos = c.como("ana"), c.como("bruno"), c.como("carlos")
        avisa = lambda r: visible("".join(re.findall(r"<div class='note bad wide'.*?</div></div>|<small class='wide fielderr'.*?</small>", r.text, re.S)))
        borra = lambda quien, i, palabra="BORRAR", **k: quien.post(f"/f/{i}/borrar", dict(confirmar=palabra), **k)

        # ── quién puede ──
        b.contiene("En la ficha, la propietaria tiene cómo borrarla", ana.get("/f/1"), "href='/crm/f/1/borrar'")
        for quien, nombre in ((bruno, "el administrador"), (carlos, "quien lleva la ficha")):
            b.ok(f"A {nombre} no se le ofrece", "/borrar'" not in quien.get("/f/1").text)
            b.igual(f"ni la puede abrir ni borrar escribiendo la dirección, {nombre}", (quien.get("/f/1/borrar").status, borra(quien, 1).status), (403, 403))
        como = lambda ruta: c.get(ruta, who=OWNER, cookie=c.sessions[OWNER] + "; pul_vista=r.administrador")
        b.ok("Ni a la propietaria mientras mira como otra persona", "/borrar'" not in como("/f/1").text and como("/f/1/borrar").status == 403)
        b.igual("De una que no existe se dice que no existe", (ana.get("/f/999/borrar").status, borra(ana, 999).status), (404, 404))

        # ── lo que pregunta antes ──
        con, sin = ana.get("/f/1/borrar"), ana.get("/f/3/borrar")
        b.contiene("Antes de borrar dice qué se va", visible(con.text), "Borrar a Marta Ferrer", "No se puede deshacer", "1 presupuesto", "2 seguimientos", "1 proyecto", "30 días")
        b.contiene("y con facturas, qué se queda", visible(con.text), "Lo que se queda", "1 factura")
        b.ok("Sin facturas no habla de ellas", "Lo que se queda" not in sin.text, resumen(sin))
        antes = c.estado()
        r = borra(ana, 3, "borra", headers=dict(accept="text/html", referer=ORIGIN + "/crm/f/3/borrar"))
        b.ok("Con otra palabra no borra: vuelve a la pregunta y lo dice", r.status == 400 and "Escribe BORRAR" in avisa(r) and "Borrar a Lucía Navarro" in r.text, (r.status, avisa(r)))
        b.igual("y no ha tocado nada", c.estado()["contacts"], antes["contacts"])

        # ── sin facturas: todo ──
        r = borra(ana, 3, " borrar ")
        b.igual("La palabra vale en minúsculas y con espacios", (r.status, r.headers.get("location")), (303, "/crm/contactos?borrado=1"))
        b.contiene("y la lista lo confirma", ana.get("/contactos?borrado=1"), "Contacto borrado.")
        b.igual("La ficha y su presupuesto ya no existen", [ana.get(x).status for x in ("/f/3", "/p/3/0", "/pdf/3/0", "/f/3/borrar")], [404] * 4)
        datos = c.copia()
        rastro = [x for x in ("Lucía Navarro", "Navarro Abogados", "lucia@cliente3.example", "Comparan con otra agencia", "600 003 003") if x.encode() in datos]
        b.ok("No queda nada suyo en los datos", not rastro, rastro)
        b.ok("El registro de actividad dice quién borró una ficha, sin decir de quién era", (a := ultimo(c, "contacto_borrar")) and a["actor"] == OWNER and "Lucía" not in json.dumps(a, ensure_ascii=False), a)

        # ── con facturas: solo ellas ──
        r = borra(ana, 1)
        b.igual("Con facturas también se borra", r.status, 303)
        b.igual("Su ficha y su presupuesto dejan de abrirse", [ana.get(x).status for x in ("/f/1", "/p/1/0")], [404, 404])
        for ruta in ("/contactos", "/contactos?q=ferrer", "/agenda", "/tablero", "/proyectos", "/documentos", "/contratos", "/revisar", ""):
            pagina = ana.get(ruta).text
            x = principal(pagina)
            b.ok(f"Ya no sale en «/crm{ruta}»", not enlaza(pagina, 1) and ("Marta Ferrer" not in x or ruta == ""), ruta)
        cobros, fiscal = ana.get("/cobros"), ana.get("/facturas/P-0001-001")
        b.contiene("La factura sigue en Cobros, con su nombre", cobros, "F-2026-014", "Clínica Dental Sonrisa" if "Clínica Dental Sonrisa" in cobros.text else "Marta Ferrer")
        b.igual("y se abre", fiscal.status, 200)
        b.ok("sin un enlace a la ficha que ya no está", not enlaza(cobros.text, 1) and not enlaza(fiscal.text, 1))
        rev = c.estado()["dashboard"]["invoices"]["P-0001-001"].get("rev", 1)
        r = ana.post("/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=rev, amount="100", note="Resto", op="pay"))
        b.ok("Se puede seguir cobrando", r.status == 303, (r.status, resumen(r)))
        b.igual("Quien lleva las facturas la sigue viendo", (c.como("fede").get("/facturas/P-0001-001").status, "F-2026-014" in c.como("gema").get("/cobros").text), (200, True))
        b.igual("y quien no veía facturas, tampoco ahora", (carlos.get("/facturas/P-0001-001").status in (403, 404), carlos.get("/f/1").status), (True, 404))
        datos = c.copia()
        rastro = [x for x in ("marta@cliente1.example", "Prefiere reuniones por la tarde", "600 001 001", "Enviar propuesta de mantenimiento ampliado") if x.encode() in datos]
        b.ok("De la persona no queda más que lo de la factura", not rastro, rastro)
        b.igual("No se puede escribir en una ficha borrada", [ana.post("/guardar", dict(d, id=1)).status for d in (dict(op="nota", text="x"), dict(op="fase", stage="Cliente"), dict(op="tarea", text="x", date=dia(1)))], [400] * 3)
        r = ana.post("/guardar", dict(op="alta", name="Marta Ferrer", company="", email="marta@cliente1.example", phone=""))
        b.ok("Si vuelve, se da de alta como nueva: su correo está libre y el número es otro", r.status == 303 and r.headers["location"] not in ("/crm/f/1", "/crm/f/3") and ana.get(r.headers["location"][4:]).status == 200, (r.status, r.headers.get("location"), resumen(r)))
        nueva = r.headers["location"].rsplit("/", 1)[1]
        b.igual("Al borrar la última, su número tampoco se repite", (borra(ana, nueva).status, ana.post("/guardar", dict(op="alta", name="Otra", company="", email="", phone="")).headers["location"] == f"/crm/f/{nueva}"), (303, False))

        # ── con la ficha fiscal rellena ──
        antes = c.estado()["dashboard"]["invoices"]["P-0002-001"]
        b.igual("Con una factura emitida, también", borra(ana, 2).status, 303)
        b.igual("La factura no cambia en nada", c.estado()["dashboard"]["invoices"]["P-0002-001"], antes)
        b.contiene("y se abre con el NIF y el domicilio de entonces", ana.get("/facturas/P-0002-001"), "Talleres Puig e Hijos S.L.", "Polígono Industrial Norte 4")

        # ── copia y vuelta ──
        datos = c.copia()
        n, r = restaurar(datos)
        try:
            b.ok("La copia con contactos borrados se restaura", r.returncode == 0, r.stderr.decode("utf-8", "replace")[-200:])
            n.start()
            e = n.estado()
            b.ok("y deja lo mismo", e["contacts"] == json.loads(datos.split(b"\n", 1)[0])["contacts"])
            n.alta_2fa(OWNER)
            b.igual("La factura se abre y la ficha no", (n.get("/facturas/P-0001-001").status, n.get("/f/1").status), (200, 404))
        finally:
            n.close()

    with Empresa() as c:
        ana, nora, laura = c.como("ana"), c.como("nora"), c.como("laura")
        # ── archivados fuera de la búsqueda ──
        ana.post("/guardar", dict(op="fase", id=9, stage="Archivado"))
        r = ana.get("/contactos?q=rosa")
        b.ok("Lo archivado no sale al buscar, pero se dice que está", not enlaza(r.text, 9) and "un contacto archivado que coincide" in visible(r.text), resumen(r))
        b.ok("y sale al pedirlo", enlaza(ana.get("/contactos?q=rosa&stage=Archivado").text, 9) and enlaza(ana.get("/contactos").text, 9))

        # ── desde la agenda ──
        b.contiene("La agenda ofrece apuntar algo", ana.get("/agenda"), "href='/crm/agenda/nueva'")
        b.ok("y no a quien solo mira", "/agenda/nueva" not in nora.get("/agenda").text and nora.get("/agenda/nueva").status == 403)
        f = ana.get("/agenda/nueva")
        opciones = lambda r: re.findall(r"<option value=(\d+)>", re.search(r"<select name=id.*?</select>", r.text, re.S)[0])
        b.igual("Se puede elegir a cualquiera menos a quien está archivado", sorted(map(int, opciones(f))), [1, 2, 3, 4, 5, 6, 7, 8, 10])
        b.igual("y cada comercial, a los suyos", sorted(map(int, opciones(laura.get("/agenda/nueva")))), [2, 4, 6])
        desde = dict(accept="text/html", referer=ORIGIN + "/crm/agenda/nueva")
        cita = dict(op="tarea", id=5, text="Llamar por lo del escaparate", date=dia(1), tipo="Llamada", hora="10:30", duracion="", lugar="", aviso="auto")
        r = ana.post("/guardar", cita, headers=desde)
        b.igual("Al guardarla se vuelve a la agenda", (r.status, r.headers.get("location")), (303, "/crm/agenda"))
        b.contiene("y está en ella", ana.get("/agenda"), "Llamar por lo del escaparate")
        r = ana.post("/guardar", dict(cita, hora=""), headers=desde)
        b.ok("Si falta la hora de una llamada, vuelve con lo escrito", r.status == 400 and "Indica la hora" in avisa(r) and "Llamar por lo del escaparate" in r.text and re.search(r"<option value='?5'? selected", r.text), (r.status, avisa(r)))
        r = ana.post("/guardar", dict(cita, id=""), headers=desde)
        b.ok("Sin decir con quién, lo pide", r.status in (400, 422) and "Elige una opción" in avisa(r), (r.status, avisa(r)))
        r = laura.post("/guardar", dict(cita, id=1), headers=desde)
        b.ok("No se apunta en la ficha de otra persona", r.status == 400 and "Marta Ferrer" not in r.text, (r.status, resumen(r)))

        # ── guardar lo que ya había ──
        historial = lambda i: len(c.ficha(i)["history"])
        antes = historial(1)
        ficha = c.ficha(1)
        for d in (dict(op="fase", stage="Cliente"), dict(op="asignar", name=login("carlos")), dict(op="editar", name=ficha["name"], company=ficha["company"], email=ficha["email"], phone=ficha["phone"])):
            r = ana.post("/guardar", dict(d, id=1))
            b.igual(f"Guardar «{d['op']}» sin cambiar nada no apunta nada", (r.status, historial(1)), (303, antes))
        ana.post("/guardar", dict(op="fase", id=1, stage="Oportunidad"))
        b.igual("y cambiarla de verdad, sí", historial(1), antes + 1)

        # ── vencimiento ──
        vence = lambda due, **d: ana.post("/mando", dict(dict(op="payment", key="P-0001-001", value="F-2026-014", payment="Pendiente", due=due), **d), headers=dict(accept="text/html", referer=ORIGIN + "/crm"))
        tiene = lambda: c.estado()["dashboard"]["invoices"]["P-0001-001"]["due"]
        b.ok("Guardar el vencimiento que ya había lo dice", (r := vence(tiene())).status == 400 and "No hay nada que guardar" in r.text, (r.status, resumen(r)))
        b.igual("Con otra fecha, se guarda", (vence(dia(20)).status, tiene()), (303, dia(20)))
        b.igual("y quitarla, también", (vence("").status, tiene()), (303, ""))
        b.ok("Sin fecha, y sin tenerla antes, pide la fecha", (r := vence("")).status == 400 and "pon la fecha de vencimiento" in r.text, (r.status, resumen(r)))
