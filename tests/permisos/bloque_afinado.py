"""Bloque 35 · Lo que ya había, afinado: firmas repetidas, textos con renglones, clientes que vuelven a
escribir, preguntas que se confundían, propuestas ya hechas, agentes que se quedaban atascados.

Cada comprobación reproduce algo que fallaba con datos corrientes. El operario de la IA es de mentira."""
from bloque_ia import CONTROL, Operario, conecta, espera
from marco import *

FIRMA = "https://firma.example"
WEB = "https://taller.example"
AG = "/agentes"


def chat(**k):
    return {"text": json.dumps(dict(dict(tipo="consulta", respuesta="Vale."), **k), ensure_ascii=False)}


def alta(cli, **d):
    return int(re.search(r"/f/(\d+)", cli.post("/guardar", dict(dict(op="alta", company="", email="", phone=""), **d)).location)[1])


def presupuesta(cli, n, index=0, fin="Aceptado", **d):
    cli.post("/guardar", dict(dict(op="presupuesto", id=n, text="Trabajo", qty=1, price="100", rate=21), **d))
    for s in ("Enviado", "Aceptado"):
        if fin != "Borrador":
            cli.post("/guardar", dict(op="estado", id=n, index=index, status=s))


def firma(b, c, ana):
    """El segundo toque en «Firmar» no puede decir que no se ha firmado."""
    n = alta(ana, name="Eva Firmante")
    presupuesta(ana, n)
    ana.post("/guardar", dict(op="contrato", id=n, index=0, text="Condiciones de prueba."))
    contrato = lambda: c.ficha(n)["quotes"][0]["contract"]
    r = ana.post(f"/invitar/{n}/0", dict(op="issue", hash=contrato()["hash"]))
    codigo = re.search(r"<code>([^<]{32})</code>", r.text)[1]

    def manda(**d):
        s, _, t = pedir(c.dir + "/mcp.sock", "POST", "/firma", {"origin": FIRMA, "content-type": "application/x-www-form-urlencoded"}, urllib.parse.urlencode(d))
        return s, t.decode()

    abierto = re.search(r"name=code value='([^']{32})'", manda(op="view", code=codigo)[1])[1]
    primera, segunda = (manda(op="sign", code=abierto, name="Eva Cliente", consent="yes") for _ in range(2))
    b.igual("Firmar dos veces seguidas enseña las dos el justificante", (primera[0], segunda[0], visible(primera[1])), (200, 200, visible(segunda[1])))
    b.ok("con la firma hecha una vez", contrato()["signature"].count("Eva Cliente") == 1 and "Aceptación registrada" in segunda[1], contrato())
    b.igual("El código que se le dio ya no abre nada", manda(op="view", code=codigo)[0], 410)
    b.igual("ni vale el nombre de otra persona", "Otra Persona" in manda(op="sign", code=abierto, name="Otra Persona", consent="yes")[1], False)


def textos(b, c, ana):
    """Un salto de línea es una letra, aunque el navegador lo mande como dos."""
    n = alta(ana, name="Textos Largos")
    presupuesta(ana, n, fin="Borrador")
    t = "\n".join(["- Condición de pago con sus detalles, bien puestos"] * 19)
    t += "x" * (1000 - len(t))
    crlf = lambda x: x.replace("\n", "\r\n")
    b.estado("1000 letras justas con renglones caben en las condiciones", ana.post("/guardar", dict(op="condiciones", id=n, index=0, text=crlf(t))), 303)
    b.estado("y en una nota", ana.post("/guardar", dict(op="nota", id=n, text=crlf(t))), 303)
    b.estado("1001, no", ana.post("/guardar", dict(op="nota", id=n, text=crlf(t) + "x")), 400)
    for s in ("Enviado", "Aceptado"):
        ana.post("/guardar", dict(op="estado", id=n, index=0, status=s))
    largo = "\n".join(["Cláusula de prueba con texto suficiente para un renglón."] * 250)
    largo += "y" * (16000 - len(largo))
    b.estado("16.000 letras justas, en el contrato", ana.post("/guardar", dict(op="contrato", id=n, index=0, text=crlf(largo))), 303)


