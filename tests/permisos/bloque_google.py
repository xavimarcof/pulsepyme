"""Bloque 32 · La agenda en Google Calendar, en los dos sentidos.

El conector es el de verdad, con su almacén cifrado; Google es un calendario falso en este mismo equipo. Lo
que se comprueba es lo que ve y lo que pierde una persona: que una cita no salga dos veces, que lo que mueve
en el móvil se mueva aquí con sus permisos, y que nada se borre por un error."""
import datetime, threading
from urllib.parse import quote
from zoneinfo import ZoneInfo

from marco import *

sys.path.insert(0, str(RAIZ / "google"))

SITIO = "/agenda/google"
CORREO = "carlos.personal@correo.example"


def servir(c):
    """El conector de Google atendiendo al CRM, y el Google falso con el que habla."""
    from calendario_falso import CLIENT, Calendario
    from connector import Connector, serve
    from cryptography.fernet import Fernet

    g = Calendario()
    carpeta = pathlib.Path(c.dir) / "google"
    almacen = carpeta / "almacen"
    almacen.mkdir(parents=True, exist_ok=True)
    k = Connector(almacen, c.origen, Fernet.generate_key(), g)
    threading.Thread(target=serve, args=(k, carpeta), daemon=True).start()
    c.espera(lambda: (carpeta / "google.sock").exists())
    return g, k, lambda: k.process(dict(v=2, op="client_set", **CLIENT))


