"""Bloque 29 · La agenda en el calendario de cada persona: una dirección secreta, de solo lectura.

Quien tiene la dirección ve lo que vería esa persona en ese momento, y nada más. Suspenderla, cambiar la
dirección o quitarla la deja sin valor.
"""
from marco import *
import datetime, zoneinfo

AQUI_SE_PONE = "/agenda/calendario"


def eventos(ics):
    """Los eventos de un calendario, cada uno con sus campos."""
    plano = ics.replace("\r\n ", "")
    sin = lambda v: re.sub(r"\\(.)", lambda m: "\n" if m[1] == "n" else m[1], v)
    campos = lambda x: {k: sin(v) for k, _, v in (l.partition(":") for l in x.split("\r\n") if l)}
    return [campos(x.split("END:VEVENT")[0]) for x in plano.split("BEGIN:VEVENT\r\n")[1:]]


def ejecutar(b):
    with Empresa() as c:
        ana, carlos, laura, nora = (c.como(q) for q in ("ana", "carlos", "laura", "nora"))
        direccion = lambda cli: (re.search(r"value='[^']*/crm(/calendario/[^']+\.ics)'", cli.get(AQUI_SE_PONE).text) or [None, None])[1]
        lee = lambda ruta, **kw: c.req("GET", ruta, cookie="", **kw)
        pide = lambda cli, op, **d: cli.post(AQUI_SE_PONE, dict(d, op=op))
        titulos = lambda ruta: [e["SUMMARY"] for e in eventos(lee(ruta).text)]

        # ── crearla ──
        b.contiene("La agenda lleva a la pantalla", carlos.get("/agenda"), "href='/crm/agenda/calendario'")
        b.ok("Sin crearla no hay dirección", direccion(carlos) is None)
        b.sin("A quien lleva fichas no se le marca todo de fábrica", carlos.get(AQUI_SE_PONE), "name=all value=1 checked")
        b.estado("Se crea", pide(carlos, "crear"), 303)
        suya = direccion(carlos)
        b.ok("y se enseña", bool(suya), suya)
        pide(carlos, "crear")
        b.igual("Pulsar dos veces deja la misma", direccion(carlos), suya)
        b.contiene("Se dice en el registro, sin la dirección", str(c.registro()), "Ha creado la dirección")
        b.sin("de verdad", str(c.registro()), suya.split("/")[-1])

        # ── lo que trae ──
        manana = dia(1)
        ana.post("/guardar", dict(op="tarea", id=5, text="Medir; el local, y\\o la fachada", date=manana, tipo="Reunión", hora="10:30", duracion="45", lugar="Calle Mayor, 3", aviso="auto"))
        r = lee(suya)
        b.igual("Se lee sin sesión, como calendario y sin guardarse por el camino", (r.status, r.headers.get("content-type"), r.headers.get("cache-control")), (200, "text/calendar; charset=utf-8", "private, no-store"))
        b.ok("Líneas de 75 bytes como mucho", all(len(l.encode()) <= 75 for l in r.text.split("\r\n")) and r.text.endswith("END:VCALENDAR\r\n"))
        fichas = {i: c.ficha(i) for i in range(1, 11)}
        ve = lambda quien, i: quien in ([fichas[i].get("assigned")] + (fichas[i].get("shared") or []))
        for quien, cli in (("carlos", carlos), ("laura", laura)):
            pide(cli, "crear")
            sale = "\n".join(titulos(direccion(cli)))
            suyos = [i for i in fichas if ve(login(quien), i) and fichas[i]["stage"] != "Archivado"]
            ajenos = [i for i in fichas if i not in suyos]
            b.igual(f"{quien} no recibe nada de las fichas que no son suyas", [i for i in ajenos if fichas[i]["name"] in sale], [])
            pendientes = [(i, t["text"]) for i in suyos for t in fichas[i]["tasks"] if not t["done"] and not t.get("cancelled") and t["date"] >= dia(-90)]
            b.igual(f"y sí lo suyo ({len(pendientes)})", [x for x in pendientes if x[1] not in sale], [])

        # ── lo suyo o todo, y sin nombres ──
        dice = lambda cli: [int(n) for n in re.findall(r"saldrían? (\d+) citas?", visible(cli.get(AQUI_SE_PONE).text))]
        antes = dice(ana)
        pide(ana, "crear")
        toda = direccion(ana)
        b.igual("La pantalla dice cuántas saldrían con lo suyo, y son las que salen", dice(ana)[0] if len(antes) == 2 else 0, len(titulos(toda)))
        b.ok("De fábrica, solo lo que lleva", not any("Medir" in t for t in titulos(toda)) or ve(login("ana"), 5), titulos(toda))
        b.estado("Quien ve más puede pedirlo todo", pide(ana, "ajustar", all="1"), 303)
        b.igual("y son las que se decían antes de crearla", len(titulos(toda)), antes[-1])
        b.sin("Con citas no avisa de que vaya a salir vacío", ana.get(AQUI_SE_PONE), "saldría vacío")
        x = nora.get(AQUI_SE_PONE)
        b.contiene("A quien no lleva nada y ve lo de los demás se le propone todo", x, "solo con lo tuyo no saldría ninguna cita; con todo lo que ves, saldría", "name=all value=1 checked")
        pide(nora, "crear")
        b.contiene("Si aun así pide solo lo suyo, se le avisa de que saldrá vacío", nora.get(AQUI_SE_PONE), "Tu calendario saldría vacío: no hay ninguna cita que lleves tú")
        pide(nora, "quitar")
        b.igual("sin que cambie la dirección", direccion(ana), toda)
        cita = [e for e in eventos(lee(toda).text) if "Medir" in e["SUMMARY"]]
        b.igual("y sale la reunión, con lo escrito tal cual", [(e["SUMMARY"], e["LOCATION"]) for e in cita], [(f"Reunión · {fichas[5]['name']}: Medir; el local, y\\o la fachada", "Calle Mayor, 3")])
        hora = lambda h: datetime.datetime.fromisoformat(f"{manana}T{h}").replace(tzinfo=zoneinfo.ZoneInfo("Europe/Madrid")).astimezone(datetime.timezone.utc).strftime("%Y%m%dT%H%M%SZ")
        b.igual("a su hora", (cita[0]["DTSTART"], cita[0]["DTEND"]), (hora("10:30"), hora("11:15")))
        b.contiene("y con el enlace a la ficha", cita[0]["DESCRIPTION"], "/crm/f/5")
        n = next(i for i, t in enumerate(c.ficha(5)["tasks"]) if "Medir" in t["text"])
        ana.post("/guardar", dict(op="hecho", id=5, index=n))
        b.ok("Al completarla se marca como hecha, y es el mismo evento", [(e["UID"], e["SUMMARY"][:2]) for e in eventos(lee(toda).text) if "Medir" in e["SUMMARY"]] == [(cita[0]["UID"], "✓ ")])
        pide(ana, "ajustar", all="1", bare="1")
        t = lee(toda).text.replace("\r\n ", "")
        b.sin("Sin nombres ni textos, no sale ninguno", t, "Medir", "Calle Mayor", *[f["name"] for f in fichas.values()])
        b.ok("pero sí que hay algo", {e["SUMMARY"].removeprefix("✓ ") for e in eventos(t)} <= {"Llamada", "Reunión", "Seguimiento"} and eventos(t))

        # ── direcciones que no valen ──
        persona, resto = suya.split("/")[-1].removesuffix(".ics").split("-", 1)
        otra = direccion(laura).split("/")[-1].removesuffix(".ics").split("-", 1)[0]
        malas = [f"{otra}-{resto}.ics", f"{persona}-{resto[:-2]}.ics", f"{persona}-.ics", f"{persona}.ics", f"{persona}-{resto}", f"x-{resto}.ics", "99999-" + resto + ".ics", f"{persona}-{'A' * 43}.ics", "%00.ics"]
        b.igual("Cualquier otra dirección no existe", [m for m in malas if lee("/calendario/" + m).status != 404], [])
        b.ok("y con una que vale no se escribe", c.req("POST", suya, cookie="", body="x").status in (403, 404, 405))
        b.estado("Una operación que no existe no hace nada", pide(carlos, "otra"), 400)
        b.ok("Cambiarla exige venir del CRM", c.req("POST", AQUI_SE_PONE, body="op=quitar", ctype="application/x-www-form-urlencoded", who=login("carlos"), origin="https://malo.example").status == 403 and direccion(carlos) == suya)

        # ── deja de valer ──
        pide(carlos, "cambiar")
        nueva = direccion(carlos)
        b.igual("Al cambiarla, la de antes no existe y la nueva sí", (lee(suya).status, lee(nueva).status), (404, 200))
        de_laura = direccion(laura)
        ana.post(US, dict(op="suspender", id=c.ids["laura"]))
        b.ok("Al suspender a alguien, su dirección se pierde", lee(de_laura).status == 404 and not c.usuario("laura").get("calendar"))
        de_nora = pide(nora, "crear") and direccion(nora)
        b.estado("Quien solo mira también puede tener la suya", lee(de_nora), 200)
        ana.post(US, dict(op="acceso", id=c.ids["nora"]))
        b.ok("y se pierde al restablecer su acceso", lee(de_nora).status == 404 and not c.usuario("nora").get("calendar"))
        pide(carlos, "quitar")
        b.igual("Al quitarla no queda ninguna", (lee(nueva).status, direccion(carlos)), (404, None))
        b.estado("y quitarla dos veces no falla", pide(carlos, "quitar"), 303)
        b.igual("La de las demás personas sigue", lee(toda).status, 200)
    with Empresa(env={"CRM_ACCESS": "internet"}) as c:
        ana = c.como("ana")
        ana.post(AQUI_SE_PONE, dict(op="crear"))
        r = ana.get(AQUI_SE_PONE)
        ruta = re.search(r"value='https://([^']*/crm(/calendario/[^']+\.ics))'", r.text)
        q = urllib.parse.quote
        b.contiene("Por internet se ofrecen el iPhone, Google y Outlook, cada uno con su enlace", r, f"href='webcal://{ruta[1]}'", "https://calendar.google.com/calendar/r?cid=" + q("webcal://" + ruta[1], safe=""), "https://outlook.live.com/calendar/0/addfromweb?url=" + q("https://" + ruta[1], safe=""))
        b.estado("y se lee sin sesión ni red privada", c.req("GET", ruta[2], cookie="", headers={"tailscale-user-login": ""}), 200)
        b.sin("sin el aviso de la red privada", r, "red privada")
