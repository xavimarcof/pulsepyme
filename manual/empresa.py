#!/usr/bin/env python3
"""La empresa ficticia del manual: la de las pruebas de correo, con más historia comercial.

    BIN=/ruta/al/binario python3 -B manual/empresa.py /ruta/datos

Deja la instancia en marcha, con su simulador de correo y su asistente simulado, hasta que exista
/ruta/datos/parar. Todo es inventado y local: ni un correo ni una consulta salen de la máquina.
La ruta tiene que ser corta: los sockets de Unix no admiten más de 107 letras.
"""
import datetime, json, os, pathlib, re, socketserver, sys, threading, time

RAIZ = pathlib.Path(__file__).resolve().parents[1]
sys.path[:0] = [str(RAIZ / "tests/correo"), str(RAIZ / "tests/permisos"), str(RAIZ / "tests/integraciones")]
from arnes import Correo  # noqa: E402
from demo import D, OWNER, dia, login, _ok  # noqa: E402
from marco import pedir  # noqa: E402
from meta_falso import CLAVE, CUENTA, SECRETO, TELEFONO, Meta, firma as sello, plantilla  # noqa: E402
from prueba_envio import empresa, entrega, guarda, manda  # noqa: E402
from prueba_rebotes import aviso  # noqa: E402
from revision import PETICION, almacen, respuesta  # noqa: E402

HOLA, VENTAS = f"hola@{D}", f"ventas@{D}"
# Lo que contestó el asistente de verdad a «¿Cómo hago un presupuesto?», con este mismo manual.
RESPUESTA = """Para hacer un presupuesto:
1. Abre la ficha del cliente y, en «Presupuestos», despliega «Nuevo presupuesto».
2. Elige una tarifa del catálogo y las unidades. Si no está en el catálogo, rellena «O escríbelo tú» con su precio sin IVA y su tipo de IVA.
3. Pulsa «Crear borrador». Se abre el presupuesto con su número, que ya no cambia.
4. Usa «Añadir línea» para sumar más conceptos, hasta 50. Para corregir uno, quítalo y añádelo de nuevo.
5. En «Condiciones y validez» pon hasta cuándo vale, en cuántos días quieres revisar la respuesta y las condiciones. Pulsa «Guardar condiciones».
6. Revísalo con «Descargar PDF». Pone «Borrador» hasta que lo marques como enviado.
Antes de empezar, revisa el nombre y el correo de la ficha: el presupuesto se queda con los que había al crearlo."""
# Lo que contesta el asistente simulado, por una palabra de la pregunta.
RESPUESTAS = [
    ("tarea para", {"tipo": "propuesta", "respuesta": "He preparado la tarea. Revísala y, si está bien, pulsa «Programar tarea».", "accion": "tarea", "id": 3, "texto": "Llamar a Lucía Navarro para cerrar el presupuesto", "fecha": dia(1)}),
    ("priorizar", {"tipo": "consulta", "accion": "ninguna", "respuesta": "Empieza por Lucía Navarro: su presupuesto de 1.452,00 € sigue sin respuesta y hoy tienes una llamada con ella.\nDespués, envía a Marta Ferrer la propuesta de mantenimiento, que lleva tres días de retraso."}),
    ("presupuesto", {"tipo": "consulta", "accion": "ninguna", "respuesta": RESPUESTA}),
]
# Lo que dice la IA del correo que revisa.
REVISION = respuesta("lead", "Pide presupuesto para una web en la que los alumnos reserven clase.", nombre="Irene Beltrán", empresa="Academia Delta", prioridad="alta", faltan="Número de páginas y fecha de lanzamiento.",
                     seguimiento="Confirmar el alcance de la web", asunto="Tu web con reservas", respuesta="Hola, Irene:\n\nGracias por escribirnos. Para prepararte un presupuesto a medida, ¿nos dices qué secciones necesitas y para cuándo te gustaría publicarla?\n\nUn saludo,\nEstudio Demo")
# Los agentes: nombre, hora, qué entregan, a qué fichas miran, qué datos leen y su encargo.
AGENTES = [
    ("Director comercial", "10:30", "informe", "", "metrics billing", "Prepara el parte de dirección con tres prioridades basadas en las cifras."),
    ("Fidelización", "10:20", "tarea", "clients", "contacts pipeline tasks quotes catalog", "Propón una tarea para cuidar a un cliente antiguo."),
    ("Cobros", "09:50", "informe", "", "receivables", "Ordena las facturas por urgencia."),
    ("Seguimiento", "09:40", "tarea", "follow", "contacts pipeline tasks quotes", "Señala la oferta que lleva más tiempo sin respuesta."),
    ("Comercial", "09:30", "presupuesto", "leads", "contacts pipeline quotes catalog", "Propón un presupuesto para la solicitud más clara."),
    ("Cualificador", "09:20", "informe", "leads", "pipeline quotes", "Ordena los contactos por lo prometedores que son."),
]

