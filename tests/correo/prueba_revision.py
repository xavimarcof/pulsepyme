#!/usr/bin/env python3
"""La revisión con IA de lo que llega, de punta a punta: entra un correo, la IA dice qué es y su propuesta queda por
confirmar. Nunca contesta, y que ella falle no le pasa a ningún correo.

    BIN=/ruta/al/binario python3 -B tests/correo/prueba_revision.py [bloque…]

El correo lo ponen los operarios simulados y la IA, un proveedor de mentira (`revision.Ia`) que contesta a cada correo
lo que se haya dicho para su asunto. Nada sale de la máquina.
"""
import json, pathlib, re, sys, time, traceback

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
from arnes import Correo, D, OWNER, login  # noqa: E402
from prueba_envio import Bloque, empresa, entrega, espera, limpio, pide, uno  # noqa: E402
from prueba_rebotes import ANA, HOLA, VENTAS, aviso, ficha  # noqa: E402
from revision import PETICION, Ia, almacen, respuesta  # noqa: E402


class Escena:
    """La empresa ficticia con su correo y la IA conectada. `dichos[asunto]` es lo que contesta de cada uno."""

    def __init__(self, activa=True, **kw):
        self.c = c = Correo(sim=["--sent-delay", "0.2"], **kw).start()
        self.dichos = {}
        c.preparar(sincroniza=False)
        self.ia = Ia(c, self.dice)
        self.ia.conecta(c)
        self.H = c.ids[HOLA]
        c.sincronizar(self.H)
        empresa(c, undo=0, ai=True)
        if activa:
            self.revisa()

    def dice(self, texto):
        if not texto.startswith(PETICION):
            return "Otra cosa"
        asunto = json.loads(texto.split("\n", 1)[1])["correo"].split("\n", 1)[0]
        x = self.dichos.get(asunto, respuesta("revisar", "No lo tengo claro", "otro"))
        return x() if callable(x) else x

    def revisa(self, si=1, **k):
        self.c.configurar(self.H, **(dict(nombre="Atención general", todos=1, ventana=90, ai=1, revisar=si) | k))

    def llega(self, asunto, de="persona@cliente-nuevo.example", texto="Hola", dice=None, sincroniza=True, **k):
        if dice:
            self.dichos[asunto] = dice
        entrega(self.c, HOLA, asunto, de=("", de), texto=texto, **k)
        if sincroniza:
            self.c.sincronizar(self.H)

    def leidos(self):
        """Los asuntos que ha visto la IA, en orden."""
        return [json.loads(x.split("\n", 1)[1])["correo"].split("\n", 1)[0] for x in self.ia.pedido if x.startswith(PETICION)]

    def mensaje(self, asunto):
        return next((m for m in almacen(self.c)["msgs"] if m["subject"] == asunto), None)

    def dicho(self, asunto, s=20):
        """Lo que quedó anotado en el mensaje."""
        m = espera(lambda: (x := self.mensaje(asunto)) and x.get("review") and x, s, 0.5)
        return m and m["review"]["what"]

    def esperan(self):
        return sorted(k for k in almacen(self.c)["metas"] if k.startswith("revisar:"))

    def persona(self, correo):
        return next((x for x in almacen(self.c)["cab"]["contacts"] if x["email"] == correo), None)

    def cierra(self):
        self.ia.cierra()
        self.c.close()