def cuentas(b, c, ana):
    """Los números que se enseñan en dos sitios dicen lo mismo."""
    n = alta(ana, name="Dormida Por Archivar")
    atender = lambda: int(re.search(r"Por atender hoy o antes (\d+)", visible(ana.get("/informe").text))[1])
    antes = atender()
    ana.post("/guardar", dict(op="tarea", id=n, text="Llamar", date=dia(0), tipo="Seguimiento", aviso="auto"))
    b.igual("Un seguimiento de hoy cuenta en el informe", atender(), antes + 1)
    ana.post("/guardar", dict(op="fase", id=n, stage="Archivado"))
    b.igual("y deja de contar si la ficha se archiva, como en la agenda", atender(), antes)
    n = alta(ana, name="Borrada Después")
    aceptado = lambda: re.search(r"(\d+) aceptados de", visible(ana.get("/informe").text))[1]
    era = aceptado()
    presupuesta(ana, n)
    ana.post(f"/f/{n}/borrar", dict(confirmar="BORRAR"))
    b.igual("Los presupuestos de quien se borra no cuentan como aceptados", aceptado(), era)


def asistente(b, c, ana):
    ia = Operario(c, openai=chat())
    conecta(c, "openai")
    ana.post(CONTROL, dict(limit=300, budget="50", rate="0,05"))
    carlos = c.como("carlos")
    veces = lambda: len(ia.pedido["openai"])

    def pide(resp, id=1, q="Prepara una nota", quien=ana):
        ia.contesta["openai"] = resp
        r = quien.post("/chat", dict(id=id, q=q))
        return r.status, quien.get(f"/chat?id={id}").text if r.status == 303 else r.text

    mal = []
    for q in ("¿Qué clientes están inactivos?", "Archiva a Marta Ferrer", "¿Cuántos usuarios incluye el presupuesto de Talleres Puig?", "Prepara un correo a Carlos Ortega para darle acceso a su factura", "Resume los pagos de Laura Gómez"):
        for quien in (ana, carlos):
            antes = veces()
            pide(chat(), id=0, q=q, quien=quien)
            if veces() != antes + 1:
                mal.append(q)
        c.adelantar(sesiones=65)
    b.igual("Lo que se pregunta de los clientes no se toma por una pregunta del equipo", mal, [])
    antes = veces()
    pide(chat(), id=0, q="Archiva a Marta Sanz")
    pide(chat(), id=0, q="¿Quién tiene acceso a la facturación?")
    b.igual("y lo del equipo sigue sin salir de aquí", veces(), antes)
    c.adelantar(sesiones=65)

    nota = ("Reunión con el cliente: pidió más información técnica. " * 40)[:1000]
    st, t = pide(chat(tipo="propuesta", accion="nota", id=1, texto=nota, respuesta="Aquí la tienes."))
    b.ok("Una nota de 1000 letras con tildes se puede guardar", st == 303 and "Propuesta sin confirmar" in t and "demasiado largo" not in t, (st, visible(t)[-300:]))
    st, t = pide(chat(tipo="propuesta", accion="nota", id=1, texto=nota + "Y más." * 20, respuesta="Aquí la tienes."))
    b.ok("Una que no cabe se enseña y se dice", "Es demasiado largo: caben 1000 letras" in t and nota[:50] in html.unescape(t), visible(t)[-300:])
    dos = json.dumps(dict(tipo="consulta", respuesta="Hay dos."))
    raras = {"con vallas": f"```json\n{dos}\n```", "con una frase delante": f"Aquí tienes:\n{dos}", "con los demás campos vacíos": json.dumps(dict(tipo="consulta", respuesta="Hay dos.", accion=None, id=None, texto=None, fecha=None)), "con el número entre comillas": json.dumps(dict(tipo="consulta", respuesta="Hay dos.", accion="ninguna", id="0"))}
    b.igual("La respuesta se entiende aunque venga envuelta", [k for k, x in raras.items() if "Hay dos." not in pide({"text": x}, id=0, q="¿Cuántos hay?")[1]], [])
    c.adelantar(sesiones=65)
    _, t = pide(chat(tipo="propuesta", accion="tarea", id=1, texto="Llamar por la web", fecha=dia(3), respuesta="Lista."))
    b.contiene("(se propone un seguimiento)", t, "Propuesta sin confirmar")
    ana.post("/guardar", dict(op="tarea", id=1, text="Llamar por la web", date=dia(3)))
    t = ana.get("/chat?id=1").text
    b.ok("Una vez confirmado, deja de ofrecerse", "Propuesta sin confirmar" not in t and "Ya está apuntado" in t, visible(t)[-300:])

    # Con más fichas de las que caben, las nombradas van primero.
    for i in range(100):
        ana.post("/guardar", dict(op="alta", name=f"Cliente {i}", company="", email=f"c{i}@muchos.example", phone=""))
        if i % 40 == 39:
            c.adelantar(sesiones=65)
    pide(chat(), id=0, q="¿Qué sabes de Marta Ferrer?")
    b.contiene("Aunque haya cien fichas más nuevas, la nombrada llega al modelo", ia.pedido["openai"][-1]["prompt"], '"nombre":"Marta Ferrer"')

    # Agentes: ven primero lo que toca hoy, dicen que miran una parte y no se atascan.
    ana.post("/guardar", dict(op="tarea", id=1, text="VENCE-HOY", date=dia(0)))
    r = ana.post(AG, dict(op="save", id=0, revision=0, name="Vencidos", kind="central:empresa", model="", job="informe", scope="", instructions="Dime qué vence", mode="manual", interval="60", hour="08:00", contacts="on", tasks="on"))
    i = re.search(r"bot-(\d+)", r.location)[1]
    art = lambda: re.search(rf"<article id='bot-{i}'>.*?</article>(?=<article|</div>)", ana.get(AG).text, re.S)[0]

    def corre():
        ana.post(AG, dict(op="run", id=i, revision=re.search(r"name=revision value=(\d+)", art())[1]))
        espera(lambda: "En curso" not in art(), 10)

    ia.contesta["openai"] = {"text": json.dumps(dict(respuesta="Vence una."))}
    corre()
    b.contiene("Un agente recibe lo que vence hoy aunque sea de la ficha más antigua", ia.pedido["openai"][-1]["prompt"], "VENCE-HOY")
    t = html.unescape(ana.get("/equipo-ia").text + art())
    b.ok("y se dice que no ha mirado todas", bool(re.search(r"Se han mirado \d+ de \d+ fichas", t)), visible(t)[-400:])
    estorbo = pathlib.Path(c.dir, "agents.tmp")
    ia.contesta["openai"] = lambda _: (estorbo.mkdir(), {"text": json.dumps(dict(respuesta="Vence una."))})[1]
    corre()
    estorbo.rmdir()
    ia.contesta["openai"] = {"text": json.dumps(dict(respuesta="Vence una."))}
    b.contiene("Si un momento no se puede guardar, el agente no se queda «En curso»", art(), "Ejecutar ahora")
    ia.cierra()