class Empresa(Correo):
    """La de las pruebas, con su nombre definitivo desde el principio: una factura guarda el del momento."""

    def post(self, path, data=(), **kw):
        if path == "/ajustes/empresa":
            data = dict(data, name="Estudio Demo", legal="Estudio Demo S.L.")
        return super().post(path, data, **kw)


class Asistente(socketserver.ThreadingUnixStreamServer):
    daemon_threads = True


class Contesta(socketserver.StreamRequestHandler):
    def handle(self):
        texto = self.rfile.read().decode("utf-8", "replace")
        if texto.startswith("{"):  # Al guardar la clave se piden los modelos.
            self.wfile.write(json.dumps({"models": ["gpt-6-luna"]}).encode())
            return
        if json.loads(texto)[1].startswith(PETICION):
            self.wfile.write(json.dumps({"text": REVISION}).encode())
            return
        pregunta = re.findall(r'\\"pregunta\\":\\"(.*?)\\"', texto)[-1:] or [texto]
        r = next((v for k, v in RESPUESTAS if k in pregunta[0].lower()), RESPUESTAS[1][1])
        self.wfile.write(json.dumps({"text": json.dumps(r, ensure_ascii=False)}).encode())


def tablon(destino):
    """Cómo van las piezas del programa, como lo deja escrito el arranque: aquí solo está el CRM."""
    ahora = int(time.time())
    filas = {"copia": dict(name="Copias de seguridad", fine=True, last=ahora - 36000, next=ahora + 50400)}
    for clave, nombre in (("buzones", "Correo"), ("google", "Google"), ("puerta", "Entrada por la web")):
        filas[clave] = dict(name=nombre, fine=True)
    nuevo = destino / "estado.nuevo"
    nuevo.write_text(json.dumps({"at": ahora, "rows": filas}))
    nuevo.replace(destino / "estado.json")


def hasta(que, tope=30):
    fin = time.time() + tope
    while time.time() < fin:
        if r := que():
            return r
        time.sleep(0.4)
    raise AssertionError("no llega")