# ═════════════════════════════════════════════════════════════ 1 · apagada hasta que alguien la activa
def activar(b):
    e = Escena(activa=False)
    c = e.c
    try:
        cuenta = lambda i=e.H: c.get(f"/ajustes/correo/cuenta/{i}").text
        casilla = lambda t: (re.search(r"<input type=checkbox name=revisar value=1( checked)?>", t) or [None, None])
        b.igual("viene apagada", (casilla(cuenta())[0] is not None, casilla(cuenta())[1]), (True, None))
        b.c("dice lo que hace y lo que no", all(x in limpio(cuenta()) for x in ("sin que nadie se lo pida", "No contesta ni envía nada", "ni lo que llegó antes de activarla")))
        e.llega("ZXI de antes")
        time.sleep(8)
        b.igual("apagada, la IA no lee nada aunque la empresa tenga la IA del correo autorizada", e.leidos(), [])
        e.revisa()
        b.igual("activada, queda marcada", casilla(cuenta())[1], " checked")
        e.llega("ZXI de después")
        b.igual("lee lo que llega desde entonces", e.dicho("ZXI de después"), "Revisión manual")
        time.sleep(4)
        b.igual("y no lo de antes", e.leidos(), ["ZXI de después"])
        # Va por cuenta.
        V = c.ids[VENTAS]
        entrega(c, VENTAS, "ZXI en ventas", de=("", "otra@cliente-nuevo.example"))
        c.sincronizar(V)
        time.sleep(5)
        b.igual("en otra cuenta, nada", e.leidos(), ["ZXI de después"])
        b.igual("en un buzón personal no se ofrece", casilla(cuenta(c.ids[ANA]))[0], None)
        c.configurar(c.ids[ANA], nombre="Ana García", tipo="personal", titular=OWNER, personal_ok=1, ventana=90, ai=1, revisar=1)
        entrega(c, ANA, "ZXI personal", de=("", "otra@cliente-nuevo.example"))
        c.sincronizar(c.ids[ANA])
        time.sleep(5)
        b.igual("ni se activa forzándolo", (e.leidos(), almacen(c)["cuentas"][ANA].get("review", 0)), (["ZXI de después"], 0))
        # Guardar otra cosa de la cuenta no reinicia desde cuándo revisa.
        desde = almacen(c)["cuentas"][HOLA]["review"]
        time.sleep(1.1)
        e.revisa(nombre="Atención")
        b.igual("volver a guardar la cuenta no cambia desde cuándo", almacen(c)["cuentas"][HOLA]["review"], desde)
        e.revisa(0)
        e.llega("ZXI apagada otra vez")
        time.sleep(5)
        b.igual("al apagarla deja de leer", e.leidos(), ["ZXI de después"])
        r = pide(c, "POST", "/ajustes/correo", dict(op="cuenta", id=e.H, nombre="X", todos=1, cada=0, ventana=90, ai=1, revisar=1), who="laura")
        b.igual("no la activa quien no administra el correo", (r.status, almacen(c)["cuentas"][HOLA].get("review", 0)), (403, 0))
    finally:
        e.cierra()