def ejecutar(b):
    try:
        import cryptography  # noqa: F401
    except ImportError:
        return b.omitir("La agenda en Google Calendar", "falta el módulo «cryptography» de Python")
    carpeta = tempfile.mkdtemp(prefix="g")
    with Empresa(env={"CRM_GOOGLE_DIR": carpeta + "/google"}) as c:
        c.espera = lambda f, n=60: next((True for _ in range(n) if f() or time.sleep(0.1)), False)
        guarda, c.dir = c.dir, carpeta
        g, k, alta = servir(c)
        c.dir = guarda
        ana, carlos, laura = c.como("ana"), c.como("carlos"), c.como("laura")
        pide = lambda cli, op, **d: cli.post(SITIO, dict(d, op=op))
        ahora = lambda cli=carlos: pide(cli, "ahora")
        tarjeta = lambda cli=carlos: visible(cli.get("/agenda/calendario").text)
        titulos = lambda correo=CORREO: sorted(e["summary"] for e in g.live(correo))
        fichas = {f["id"]: f for f in c.estado()["contacts"]}
        lleva = lambda quien: [i for i, f in fichas.items() if f.get("assigned") == login(quien) and f["stage"] != "Archivado"]
        suya, otra = lleva("carlos")[:2]
        ajena = lleva("laura")[0]

        def conectar(cli, correo, **kw):
            r = pide(cli, "conectar", **kw)
            url = html.unescape(re.search(r"https://accounts\.google\.com/[^'\"<>\s]+", r.text)[0])
            estado, codigo = g.consent(url, correo)
            vuelta = cli.get(f"/ajustes/correo/google/retorno?state={estado}&code={codigo}")
            return vuelta, lambda quien=cli: pide(quien, "terminar", state=estado, code=codigo)

        def tarea(ident, texto):
            for i, t in enumerate(c.ficha(ident)["tasks"]):
                if t["text"] == texto:
                    return i, dict(t["schedule"], **t)
            return None, None

        # ── antes de conectar ──
        b.contiene("Sin dar de alta el CRM en Google se dice qué falta", ana.get("/agenda/calendario"), "Antes hay que dar de alta el CRM en Google", "/ajustes/integraciones/google")
        b.contiene("y a quien no puede hacerlo, quién", carlos.get("/agenda/calendario"), "quien administra el CRM tiene que darlo de alta")
        alta()
        b.contiene("Con ella, se ofrece", carlos.get("/agenda/calendario"), "Conectar con Google")
        b.ok("El permiso no lo pide nadie desde otra web", carlos.post(SITIO, dict(op="conectar"), origin="https://otra.example").status == 403)

        # ── conectar ──
        carlos.post("/guardar", dict(op="tarea", id=suya, text="Llevar muestras", date=dia(2), tipo="Reunión", hora="10:30", duracion="45", lugar="Calle Mayor 3", aviso="auto"))
        carlos.post("/guardar", dict(op="tarea", id=suya, text="Repasar el precio", date=dia(3), tipo="Seguimiento", aviso="auto"))
        ana.post("/guardar", dict(op="tarea", id=ajena, text="Cosa de Laura", date=dia(2), tipo="Seguimiento", aviso="auto"))
        vuelta, termina = conectar(carlos, CORREO)
        b.contiene("Al volver de Google hay que confirmar", vuelta, "terminar", "tu calendario")
        b.ok("y no vale con la sesión de otra persona", "caducado" in visible(seguir(c, termina(laura), who=login("laura")).text) and not k.links, k.links)
        vuelta, termina = conectar(carlos, CORREO)
        b.estado("Con la suya, sí", termina(), 303)
        b.contiene("La pantalla dice con qué cuenta y que está al día", carlos.get("/agenda/calendario"), CORREO, "Al día")
        nombre = fichas[suya]["name"]
        sale = titulos()
        b.ok("Sale lo suyo", f"Reunión · {nombre}: Llevar muestras" in sale and f"Seguimiento · {nombre}: Repasar el precio" in sale, sale)
        b.ok("y nada de los demás", not any("Cosa de Laura" in t for t in sale), sale)
        b.igual("en un calendario propio con el nombre de la empresa", len(g.of(CORREO)), 1)
        cita = next(e for e in g.live(CORREO) if "muestras" in e["summary"])
        dura = datetime.datetime.fromisoformat(cita["end"]["dateTime"].replace("Z", "+00:00")) - datetime.datetime.fromisoformat(cita["start"]["dateTime"].replace("Z", "+00:00"))
        local = datetime.datetime.fromisoformat(cita["start"]["dateTime"].replace("Z", "+00:00")).astimezone(ZoneInfo("Europe/Madrid"))
        b.igual("a su hora, con lo que dura y el sitio", (local.strftime("%Y-%m-%d %H:%M"), dura.seconds // 60, cita["location"]), (dia(2) + " 10:30", 45, "Calle Mayor 3"))
        b.contiene("con el enlace a su ficha", cita["description"], f"{c.origen}/crm/f/{suya}")
        llama = f"Teléfono: {fichas[suya]['phone']}"
        b.contiene("y su teléfono, para llamar desde el calendario", cita["description"], llama)
        n = len(g.calls)
        ahora()
        b.igual("Si no cambia nada, no se escribe nada", ([m for m, *_ in g.calls[n:]], len(titulos())), (["GET"], len(sale)))

        # ── de Google al CRM ──
        manana = lambda hora, d=4: f"{dia(d)}T{hora}:00+0{int(datetime.datetime.fromisoformat(f'{dia(d)}T{hora}').replace(tzinfo=ZoneInfo('Europe/Madrid')).utcoffset().seconds / 3600)}:00"
        g.move(CORREO, "muestras", start=dict(dateTime=manana("17:00")), end=dict(dateTime=manana("18:00")), location="Su tienda")
        ahora()
        i, t = tarea(suya, "Llevar muestras")
        b.igual("Lo que se mueve en el móvil se mueve aquí", (t["date"], t["time"], t["minutes"], t["place"]), (dia(4), "17:00", 60, "Su tienda"))
        b.contiene("y el historial dice de dónde viene", visible(carlos.get(f"/f/{suya}").text), "desde Google Calendar")
        g.move(CORREO, "muestras", summary=f"Reunión · {nombre}: Llevar el muestrario nuevo")
        ahora()
        i, t = tarea(suya, "Llevar el muestrario nuevo")
        b.ok("Si se cambia el texto, cambia el texto y nada más", t and (t["date"], t["time"], t["kind"]) == (dia(4), "17:00", "Reunión"), c.ficha(suya)["tasks"])
        g.move(CORREO, "precio", start=dict(dateTime=manana("09:15", 5)), end=dict(dateTime=manana("09:30", 5)))
        ahora()
        _, t = tarea(suya, "Repasar el precio")
        b.igual("Una de todo el día puede pasar a tener hora", (t["date"], t["time"], t["minutes"]), (dia(5), "09:15", 15))
        g.move(CORREO, "precio", start=dict(date=dia(6)), end=dict(date=dia(7)))
        ahora()
        _, t = tarea(suya, "Repasar el precio")
        b.igual("y al revés", (t["date"], t.get("time") or ""), (dia(6), ""))
        n = len(g.calls)
        ahora()
        b.igual("Lo que ha llegado de Google no rebota", [m for m, *_ in g.calls[n:]], ["GET"])

        # ── los dos a la vez ──
        i, _ = tarea(suya, "Repasar el precio")
        b.estado("(se reprograma en el CRM)", carlos.post("/guardar", dict(op="reprogramar", id=suya, index=i, reference=c.ficha(suya)["tasks"][i]["uid"], aviso="auto", text="Repasar el precio", date=dia(8), tipo="Seguimiento")), 303)
        g.move(CORREO, "precio", start=dict(date=dia(9)), end=dict(date=dia(10)))
        ahora()
        _, t = tarea(suya, "Repasar el precio")
        e = next(e for e in g.live(CORREO) if "precio" in e["summary"])
        b.igual("Si se ha cambiado en los dos sitios, vale lo del CRM", (t["date"], e["start"].get("date")), (dia(8), dia(8)))

        # ── cancelar ──
        carlos.post("/guardar", dict(op="tarea", id=otra, text="Se cancela aquí", date=dia(3), tipo="Seguimiento", aviso="auto"))
        carlos.post("/guardar", dict(op="tarea", id=otra, text="Se borra allí", date=dia(3), tipo="Seguimiento", aviso="auto"))
        ahora()
        b.igual("(están las dos)", sum("Se " in t for t in titulos()), 2)
        g.erase(CORREO, "Se borra allí")
        i, _ = tarea(otra, "Se cancela aquí")
        carlos.post("/guardar", dict(op="cancelar_actividad", id=otra, index=i, reference=c.ficha(otra)["tasks"][i]["uid"], status="confirmar"))
        ahora()
        b.igual("Lo que se cancela aquí se va de allí", [t for t in titulos() if "Se " in t], [])
        b.ok("y lo que se borra allí queda cancelado aquí", tarea(otra, "Se borra allí")[1].get("cancelled"), tarea(otra, "Se borra allí"))
        i, _ = tarea(suya, "Repasar el precio")
        carlos.post("/guardar", dict(op="hecho", id=suya, index=i))
        ahora()
        b.ok("Lo hecho se queda marcado", any(t.startswith("✓ ") and "precio" in t for t in titulos()), titulos())
        g.erase(CORREO, "precio")
        ahora(), ahora()
        b.ok("y si allí se quita, no vuelve ni se deshace aquí", tarea(suya, "Repasar el precio")[1]["done"] and not any("precio" in t for t in titulos()))

        # ── un accidente no se lleva la agenda ──
        for x in range(12):
            carlos.post("/guardar", dict(op="tarea", id=otra, text=f"Visita {x}", date=dia(10 + x), tipo="Seguimiento", aviso="auto"))
        ahora()
        g.erase(CORREO, "Visita")
        ahora()
        b.igual("Si desaparecen muchas de golpe, no se cancelan: se vuelven a poner", (sum("Visita" in t for t in titulos()), sum("Visita" in t["text"] and not t.get("cancelled") for t in c.ficha(otra)["tasks"])), (12, 12))
        b.contiene("y se cuenta", tarjeta(), "De golpe desaparecieron 12 citas")
        g.floor = 10**6
        g.of(CORREO)[0]["events"].clear()
        ahora()
        b.igual("Tampoco si Google pide empezar de cero y ya no las tiene", (sum("Visita" in t for t in titulos()), sum(bool(t.get("cancelled")) for t in c.ficha(otra)["tasks"] if "Visita" in t["text"])), (12, 0))
        g.floor = 0

        # ── lo apuntado en el móvil ──
        g.note(CORREO, f"Comida con {nombre}", dict(dateTime=manana("14:00")), dict(dateTime=manana("15:30")), location="Casa Pepe")
        g.note(CORREO, "Dentista <b>", dict(date=dia(4)), dict(date=dia(5)))
        g.note(CORREO, "Gimnasio", dict(date=dia(4)), dict(date=dia(5)), recurrence=["RRULE:FREQ=WEEKLY"])
        ahora()
        t = carlos.get("/agenda").text
        b.ok("Lo que se apunta en Google espera en la agenda a que se diga con quién es", "De tu Google Calendar, sin contacto" in t and f"Comida con {nombre}" in t and "Dentista &lt;b&gt;" in t and "Dentista <b>" not in t)
        b.ok("y propone a quien nombra", f"Es de {nombre}" in t, resumen(carlos.get("/agenda")))
        apellido = nombre.split()[-1]
        solo = sum(apellido in f["name"].split() for f in fichas.values() if f["stage"] != "Archivado" and f.get("assigned") == login("carlos")) == 1
        g.note(CORREO, f"Café {apellido.lower()}", dict(dateTime=manana("12:00")), dict(dateTime=manana("12:30")))
        ahora()
        fila = carlos.get("/agenda").text.split(f"Café {apellido.lower()}")[1].split("class=row")[0]
        b.igual("Basta el apellido, si solo hay una persona que se llame así", f"Es de {nombre}" in fila, solo)
        pide(carlos, "dejar", cita=re.search(r"name=cita value='([^']+)'", fila)[1])
        b.ok("Lo que se repite no se trae", "Gimnasio" not in t)
        b.sin("Solo lo ve su dueña o dueño", ana.get("/agenda"), "Dentista", "Comida con")
        cual = lambda texto: next(html.unescape(x[1]) for x in re.finditer(r"name=cita value='([^']+)'", carlos.get("/agenda").text) if texto in carlos.get(SITIO + "?cita=" + quote(html.unescape(x[1]))).text)
        comida, dentista = cual("Comida con"), cual("Dentista")
        r = pide(carlos, "ficha", cita=comida, id=ajena)
        b.ok("No se puede poner en la ficha de otra persona", r.status in (400, 403, 404) and not any("Comida" in x["text"] for x in c.ficha(ajena)["tasks"]), r.status)
        b.estado("De otra persona no se lee", laura.get(SITIO + "?cita=" + quote(comida)), 404, 403)
        b.estado("Se pone en su ficha", pide(carlos, "ficha", cita=comida, id=suya), 303)
        _, t = tarea(suya, f"Comida con {nombre}")
        b.igual("con su hora y su sitio", (t["date"], t["time"], t["minutes"], t["place"], t["kind"]), (dia(4), "14:00", 90, "Casa Pepe", "Reunión"))
        pide(carlos, "dejar", cita=dentista)
        ahora()
        b.igual("y no sale dos veces", sum("Comida con" in x for x in titulos()), 1)
        b.sin("De la descartada no se vuelve a preguntar", carlos.get("/agenda"), "Dentista", "De tu Google Calendar, sin contacto")
        b.ok("pero sigue en su calendario", any("Dentista" in x for x in titulos()))

        # ── lo que se ve ──
        pide(carlos, "ajustar", bare="1")
        ahora()
        b.igual("Sin nombres ni textos no queda ninguno de los clientes", [x for x in titulos() if nombre in x or "Visita" in x or "muestrario" in x], [])
        notas = lambda: [e.get("description", "") for e in g.live(CORREO)]
        b.igual("ni ningún teléfono", [x for x in notas() if "Teléfono:" in x or "Empresa:" in x], [])
        pide(carlos, "ajustar")
        ahora()
        b.ok("y vuelven al quitarlo, sin haber perdido nada", sum("Visita" in x for x in titulos()) == 12 and tarea(suya, "Llevar el muestrario nuevo")[1])
        b.ok("con sus teléfonos", any(llama in x for x in notas()), notas())

        # ── permisos que cambian ──
        b.estado("(la ficha pasa a otra persona)", ana.post("/guardar", dict(op="asignar", id=otra, name=login("laura"))), 303)
        ahora()
        b.igual("Lo que deja de llevar se va de su calendario", sum("Visita" in x for x in titulos()), 0)
        b.igual("y no se cancela", sum(bool(t.get("cancelled")) for t in c.ficha(otra)["tasks"] if "Visita" in t["text"]), 0)

        # ── cuando no va ──
        g.fault("/events", 503, times=9)
        ahora()
        b.contiene("Si Google no contesta, se dice", tarjeta(), "Requiere atención", "Google no contesta")
        g.faults.clear()
        g.fault("/events", 403, "accessNotConfigured", times=9)
        ahora()
        b.contiene("Si falta activar algo en Google, se dice qué", tarjeta(), "Falta activar «Google Calendar API»")
        g.faults.clear()
        ahora()
        b.contiene("y se arregla solo", tarjeta(), "Al día")
        cuantas = sum(not t["done"] and not t.get("cancelled") for t in c.ficha(suya)["tasks"])
        del g.calendars[next(x for x, v in g.calendars.items() if v["owner"] == CORREO)]
        ahora()
        b.contiene("Si se borra el calendario entero, se pregunta", tarjeta(), "Has borrado el calendario del CRM en Google", "Volver a crear el calendario")
        b.igual("y aquí no se toca nada", sum(not t["done"] and not t.get("cancelled") for t in c.ficha(suya)["tasks"]), cuantas)
        ahora()
        b.ok("Se vuelve a crear", len(g.of(CORREO)) == 1 and any("muestrario" in x for x in titulos()), titulos())
        g.revoke(CORREO)
        ahora()
        b.contiene("Si se retira el permiso, se pide volver a conectar", tarjeta(), "ya no nos deja entrar", "Volver a conectar")
        conectar(carlos, CORREO)[1]()
        b.igual("y al volver es el mismo calendario, sin repetir nada", (len(g.of(CORREO)), sum("muestrario" in x for x in titulos())), (1, 1))

        # ── irse ──
        b.ok("En las copias no va nada de Google", "refresco" not in c.copia().decode("utf-8", "replace") and "Dentista" not in c.copia().decode("utf-8", "replace"))
        conectar(laura, "laura.personal@correo.example")[1]()
        b.ok("(Laura también)", len(g.live("laura.personal@correo.example")) > 0)
        ana.post(US, dict(op="suspender", id=c.ids["laura"]))
        b.estado("Se desconecta", pide(carlos, "quitar"), 303)
        b.igual("y se borra de Google su calendario", len(g.of(CORREO)), 0)
        b.contiene("La pantalla vuelve a ofrecerlo", carlos.get("/agenda/calendario"), "Conectar con Google")
        b.ok("y en el CRM se queda todo", tarea(suya, "Llevar el muestrario nuevo")[1])
        b.ok("Queda en el registro, sin la cuenta de Google", any("Google Calendar" in json.dumps(a, ensure_ascii=False) for a in c.registro()) and CORREO not in json.dumps(c.registro()))
        b.ok("A quien se suspende se le quita en un minuto, sin que haga nada", c.espera(lambda: not g.of("laura.personal@correo.example"), 750), g.of("laura.personal@correo.example"))
    shutil.rmtree(carpeta, ignore_errors=True)
