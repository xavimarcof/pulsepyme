#!/usr/bin/env python3
"""El relevo entre proveedores de IA, de extremo a extremo: el CRM completo contra operarios simulados.

    BIN=/ruta/al/binario python3 -B tests/integraciones/prueba_relevo.py [bloque…]

El operario (`provider.sock`) habla el protocolo de verdad, anota cada petición y contesta lo que se le
diga. Nada sale de la máquina, todas las claves son inventadas y las esperas se saltan con el reloj de
pruebas de `tests/permisos`.
"""
import html, json, os, pathlib, re, shutil, socketserver, struct, subprocess, sys, tempfile, threading, time, traceback

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
sys.path.insert(0, str(AQUI.parent / "permisos"))
sys.path.insert(0, str(AQUI.parent / "correo"))
from arnes import Correo, JSON  # noqa: E402  (tests/correo/arnes.py)
from marco import Empresa, D, OWNER, limpiar, login  # noqa: E402  (tests/permisos/marco.py)
from prueba_envio import entrega  # noqa: E402  (tests/correo/)
from prueba_integraciones import Bloque, espera, filas, limpio, secretos  # noqa: E402
from revision import PETICION, respuesta  # noqa: E402  (tests/correo/)

IA, LIMITES = "/ajustes/ia", "/ajustes/control"
CLAVES = {k: f"clave-ficticia-{k}-CENTINELA" for k in ("openai", "anthropic", "gemini", "mistral", "deepseek", "propia")}
MODELOS = {"openai": "gpt-6-luna", "anthropic": "claude-haiku-5-5", "gemini": "gemini-4-hydrogen", "mistral": "mistral-small-latest", "deepseek": "deepseek-flash", "propia": "modelo-propio"}
MESES = "ene feb mar abr may jun jul ago sep oct nov dic".split()
MINUTO, HORA, DIA = 60, 3600, 86400
# Solo está en lo que se le manda al asistente.
ASISTENTE = '{"tipo":"consulta"'


# ───────────────────────────── operario simulado ─────────────────────────────
def corta(_):
    """Contesta cerrando la conexión sin decir nada."""
    return b""