# ═════════════════════════════════════════════════════════════ 2 · lo que hace con cada uno
def clases(b):
    e = Escena()
    c = e.c
    try:
        nueva, suya, robo = "nerea@cliente-nuevo.example", "marta@cliente1.example", "proveedor@luz.example"
        n = len(almacen(c)["cab"]["contacts"])
        propuesta = dict(nombre="Nerea Sanz", empresa="Inventada S.L.", telefono="600 111 222", prioridad="alta", faltan="El plazo", seguimiento="Llamar a Nerea", asunto="Tu tienda", respuesta="Hola, Nerea:\n¿para cuándo la necesitas? <b>")
        e.llega("ZXI tienda", nueva, "Soy Nerea Sanz. Quiero una tienda. Mi teléfono es 600 111 222.", respuesta("lead", "Pide una <tienda>. Conviene llamar.", **propuesta))
        b.igual("quien pide algo y no tenía ficha: potencial cliente", e.dicho("ZXI tienda"), "Potencial cliente")
        p = e.persona(nueva)
        b.c("se le hace la ficha, como lead", p and p["stage"] == "Lead" and len(almacen(c)["cab"]["contacts"]) == n + 1, p)
        m = e.mensaje("ZXI tienda")
        b.igual("el mensaje queda con su ficha y su categoría, sin leer y donde estaba", (m.get("contact"), m.get("cat"), m["flags"] & 1, m["folder"]), (p["id"], "lead", 1, 0))
        pedido = json.loads(e.ia.pedido[-1].split("\n", 1)[1])
        b.c("a la IA le llega el asunto y el texto, y si es conocido; ninguna dirección", pedido["conocido"] is False and "Quiero una tienda" in pedido["correo"] and "@" not in e.ia.pedido[-1].split("\n", 1)[1], pedido)
        t = c.get("/revisar").text
        b.c("queda en «Por revisar», con su prioridad y sin pintar lo que venga escrito", "Pide una &lt;tienda&gt;. Conviene llamar." in t and "Prioridad Alta" in limpio(t) and f"/crm/f/{p['id']}#ia-{m['id']}" in t, limpio(t)[:600])
        t = c.get(f"/f/{p['id']}").text
        b.c("en la ficha: los datos que estaban en el correo, y no los inventados", "value='Nerea Sanz'" in t and "value='600 111 222'" in t and "Inventada" not in t, limpio(t)[:900])
        b.c("el seguimiento, lo que falta y la respuesta para revisarla", all(x in limpio(t) for x in ("Llamar a Nerea", "El plazo", "¿para cuándo la necesitas?")) and "necesitas? <b>" not in t and f"/crm/buzon/redactar?ct={p['id']}&propuesta={m['id']}" in t)
        # Una persona le da salida.
        r = pide(c, "GET", f"/buzon/redactar?ct={p['id']}&propuesta={m['id']}").text
        campo = lambda k: next((x or y for x, y in re.findall(rf"name={k} [^>]*?value=(?:'([^']*)'|([^\s>]+))", r)), "")
        b.c("el redactor se abre con la respuesta, en la conversación y a quien escribió", nueva in campo("para") and campo("asunto") == "Re: ZXI tienda" and "¿para cuándo la necesitas?" in r and "Quiero una tienda" in r, (campo("para"), campo("asunto")))
        b.igual("hasta aquí no ha salido nada", len(c.enviados()), 0)

        e.llega("ZXI ampliar", suya, "¿Podéis ampliar la web?", respuesta("cliente", "Quiere ampliar la web", asunto="Re: ampliar", respuesta="Claro."))
        b.igual("quien ya tiene ficha: cliente existente", e.dicho("ZXI ampliar"), "Cliente existente")
        b.c("con la propuesta en la suya", len(e.persona(suya)["proposals"]) == 1 and json.loads(e.ia.pedido[-1].split("\n", 1)[1])["conocido"] is True)
        e.llega("ZXI otra vez", suya, "Quiero otra web", respuesta("lead", "Quiere otra web"))
        b.igual("si la IA lo toma por nuevo, el programa sabe que no: contacto existente", (e.dicho("ZXI otra vez"), len(almacen(c)["cab"]["contacts"])), ("Contacto existente", n + 1))
        e.llega("ZXI factura", robo, "Adjuntamos la factura", respuesta("administracion", "Factura de la luz", "otro"))
        e.llega("ZXI oferta", "ventas@anuncios.example", "Compra ya", respuesta("spam", "Publicidad", "otro"))
        b.igual("proveedores y publicidad se dicen, y no se les hace ficha", (e.dicho("ZXI factura"), e.dicho("ZXI oferta"), len(almacen(c)["cab"]["contacts"])), ("Proveedor o administración", "Spam o publicidad", n + 1))
        b.igual("la publicidad no se mueve a ningún sitio", (e.mensaje("ZXI oferta")["folder"], e.mensaje("ZXI oferta").get("cat")), (0, "spam"))
        e.llega("ZXI desconocida", "nadie@cliente-x.example", "Lo de siempre", respuesta("cliente", "Dice que es cliente"))
        b.igual("dice que es cliente y no consta: que lo mire una persona, sin ficha", (e.dicho("ZXI desconocida"), e.persona("nadie@cliente-x.example")), ("Revisión manual", None))
        e.llega("ZXI baja", suya, "No me escribáis más", respuesta("lead", "No quiere más correos", "baja", asunto="Hola", respuesta="Compra"))
        b.igual("una baja no trae propuesta, diga lo que diga la IA", (e.dicho("ZXI baja"), len(e.persona(suya)["proposals"])), ("Revisión manual", 2))
        ficticia = ficha(c, "Archivada", "archivo@cliente-y.example")
        c.post("/guardar", dict(op="fase", id=ficticia, stage="Archivado"))
        antes = len(e.leidos())
        e.llega("ZXI archivada", "archivo@cliente-y.example", "Hola otra vez")
        b.c("de quien se ha archivado no se le enseña nada", espera(lambda: not e.esperan(), 15) and len(e.leidos()) == antes, e.leidos()[antes:])
        b.igual("y en todo esto no ha salido ni un correo", len(c.enviados()), 0)
        uso = limpio(c.get("/ajustes/control").text)
        b.igual("lo gastado cuenta en los límites de siempre", re.findall(r"Peticiones de hoy (\d+) de", uso), [str(len(e.ia.pedido))])

        # Al enviarla, la propuesta deja de esperar.
        d = {k: campo(k) for k in ("para", "asunto", "n", "ct", "origen", "tipo", "propuesta", "quien")}
        d.update(c=e.H, html="<p>¿Para cuándo?</p>", op="enviar", b=0)
        r = pide(c, "POST", "/buzon/enviar", d)
        b.c("la envía una persona, y sale una", r.status == 303 and espera(lambda: len(c.enviados()) == 1, 15) and [x["a"] for x in c.enviados()[0]["to"]] == [nueva], (r.status, r.headers.get("location")))
        b.c("la propuesta ya no ofrece esa respuesta", espera(lambda: "propuesta=" not in c.get(f"/f/{p['id']}").text, 10))
        r = pide(c, "GET", f"/buzon/redactar?ct={p['id']}&propuesta={m['id']}").text
        b.c("y volver a abrir el enlace lo dice", "ya se ha contestado o descartado" in limpio(r), limpio(r)[:300])
    finally:
        e.cierra()