def historia(c):
    """Lo que añade el manual a la empresa de las pruebas."""
    o = lambda path, form, who=OWNER, espera=303: _ok(c.post(path, form, who=who), espera)
    g = lambda **f: o("/guardar", f)
    for texto, precio in [("Diseño de logotipo", "350"), ("Campaña de anuncios", "480"), ("Sesión de formación en IA", "180")]:
        g(op="producto", text=texto, price=precio, rate=21)
    # Alguien recién dado de alta, que todavía no ha vinculado su aplicación
    o("/ajustes/equipo/usuarios", dict(op="crear", login=f"eva.prieto@{D}", nombre="Eva", apellidos="Prieto", cargo="Diseñadora", rol="trabajador", modo="activar"))
    # Una gestoría que solo consulta las facturas.
    o("/ajustes/equipo/dominios", {"op": "externa_crear", "nombre": "Gestoría Luna", "direcciones": "gestorialuna.example", "m.facturacion": "ver", "m.cobros": "ver", "m.vencimientos": "ver", "alcance": "todas", "importes": "si"})
    o("/ajustes/equipo/dominios", dict(op="dominios", dominios=D))
    # Oportunidades
    for i, texto, precio, prob, cierre in [(3, "Web nueva del despacho", "1452", 60, 12), (4, "Carta digital y reservas", "907,50", 40, 25), (10, "Citas en línea", "786,50", 70, 8), (4, "Campaña de primavera", "580,80", 20, 70)]:
        g(op="oportunidad", id=i, text=texto, price=precio, rate=prob, date=dia(cierre))
    # Agenda con horas
    g(op="tarea", id=3, text="Llamada con Lucía sobre plazos", date=dia(1), tipo="Llamada", hora="10:30", duracion="20", aviso="auto")
    g(op="tarea", id=8, text="Reunión de arranque", date=dia(4), tipo="Reunión", hora="16:00", duracion="60", lugar="Oficina de Reformas Campos", aviso="auto")
    # Contratos: uno firmado, otro pendiente de firma y otro por preparar
    g(op="contrato", id=1, index=0, status="nuevo", text="PRIMERA. Objeto: diseño y desarrollo de la página web corporativa.\nSEGUNDA. Plazo de entrega: seis semanas desde la aceptación.\nTERCERA. Forma de pago: 50 % al inicio y 50 % a la entrega.")
    huella = re.search(r"name=status value='([^']+)'><label class=wide>Nombre completo", c.get("/p/1/0").text)[1]
    g(op="firmar", id=1, index=0, status=huella, name="Marta Ferrer", stage="acepto")
    g(op="contrato", id=2, index=0, status="nuevo", text="PRIMERA. Objeto: tienda en línea de recambios con catálogo y pasarela de pago.\nSEGUNDA. Plazo de entrega: ocho semanas desde la firma.\nTERCERA. Forma de pago: 40 % a la firma y 60 % a la entrega.")
    # Datos fiscales de un cliente
    g(op="perfil", id=1, tax="12345678Z", person="Marta Ferrer", address="Avenida del Puerto 12, 2.º", zip="46001", city="Valencia", region="Valencia", country="España", site="clinicasonrisa.example", source="Recomendación", tags="salud, mantenimiento")
    # Proyectos con más vida
    rev = lambda k: int((re.search(r"name=rev value=(\d+)", c.get("/proyectos?open=" + k).text) or [0, 0])[1])
    p = "P-0001-001"
    o("/proyectos", dict(op="move", key=p, rev=rev(p), phase=1))
    o("/proyectos", dict(op="time", key=p, rev=rev(p), minutes=90, text="Reunión de arranque"))
    o("/proyectos", dict(op="comment", key=p, rev=rev(p), text="La clienta envía los textos el lunes."))
    for tarea in ["Catálogo de recambios", "Pasarela de pago", "Formación al cliente"]:
        o("/proyectos", dict(key="P-0002-001", rev=rev("P-0002-001"), task=tarea))
    # Un proveedor de IA conectado y un agente para cada cosa
    o("/ajustes/ia", dict(op="clave", p="openai", clave="clave-ficticia-0001"))
    o("/ajustes/control", dict(limit=100, budget="20", rate="0,02"))
    for nombre, hora, trabajo, fichas, datos, encargo in AGENTES:
        r = o("/agentes", dict(op="save", id=0, revision=0, name=nombre, kind="central:empresa", model="", secret="", job=trabajo, scope=fichas, instructions=encargo, mode="weekdays", hour=hora, **dict.fromkeys(datos.split(), "on")))
        o("/agentes", dict(op="enable", id=re.search(r"bot-(\d+)", r.location)[1], revision=1))
    # Ya lo usan a diario: la lista de primeros pasos está cerrada
    o("/estreno/empresa", dict(ir="ocultar"))
    # Una regla de clasificación, un borrador, un correo programado y uno devuelto
    o("/ajustes/correo/reglas", dict(op="crear", account=0, label="", name="Facturas de proveedores", field="asunto", value="factura", cat="factura"))
    empresa(c, undo=0, firma="Estudio Demo · Calle de la Prueba 1, 28001 Madrid", ai=True)
    # Un correo que revisa la IA, con su propuesta
    c.configurar(c.ids[HOLA], nombre="Atención general", todos=1, ventana=90, ai=1, revisar=1)
    entrega(c, HOLA, "Consulta por una web con reservas", de=("Irene Beltrán", "irene@academiadelta.example"), texto="Hola, soy Irene Beltrán, de Academia Delta. Queremos una página web en la que los alumnos reserven clase. ¿Nos pasáis presupuesto?")
    c.sincronizar(c.ids[HOLA])
    hasta(lambda: any(x["email"] == "irene@academiadelta.example" and x["proposals"] for x in almacen(c)["cab"]["contacts"]))
    firma = "<p>Un saludo,<br>Ana</p>"
    st, j = guarda(c, c=c.ids[HOLA], para="tomas@cliente10.example", asunto="Citas en línea: dos preguntas", html="<p>Hola, Tomás:</p><p>Antes de cerrar la propuesta necesito saber cuántos fisioterapeutas atienden a la vez.</p>" + firma)
    assert j.get("ok"), (st, j)
    st, j = manda(c, op="programar", cuando=dia(3) + "T09:00", c=c.ids[HOLA], para="lucia@cliente3.example", asunto="Modelo de contrato", html="<p>Hola, Lucía:</p><p>Te adjunto el modelo de contrato que hablamos.</p>" + firma)
    assert j.get("ok"), (st, j)
    mal = "rosa.marin@optica-mirada.example"
    st, j = manda(c, c=c.ids[HOLA], para=mal, asunto="Presupuesto de la web", html="<p>Hola, Rosa:</p><p>Te envío el presupuesto que me pediste. Cualquier duda, aquí estoy.</p>" + firma)
    assert j.get("ok"), (st, j)
    hasta(lambda: any(x["subject"] == "Presupuesto de la web" and x["state"] == "enviado" for x in almacen(c)["outs"]))
    # El aviso se empareja con la copia del enviado: si llegara antes que ella, tardaría minutos en mirarse otra vez.
    mid = c.enviados()[-1]["mid"]
    hasta(lambda: c.sincronizar(c.ids[HOLA]) + 1 and any(m.get("mid") == mid for m in almacen(c)["msgs"]))
    c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", mal, mid)})
    c.sincronizar(c.ids[HOLA])
    hasta(lambda: any(m.get("returns") for m in almacen(c)["msgs"] if m["subject"] == "Presupuesto de la web"))