def conector(b, c, ana):
    clave, _ = c.clave_mcp("ana", "Programa", ["contacts", "quotes"])
    for i in range(100):
        ana.post("/guardar", dict(op="presupuesto", id=5, text=f"Trabajo {i}", qty=1, price="10", rate=21))
        if i % 40 == 39:
            c.adelantar(sesiones=65)
    todos = {q["number"] for f in c.estado()["contacts"] for q in f["quotes"]}
    vistos, inicio = set(), 0
    for _ in range(5):
        filas = c.usar(clave, "presupuestos", inicio=inicio)[1]
        vistos |= {x["numero"] for x in filas if "numero" in x}
        aviso = next((x["aviso"] for x in filas if set(x) == {"aviso"}), None)
        if not aviso:
            break
        inicio = int(re.search(r"inicio (\d+)", aviso)[1])
    b.igual("Con más de cien presupuestos, el programa conectado sabe que hay más y llega a todos", (len(todos) > 100, todos - vistos), (True, set()))

    nota = lambda **d: c.usar(clave2, "nota", **dict(dict(id=2, text="Quiere carteles"), **d))
    clave2, _ = c.clave_mcp("ana", "Otro programa", ["contacts", "create", "follow", "draft", "history"])
    primera, segunda = nota(), nota()
    b.ok("Una petición que el programa repite porque no le llegó la respuesta no se hace dos veces, y se le dice", primera[0] and segunda[0] and "no se ha repetido" in segunda[1].get("aviso", "") and sum("Quiere carteles" in h for h in c.ficha(2)["history"]) == 1, (primera, segunda))
    b.ok("otra distinta, sí", nota(text="Quiere carteles grandes")[0] and "Quiere carteles grandes" in "".join(c.ficha(2)["history"]))
    casos = {
        "caben 1000 letras": ("nota", dict(id=1, text="a" * 1200)),
        "ya tiene ficha": ("alta", dict(name="Marta F.", email=c.ficha(1)["email"])),
        "Falta «text»": ("nota", dict(id=1)),
        "Sobra «nota»": ("nota", dict(id=1, text="a", nota="b")),
        "«id» tiene que ser un número entero": ("nota", dict(id="uno", text="a")),
        "se escribe como": ("tarea", dict(id=1, text="Llamar", date="31/12/2026")),
        "como 09:30": ("tarea", dict(id=1, text="Llamar", date=dia(1), tipo="Llamada", hora="9:30")),
        "está cerrado": ("linea", dict(id=1, index=0, text="x", qty=1, price="10", rate=21)),
        "No se entiende el importe": ("presupuesto", dict(id=1, text="x", qty=1, price="diez", rate=21)),
        "Ficha inexistente": ("nota", dict(id=999, text="a")),
    }
    dichos = {k: c.usar(clave2, n, **d) for k, (n, d) in casos.items()}
    b.igual("Si algo no vale, se le dice qué", {k: v for k, v in dichos.items() if v[0] or k not in str(v[1])}, {})
    b.igual("Un número escrito como texto se entiende", nota(id="3", text="Con comillas")[0] and "Con comillas" in "".join(c.ficha(3)["history"]), True)