# ═════════════════════════════════════════════════════════════ 3 · lo que no se le enseña
def ajenos(b):
    e = Escena()
    c = e.c
    try:
        e.llega("ZXI aviso", sincroniza=False)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("postfix", "x@y.example", "desconocido@pulsepyme.crm")})
        e.llega("ZXI automático", "no-reply@servicio.example", "Tu código es 1234", sincroniza=False)
        e.llega("ZXI boletín", "boletin@tienda.example", "Rebajas", categoria="promocion", cabeceras={"List-Unsubscribe": "<https://tienda.example/baja>", "Precedence": "bulk"}, sincroniza=False)
        e.llega("ZXI no deseado", folder="spam", sincroniza=False)
        e.llega("ZXI enviado", HOLA, folder="sent", sincroniza=False)
        e.llega("ZXI a sí mismo", HOLA.upper(), "Nuevo mensaje de tu web", respuesta("lead", "Pide una web"), sincroniza=False)
        e.llega("ZXI de otro buzón", VENTAS, "Mirad esto", respuesta("lead", "Pide una web"), sincroniza=False)
        e.llega("ZXI reenviado", login("carlos"), "Os reenvío esto", respuesta("lead", "Pide una web"), sincroniza=False)
        c.sincronizar(e.H)
        b.igual("el de una persona se lee", e.dicho("ZXI aviso"), "Revisión manual")
        time.sleep(6)
        b.igual("ni avisos de servidores, ni robots, ni boletines, ni spam, ni lo que envía la empresa, tampoco a sí misma", (e.leidos(), e.esperan()), (["ZXI aviso"], []))
        b.c("y todos están en su sitio", all(e.mensaje(x) for x in ("ZXI automático", "ZXI boletín", "ZXI no deseado", "ZXI enviado", "ZXI a sí mismo", "ZXI de otro buzón", "ZXI reenviado")))
        b.c("y nadie de la casa acaba con ficha", not any(e.persona(x) for x in (HOLA, VENTAS, login("carlos"))))
    finally:
        e.cierra()


# ═════════════════════════════════════════════════════════════ 4 · cuando la IA falla
def fallos(b):
    e = Escena()
    c = e.c
    try:
        # No contesta.
        e.llega("ZXI sin respuesta", dice=lambda: {"error": "Sin conexión con el proveedor"})
        b.c("se le pregunta", espera(lambda: e.leidos(), 15))
        e.llega("ZXI detrás", "detras@cliente-nuevo.example", dice=respuesta("lead", "Pide precio"))
        time.sleep(3)
        entrada = c.get("/buzon").text
        b.c("sin IA el correo entra igual, y espera", "ZXI sin respuesta" in entrada and "ZXI detrás" in entrada and len(e.esperan()) == 2 and not e.mensaje("ZXI detrás").get("review"), e.esperan())
        t = limpio(c.get(f"/ajustes/correo/cuenta/{e.H}").text)
        b.c("en la cuenta se dice cuántos esperan, por qué y que no se pierde ninguno", "Esperan 2 correos: la IA no contesta" in t and "no se pierde ninguno" in t, t[-900:])
        n = len(e.leidos())
        time.sleep(6)
        b.igual("no se insiste sin parar", len(e.leidos()), n)
        c.stop()
        e.dichos["ZXI sin respuesta"] = respuesta("lead", "Pide una web")
        c.start()
        c.login(OWNER)
        # El proveedor que no contestaba está en pausa dos minutos: alguien pide que se le vuelva a preguntar.
        c.post("/ajustes/ia", dict(p="openai", op="reanudar"))
        b.igual("ni un reinicio los pierde: al volver, los lee los dos", (e.dicho("ZXI sin respuesta", 100), e.dicho("ZXI detrás", 60), e.esperan()), ("Potencial cliente", "Potencial cliente", []))
        # Contesta cualquier cosa.
        for k, x in (("texto suelto", "Es un cliente"), ("otra categoría", respuesta("urgente")), ("sin resumen", '{"categoria":"lead"}')):
            e.llega(f"ZXI {k}", f"{k.split()[0]}@cliente-raro.example", dice=x)
        # Tres intentos cada uno, con un minuto entre ellos.
        b.igual("lo que no se entiende queda para una persona, tras repetirlo", [e.dicho(f"ZXI {k}", 200) for k in ("texto suelto", "otra categoría", "sin resumen")], ["Revisión manual"] * 3)
        b.igual("sin hacer ninguna ficha", [x["email"] for x in almacen(c)["cab"]["contacts"] if x["email"].endswith("@cliente-raro.example")], [])
        b.igual("cada uno se ha preguntado tres veces", {k: e.leidos().count(f"ZXI {k}") for k in ("texto suelto", "otra categoría", "sin resumen")}, {k: 3 for k in ("texto suelto", "otra categoría", "sin resumen")})
        e.llega("ZXI con marcas", "marcas@cliente-nuevo.example", dice="```json\n" + respuesta("lead", "Pide una web") + "\n```")
        b.igual("envuelta en marcas de código sí se entiende", e.dicho("ZXI con marcas", 70), "Potencial cliente")
        # Se acaba lo del día.
        c.post("/ajustes/control", dict(limit=len(e.ia.pedido), budget="10", rate="0,01"))
        e.llega("ZXI sin límite", "limite@cliente-nuevo.example", dice=respuesta("lead", "Pide una web"))
        time.sleep(5)
        b.c("con el límite del día gastado no se le pregunta, y espera", "ZXI sin límite" not in e.leidos() and len(e.esperan()) == 1, (e.leidos()[-1], e.esperan()))
        b.igual("ni en los fallos ha salido un correo", len(c.enviados()), 0)
    finally:
        e.cierra()


