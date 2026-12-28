"""Bloque 30 · El formulario de contacto de la web de la empresa.

Lo rellena cualquiera, sin sesión y desde otra página. Lo que llega entra como lead, o en la ficha que ya
hubiera, con un seguimiento para hoy; a quien escribe no se le dice nunca si ya se le conocía."""
from marco import *

AJUSTE = "/ajustes/formulario"
WEB = "https://taller.example"
POLITICA = WEB + "/privacidad"


def ejecutar(b):
    with Empresa(env={"CRM_ACCESS": "internet"}) as c:
        ana, carlos = c.como("ana"), c.como("carlos")
        pon = lambda op, **d: ana.post(AJUSTE, dict(d, op=op))
        ruta = lambda: (re.search(r"value='https://[^']*/crm(/formulario/[^']+)'", ana.get(AJUSTE).text) or [None, None])[1]
        fuera = lambda metodo, x, datos=None, **h: c.req(metodo, x, body=urllib.parse.urlencode(datos) if datos else None, cookie="", origin=WEB, headers={"tailscale-user-login": "", **h})
        escrito = dict(nombre="Rosa Gil", correo="Rosa@Bar.example", telefono="", empresa="Bar Rosa", mensaje="Quiero una web & <b>un logo</b>.\n¿Cuánto cuesta?", acepto="1", dejar_vacio="")
        manda = lambda **d: fuera("POST", suya, dict(escrito, **d))
        fichas = lambda: c.estado()["contacts"]
        de = lambda correo: [x for x in fichas() if x["email"] == correo]

        # ── ponerlo ──
        b.igual("Sin crearlo, ninguna dirección lleva a un formulario", (ruta(), fuera("GET", "/formulario/abc").status), (None, 404))
        b.igual("Solo lo pone quien configura las integraciones", (carlos.get(AJUSTE).status, carlos.post(AJUSTE, dict(op="crear")).status), (403, 403))
        r = pon("crear", owner=login("laura"), policy="javascript:alert(1)")
        b.ok("La política de privacidad tiene que ser una página", r.status == 400 and "empezando por https://" in r.text and ruta() is None, (r.status, resumen(r)))
        b.ok("y quien se encarga, alguien del equipo", pon("crear", owner="nadie@otra.example").status == 400 and ruta() is None)
        b.estado("Se crea", pon("crear", owner=login("laura"), policy=POLITICA), 303)
        suya = ruta()
        b.ok("y da su dirección, el marco y el código para pegarlo", bool(suya) and all(x in html.unescape(ana.get(AJUSTE).text) for x in (f'<iframe src="{c.origen}/crm{suya}"', f'<form method="post" action="{c.origen}/crm{suya}"', 'name="acepto"', POLITICA)), suya)

        # ── lo que ve quien visita la web ──
        r = fuera("GET", suya)
        b.ok("Se abre sin sesión y se puede meter en otra web", r.status == 200 and "frame-ancestors *" in r.headers["content-security-policy"] and "set-cookie" not in r.headers and "x-frame-options" not in r.headers, (r.status, dict(r.headers)))
        b.contiene("Enlaza la política", r, f"href='{POLITICA}'", "name=acepto")
        b.sin("y no enseña nada del equipo ni lleva guiones", r, "Laura", login("laura"), "<script")

        # ── lo que llega ──
        antes = len(fichas())
        r = manda()
        b.igual("Al enviarlo se le dan las gracias", (r.status, r.headers.get("location")), (303, f"/crm{suya}?gracias=1"))
        b.contiene("en otra página, que se puede recargar", fuera("GET", suya + "?gracias=1"), "hemos recibido tu mensaje")
        rosa = de("rosa@bar.example")
        b.igual("Entra un lead con sus datos, de quien se encarga", [(x["name"], x["company"], x["stage"], x["assigned"], x["profile"]["source"]) for x in rosa], [("Rosa Gil", "Bar Rosa", "Lead", login("laura"), "Web")])
        b.igual("con un seguimiento para hoy que lleva el mensaje entero", [(t["date"], t["done"], t["text"]) for t in rosa[0]["tasks"]], [(dia(0), False, "Contestar a su mensaje de la web: «" + escrito["mensaje"] + "»")])
        b.contiene("y apuntado qué política aceptó, y que llegó de la web", "\n".join(rosa[0]["history"]), "Formulario de la web · Lead creado", "Acepta la política de privacidad: " + POLITICA)
        t = c.como("laura").get("/agenda")
        b.ok("A quien se encarga le sale en la agenda, sin que el mensaje se tome por código", "&lt;b&gt;un logo&lt;/b&gt;" in t.text and "<b>un logo" not in t.text, resumen(t))
        b.sin("y a otro comercial, no", carlos.get("/agenda"), "Rosa Gil")
        manda()
        b.igual("Pulsar dos veces no lo repite", (len(fichas()), len(de("rosa@bar.example")[0]["tasks"])), (antes + 1, 1))

        manda(mensaje="¿Hacéis también carteles?")
        b.igual("Si vuelve a escribir, se nota que es otro mensaje", [x["text"] for x in de("rosa@bar.example")[0]["tasks"]][1:], ["Ha vuelto a escribir. Contestar también a este mensaje de la web: «¿Hacéis también carteles?»"])

        # ── quien ya tiene ficha ──
        otra = next(x for x in fichas() if x["email"] and x["assigned"] == login("carlos") and x["stage"] != "Archivado")
        nueva, sabida = manda(correo="otra@bar.example"), manda(nombre="Impostor", correo=otra["email"].upper(), telefono="600999888", empresa="Otra", mensaje="Llámame")
        ahora = c.ficha(otra["id"])
        b.igual("Quien ya tiene ficha no abre otra", [x["id"] for x in de(otra["email"])], [otra["id"]])
        b.igual("ni cambia sus datos ni de quién es", [ahora[k] for k in ("name", "phone", "company", "assigned", "stage")], [otra[k] for k in ("name", "phone", "company", "assigned", "stage")])
        b.ok("y lo escrito queda en ella", any("«Llámame»" in t["text"] for t in ahora["tasks"]))
        igual = lambda r: (r.status, r.headers.get("location"), r.text)
        b.igual("La respuesta es la misma que a un desconocido", igual(sabida), igual(nueva))
        ana.post("/guardar", dict(op="fase", id=6, stage="Archivado"))
        guardada = c.ficha(6)
        manda(correo=guardada["email"])
        b.ok("Con la ficha archivada entra como lead nuevo, que se ve", len(de(guardada["email"])) == 2 and c.ficha(guardada["id"])["tasks"] == guardada["tasks"])

        # ── lo que no vale ──
        antes = len(fichas())
        for falta, d in (("Escribe tu nombre", dict(nombre=" ")), ("Escribe tu correo o tu teléfono", dict(correo="")), ("no parece una dirección", dict(correo="rosa@bar")), ("aceptar la política", dict(acepto="")), ("demasiados enlaces", dict(mensaje="http://a.example " * 3)), ("demasiado largo", dict(mensaje="ñ" * 901))):
            r = manda(**dict(dict(correo="nueva@bar.example"), **d))
            b.ok(f"Si algo no vale, vuelve y dice «{falta}»", r.status == 400 and falta in r.text and "Bar Rosa" in r.text, (r.status, resumen(r)))
        b.ok("Lo escrito vuelve como texto", "&lt;b&gt;un logo" in manda(nombre="'><b>x").text or "'><b>x" not in manda(nombre="'><b>x", correo="").text)
        r = manda(correo="robot@bar.example", dejar_vacio="http://robot.example")
        b.ok("A una máquina se le dan las gracias y no se guarda nada", r.status == 303 and not de("robot@bar.example"))
        b.igual("Un envío enorme no se lee", fuera("POST", suya, dict(escrito, mensaje="a" * 20000)).status, 413)
        b.sin("Del formulario no se entra a ningún sitio", fuera("GET", "/contactos"), "Rosa Gil")

        # ── el tope ──
        n = len(fichas())
        codigos = [manda(correo=f"uno{i}@bar.example", mensaje=f"Hola {i}").status for i in range(40)]
        b.ok("En una hora no entran más de 30", 429 in codigos and codigos[-1] == 429 and len(fichas()) - n == codigos.count(303) < 30, codigos)
        c.adelantar(sesiones=3700)
        c.sessions.clear()
        b.estado("y a la hora vuelve a haber sitio", manda(correo="tarde@bar.example"), 303)

        # ── cambiarlo y quitarlo ──
        ana.post(US, dict(op="suspender", id=c.ids["laura"]))
        manda(correo="sin@bar.example")
        b.igual("Si quien se encarga ya no está, entra sin asignar", [x["assigned"] for x in de("sin@bar.example")], [""])
        pon("cambiar")
        b.ok("Con otra dirección, la de antes deja de valer", ruta() != suya and (fuera("GET", suya).status, manda().status, fuera("GET", ruta()).status) == (404, 404, 200))
        ultima = ruta()
        antes = c.estado()["dashboard"].get("web")
        b.ok("La copia de seguridad lo lleva", antes and antes["policy"] == POLITICA, antes)
        pon("quitar")
        b.igual("Al quitarlo no queda ninguno", (ruta(), fuera("GET", ultima).status), (None, 404))
        b.ok("Y queda en el registro", [a["changes"] if "changes" in a else a for a in c.registro() if a["action"] == "formulario"].__len__() == 3)