def whatsapp(c):
    """El número de la empresa conectado, con tres conversaciones: dos de clientes y una de alguien nuevo."""
    meta = Meta("Estudio Demo")
    meta.plantillas = [
        plantilla("cita_confirmada", "Hola {{1}}, tu cita con nosotros es el {{2}}. Si no puedes venir, contesta a este mensaje."),
        plantilla("presupuesto_enviado", "Hola {{1}}, te hemos mandado por correo el presupuesto que nos pediste. ¿Tienes alguna duda?"),
        plantilla("novedades_del_mes", "Este mes, la revisión de tu web es gratis.", category="MARKETING"),
    ]
    meta.operario(c.exe, c.dir)
    _ok(c.post("/ajustes/whatsapp", dict(op="guardar", phone=TELEFONO, waba=CUENTA, token=CLAVE, secret=SECRETO), who=OWNER), 303)

    def llega(aviso):
        cuerpo = json.dumps(aviso).encode()
        assert pedir(c.sock, "POST", "/crm/hooks/whatsapp", {"content-type": "application/json", "x-hub-signature-256": sello(cuerpo)}, cuerpo)[0] == 200

    fichas = {f["id"]: f for f in almacen(c)["cab"]["contacts"]}
    tel = lambda i: "34" + re.sub(r"\D", "", fichas[i]["phone"])
    hilo = lambda i: re.search(r"/crm/whatsapp/(\d+)#", c.get(f"/f/{i}").text)[1]
    escribe = lambda de, nombre, texto, hace: llega(meta.aviso(**meta.mensaje(de, nombre, hace=hace, texto=texto)))
    escribe(tel(1), "Marta F.", "Hola, ¿podemos pasar la reunión a la semana que viene?", 7200)
    _ok(c.post("/whatsapp/" + hilo(1), dict(op="escribir", key="m1", text="Claro, Marta. ¿Te va bien el martes a las 10?")), 303)
    llega(meta.aviso(statuses=[dict(id=meta.ultimo(), status="read")]))
    escribe(tel(1), "Marta F.", "Perfecto, el martes a las 10.", 0)
    c.get("/whatsapp/" + hilo(1))
    escribe(tel(3), "Lucía", "Ya he mirado el presupuesto. ¿El precio lleva el IVA?", 300)
    escribe("34699000111", "Óscar", "Buenas, ¿hacéis tiendas en línea?", 60)


if __name__ == "__main__":
    destino = pathlib.Path(sys.argv[1]).resolve()
    destino.mkdir(parents=True, exist_ok=True)
    exe = os.path.abspath(os.environ.get("BIN") or RAIZ / "target/release/pulsepyme")
    c = Empresa(sim=["--sent-delay", "0.2"], dir=str(destino), exe=exe).start()
    ia = Asistente(str(destino / "provider.sock"), Contesta)
    threading.Thread(target=ia.serve_forever, daemon=True).start()
    try:
        c.preparar()
        historia(c)
        whatsapp(c)
        (destino / "demo.json").write_text(json.dumps(dict(c.datos, cuentas=c.ids, sesiones=dict(c.sessions), semillas=dict(c.seeds)), ensure_ascii=False, indent=1))
        print("Empresa del manual lista en", destino, flush=True)
        while not (destino / "parar").exists():
            tablon(destino)
            time.sleep(1)
    finally:
        ia.shutdown()
        c.stop()
        c.stop_sim()