# ═════════════════════════════════════════════════════════════ 5 · quién lo autoriza
def permiso(b):
    e = Escena()
    c = e.c
    try:
        empresa(c, undo=0)
        e.llega("ZXI sin permiso", dice=respuesta("lead", "Pide una web"))
        time.sleep(6)
        b.igual("si la empresa retira la autorización, no se le enseña", (e.leidos(), len(e.esperan())), ([], 1))
        t = limpio(c.get(f"/ajustes/correo/cuenta/{e.H}").text)
        b.c("y en la cuenta se dice que está parada", "La revisión está parada" in t, t[-700:])
        empresa(c, undo=0, ai=True)
        b.igual("al devolverla, lo lee", e.dicho("ZXI sin permiso"), "Potencial cliente")
        # Mientras la IA contesta, alguien la apaga.
        def apaga():
            e.revisa(0)
            return respuesta("lead", "Pide una web")
        e.llega("ZXI a medias", "medias@cliente-nuevo.example", dice=apaga)
        b.c("lo que contesta después de apagarla no se guarda", espera(lambda: not e.esperan() and "ZXI a medias" in e.leidos(), 20) and e.persona("medias@cliente-nuevo.example") is None and not e.mensaje("ZXI a medias").get("review"), e.mensaje("ZXI a medias"))
        # La copia de seguridad se lleva lo que espera.
        e.revisa()
        empresa(c, undo=0)
        e.llega("ZXI en la copia", dice=respuesta("cliente", "Escribe otra vez"))
        b.igual("lo que espera va en la copia de seguridad", len(e.esperan()), 1)
        # Y lo dicho en un mensaje solo lo ve quien puede abrirlo.
        m = e.mensaje("ZXI sin permiso")
        b.c("quien abre el correo ve qué es y su resumen", "Pide una web" in limpio(pide(c, "GET", f"/buzon/m/{m['id']}?parcial=1").text))
        b.c("quien no lo abre, no", pide(c, "GET", f"/buzon/m/{m['id']}?parcial=1", who="laura").status in (403, 404))
    finally:
        e.cierra()


BLOQUES = [activar, clases, ajenos, fallos, permiso]


def main():
    bien = mal = 0
    t0 = time.time()
    for f in BLOQUES:
        if sys.argv[1:] and f.__name__ not in sys.argv[1:]:
            continue
        b, t = Bloque(f.__name__), time.time()
        try:
            f(b)
        except Exception:
            b.fallos.append(("el bloque se ha interrumpido", traceback.format_exc()[-1200:]))
        bien, mal = bien + b.bien, mal + len(b.fallos)
        print(f"{'FALLO' if b.fallos else 'ok   '} {b.nombre} · {b.bien} comprobaciones · {time.time() - t:.0f} s", flush=True)
        for nombre, detalle in b.fallos:
            print(f"      ✗ {nombre}\n          {str(detalle)[:1500]}", flush=True)
    print(f"{'CORRECTO' if not mal else 'FALLOS'}: {bien} comprobaciones correctas, {mal} fallidas · {time.time() - t0:.0f} s")
    return 1 if mal else 0


if __name__ == "__main__":
    sys.exit(main())