class Operario:
    """El operario de IA. `pedidos` es la lista de peticiones, en orden; `guion`, lo que contesta cada
    proveedor: un objeto, unos bytes tal cual o una función que recibe la petición."""

    def __init__(self, carpeta):
        self.pedidos, self.sondeos, self.guion, self.fuera = [], [], {}, []
        self.claves = {v: k for k, v in CLAVES.items()}
        self.fin = threading.Event()
        yo = self

        class Atiende(socketserver.StreamRequestHandler):
            def handle(self):
                salida = yo.atiende(self.rfile.read())
                try:
                    self.wfile.write(salida)
                except OSError:
                    pass  # El CRM ya no espera la respuesta.

        class Servidor(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
            daemon_threads = True

        ruta = pathlib.Path(carpeta, "provider.sock")
        ruta.unlink(missing_ok=True)
        self.servidor = Servidor(str(ruta), Atiende)
        threading.Thread(target=self.servidor.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True).start()

    def atiende(self, bruto):
        r = json.loads(bruto)
        if isinstance(r, dict):
            quien = self.claves.get(r["probe"]["secret"], "?")
            self.sondeos.append(quien)
            return json.dumps(self.guion.get("sondeo " + quien) or {"models": [MODELOS.get(quien, "m-1"), "otro-modelo"], "usage": None}).encode()
        api, texto = r
        p = {"quien": self.claves.get(api["secret"], "?"), "modelo": api["model"], "texto": texto, "url": api["url"], "tipo": api["kind"]}
        # Una clave solo viaja en su sitio, y la de cada uno, solo a su dirección.
        if "CENTINELA" in texto or bruto.count(b"CENTINELA") != 1:
            self.fuera.append(p["quien"])
        self.pedidos.append(p)
        x = self.guion.get(p["quien"])
        x = x(p) if callable(x) else x
        if x is None:
            x = {"text": self.texto(p)}
        return x if isinstance(x, bytes) else json.dumps(x).encode()

    @staticmethod
    def texto(p):
        """Lo que contestaría un modelo: al asistente, su JSON; al resto, texto."""
        t = f"Contesta {p['quien']}."
        return json.dumps({"tipo": "consulta", "respuesta": t}) if ASISTENTE in p["texto"] else t

    def cierra(self):
        self.fin.set()
        self.servidor.shutdown()
        self.servidor.server_close()

    # ── respuestas que esperan ──
    def lento(self, luego=None):
        """Una respuesta que no llega hasta que se le dé paso. Devuelve (función, llegada, paso)."""
        llegada, paso = threading.Event(), threading.Event()

        def f(p):
            llegada.set()
            while not paso.wait(0.05) and not self.fin.is_set():
                pass
            return luego if luego is not None else {"text": self.texto(p)}

        return f, llegada, paso


# ─────────────────────────────── banco de pruebas ───────────────────────────────
class Banco:
    """Una empresa ficticia con su operario y dos proveedores conectados, OpenAI y Anthropic: el primero
    entra solo en la lista. `with Banco() as x:`"""

    def __init__(self, claves=("openai", "anthropic"), dinero=True):
        self.c = Empresa()
        self.op = Operario(self.c.dir)
        self.claves, self.dinero = claves, dinero

    def __enter__(self):
        self.c.start()
        self.conecta(*self.claves)
        if self.dinero:
            self.limites()
        return self

    def __exit__(self, *_):
        self.op.cierra()
        self.c.close()

    # ── ajustes ──
    def limites(self, dia=100, mes="50", tarifa="0,05"):
        r = self.c.post(LIMITES, {"limit": dia, "budget": mes, "rate": tarifa})
        assert r.status == 303, r.status

    def ajusta(self, _op, who=None, **campos):
        """Una operación de la pantalla de proveedores. Devuelve (estado, aviso)."""
        r = self.c.post(IA, dict(campos, op=_op), who=who)
        return r.status, aviso(r)

    def conecta(self, *cuales):
        for p in cuales:
            assert self.ajusta("clave", p=p, clave=CLAVES[p])[0] == 303
            self.ajusta("modelo", p=p, modelo=MODELOS[p])

    def orden(self, *lista, who=None):
        """La lista de la empresa. Cada puesto, «proveedor» o «proveedor=modelo»."""
        campos = {}
        for n, x in enumerate(lista, 1):
            campos[f"p{n}"], _, campos[f"m{n}"] = x.partition("=")
        return self.ajusta("orden", who=who, **campos)

    # ── preguntas ──
    def di(self, **guion):
        self.op.guion.update(guion)

    def falla(self, quien, codigo, dentro=0):
        """Deja a un proveedor fallando. `dentro`: segundos hasta que diga que vuelve."""
        self.di(**{quien: dict({"error": codigo}, **({"until": self.ahora() + dentro} if dentro else {}))})

    def bien(self, *quienes):
        for q in quienes or list(self.op.guion):
            self.op.guion.pop(q, None)

    def pregunta(self, q="¿Qué hago hoy?", who=None):
        """Pregunta al asistente. Devuelve (lo que se lee, a quién se ha preguntado)."""
        n = len(self.op.pedidos)
        r = self.c.post("/chat", {"id": 0, "q": q}, who=who)
        texto = r.text if r.status == 200 else self.c.get("/chat", who=who).text
        if r.status == 303:
            leido = re.findall(r"(?s)<div class='bubble reply'>(.*?)</div>", texto)[-1]
        else:
            leido = "".join(re.findall(r"(?s)<p role=status>(.*?)</p>", texto)) or f"estado {r.status}"
        return limpio(leido).removeprefix("Asistente").strip(), [p["quien"] for p in self.op.pedidos[n:] if ASISTENTE in p["texto"]]

    def desde(self, n):
        return [p["quien"] for p in self.op.pedidos[n:]]

    def consumo(self):
        """Lo gastado hoy: peticiones por origen, el total y lo reservado este mes."""
        t = self.c.get(LIMITES).text
        filas_ = {limpio(k): int(v) for k, v in re.findall(r"<div class=row>(?:<span>)?([^<]*)(?:</span>)?<b[^>]*>(\d+)</b></div>", t)}
        t = limpio(t)
        return filas_, int(re.search(r"Peticiones de hoy (\d+) de", t)[1]), re.search(r"Gasto de este mes ([\d.,]+)", t)[1]

    # ── reloj ──
    def ahora(self):
        return int(time.time() + self.c.real)

    def pasa(self, segundos):
        """Adelanta la hora del CRM, sin tocar las sesiones."""
        self.c.adelantar(fechas=segundos)

    def se_harta(self, segundos=95):
        """Agota la espera de una petición que no contesta: adelanta el reloj y despierta al CRM."""
        self.c.adelantar(sesiones=segundos)
        self.c.get("/chat")

    # ── agentes ──
    def agente(self, nombre, tipo="central:openai", **campos):
        f = {"op": "save", "id": 0, "revision": 0, "name": nombre, "kind": tipo, "model": "", "secret": "", "job": "informe", "instructions": f"Instrucciones de {nombre}", "mode": "manual", "metrics": "on", "scope": ""}
        r = self.c.post("/agentes", dict(f, **campos))
        assert r.status == 303, limpio(r.text)[-300:]
        return re.search(r"bot-(\d+)", r.headers["location"])[1]

    def tarjeta(self, id):
        t = self.c.get("/agentes").text
        return re.search(rf"(?s)<article id='bot-{id}'>.*?</article>", t)[0]

    def manda(self, op, id):
        rev = re.search(r"name=revision value=(\d+)", self.tarjeta(id))[1]
        return self.c.post("/agentes", {"op": op, "id": id, "revision": rev}).status

    def resultado(self, id, tope=60):
        """Espera a que termine y devuelve lo que se lee en su última ejecución."""
        t = espera(lambda: (lambda x: None if "En curso" in x else x)(self.tarjeta(id)), tope, 0.1)
        assert t, "el agente no termina"
        return limpio(re.search(r"(?s)Últimas ejecuciones</h3>(.*?)</details>", t)[1])

    def ejecuta(self, id):
        n = len(self.op.pedidos)
        assert self.manda("run", id) == 303
        return self.resultado(id), self.desde(n)


def aviso(r):
    m = re.search(r"[?&]aviso=([^#&]*)", r.headers.get("location", ""))
    return re.sub("((?:%[0-9A-F]{2})+)", lambda x: bytes.fromhex(x[1].replace("%", "")).decode("utf-8", "replace"), m[1]) if m else ""


def contesta(b, texto, r, quien, lista):
    """`r` es lo que devuelve `pregunta`: comprueba quién contesta y a quién se ha preguntado."""
    b.c(texto, f"Contesta {quien}." in r[0] and r[1] == lista, r)


def bloqueadas(x):
    """Las peticiones que hoy no han salido por los límites, como se dicen en «Alertas y límites»."""
    return re.findall(r"(\d+) petici(?:ón|ones) bloqueadas? hoy", limpio(x.c.get(LIMITES).text))


def gasto(x):
    """Lo apartado este mes, en euros."""
    return float(x.consumo()[2].replace(".", "").replace(",", "."))


# ═════════════════════════════════════════════════════════════ 1 · las primeras claves
def primeras(b):
    with Banco(claves=()) as x:
        t, lista = x.pregunta()
        b.c("sin ningún proveedor conectado no sale nada, y se dice dónde se conecta", lista == [] and "Todavía no hay ninguna IA conectada" in t and "Ajustes → Inteligencia artificial" in t, (t, lista))
        b.igual("ni cuenta como bloqueada", bloqueadas(x), [])
        x.conecta("openai")
        contesta(b, "la primera clave que se conecta contesta a todo", x.pregunta(), "openai", ["openai"])
        b.igual("al operario le llegan el modelo de la clave y el texto", (x.op.pedidos[-1]["modelo"], "¿Qué hago hoy?" in x.op.pedidos[-1]["texto"]), (MODELOS["openai"], True))
        x.conecta("gemini", "deepseek")
        x.falla("openai", "limit", 2 * DIA)
        t, lista = x.pregunta()
        b.c("si falla, se dice quién y por qué, y no se prueba con otro que esté conectado pero fuera de la lista", lista == ["openai"] and "OpenAI: sin cuota hasta el" in t, (t, lista))
        t, lista = x.pregunta()
        b.igual("sin nadie más en la lista se le sigue preguntando", lista, ["openai"])
        x.bien()
        contesta(b, "y en cuanto puede, contesta", x.pregunta(), "openai", ["openai"])
        x.orden("openai", "gemini")
        contesta(b, "haber contestado quita la pausa: al poner reservas no la arrastra", x.pregunta(), "openai", ["openai"])
        x.orden("openai")
        # Un proveedor elegido para la función.
        x.ajusta("usos", **{"u.asistente": "gemini"})
        contesta(b, "con un proveedor elegido para la función, contesta ese", x.pregunta(), "gemini", ["gemini"])
        x.falla("gemini", "credit")
        contesta(b, "y si falla, la lista", x.pregunta(), "openai", ["gemini", "openai"])
        x.bien()
        # Un agente con el suyo.
        propio = x.agente("ZX de DeepSeek", "central:deepseek")
        t, lista = x.ejecuta(propio)
        b.c("un agente pregunta a su proveedor", lista == ["deepseek"] and "Contesta deepseek." in t, (t, lista))
        x.ajusta("retirar", p="deepseek", confirmar="si")
        t, lista = x.ejecuta(propio)
        b.c("si se retira su clave, pasa a la lista de la empresa", lista == ["openai"] and "Contesta openai." in t, (t, lista))
        # Se retira la única de la lista, con otra conectada.
        x.ajusta("usos")
        x.ajusta("retirar", p="openai", confirmar="si")
        contesta(b, "al retirar la última de la lista contesta la que queda conectada", x.pregunta(), "gemini", ["gemini"])
        x.ajusta("retirar", p="gemini", confirmar="si")
        t, lista = x.pregunta()
        b.c("sin ninguna, no contesta nadie", lista == [] and "Todavía no hay ninguna IA conectada" in t, (t, lista))
        b.igual("cada clave ha viajado solo en su sitio", x.op.fuera, [])


# ═════════════════════════════════════════════════════════════ 2 · sin cuota, con fecha
def cuota(b):
    with Banco() as x:
        b.igual("guardar el orden", x.orden("openai", "anthropic=haiku")[1], "Orden guardado")
        contesta(b, "mientras puede, contesta el principal", x.pregunta(), "openai", ["openai"])
        x.falla("openai", "limit", 30 * MINUTO)
        contesta(b, "sin cuota: contesta el siguiente", x.pregunta(), "anthropic", ["openai", "anthropic"])
        b.igual("con el modelo que se le puso en la lista", x.op.pedidos[-1]["modelo"], "haiku")
        b.igual("y con el mismo texto", x.op.pedidos[-1]["texto"], x.op.pedidos[-2]["texto"])
        contesta(b, "durante la pausa no se le vuelve a preguntar", x.pregunta(), "anthropic", ["anthropic"])
        x.pasa(28 * MINUTO)
        contesta(b, "tampoco un poco antes de que acabe", x.pregunta(), "anthropic", ["anthropic"])
        x.pasa(3 * MINUTO)
        x.falla("openai", "limit", 10 * MINUTO)
        contesta(b, "al acabar se le pregunta; si sigue sin cuota, contesta el siguiente", x.pregunta(), "anthropic", ["openai", "anthropic"])
        contesta(b, "y empieza otra pausa", x.pregunta(), "anthropic", ["anthropic"])
        x.bien()
        x.pasa(11 * MINUTO)
        contesta(b, "cuando vuelve a tener cuota, contesta el principal", x.pregunta(), "openai", ["openai"])
        contesta(b, "y no se queda nada en pausa", x.pregunta(), "openai", ["openai"])
        # Una semana sin cuota: se prueba antes, por si se ha recargado.
        x.falla("openai", "limit", 5 * DIA)
        x.pregunta()
        x.pasa(5 * HORA)
        contesta(b, "sin cuota hasta dentro de días: a las cinco horas, aún en pausa", x.pregunta(), "anthropic", ["anthropic"])
        x.pasa(HORA + MINUTO)
        contesta(b, "a las seis se prueba por si se ha recargado", x.pregunta(), "anthropic", ["openai", "anthropic"])
        # Quitar la pausa a mano.
        x.bien()
        b.igual("quien no configura agentes no puede quitarla", x.ajusta("reanudar", who=login("laura"), p="openai")[0], 403)
        contesta(b, "y la pausa sigue", x.pregunta(), "anthropic", ["anthropic"])
        b.c("quitar la pausa", "volverá a preguntar" in x.ajusta("reanudar", p="openai")[1])
        contesta(b, "quitada, se le pregunta ya", x.pregunta(), "openai", ["openai"])
        # Una hora que ya ha pasado no se anuncia como futura.
        x.orden("openai", "anthropic")
        x.di(openai={"error": "limit", "until": x.ahora() - 5}, anthropic={"error": "limit", "until": x.ahora() - 5})
        t, lista = x.pregunta()
        b.c("una fecha pasada no se dice", lista == ["openai", "anthropic"] and "sin cuota" in t and "hasta" not in t, t)
    with Banco() as x:
        # Uno solo: no aceptaba la clave, se arregla en su web, y ahora dice cuándo vuelve.
        x.falla("openai", "auth")
        x.pregunta()
        x.falla("openai", "limit", 20 * MINUTO)
        t, lista = x.pregunta()
        b.c("con un solo proveedor se pregunta aunque esté en pausa", lista == ["openai"] and "sin cuota hasta" in t, (t, lista))
        t = limpio(x.c.get(LIMITES).text)
        b.c("lo último que ha dicho sustituye a la pausa anterior, aunque durara más", "OpenAI sin cuota hasta" in t and "no acepta la clave" not in t, t[:600])
        x.falla("openai", "network")
        x.pregunta()
        b.c("un corte, que no dice nada, no", "OpenAI sin cuota hasta" in limpio(x.c.get(LIMITES).text))
        x.bien()
        x.orden("openai", "anthropic")
        contesta(b, "con relevo se respeta", x.pregunta(), "anthropic", ["anthropic"])
        x.pasa(21 * MINUTO)
        contesta(b, "y acaba cuando dijo", x.pregunta(), "openai", ["openai"])


# ═════════════════════════════════════════════════════════════ 3 · la lista
def lista(b):
    with Banco() as x:
        b.igual("un proveedor sin conectar no entra", x.orden("gemini", "openai")[1], "Conecta primero ese proveedor")
        b.igual("uno inventado, tampoco", x.orden("openai", "otro")[1], "Conecta primero ese proveedor")
        b.igual("ni un modelo con caracteres raros", x.orden("openai=<script>")[1], "Revisa el nombre del modelo")
        x.falla("openai", "limit")
        b.igual("y no se guarda a medias: sigue sin haber relevo", x.pregunta()[1], ["openai"])
        x.bien()
        b.igual("sin «Agentes · Configurar» no se cambia", x.orden("anthropic", who=login("laura"))[0], 403)
        contesta(b, "y sigue igual", x.pregunta(), "openai", ["openai"])
        x.conecta("gemini")
        x.orden("", "anthropic", "", "anthropic", "gemini", "openai")
        contesta(b, "los puestos vacíos no cuentan", x.pregunta(), "anthropic", ["anthropic"])
        x.di(anthropic={"text": ""})
        contesta(b, "a uno repetido se le pregunta una vez", x.pregunta(), "gemini", ["anthropic", "gemini"])
        x.bien()
        x.ajusta("usos", **{"u.asistente": "openai"})
        contesta(b, "el elegido para una función va primero, por detrás la lista", x.pregunta(), "openai", ["openai"])
        x.falla("openai", "auth")
        contesta(b, "y si falla, sigue la lista desde su principal", x.pregunta(), "anthropic", ["openai", "anthropic"])
        x.bien()
        x.ajusta("usos")
        x.orden("gemini", "openai")
        x.ajusta("retirar", p="gemini", confirmar="si")
        contesta(b, "al retirar una clave su puesto desaparece", x.pregunta(), "openai", ["openai"])
        x.conecta("gemini")
        contesta(b, "y conectarla de nuevo no lo devuelve a la lista", x.pregunta(), "openai", ["openai"])
        x.orden("gemini", "openai")
        x.ajusta("usos", **{"u.asistente": "gemini", "m.asistente": MODELOS["gemini"]})
        x.di(gemini={"text": ""})
        contesta(b, "el elegido con el modelo de su clave es el mismo de la lista: no se le paga dos veces", x.pregunta(), "openai", ["gemini", "openai"])
        x.bien()
        x.ajusta("usos")
        b.igual("la lista no se puede dejar vacía", x.orden()[1], "Deja al menos un proveedor en la lista")
        x.orden("openai")
        x.falla("openai", "limit")
        b.igual("con uno solo no hay relevo", x.pregunta()[1], ["openai"])
        x.bien()
        # Un modelo mal escrito es cosa de quien lo pide, no una avería del proveedor.
        x.conecta("gemini")
        x.orden("gemini=no-existe", "gemini=gemini-4-hydrogen", "openai")
        x.di(gemini=lambda p: {"error": "model"} if p["modelo"] == "no-existe" else None)
        contesta(b, "un modelo que no existe: vale el mismo proveedor con otro", x.pregunta(), "gemini", ["gemini", "gemini"])
        contesta(b, "y ese modelo queda en pausa, el otro no", x.pregunta(), "gemini", ["gemini"])
        id = x.agente("ZX errata", "central:gemini", model="no-existe-2")
        x.di(gemini=lambda p: {"error": "model"} if p["modelo"].startswith("no-existe") else None)
        x.ejecuta(id)
        contesta(b, "la errata de un agente no deja sin proveedor a los demás", x.pregunta(), "gemini", ["gemini"])
        x.orden("gemini", "openai")
        x.di(gemini=lambda p: {"error": "model"} if p["modelo"] == "gemini-4-hydrogen" else None)
        x.pregunta()
        x.ajusta("modelo", p="gemini", modelo="otro-modelo")
        contesta(b, "al cambiar el modelo de la clave se le vuelve a preguntar", x.pregunta(), "gemini", ["gemini"])


# ═════════════════════════════════════════════════════════════ 4 · saldo y presupuesto
def saldo(b):
    with Banco(dinero=False) as x:
        x.orden("openai", "anthropic")
        contesta(b, "de fábrica contesta el principal, sin configurar nada", x.pregunta(), "openai", ["openai"])
        b.igual("y cuenta un céntimo de los cinco euros del mes", gasto(x), 0.01)
        x.limites(mes="0")
        t, lista = x.pregunta()
        b.c("con el gasto a cero no sale nada, y se dice", lista == [] and "gasto máximo" in t, (t, lista))
        b.igual("y cuenta como una bloqueada, no una por proveedor", bloqueadas(x), ["1"])
        x.limites()
        contesta(b, "con presupuesto contesta el principal", x.pregunta(), "openai", ["openai"])
        x.falla("openai", "credit")
        contesta(b, "sin saldo, contesta el siguiente", x.pregunta(), "anthropic", ["openai", "anthropic"])
        antes = gasto(x)
        contesta(b, "y mientras no se le vuelve a preguntar", x.pregunta(), "anthropic", ["anthropic"])
        b.igual("ni a reservar gasto", round(gasto(x) - antes, 2), 0.05)
        x.pasa(HORA + MINUTO)
        contesta(b, "al cabo de una hora se prueba, por si se ha recargado", x.pregunta(), "anthropic", ["openai", "anthropic"])
        x.bien()
        x.ajusta("probar", p="openai")
        contesta(b, "probar la conexión con éxito quita la pausa", x.pregunta(), "openai", ["openai"])
        x.falla("openai", "auth")
        x.di(**{"sondeo openai": {"error": "network"}})
        contesta(b, "clave rechazada: contesta el siguiente", x.pregunta(), "anthropic", ["openai", "anthropic"])
        x.bien("openai")
        x.ajusta("clave", p="openai", clave=CLAVES["openai"])
        contesta(b, "cambiar la clave quita la pausa aunque no se haya podido comprobar", x.pregunta(), "openai", ["openai"])
        x.bien()
        # El presupuesto se agota: tarifa 0,05 y margen para una petición más.
        justo = lambda: x.limites(mes=f"{gasto(x) + 0.05:.2f}".replace(".", ","))
        justo()
        contesta(b, "última petición que cabe en el presupuesto", x.pregunta(), "openai", ["openai"])
        t, lista = x.pregunta()
        b.c("agotado el presupuesto no sale nada, y se dice", lista == [] and "gasto máximo" in t, (t, lista))
        x.limites()
        contesta(b, "y al ampliarlo se sigue: nadie se había quedado en pausa", x.pregunta(), "openai", ["openai"])
        justo()
        x.falla("openai", "limit")
        t, lista = x.pregunta()
        b.c("si se agota a mitad del relevo, se dicen las dos cosas", lista == ["openai"] and "OpenAI: sin cuota" in t and "gasto máximo" in t, (t, lista))
        x.limites()
        x.bien()
        # Una clave sin modelo no llega a usarse: ni petición, ni gasto, ni pausa.
        x.di(**{"sondeo deepseek": {"models": ["uno-sin-sugerir"], "usage": None}})
        x.ajusta("clave", p="deepseek", clave=CLAVES["deepseek"])
        x.orden("deepseek", "anthropic")
        antes = gasto(x)
        contesta(b, "a una clave sin modelo no se le pregunta", x.pregunta(), "anthropic", ["anthropic"])
        b.igual("ni se le reserva gasto", round(gasto(x) - antes, 2), 0.05)
        x.orden("deepseek")
        t, lista = x.pregunta()
        b.c("si es la única, se dice que falta el modelo", lista == [] and "Elige un modelo" in t, (t, lista))
        x.ajusta("modelo", p="deepseek", modelo="uno-sin-sugerir")
        contesta(b, "y al elegirlo contesta", x.pregunta(), "deepseek", ["deepseek"])
        # Lo que ha costado de verdad: lo que dice el proveedor, o sus tokens por su tarifa.
        x.orden("openai")
        dice = lambda **used: x.di(openai=lambda p: {"text": Operario.texto(p), "used": used})
        for nombre, used, sube in (
            ("sin decir nada, se queda lo apartado", {}, 0.05),
            ("con sus tokens, lo que marca la tarifa", {"read": 200_000, "wrote": 40_000}, 0.04),
            ("si dice lo que cobra, eso", {"read": 200_000, "wrote": 40_000, "cost": 0.17}, 0.17),
            ("algo que no se entiende es como no decir nada", {"read": "mucho", "cost": -3}, 0.05),
        ):
            dice(**used)
            antes = gasto(x)
            contesta(b, f"gasto real · {nombre}: contesta", x.pregunta(), "openai", ["openai"])
            b.igual(f"gasto real · {nombre}", round(gasto(x) - antes, 2), sube)
        t = limpio(x.c.get(LIMITES).text)
        b.c("y se ve cuánto texto ha sido", "400.000 y 80.000 tokens" in t, t)
        b.c("y qué parte es una estimación", "son una estimación" in t, t)


# ═════════════════════════════════════════════════════════════ 5 · límite diario
def limite_diario(b):
    with Banco() as x:
        x.orden("openai", "anthropic")
        x.limites(dia=3)
        x.falla("openai", "network")
        contesta(b, "el intento fallido y el bueno caben", x.pregunta(), "anthropic", ["openai", "anthropic"])
        b.igual("y cuentan los dos", x.consumo()[1], 2)
        contesta(b, "la tercera petición", x.pregunta(), "anthropic", ["anthropic"])
        t, lista = x.pregunta()
        b.c("agotado el límite del día no sale nada y se dice", lista == [] and "máximo de peticiones de IA de hoy" in t, (t, lista))
        b.igual("ni se cuenta", x.consumo()[1], 3)
        x.bien()
        x.limites(dia=4)
        x.ajusta("reanudar", p="openai")
        x.falla("openai", "limit")
        t, lista = x.pregunta()
        b.c("si se agota a mitad del relevo, se dicen las dos cosas", lista == ["openai"] and "OpenAI: sin cuota" in t and "máximo de peticiones" in t, (t, lista))
        x.limites(dia=100)
        contesta(b, "al ampliarlo se sigue", x.pregunta(), "anthropic", ["anthropic"])
    with Banco() as x:
        x.conecta("gemini")
        x.orden("gemini", "openai")
        x.limites(dia=0)
        b.igual("agotado el límite, una pregunta no llega a nadie", x.pregunta()[1], [])
        b.igual("y cuenta como una bloqueada, no una por proveedor", bloqueadas(x), ["1"])
        x.limites()
        x.falla("gemini", "limit")
        x.pregunta()
        x.limites(dia=2)
        b.igual("con uno en pausa, tampoco se insiste", x.pregunta()[1], [])
        b.igual("ni se cuenta dos veces", bloqueadas(x), ["2"])


# ═════════════════════════════════════════════════════════════ 6 · todos caídos
def todos_caidos(b):
    with Banco() as x:
        x.conecta("gemini", "mistral")
        x.orden("openai", "anthropic", "gemini", "mistral")
        x.falla("openai", "limit", DIA)
        x.falla("anthropic", "auth")
        x.falla("gemini", "credit")
        x.falla("mistral", "network")
        d = time.localtime(x.op.guion["openai"]["until"])
        mes = MESES[d.tm_mon - 1]
        cuando = f"{d.tm_mday} {mes}" + ("" if d.tm_year == time.localtime().tm_year else f" {d.tm_year}") + time.strftime(" a las %H:%M", d)
        t, lista = x.pregunta("Pregunta que no se pierde")
        b.igual("se pregunta a todos, por orden", lista, ["openai", "anthropic", "gemini", "mistral"])
        for trozo in (f"OpenAI: sin cuota hasta el {cuando}", "Anthropic (Claude): no acepta la clave", "Google Gemini: sin saldo", ": no responde"):
            b.c(f"el aviso dice «{trozo}»", trozo in t, t)
        r = x.c.post("/chat", {"id": 0, "q": "Pregunta que no se pierde"})
        b.c("la pregunta sigue escrita para reintentarlo", re.search(r"<textarea[^>]*>Pregunta que no se pierde</textarea>", r.text), r.status)
        t, lista = x.pregunta()
        b.c("con todos en pausa se prueba solo con el que antes puede volver, y se dice lo mismo", lista == ["mistral"] and all(n in t for n in ("OpenAI", "Anthropic", "Google Gemini", "Mistral AI")), (t, lista))
        b.c("y no se escapan ni claves ni direcciones", "CENTINELA" not in t and "http" not in t, t)
        x.bien()
        x.pasa(3 * MINUTO)
        contesta(b, "el que solo no respondía vuelve a los dos minutos", x.pregunta(), "mistral", ["mistral"])
        x.pasa(HORA)
        contesta(b, "el que estaba sin saldo, a la hora", x.pregunta(), "gemini", ["gemini"])
        x.pasa(6 * HORA)
        contesta(b, "y el principal, a las seis", x.pregunta(), "openai", ["openai"])
    with Banco() as x:
        # Lo de hoy: uno sin cuota durante días y el otro con un corte.
        x.orden("anthropic", "openai")
        x.falla("openai", "limit", 3 * DIA)
        x.falla("anthropic", "network")
        x.pregunta()
        x.bien("anthropic")
        contesta(b, "tras un corte del único que puede, la pregunta siguiente ya le llega", x.pregunta(), "anthropic", ["anthropic"])
        b.c("y no se apunta que el principal contesta por su reserva", "contesta por" not in limpio(x.c.get(IA).text))
        x.falla("anthropic", "limit", HORA)
        x.pregunta()
        t, lista = x.pregunta()
        b.c("si los dos han dicho cuándo vuelven, no se insiste", lista == [] and t.count("sin cuota hasta") == 2, (t, lista))
        # Lo que se repite solo no insiste: gastaría el límite del día.
        x.bien()
        for q in ("anthropic", "openai"):
            x.ajusta("reanudar", p=q)
        solo = x.agente("ZX cada cinco minutos", "central:empresa", mode="interval", interval=5)
        x.ejecuta(solo)
        x.falla("anthropic", "network")
        x.falla("openai", "network")
        assert x.manda("enable", solo) == 303
        n = len(x.op.pedidos)
        x.pasa(5 * MINUTO + 1)
        espera(lambda: len(x.op.pedidos) >= n + 2, 60, 0.2)
        x.resultado(solo)
        b.igual("un agente que se repite cada poco pregunta una vez a cada uno y no insiste", x.desde(n), ["anthropic", "openai"])
        x.manda("pause", solo)
    for modo in ("daily", "weekdays"):
        with Banco() as x:
            # Solo tiene una oportunidad al día, y con una pausa de seis horas la perdía.
            hora = time.strftime("%H:%M", time.gmtime(x.ahora() + 2 * HORA))
            diario = x.agente("ZX de cada día", mode=modo, hour=hora)
            x.ejecuta(diario)
            assert x.manda("enable", diario) == 303
            dia, mes, ano, h, m = re.search(r"Próxima ejecución · (\d+) ([a-z]{3})(?: (\d{4}))? · (\d+):(\d+)", limpio(x.tarjeta(diario))).groups()
            ano = int(ano or time.localtime(x.ahora()).tm_year)
            falta = int(time.mktime((ano, MESES.index(mes) + 1, int(dia), int(h), int(m), 0, 0, 0, -1))) - x.ahora()
            x.pasa(falta - HORA)
            x.falla("openai", "auth")
            x.pregunta()
            x.bien()
            n = len(x.op.pedidos)
            x.pasa(HORA + MINUTO)
            espera(lambda: len(x.op.pedidos) > n, 30, 0.2)
            t = x.resultado(diario)
            b.c(f"un agente de una vez al día ({modo}) sí pregunta, aunque su proveedor esté en pausa", x.desde(n) == ["openai"] and "Contesta openai." in t, (x.desde(n), t))


# ═════════════════════════════════════════════════════════════ 7 · respuestas raras
def raras(b):
    with Banco() as x:
        x.conecta("gemini")
        x.orden("openai", "gemini")
        for nombre, salida in (("vacía", {"text": ""}), ("en blanco", {"text": " \n "}), ("con la clave dentro", {"text": "La clave es " + CLAVES["openai"]})):
            x.di(openai=salida)
            t, lista = x.pregunta()
            b.c(f"respuesta {nombre}: contesta el siguiente", "Contesta gemini." in t and lista == ["openai", "gemini"] and "CENTINELA" not in t, (t, lista))
            contesta(b, f"respuesta {nombre}: no se le castiga con una pausa", x.pregunta(), "gemini", ["openai", "gemini"])
        casos = {"larguísima": {"text": "x" * 70000}, "ilegible": b"esto no es JSON", "cortada": b'{"text": "a med', "sin texto": {"otra": "cosa"}, "de otro tipo": {"text": 7}, "con un código desconocido": {"error": "rarísimo"}, "«todo bien» sin texto": {"error": "ok"}, "ninguna": corta}
        for nombre, salida in casos.items():
            x.di(openai=salida)
            contesta(b, f"respuesta {nombre}: contesta el siguiente", x.pregunta(), "gemini", ["openai", "gemini"])
            contesta(b, f"respuesta {nombre}: queda en pausa", x.pregunta(), "gemini", ["gemini"])
            x.pasa(2 * MINUTO + 5)
        x.bien()
        # El texto llega, pero no es lo que se le ha pedido.
        x.di(openai={"text": "Hola, soy un modelo que no hace caso"})
        t, lista = x.pregunta()
        b.c("un texto que no sigue el formato no se enseña ni se da por bueno", lista == ["openai"] and "no se ha podido interpretar" in t and "no hace caso" not in t, (t, lista))


# ═════════════════════════════════════════════════════════════ 8 · quien no contesta
def mudo(b):
    with Banco() as x:
        x.orden("openai", "anthropic", "openai=otro")
        lento, llega, _ = x.op.lento()
        x.di(openai=lento)
        r = []
        h = threading.Thread(target=lambda: r.append(x.pregunta()))
        h.start()
        assert llega.wait(30), "no llega la petición"
        t0 = time.time()
        b.igual("mientras uno no contesta, el resto del CRM funciona", x.c.get("/contactos").status, 200)
        b.c("y sin esperar", time.time() - t0 < 5, time.time() - t0)
        x.se_harta()
        h.join(60)
        contesta(b, "agotada la espera, contesta el siguiente", r[0] if r else ("sin respuesta", []), "anthropic", ["openai", "anthropic"])
        contesta(b, "y queda en pausa", x.pregunta(), "anthropic", ["anthropic"])
        # Dos mudos: no se alarga la espera sin fin.
        x.conecta("gemini")
        x.orden("openai", "anthropic", "gemini")
        x.pasa(3 * MINUTO)
        otro, llega2, _ = x.op.lento()
        llega.clear()
        x.di(anthropic=otro)
        r.clear()
        h = threading.Thread(target=lambda: r.append(x.pregunta()))
        h.start()
        assert llega.wait(30)
        x.se_harta()
        assert llega2.wait(30), "no pasa al segundo"
        x.se_harta()
        h.join(60)
        t, lista = r[0] if r else ("sin respuesta", [])
        b.c("tras dos sin contestar se deja de esperar y se dice", lista == ["openai", "anthropic"] and "OpenAI: no responde" in t and "Anthropic (Claude): no responde" in t and "No ha dado tiempo" in t, (t, lista))


# ═════════════════════════════════════════════════════════════ 9 · a la vez
def a_la_vez(b):
    def lanza(*tareas):
        salida = [None] * len(tareas)
        def uno(i, f):
            salida[i] = f()
        hs = [threading.Thread(target=uno, args=(i, f)) for i, f in enumerate(tareas)]
        for h in hs:
            h.start()
        return salida, hs

    with Banco() as x:
        x.orden("openai", "anthropic")
        x.c.get("/chat", who=login("carla"))
        lento, llega, paso = x.op.lento()
        x.di(openai=lento)
        r, hs = lanza(lambda: x.pregunta("La primera"))
        assert llega.wait(30)
        segunda = x.c.post("/chat", {"id": 0, "q": "La segunda"}, who=login("carla"))
        b.c("dos preguntas a la vez: la segunda espera turno, sin petición de más", "Hay una consulta en curso" in limpio(segunda.text) and len(x.op.pedidos) == 1, segunda.status)
        paso.set()
        hs[0].join(60)
        b.c("y la primera se contesta", "Contesta openai." in r[0][0], r)
        # Un agente y una persona a la vez, con el principal recién agotado.
        id = x.agente("ZX a la vez")
        x.falla("openai", "limit", HORA)
        n = len(x.op.pedidos)
        x.manda("run", id)
        t, _ = x.pregunta()
        ra = x.resultado(id)
        b.c("un agente y una persona a la vez: los dos tienen respuesta", "Contesta anthropic." in t and "Contesta anthropic." in ra, (t, ra))
        b.c("y nadie pregunta dos veces al mismo", sorted(x.desde(n)) in (["anthropic", "anthropic", "openai"], ["anthropic", "anthropic", "openai", "openai"]), x.desde(n))
        b.igual("después solo se pregunta al que puede", x.pregunta()[1], ["anthropic"])
        x.bien()
        x.ajusta("reanudar", p="openai")
        # Una respuesta que salió antes de agotarse la cuota no quita la pausa que vino después.
        lento, llega, paso = x.op.lento()
        x.di(openai=lento)
        x.manda("run", id)
        assert llega.wait(30)
        x.falla("openai", "limit", HORA)
        contesta(b, "mientras un agente espera, a otro se le agota la cuota", x.pregunta(), "anthropic", ["openai", "anthropic"])
        paso.set()
        b.c("el agente recibe su respuesta", "Contesta openai." in x.resultado(id))
        contesta(b, "y la pausa sigue", x.pregunta(), "anthropic", ["anthropic"])
        x.bien()
        # Cambios de quien configura mientras alguien espera.
        x.conecta("gemini")
        x.orden("gemini", "openai")
        x.ajusta("reanudar", p="openai")
        lento, llega, paso = x.op.lento({"error": "auth"})
        x.di(gemini=lento)
        r, hs = lanza(lambda: x.pregunta())
        assert llega.wait(30)
        x.op.claves["clave-ficticia-nueva-CENTINELA"] = "gemini"
        x.ajusta("clave", p="gemini", clave="clave-ficticia-nueva-CENTINELA")
        x.bien()
        paso.set()
        hs[0].join(60)
        contesta(b, "la clave vieja se rechaza y contesta el siguiente", r[0], "openai", ["gemini", "openai"])
        contesta(b, "pero la nueva no paga por la vieja", x.pregunta(), "gemini", ["gemini"])
        x.orden("openai", "anthropic")
        lento, llega, paso = x.op.lento({"error": "limit"})
        x.di(openai=lento)
        r, hs = lanza(lambda: x.pregunta())
        assert llega.wait(30)
        x.orden("openai", "gemini")
        paso.set()
        hs[0].join(60)
        b.c("a quien se quita de la lista mientras tanto ya no se le pregunta", r[0][1] == ["openai"], r)


# ═════════════════════════════════════════════════════════════ 10 · agentes
def agentes(b):
    with Banco() as x:
        x.conecta("gemini", "deepseek")
        x.orden("anthropic", "openai")
        central = x.agente("ZX de Google Gemini", "central:gemini", model="gemini-5-lithium")
        t, lista = x.ejecuta(central)
        b.c("agente con proveedor de la empresa: el suyo y su modelo", lista == ["gemini"] and x.op.pedidos[-1]["modelo"] == "gemini-5-lithium" and "Contesta gemini." in t, (t, lista))
        x.falla("gemini", "credit")
        t, lista = x.ejecuta(central)
        b.c("sin saldo en el suyo: contesta la lista de la empresa", lista == ["gemini", "anthropic"] and "Contesta anthropic." in t and "Completado" in t, (t, lista))
        b.igual("con el mismo encargo", x.op.pedidos[-1]["texto"], x.op.pedidos[-2]["texto"])
        x.falla("anthropic", "limit", HORA)
        t, lista = x.ejecuta(central)
        b.c("y si el siguiente tampoco puede, el otro", lista == ["anthropic", "openai"] and "Contesta openai." in t, (t, lista))
        x.falla("openai", "auth")
        t, lista = x.ejecuta(central)
        b.c("sin nadie: la ejecución falla y dice por qué", lista == ["openai"] and "no ha podido contestar" in t and all(n in t for n in ("Google Gemini: sin saldo", "Anthropic (Claude): sin cuota", "OpenAI: no acepta")), (t, lista))
        b.c("y sale en los avisos", "ZX de Google Gemini · La IA no ha podido contestar" in limpio(x.c.get(LIMITES).text))
        x.bien()
        for p in ("gemini", "anthropic", "openai"):
            x.ajusta("reanudar", p=p)
        # Uno programado.
        solo = x.agente("ZX programado", mode="interval", interval=5)
        t, lista = x.ejecuta(solo)
        b.c("primero su proveedor, aunque no sea el principal", lista == ["openai"], (t, lista))
        x.falla("openai", "limit", 2 * HORA)
        b.igual("activarlo", x.manda("enable", solo), 303)
        n = len(x.op.pedidos)
        x.pasa(5 * MINUTO + 1)
        espera(lambda: len(x.op.pedidos) >= n + 2, 60, 0.2)
        t = x.resultado(solo)
        b.c("a su hora se ejecuta solo y hay relevo", x.desde(n) == ["openai", "anthropic"] and "Programado" in t and "Contesta anthropic." in t, (t, x.desde(n)))
        n = len(x.op.pedidos)
        x.pasa(5 * MINUTO + 1)
        espera(lambda: len(x.op.pedidos) >= n + 1, 60, 0.2)
        x.resultado(solo)
        b.igual("la siguiente vez, directamente al que puede", x.desde(n), ["anthropic"])
        x.manda("pause", solo)
        x.bien()
        # Con clave propia.
        propia = x.agente("ZX con clave propia", "compatible", url="https://ia.propia.example/v1/chat/completions", model="modelo-propio", secret=CLAVES["propia"])
        t, lista = x.ejecuta(propia)
        b.c("agente con clave propia: contesta el suyo, en su dirección", lista == ["propia"] and x.op.pedidos[-1]["url"] == "https://ia.propia.example/v1/chat/completions" and "Contesta propia." in t, (t, lista))
        x.falla("propia", "limit", HORA)
        t, lista = x.ejecuta(propia)
        b.c("si no puede, sus datos no van a nadie más, aunque haya lista", lista == ["propia"] and "Su proveedor: sin cuota" in t, (t, lista))
        b.igual("y no comparte pausa: la próxima vez se le vuelve a preguntar", x.ejecuta(propia)[1], ["propia"])
        x.bien()
        x.limites(mes="0")
        t, lista = x.ejecuta(propia)
        b.c("sin presupuesto para su API tampoco pasa a otro", lista == [] and "gasto máximo" in t, (t, lista))
        x.limites()
        b.c("la clave del agente solo ha viajado con sus peticiones", all(p["quien"] == "propia" for p in x.op.pedidos if "ia.propia.example" in p.get("url", "")) and not x.op.fuera, x.op.fuera)


# ═════════════════════════════════════════════════════════════ 11 · consumo del día
def consumo(b):
    with Banco() as x:
        x.conecta("gemini", "deepseek")
        x.orden("gemini", "anthropic", "deepseek", "openai")
        b.igual("conectar y ordenar no gasta", x.consumo(), ({}, 0, "0,00"))
        x.falla("gemini", "credit")
        x.falla("anthropic", "limit", HORA)
        x.falla("deepseek", "network")
        contesta(b, "tres que no pueden y uno que sí", x.pregunta(), "openai", ["gemini", "anthropic", "deepseek", "openai"])
        b.igual("cuenta cada intento, con y sin éxito", x.consumo(), ({"Asistente": 4}, 4, "0,20"))
        contesta(b, "con los demás en pausa", x.pregunta(), "openai", ["openai"])
        b.igual("solo cuenta el que contesta", x.consumo(), ({"Asistente": 5}, 5, "0,25"))
        x.bien()
        for p in ("gemini", "anthropic", "deepseek"):
            x.ajusta("reanudar", p=p)
        b.igual("quitar pausas no gasta", x.consumo()[1], 5)
        x.falla("gemini", "limit", HORA)
        id = x.agente("ZX que gasta", "central:gemini")
        t, lista = x.ejecuta(id)
        b.igual("un agente cuenta en lo suyo", (lista, x.consumo()), (["gemini", "anthropic"], ({"Agentes": 2, "Asistente": 5}, 7, "0,35")))
        b.igual("tantas como han salido", len(x.op.pedidos), 7)


# ═════════════════════════════════════════════════════════════ 12 · reinicio
def reinicio(b):
    with Banco() as x:
        x.conecta("gemini")
        x.orden("openai=modelo-a", "gemini", "anthropic=modelo-c")
        x.falla("openai", "limit", 2 * HORA)
        x.falla("gemini", "credit")
        contesta(b, "antes de reiniciar", x.pregunta(), "anthropic", ["openai", "gemini", "anthropic"])
        x.bien()
        x.c.reiniciar()
        contesta(b, "las pausas y el orden sobreviven a un reinicio", x.pregunta(), "anthropic", ["anthropic"])
        b.igual("y el modelo de cada puesto", x.op.pedidos[-1]["modelo"], "modelo-c")
        x.pasa(HORA + MINUTO)
        contesta(b, "la espera sigue contando desde donde iba", x.pregunta(), "gemini", ["gemini"])
        x.pasa(HORA)
        contesta(b, "y al final vuelve el principal", x.pregunta(), "openai", ["openai"])
        b.igual("con su modelo", x.op.pedidos[-1]["modelo"], "modelo-a")
        # Parado durante toda la pausa.
        x.falla("openai", "limit", HORA)
        x.pregunta()
        x.bien()
        x.c.stop()
        x.pasa(HORA + MINUTO)
        x.c.sessions.clear()
        x.c.start()
        contesta(b, "si la pausa acaba con el CRM parado, al arrancar contesta el principal", x.pregunta(), "openai", ["openai"])


# ═════════════════════════════════════════════════════════════ 13 · las claves no salen
def claves(b):
    with Banco() as x:
        x.conecta("gemini", "mistral")
        id = x.agente("ZX con su clave", "openai", model="gpt-6-luna", secret=CLAVES["propia"])
        x.orden("gemini", "mistral", "openai", "anthropic")
        eco = lambda p: {"text": f"tu clave es {CLAVES[p['quien']]}"}
        x.di(gemini={"error": "auth", "detalle": CLAVES["gemini"]}, mistral=eco, propia=eco)
        t1, l1 = x.pregunta()
        t2, l2 = x.ejecuta(id)
        x.falla("openai", "limit")
        x.falla("anthropic", CLAVES["gemini"])
        t3, _ = x.pregunta()
        b.igual("se ha pasado por todos", (l1, l2), (["gemini", "mistral", "openai"], ["propia"]))
        b.c("ninguna respuesta la enseña", "CENTINELA" not in t1 + t2 + t3, (t1, t2, t3))
        aguja = b"CENTINELA"
        malas = [p for p in (IA, "/ajustes/integraciones", LIMITES, "/agentes", "/equipo-ia", "/chat", "/", "/ajustes/equipo/actividad", "/ajustes/empresa", "/ajustes/correo") if aguja in x.c.get(p).raw]
        b.igual("ninguna página la enseña", malas, [])
        b.igual("no está en claro en ningún archivo, tampoco en el registro del proceso", secretos(x.c, aguja), [])
        copia = x.c.copia()
        b.c("no está en la copia de seguridad", aguja not in copia and b"ficticia" not in copia)
        b.c("el registro de actividad dice que cambió el orden, sin claves", any("Orden de los proveedores" in json.dumps(l, ensure_ascii=False) for l in x.c.registro()))
        b.igual("y cada una ha viajado solo en su sitio", x.op.fuera, [])


# ═════════════════════════════════════════════════════════════ 14 · el correo
def correo(b):
    c = Correo()
    op = None
    try:
        c.start()
        op = Operario(c.dir)
        c.preparar(sincroniza=False)
        h = c.ids[f"hola@{D}"]
        c.sincronizar(h)
        id, asunto = filas(c, f"c={h}")[0]
        for p in ("openai", "anthropic"):
            c.post(IA, {"op": "clave", "p": p, "clave": CLAVES[p]})
        c.post(LIMITES, {"limit": 100, "budget": "50", "rate": "0,05"})
        empresa = {"op": "empresa", "undo": 10, "max_send": 15, "max_att": 20, "cache": 512, "firma": "", "ai": 1}

        def autoriza():
            """Como una persona: abre la pantalla, marca la casilla y guarda lo que la pantalla envía."""
            return c.post("/ajustes/correo", dict(empresa, **ocultos()))

        def ocultos():
            form = re.search(r"(?s)<h2>Empresa</h2><form.*?</form>", c.get("/ajustes/correo").text)[0]
            return {k: html.unescape(v) for k, v in re.findall(r"<input type=hidden name=(\w+) value='([^']*)'", form) if k != "op"}

        def pide(que="resumen"):
            n = len(op.pedidos)
            r = json.loads(c.post("/buzon/ia", {"id": id, "op": que}, headers=JSON).text)
            return r["ok"], r["text"], [p["quien"] for p in op.pedidos[n:]]

        def orden(*ps):
            assert c.post(IA, dict({"op": "orden"}, **{f"p{n}": p for n, p in enumerate(ps, 1)})).status == 303

        def parado(texto):
            r = pide()
            b.c(texto, not r[0] and r[2] == [] and "volver a autorizarlo" in r[1], r)

        def sirve(texto, quien, lista):
            r = pide()
            b.c(texto, r[0] and f"Contesta {quien}." in r[1] and r[2] == lista, r)

        ok, _, lista = pide()
        b.c("sin autorizar, el correo no se manda a nadie", not ok and lista == [], lista)
        autoriza()
        sirve("autorizada, contesta el proveedor conectado", "openai", ["openai"])
        b.c("y recibe el correo", asunto.split("·")[0].strip()[:20] in op.pedidos[-1]["texto"], asunto)
        orden("openai", "anthropic")
        parado("al añadir una reserva hay que autorizar otra vez, aunque el principal sea el mismo")
        b.c("y «Alertas y límites» lo dice, porque la revisión programada no falla", "La IA no lee el correo · hay que volver a autorizarla" in limpio(c.get(LIMITES).text))
        t = limpio(c.get("/ajustes/correo").text)
        b.c("la pantalla nombra a todos los que podrían recibirlo", "OpenAI y Anthropic (Claude)" in t, t[-600:])
        vieja = dict(empresa, **ocultos())
        autoriza()
        sirve("autorizado, contesta el principal", "openai", ["openai"])
        # El resumen que la revisión deja en la ficha es contenido del correo.
        def revisa(asunto, tope=20):
            """Llega un correo con la revisión encendida: a quién se le ha enseñado."""
            n = len(op.pedidos)
            vistos = lambda: [p["quien"] for p in op.pedidos[n:] if PETICION in p["texto"]]
            c.configurar(h, todos=1, ventana=90, ai=1, revisar=1)
            entrega(c, f"hola@{D}", asunto, de=("Marta Ferrer", "marta@cliente1.example"))
            c.sincronizar(h)
            espera(vistos, tope)
            return vistos()

        op.guion["openai"] = lambda p: {"text": respuesta(resumen="RESUMEN-DE-UN-CORREO")} if PETICION in p["texto"] else None
        b.igual("la revisión del correo la contesta el principal", revisa("Otro pedido"), ["openai"])
        b.c("la revisión deja su resumen en la ficha", espera(lambda: "RESUMEN-DE-UN-CORREO" in c.get("/f/1").text), limpio(c.get("/f/1").text)[-300:])
        c.configurar(h, todos=1, ventana=90, ai=1)
        actividad = lambda: (c.post("/chat", {"id": 1, "q": "¿Qué pide?"}), op.pedidos[-1])[1]
        x = actividad()
        b.c("el asistente lo recibe si todos los que contestan pueden leer el correo", "RESUMEN-DE-UN-CORREO" in x["texto"], x["quien"])
        # Un correo importado a mano en la ficha también lo es.
        eml = "From: Marta <marta@cliente1.example>\r\nTo: hola@ficticia.example\r\nSubject: Pedido\r\nDate: Mon, 21 Dec 2026 10:00:00 +0000\r\nMessage-ID: <zx1@cliente1.example>\r\n\r\nTEXTO-DE-UN-EML con cuarenta sillas\r\n"
        r = c.req("POST", "/importar/1", b"--limite\r\ncontent-disposition: form-data; name=\"email\"; filename=\"a.eml\"\r\ncontent-type: message/rfc822\r\n\r\n" + eml.encode() + b"\r\n--limite--\r\n", "multipart/form-data; boundary=limite")
        assert r.status == 303, limpio(r.text)[-300:]
        op.guion["openai"] = {"text": json.dumps({"tipo": "consulta", "respuesta": "Pide RESPUESTA-SOBRE-UN-CORREO"})}
        x = actividad()
        b.c("autorizado, recibe también el texto de un .eml importado", "TEXTO-DE-UN-EML" in x["texto"], x["quien"])
        del op.guion["openai"]
        delatan = ("RESUMEN-DE-UN-CORREO", "TEXTO-DE-UN-EML", "RESPUESTA-SOBRE-UN-CORREO")
        b.c("y en la conversación, lo que ya había contestado", all(d in actividad()["texto"] for d in delatan))
        c.post(IA, {"op": "clave", "p": "deepseek", "clave": CLAVES["deepseek"]})
        c.post(IA, {"op": "usos", "u.asistente": "deepseek"})
        x = actividad()
        b.c("nada de eso sale hacia un proveedor que no está autorizado para el correo", x["quien"] == "deepseek" and not any(d in x["texto"] for d in delatan), (x["quien"], [d for d in delatan if d in x["texto"]]))
        historial = lambda x: json.loads(x["texto"].split("Entrada JSON\n")[1])["historial"]
        b.igual("lo contestado con un correo se queda fuera de la conversación, y lo siguiente no", (len(historial(x)), len(historial(actividad()))), (0, 1))
        # La revisión va a los del correo, no al del asistente.
        b.igual("la revisión la contesta uno autorizado, aunque el asistente use otro", revisa("Un pedido más"), ["openai"])
        c.configurar(h, todos=1, ventana=90, ai=1)
        c.post(IA, {"op": "usos"})
        c.post(IA, {"op": "retirar", "p": "deepseek", "confirmar": "si"})
        op.guion["openai"] = {"error": "limit"}
        sirve("sin cuota, contesta la reserva autorizada", "anthropic", ["openai", "anthropic"])
        b.c("autorizada, el aviso se va", "La IA no lee el correo" not in limpio(c.get(LIMITES).text))
        # Se retira la autorización mientras el primero piensa: el segundo no recibe nada.
        c.post(IA, {"op": "reanudar", "p": "openai"})
        espera_, llegada, paso = op.lento({"error": "network"})
        op.guion["openai"] = espera_
        n, salida = len(op.pedidos), []
        hilo = threading.Thread(target=lambda: salida.append(pide()))
        hilo.start()
        assert llegada.wait(20)
        c.post("/ajustes/correo", {k: v for k, v in dict(empresa, **ocultos()).items() if k != "ai"})
        paso.set()
        hilo.join(30)
        b.c("si se retira la autorización a mitad, el correo no pasa al siguiente", [p["quien"] for p in op.pedidos[n:]] == ["openai"] and salida and not salida[0][0] and "ya no autoriza" in salida[0][1], salida)
        n = len(op.pedidos)
        b.igual("retirada, la revisión tampoco sale", (revisa("Y otro", 6), len(op.pedidos)), ([], n))
        c.configurar(h, todos=1, ventana=90, ai=1)
        op.guion["openai"] = {"error": "limit"}
        autoriza()
        orden("anthropic", "openai")
        sirve("cambiar el orden entre los mismos no pide otra autorización", "anthropic", ["anthropic"])
        c.post(IA, {"op": "clave", "p": "gemini", "clave": CLAVES["gemini"]})
        sirve("conectar una clave que no está en la lista, tampoco", "anthropic", ["anthropic"])
        orden("anthropic", "openai", "gemini")
        parado("añadir una API la pide")
        c.post("/ajustes/correo", vieja)
        parado("guardar una pantalla abierta antes del cambio no autoriza al que no salía en ella")
        autoriza()
        op.guion["anthropic"] = {"error": "auth"}
        sirve("con la API autorizada, llega hasta ella", "gemini", ["anthropic", "gemini"])
        # Con una función en otro proveedor.
        c.post(IA, {"op": "clave", "p": "deepseek", "clave": CLAVES["deepseek"]})
        c.post(IA, {"op": "usos", "u.asistente": "deepseek"})
        sirve("cambiar el proveedor del asistente no afecta al correo", "gemini", ["gemini"])
        c.post(IA, {"op": "usos", "u.correo_redactar": "deepseek"})
        parado("cambiar el de redactar correos lo para, también para resumir")
        c.post(IA, {"op": "usos"})
        sirve("al dejarlo como estaba, vale la autorización que había", "gemini", ["gemini"])
        # Se quita a uno de la lista con un correo esperando.
        orden("gemini", "anthropic")
        autoriza()
        op.guion.clear()
        c.post(IA, {"op": "reanudar", "p": "anthropic"})
        op.guion["gemini"], llega, paso = op.lento({"error": "credit"})
        r = []
        hilo = threading.Thread(target=lambda: r.append(pide()))
        hilo.start()
        assert llega.wait(30)
        orden("gemini")
        paso.set()
        hilo.join(60)
        b.c("a quien se quita de la lista con un correo en curso ya no se le manda", r and not r[0][0] and r[0][2] == ["gemini"], r)
        c.post(IA, {"op": "retirar", "p": "gemini", "confirmar": "si"})
        parado("retirar la clave no pasa el correo a otro proveedor sin permiso")
        # Otro servidor propio es otro sitio al que irían los correos.
        c.post(IA, {"op": "clave", "p": "ollama-local", "clave": "clave-ficticia-ollama", "url": "https://uno.example.net/v1"})
        orden("openai", "ollama-local")
        autoriza()
        c.post(IA, {"op": "clave", "p": "ollama-local", "clave": "clave-ficticia-ollama", "url": "https://otro.example.net/v1"})
        parado("cambiar la dirección de un servidor propio pide otra autorización")
        for p in ("/ajustes/correo", IA):
            t = limpio(c.get(p).text)
            b.c(f"y {p} dice a qué servidor irían", "Ollama en tu equipo (otro.example.net)" in t and "uno.example.net" not in t, t[-500:])
        # Lo que no es la IA del correo no lleva correos.
        orden("openai", "anthropic")
        op.guion.clear()
        n = len(op.pedidos)
        c.post("/chat", {"id": 0, "q": "¿Qué correos tengo?"})
        b.c("el asistente general no lleva correos a la lista", len(op.pedidos) == n + 1 and asunto.split("·")[0].strip()[:20] not in op.pedidos[-1]["texto"], op.pedidos[-1]["quien"])
        b.igual("sin claves fuera de su sitio", op.fuera, [])
    finally:
        if op:
            op.cierra()
        c.close()


BLOQUES = [primeras, cuota, lista, saldo, limite_diario, todos_caidos, raras, mudo, a_la_vez, agentes, consumo, reinicio, claves, correo]


def main():
    pedidos = sys.argv[1:]
    total = mal = 0
    t0 = time.time()
    try:
        for f in BLOQUES:
            if pedidos and f.__name__ not in pedidos:
                continue
            b, t = Bloque(f.__name__), time.time()
            try:
                f(b)
            except Exception:
                b.mal.append(("el bloque se ha interrumpido", traceback.format_exc()[-1500:]))
                print("      ✗ el bloque se ha interrumpido\n" + traceback.format_exc()[-1500:], flush=True)
            total += b.ok
            mal += len(b.mal)
            print(f"{'FALLO' if b.mal else 'ok   '} {b.nombre} · {b.ok} correctas{f', {len(b.mal)} fallidas' if b.mal else ''} · {time.time() - t:.1f} s", flush=True)
    finally:
        limpiar()
    print(f"{'INCORRECTO' if mal else 'CORRECTO'}: {total} comprobaciones correctas, {mal} fallidas · {time.time() - t0:.0f} s")
    return 1 if mal else 0


if __name__ == "__main__":
    sys.exit(main())
