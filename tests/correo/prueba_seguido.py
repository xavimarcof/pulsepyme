"""Lo que pasa con una conversación después del primer correo.

    python3 -B tests/correo/prueba_seguido.py

Lo que se decide para una conversación (a quién está asignada, de qué ficha es, una nota interna) vale también
para lo que llega después. Se puede escribir a quien lleva una coma en el nombre, un borrador a medias no quita
a nadie de los pendientes y dos correos iguales seguidos no salen repetidos en Enviados.
"""
import datetime, html, pathlib, re, sys, time, zoneinfo

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
sys.path.insert(0, str(AQUI.parent / "integraciones"))
from prueba_redactor import abre, almacen, campos, pulsa  # noqa: E402
from prueba_envio import HOLA, PDF, VENTAS, Correo, a_la_hora, accion, empresa, entrega, espera, filas, guarda, login, manda, nota_interna, pide, salidos, sube  # noqa: E402

MADRID = zoneinfo.ZoneInfo("Europe/Madrid")
PERSONAS = "/ajustes/equipo/usuarios"
bien, mal = 0, []


def ok(nombre, cond, detalle=""):
    global bien
    if cond:
        bien += 1
    else:
        mal.append(nombre)
        print("   FALLO", nombre, str(detalle)[:300])


def suyos(c, asunto):
    return [m for m in almacen(c)["msgs"] if m["subject"] == asunto]


def llega(c, asunto, de, cuenta=HOLA, **k):
    r = entrega(c, cuenta, asunto, de=de, **k)
    c.sincronizar(c.ids[cuenta])
    return suyos(c, asunto)[-1], r


def ficha(c, **d):
    return int(re.search(r"/f/(\d+)", c.post("/guardar", dict(op="alta", company="", phone="", **d)).headers["location"])[1])


def nombres(c, H):
    i = ficha(c, name="Reformas López, S.L.", email="info@reformas-lopez.example")
    f = abre(c, f"ct={i}")
    st, t, _ = pulsa(c, f, asunto="A la ficha", html="<p>Hola</p>")
    ok("Se escribe a una ficha con una coma en el nombre", "<form class=compose" not in t, f["para"])
    ok("y sale con el nombre entero", espera(lambda: [x["to"][0]["n"] for x in salidos(c, "A la ficha")] == ["Reformas López, S.L."]), salidos(c, "A la ficha"))
    m, _ = llega(c, "Coma", ("Pérez, Juan", "juan@cliente-x.example"), cc=[{"n": "López, Marta", "a": "marta@cliente-x.example"}])
    st, t, _ = pulsa(c, abre(c, f"r={m['id']}&todos=1"), html="<p>Hola</p>")
    ok("Se responde a todos los que llevan coma", espera(lambda: [x["cc"][0]["n"] for x in salidos(c, "Re: Coma")] == ["López, Marta"]), campos(t) if "<form class=compose" in t else salidos(c, "Re: Coma"))
    for a in ("d'angelo@cliente-x.example", "info&ventas@cliente-x.example"):
        st, j = manda(c, c=H, para=a, asunto="Signos")
        ok(f"Se puede escribir a {a}", st == 200, j)
    st, j = manda(c, c=H, para="info@muñoz.example", asunto="Otro dominio")
    ok("Un dominio con ñ no se cambia por el de otra empresa", st == 422 and "munoz" not in str(j), j)
    m, _ = llega(c, "Dos respuestas", ("Formulario", "web@x.example"), reply_to="Ana <ana@y.example>, b@y.example")
    ok("Si pide que se responda a dos, se responde a las dos", all(x in abre(c, f"r={m['id']}")["para"] for x in ("ana@y.example", "b@y.example")))


