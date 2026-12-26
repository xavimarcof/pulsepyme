"""Bloque 24 · «Hoy» y «este mes» son los de la empresa. De medianoche a la una, o a las dos en verano, en UTC
todavía es ayer: ni se propone, ni se exige, ni se guarda ese día."""
import calendar, datetime

from marco import *

MESES = "enero febrero marzo abril mayo junio julio agosto septiembre octubre noviembre diciembre".split()


def primera_hora(c):
    """Los dos próximos cambios de mes de invierno y de verano, a las 00:30 de Madrid: 23:30 y 22:30 UTC."""
    ya = datetime.datetime.fromtimestamp(time.time() + c.real, datetime.timezone.utc)
    casos = []
    for hora, meses in ((23, (12, 1, 2)), (22, (6, 7, 8))):
        anio = ya.year
        fines = [datetime.datetime(a, m, calendar.monthrange(a, m)[1], hora, 30, tzinfo=datetime.timezone.utc) for a in (anio, anio + 1) for m in sorted(meses)]
        casos.append(next(f for f in fines if f > ya))
    return sorted(casos)


def campo(pagina):
    """El campo de la fecha del primer formulario para registrar una factura: (el máximo, el que se propone)."""
    f = re.search(r"Fecha de emisión<input[^>]*max='([^']*)' value='([^']*)'", pagina)
    return f and f.groups()


def ejecutar(b):
    if not hay_reloj():
        b.omitir("El día es el de la empresa a las 23:30 UTC de invierno y a las 22:30 de verano", "no hay compilador de C para el reloj de pruebas")
        return
    with Empresa(reloj=True) as c:
        ana = c.como("ana")
        quien = int(ana.post("/guardar", dict(op="alta", id=0, name="Noctámbula", email="noche@demo.example")).location.split("/")[-1])
        for n, instante in enumerate(primera_hora(c)):
            c.adelantar(fechas=int(instante.timestamp() - time.time() - c.real))
            c.sessions.clear()
            local = instante.replace(tzinfo=None) + datetime.timedelta(hours=24 - instante.hour)
            hoy, ayer, manana = (str(local.date() + datetime.timedelta(days=d)) for d in (0, -1, 1))
            cuando = f"{instante:%d/%m a las %H:%M} UTC"
            presupuesto = lambda **d: b.estado(f"{cuando}: el presupuesto se guarda ({d['op']})", ana.post("/guardar", dict(d, id=quien)), 303)
            presupuesto(op="presupuesto", index=0, text="Trabajo", qty=1, price="100", rate=21)
            q = c.ficha(quien)["quotes"][n]
            b.igual(f"{cuando}: el presupuesto lleva la fecha de hoy", q["date"], hoy)
            for estado in ("Enviado", "Aceptado"):
                presupuesto(op="estado", index=n, status=estado)
            for ruta in ("", "/cobros"):
                b.igual(f"{cuando}: «{ruta or '/'}» propone la factura con fecha de hoy", campo(ana.get(ruta).text), (hoy, hoy))
            factura = lambda fecha: ana.post("/mando", dict(op="invoice", key=q["number"], value=f"NOCHE-{n}", date=fecha))
            b.estado(f"{cuando}: una factura con fecha de mañana no se registra", factura(manana), 400)
            b.estado(f"{cuando}: con la de hoy, sí", factura(hoy), 303)
            mes = hoy[:7]
            b.contiene(f"{cuando}: el inicio habla del mes que empieza", ana.get(""), f"Facturado en {MESES[local.month - 1]}")
            b.estado(f"{cuando}: el objetivo es el del mes que empieza", ana.post("/mando", dict(op="goal", key=mes, value="5000")), 303)
            b.estado(f"{cuando}: el del mes que acabó ya no se cambia", ana.post("/mando", dict(op="goal", key=ayer[:7], value="5000")), 400)
            panel = c.estado()["dashboard"]
            b.igual(f"{cuando}: lo guardado lleva ese día y ese mes", (panel["invoices"][q["number"]]["date"], panel["goals"].get(mes)), (hoy, 500000))