def formulario(b):
    with Empresa(env={"CRM_ACCESS": "internet"}) as c:
        ana = c.como("ana")
        ana.post("/ajustes/formulario", dict(op="crear", owner=login("laura"), policy=WEB + "/privacidad"))
        pagina = html.unescape(ana.get("/ajustes/formulario").text)
        suya = re.search(r"https://[^\"']*/crm(/formulario/[^\"']+)", pagina)[1]
        escrito = dict(nombre="Marta Ferrer", correo="", telefono="", empresa="", mensaje="Llámame", acepto="1", dejar_vacio="")
        manda = lambda **d: c.req("POST", suya, body=urllib.parse.urlencode(dict(escrito, **d)), cookie="", origin=WEB, headers={"tailscale-user-login": ""})
        marta = c.ficha(1)
        manda(correo=marta["email"], telefono="699 888 777")
        f = c.ficha(1)
        b.ok("Si una clienta escribe desde otro móvil, el número se apunta en el seguimiento", f["phone"] == marta["phone"] and "699 888 777" in f["tasks"][-1]["text"], f["tasks"][-1])
        antes = len(c.estado()["contacts"])
        manda(telefono=marta["phone"].replace(" ", ""), mensaje="¿Me llamáis hoy?")
        b.igual("Si solo deja el teléfono que ya tiene en su ficha, va a su ficha", (len(c.estado()["contacts"]), "¿Me llamáis hoy?" in c.ficha(1)["tasks"][-1]["text"]), (antes, True))
        b.contiene("El código para pegar fija las tildes", pagina, 'accept-charset="utf-8"')
        for i in range(32):
            r = manda(nombre=f"Visita {i}", correo=f"v{i}@visita.example", mensaje=f"Mensaje {i} que ha costado escribir")
            if r.status != 303:
                break
        b.ok("Pasado el tope de la hora, no se pierde lo escrito", r.status == 429 and f"Mensaje {i} que ha costado escribir" in r.text and f"v{i}@visita.example" in r.text, (r.status, resumen(r)))


def ejecutar(b):
    with Empresa(env={"CRM_SIGNING": "1", "CRM_MCP_ORIGIN": FIRMA}) as c:
        ana = c.como("ana")
        firma(b, c, ana)
        textos(b, c, ana)
        cuentas(b, c, ana)
        asistente(b, c, ana)
    with Empresa() as c:
        conector(b, c, c.como("ana"))
    formulario(b)