def conversacion(c, H):
    u = c.datos["usuarios"]["laura"]["id"]
    c.post(f"{PERSONAS}/{u}", [("convertido", "1"), ("p.buzon.ver", "1"), ("p.buzon_lectura.ver", "1"), ("p.buzon.editar", "1")])
    m, r = llega(c, "Nave", ("Nuria", "nuria@nueva.example"))
    ve = lambda x: pide(c, "GET", f"/buzon/m/{x['id']}?parcial=2", who="laura").status
    ok("Laura solo ve lo suyo", ve(m) == 404)
    accion(c, "asignar", [m["id"]], persona=login("laura"))
    m2, _ = llega(c, "Re: Nave", ("Nuria", "nuria@nueva.example"), irt=r["mid"], texto="Adelante.")
    ok("La respuesta a una conversación asignada es de la misma persona", m2.get("assigned") == login("laura") and ve(m2) == 200, m2.get("assigned"))
    st, j = accion(c, "asignar", [m["id"]], persona=login("nora"))
    ok("No se asigna a quien no tiene bandeja", j.get("n") == 0 and suyos(c, "Nave")[0].get("assigned") == login("laura"), j)
    lista = re.search(r"<select name=persona>.*?</select>", pide(c, "GET", f"/buzon/m/{m['id']}?parcial=1").text, re.S)[0]
    ok("ni se ofrece", login("laura") in lista and login("nora") not in lista)

    i = ficha(c, name="Cliente Mano", email="mano@empresa-mano.example")
    crm = lambda op, m, **k: pide(c, "POST", "/buzon/crm", dict(op=op, m=m["id"], volver="/crm/buzon", **k))
    m, r = llega(c, "Obra", ("Contable", "contable@otra.example"))
    crm("vincular", m, ficha=i)
    m2, _ = llega(c, "Re: Obra", ("Contable", "contable@otra.example"), irt=r["mid"])
    ok("Vinculada a mano, lo siguiente va a la misma ficha", m2.get("contact") == i, m2.get("contact"))
    m3, _ = llega(c, "Re: Obra otra vez", ("Mano", "mano@empresa-mano.example"), irt=r["mid"])
    ok("y lo de quien tiene la suya, a la suya", m3.get("contact") == i)
    m, r = llega(c, "Personal", ("Mano", "mano@empresa-mano.example"))
    crm("desvincular", m)
    m2, _ = llega(c, "Re: Personal", ("Mano", "mano@empresa-mano.example"), irt=r["mid"])
    ok("Desvinculada a mano, lo siguiente tampoco se vincula", m.get("contact") == i and m2.get("contact") is None, m2.get("contact"))

    m, r = llega(c, "Con nota", ("Nico", "nico@nueva.example"))
    nota_interna(c, m["id"], "OJO: no bajar del 10 %")
    m2, _ = llega(c, "Re: Con nota", ("Nico", "nico@nueva.example"), irt=r["mid"])
    abierta = pide(c, "GET", f"/buzon/m/{m2['id']}?parcial=1", hilos=True).text
    ok("La nota interna sigue a la vista cuando contesta", abierta.count("no bajar del 10 %") == 1, abierta.count("no bajar del 10 %"))


def pendientes(c, H):
    ficha(c, name="Cliente Espera", email="espera@x.example")
    m, r = llega(c, "Espero", ("Cliente", "espera@x.example"))
    espera_ = lambda: int(re.search(r"data-total=(\d+)", pide(c, "GET", f"/buzon?v=respuesta&c={H}", hilos=True).text)[1])
    antes = espera_()
    entrega(c, HOLA, "Re: Espero", de=("Hola", HOLA), to=[{"n": "", "a": "espera@x.example"}], irt=r["mid"], folder="drafts", texto="a medias")
    c.sincronizar(H)
    ok("Un borrador a medias no quita al cliente de los pendientes", antes and espera_() == antes, (antes, espera_()))


def enviados(c, H):
    for k in range(2):
        manda(c, c=H, para="dup@x.example", asunto="Recordatorio", html=f"<p>{k}</p>")
        espera(lambda: len(salidos(c, "Recordatorio")) == k + 1)
    time.sleep(1)
    for _ in range(2):
        c.sincronizar(H)
    ok("Dos correos iguales seguidos son dos en Enviados, no cuatro", len(suyos(c, "Recordatorio")) == 2, len(suyos(c, "Recordatorio")))


def varios(c, H):
    _, j = guarda(c, c=H, para="x@x.example", asunto="Adjunto")
    sube(c, j["id"], "Presupuesto cañería – año 1 €.pdf", PDF)
    r = pide(c, "GET", f"/buzon/salida/{j['id']}/a/0")
    ok("El adjunto de un borrador se abre aunque su nombre lleve tildes", r.status == 200 and "filename*=UTF-8''Presupuesto%20ca%C3%B1er" in r.headers.get("content-disposition", ""), r.status)

    d = datetime.datetime(2026, 10, 25, 23, 30, tzinfo=MADRID)
    c.ctl("deliver", account=HOLA, message={"subject": "Noche larga", "from": {"n": "X", "a": "x@x.example"}, "date": int(d.timestamp())})
    c.sincronizar(H)
    del_ = lambda a, b: [f["asunto"] for f in filas(c, H, "todos", desde=a, hasta=b)]
    ok("El día en que cambia la hora se busca entero", del_("2026-10-25", "2026-10-25") == ["Noche larga"] and del_("2026-10-26", "2026-10-26") == [], del_("2026-10-25", "2026-10-25"))

    u = c.datos["usuarios"]["carla"]["id"]
    pagina = lambda: pide(c, "GET", f"{PERSONAS}/{u}").text
    antes = "correo programado" in pagina()
    manda(c, who="carla", c=c.ids[VENTAS], para="cliente@x.example", asunto="Mañana", op="programar", cuando=a_la_hora(600))
    ok("Antes de dar de baja a alguien se dice que tiene un correo programado", not antes and "Tiene un correo programado" in pagina())


t0 = time.time()
with Correo(sim=["--sent-delay", "0.2"]) as c:
    c.preparar(sincroniza=False)
    empresa(c, undo=0)
    H = c.ids[HOLA]
    c.sincronizar(H)
    for f in (nombres, conversacion, pendientes, enviados, varios):
        f(c, H)
print(f"{'CORRECTO' if not mal else 'FALLOS'}: {bien} comprobaciones correctas, {len(mal)} fallidas · {time.time() - t0:.1f} s")
sys.exit(1 if mal else 0)
