"""Bloque 18 · Relevo entre proveedores de IA: quién ve y quién cambia el orden, qué se guarda y qué se
rechaza, la vista previa, las pausas y dónde se avisa de ellas.

Nada sale de la máquina: el operario (`provider.sock`) se simula aquí, con el mismo protocolo, dentro de
la carpeta de la instancia. Las claves son ficticias."""
import threading

from marco import *

IA = "/ajustes/ia"
CONTROL = "/ajustes/control"
CLAVES = {k: f"clave-ficticia-de-{k}-0001" for k in ("openai", "anthropic", "gemini")}
NOMBRES = {"openai": "OpenAI", "anthropic": "Anthropic (Claude)", "gemini": "Google Gemini"}
MODELOS = {"openai": ["gpt-6-luna", "gpt-6.1-terra"], "anthropic": ["claude-haiku-5-5"], "gemini": ["gemini-4-hydrogen"]}


class Operario:
    """El operario de los proveedores de la instancia. `contesta[proveedor]` es lo que devuelve, o una
    función que lo calcula; `None`, colgar sin contestar. Anota lo que se le pide a cada uno."""

    def __init__(self, c, **contesta):
        self.ruta, self.contesta, self.pedido = f"{c.dir}/provider.sock", contesta, {k: [] for k in CLAVES}
        self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.s.bind(self.ruta)
        self.s.listen(16)
        threading.Thread(target=self.atiende, daemon=True).start()

    def atiende(self):
        while True:
            try:
                con, _ = self.s.accept()
            except OSError:
                return
            with con:
                con.settimeout(10)
                crudo = b""
                while trozo := con.recv(65536):
                    crudo += trozo
                r = self.responde(json.loads(crudo))
                if r is not None:
                    con.sendall(json.dumps(r).encode())

    def responde(self, pide):
        quien = lambda secreto: next(k for k, v in CLAVES.items() if v == secreto)
        if isinstance(pide, dict):  # Guardar o probar una clave: la lista de modelos.
            return {"models": MODELOS[quien(pide["probe"]["secret"])], "usage": None}
        api, texto = pide
        k = quien(api["secret"])
        self.pedido[k].append({"model": api["model"], "prompt": texto})
        r = self.contesta.get(k)
        return r(texto) if callable(r) else r

    def cierra(self):
        self.s.close()
        pathlib.Path(self.ruta).unlink(missing_ok=True)


def dice(quien):
    """Lo que contestaría un modelo: el asistente espera un JSON; los agentes y el correo, texto."""
    chat = json.dumps({"tipo": "consulta", "respuesta": f"Respuesta de {quien}."})
    return lambda texto: {"text": chat if '{"tipo":"consulta"' in texto else f"Texto de {quien}."}


def conecta(c, *cuales):
    """Conecta proveedores y pone presupuesto, como quien tiene la propiedad."""
    ana = c.como("ana")
    for k in cuales:
        ana.post(IA, dict(op="clave", p=k, clave=CLAVES[k]))
    ana.post(CONTROL, dict(limit=100, budget="10", rate="0,05"))


def aviso(r):
    return urllib.parse.unquote(re.search(r"aviso=([^#]*)", r.location or "aviso=")[1])


def espera(cond, s=20):
    fin = time.time() + s
    while time.time() < fin:
        if x := cond():
            return x
        time.sleep(0.1)
    return cond()


def seccion(pagina):
    """El artículo del orden, tal cual."""
    return re.search(r"<article class=card id=orden>.*?</article>", pagina, re.S)[0]


def lista(pagina):
    """[(proveedor, puesto, etiqueta)] de la lista que se enseña."""
    return [tuple(html.unescape(x) for x in m) for m in re.findall(
        r"<li[^>]*><span class='?logo.*?<b>(.*?)</b><small>(.*?)</small></div><div class=istate><span class='badge[^']*'>(.*?)</span>",
        re.search(r"<ol class=iorder>(.*?)</ol>", pagina, re.S)[1], re.S)]


def puestos(pagina):
    """Lo que ofrece el formulario ya elegido: [(proveedor, modelo)] sin los vacíos."""
    f = re.search(r"<ol class=iplaces>(.*?)</ol>", pagina, re.S)[1]
    quien = [re.search(r"<option value='([^']*)' selected", x) for x in re.findall(r"<select name=p\d>(.*?)</select>", f, re.S)]
    modelo = re.findall(r"<input name=m\d[^>]*? value='([^']*)'", f)
    return [(q[1], m) for q, m in zip(quien, modelo) if q]


def elegidos(pagina):
    """Las funciones con proveedor propio: {función: proveedor}."""
    return dict(re.findall(r"<select name='u\.(\w+)'>(?:(?!</select>).)*?<option value='([^']+)' selected", pagina, re.S))


def ejecutar(b):
    k = Catalogo()
    with Empresa() as c:
        ana, bruno, carlos = c.como("ana"), c.como("bruno"), c.como("carlos")
        roles = {clave: rol for clave, _, _, _, rol, *_ in EQUIPO if not rol.startswith("@")}
        ve = {q: k.puede(k.rol(r), "agentes", "ver") for q, r in roles.items()}
        manda = {q: k.puede(k.rol(r), "agentes", "configurar") for q, r in roles.items()}
        # Ningún rol de fábrica ve los agentes sin poder configurarlos: se le da uno así a Nora.
        ana.post(EQ + "/roles", dict(op="rol_crear", base="solo-lectura", nombre="Mira agentes"))
        rol = rol_por_nombre(c, "Mira agentes")["id"]
        ana.post(f"{EQ}/roles/{rol}", [("op", "rol_guardar"), ("id", rol), ("convertido", "1"), ("nombre", "Mira agentes"), ("p.agentes.ver", "5"), ("p.asistente.ver", "5")])
        ana.post(US, dict(op="rol", id=c.ids["nora"], rol=rol))
        roles["nora"], ve["nora"], manda["nora"] = "rol a medida «Mira agentes»", (celdas_rol(c, rol) or {}).get(("agentes", "ver"), 0) > 0, False
        mira = [q for q in roles if ve[q] and not manda[q]]
        orden = lambda *pares, quien=ana, **kw: quien.post(IA, dict([("op", "orden")] + [(f"{x}{n}", v) for n, par in enumerate(pares, 1) for x, v in zip("pm", par)]), **kw)
        pagina = lambda quien=ana: quien.get(IA).text

        # ── sin nadie y con uno solo ──
        t = pagina()
        b.contiene("Sin ningún proveedor conectado, la pantalla dice que la IA no contesta y qué hacer", seccion(t), "Todavía no hay ningún proveedor conectado", "Conecta uno más abajo")
        b.sin("…y no enseña una lista vacía ni un formulario que no serviría", seccion(t), "<ol", "<form")
        estado = re.search(r"<h2>Estado actual</h2>.*?</article>", ana.get(CONTROL).text, re.S)[0]
        b.sin("«Alertas y límites» no da por averiado lo que nadie ha conectado", estado, "contesta", "sin cuota", "en su lugar", "Proveedores de IA →")
        b.contiene("El asistente también lo dice, con el camino para quien puede ir", ana.get("/chat"), "El asistente todavía no está conectado", "href='/crm/ajustes/ia", "Conectar el asistente")
        dicho = re.search(r"<article class=welcome>.*?</article>", carlos.get("/chat").text, re.S)[0]
        b.contiene("…y a quien no, quién puede", dicho, "Quien administra el CRM puede conectarlo")
        b.sin("…sin un enlace que no le abriría", dicho, "/crm/ajustes/ia")
        ia = Operario(c, **{k: dice(n) for k, n in NOMBRES.items()})
        conecta(c, "openai", "anthropic")
        t = pagina()
        b.igual("El primero que se conecta entra solo en la lista y contesta; el segundo espera a que lo pongan", lista(t), [("OpenAI", "Principal", "Contesta ahora")])
        b.contiene("…y se dice que no tiene reservas", seccion(t), "No tiene reservas", "Poner proveedores de reserva")
        b.ok("Cada función empieza en «La lista de la empresa»", t.count("<option value=''>La lista de la empresa</option>") == 4 and not elegidos(t), elegidos(t))
        solo = lambda: lista(pagina()) == [("OpenAI", "Principal", "Contesta ahora")]

        # ── quién lo ve y quién lo cambia ──
        b.ok("Referencia: según los roles hay quien configura los agentes, quien solo los ve y quien ni eso", any(manda.values()) and mira and not all(ve.values()), (ve, manda))
        fallos = [(q, st) for q in roles if (st := c.como(q).get(IA).status) != (200 if ve[q] else 403)]
        b.ok("La pantalla la abre quien tiene «Agentes · Ver» y nadie más", not fallos, fallos)
        fallos = [(q, st) for q in roles if not manda[q] for r in [orden(("anthropic", ""), quien=c.como(q))] if (st := r.status) != 403]
        fallos += [(q, st) for q in roles if not manda[q] if (st := c.como(q).post(IA, dict(op="reanudar", p="openai")).status) != 403]
        b.ok("Sin «Agentes · Configurar» no se cambia el orden ni se quita una pausa: 403", not fallos, fallos)
        b.ok("…y no ha cambiado nada", solo())
        r = c.post(IA, dict(op="orden", p1="anthropic"), who=OWNER, origin="https://otra.example")
        b.ok("Desde otra web no se cambia", r.status == 403 and solo(), r.status)

        # ── qué se guarda ──
        conecta(c, "gemini")
        r = orden(("openai", ""), ("anthropic", "haiku"), ("", ""), ("gemini", "gemini-5-lithium"), ("anthropic", "haiku"))
        b.igual("La propietaria guarda el orden", (r.status, aviso(r)), (303, "Orden guardado"))
        t = pagina()
        b.igual("Se guarda por orden, sin huecos ni repetidos, con el modelo de cada uno", puestos(t), [("openai", ""), ("anthropic", "haiku"), ("gemini", "gemini-5-lithium")])
        b.igual("La lista dice el puesto de cada uno y cuál contesta", lista(t),
                [("OpenAI", "Principal", "Contesta ahora"), ("Anthropic (Claude)", "1.ª reserva · haiku", "En reserva"), ("Google Gemini", "2.ª reserva · gemini-5-lithium", "En reserva")])
        b.contiene("Avisa del gasto y de a quién llegan los datos", visible(seccion(t)), "dejan de contestar al llegar al gasto máximo del mes, que está en Alertas y límites", "llega al que contesta y a los que se ha intentado antes")
        e = ultimo(c, "ia_usos")
        b.ok("El cambio queda en el registro: quién y en qué orden", bool(e) and e["actor"] == OWNER and "Orden de los proveedores" in e["target"] and "OpenAI → Anthropic (Claude) → Google Gemini" in e["after"], e)
        c.reiniciar()
        b.igual("El orden sigue ahí al reiniciar", puestos(pagina()), [("openai", ""), ("anthropic", "haiku"), ("gemini", "gemini-5-lithium")])
        r = orden(("openai", ""), ("anthropic", "haiku"), ("gemini", ""), quien=bruno)
        b.ok("También puede cambiarlo un administrador", manda["bruno"] and aviso(r) == "Orden guardado", r.status)
        guardado = puestos(pagina())
        for que, pares, dice_que in [
            ("un proveedor sin conectar", [("anthropic", ""), ("mistral", "")], "Conecta primero ese proveedor"),
            ("dejar la lista vacía", [], "Deja al menos un proveedor en la lista"),
            ("un proveedor que no existe", [("inventado", "")], "Conecta primero ese proveedor"),
            ("un modelo con espacios y símbolos", [("anthropic", "haiku; rm -rf")], "Revisa el nombre del modelo"),
            ("un modelo que sube de carpeta", [("anthropic", "../../modelo")], "Revisa el nombre del modelo"),
            ("un modelo larguísimo", [("anthropic", "m" * 161)], "Revisa el nombre del modelo"),
        ]:
            r = orden(*pares)
            b.ok(f"Se rechaza {que}, y el orden no cambia", aviso(r) == dice_que and puestos(pagina()) == guardado, (r.status, aviso(r)))
        for q in mira:
            t = pagina(c.como(q))
            cuerpo = re.search(r"<main.*?</main>", t, re.S)[0]
            b.ok(f"Quien solo ve los agentes ({roles[q]}) ve el orden y el estado, sin ningún formulario", lista(t)[0][2] == "Contesta ahora" and "<form" not in cuerpo and "<select" not in cuerpo and "La lista de la empresa" in cuerpo, re.findall(r"<form[^>]*>", cuerpo))

        # ── vista previa ──
        vista = c.sessions[OWNER] + f"; pul_vista=u{c.ids['bruno']}"
        t = c.get(IA, who=OWNER, cookie=vista)
        b.ok("En la vista previa de quien puede configurarlo se ve el orden, sin formularios", t.status == 200 and "<ol class=iorder>" in t.text and "<ol class=iplaces>" not in t.text and "value=reanudar" not in t.text, t.status)
        st = [orden(("anthropic", ""), cookie=vista).status, ana.post(IA, dict(op="reanudar", p="openai"), cookie=vista).status]
        b.ok("La vista previa no cambia nada", st == [403, 403] and puestos(pagina()) == guardado, st)

        # ── se queda sin cuota: contesta el siguiente ──
        hasta = int(time.time()) + 3 * 86400
        fecha = dicha(hasta).replace(" · ", " a las ")
        ia.contesta["openai"] = {"error": "limit", "until": hasta}
        pregunta = lambda quien=ana: (quien.post("/chat", dict(id=0, q="¿Qué presupuestos esperan respuesta?")), quien.get("/chat").text)[1]
        t = ana.get("/chat").text
        b.ok("Antes de fallar, el asistente nombra al principal y a quién se preguntaría después", "OpenAI</span>" in t and "Si no puede contestar, se envían a Anthropic (Claude) y Google Gemini." in t)
        t = pregunta()
        b.ok("Sin cuota en el principal contesta la primera reserva, con su modelo", "Respuesta de Anthropic (Claude)." in t and ia.pedido["anthropic"] and ia.pedido["anthropic"][-1]["model"] == "haiku" and len(ia.pedido["openai"]) == 1, (len(ia.pedido["openai"]), len(ia.pedido["anthropic"])))
        b.ok("El asistente dice quién contesta de verdad, y sigue nombrando al que está en pausa", "Anthropic (Claude)</span>" in t and "se envían a Anthropic (Claude) tu consulta" in t and "Si no puede contestar, se envían a OpenAI y Google Gemini." in t)
        pregunta()
        b.igual("Mientras dura la pausa no se vuelve a preguntar al principal", len(ia.pedido["openai"]), 1)
        t = pagina()
        b.igual("La lista cambia de un vistazo", [(n, e) for n, _, e in lista(t)], [("OpenAI", "Sin cuota"), ("Anthropic (Claude)", "Contesta ahora"), ("Google Gemini", "En reserva")])
        b.contiene("…y dice por qué contesta otro, y hasta cuándo", visible(seccion(t)), f"Ahora contesta Anthropic (Claude) en lugar de OpenAI (sin cuota hasta el {fecha})", "Dice que vuelve", "Se le vuelve a preguntar", "Volver a preguntarle")
        b.contiene("«Últimos relevos» lo cuenta, plegado", seccion(t), "<details><summary>Últimos relevos</summary>", f"OpenAI: sin cuota hasta el {fecha}", "Anthropic (Claude) contesta por OpenAI")
        b.ok("La tarjeta del proveedor también está en pausa", re.search(r"id='ia-openai'>(?:(?!</article>).)*Sin cuota(?:(?!</article>).)*value=reanudar", t, re.S))
        b.ok("Cada función dice quién contesta ahora", visible(t).count("Ahora contesta Anthropic (Claude) en lugar de OpenAI.") == 3)
        for q in mira:
            t = c.como(q).get(IA).text
            b.ok(f"Quien solo ve los agentes ({roles[q]}) también lo sabe, sin el botón", "Sin cuota" in seccion(t) and "value=reanudar" not in t)
        frase = f"OpenAI sin cuota hasta el {fecha} · contesta Anthropic (Claude)"
        b.contiene("«Alertas y límites» lo avisa en una línea", ana.get(CONTROL), frase)
        b.contiene("…y el centro de mando lo adelanta", ana.get("").text, "Avisos · ", frase)
        ven_control = [q for q, r in roles.items() if q != "nora" and k.puede(k.rol(r), "automatizaciones", "ver")]
        fuera = [q for q in roles if q not in ven_control and "contesta Anthropic (Claude)" in c.como(q).get("").text]
        b.ok("Quien no veía esos avisos sigue sin verlos", not fuera, fuera)
        t = ana.get("/ajustes/integraciones").text
        ficha = lambda t, n: re.search(rf"<h3>{n}</h3>.*?</article>", t, re.S)[0]
        b.ok("El centro de integraciones enseña uno en pausa y el otro conectado", "En pausa" in ficha(t, "OpenAI") and "sin cuota hasta" in ficha(t, "OpenAI") and "Conectado" in ficha(t, r"Anthropic \(Claude\)"))

        # ── acaba la pausa ──
        if c.archivo_reloj:
            c.adelantar(fechas=6 * 3600 + 60)
            # La noche de fin de año, esas seis horas cambian de año y la fecha ya no lo dice.
            año = time.localtime(time.time() + 6 * 3600 + 60).tm_year
            fecha, frase = (x.replace(f" {año} a las", " a las") for x in (fecha, frase))
            t = pagina()
            b.ok("A las seis horas se le puede volver a preguntar, aunque dijera que tardaría días, y se dice así", lista(t)[0][2] == "Por comprobar" and "La próxima petición prueba con OpenAI" in visible(seccion(t)), lista(t))
            b.contiene("…pero el aviso no se va: nada ha cambiado todavía", ana.get(CONTROL), frase)
            t = pregunta()
            b.ok("La siguiente pregunta lo comprueba y, como sigue igual, contesta la reserva y vuelve la pausa", len(ia.pedido["openai"]) == 2 and "Respuesta de Anthropic (Claude)." in t and lista(pagina())[0][2] == "Sin cuota", len(ia.pedido["openai"]))
        else:
            b.omitir("Al acabar la pausa se vuelve a preguntar al principal", "no hay compilador de C para el reloj de pruebas")

        # ── volver a preguntarle ──
        r = ana.post(IA, dict(op="reanudar", p="openai"))
        b.ok("«Volver a preguntarle» quita la pausa", r.status == 303 and "volverá a preguntar" in aviso(r) and lista(pagina())[0][2] == "Contesta ahora", aviso(r))
        b.sin("…y el aviso se va", ana.get(CONTROL), "sin cuota hasta")
        ia.contesta["openai"], n = dice("OpenAI"), len(ia.pedido["openai"])
        b.ok("La siguiente pregunta vuelve al principal", "Respuesta de OpenAI." in pregunta() and len(ia.pedido["openai"]) == n + 1, len(ia.pedido["openai"]))

        # ── sin presupuesto no se pregunta a nadie ──
        orden(("gemini", ""), ("openai", ""))
        ana.post(CONTROL, dict(limit=100, budget="0", rate="0,01"))
        n = sum(map(len, ia.pedido.values()))
        r = ana.post("/chat", dict(id=0, q="Hola"))
        b.ok("Con el gasto a cero no sale nada, y se dice por qué", "gasto máximo" in visible(r.text) and sum(map(len, ia.pedido.values())) == n, visible(r.text)[-300:])
        b.contiene("…y la pantalla de IA también", visible(seccion(pagina())), "La IA no contesta", "gasto máximo de este mes", "Alertas y límites")
        conecta(c)
        b.ok("Con presupuesto contesta el principal, con el modelo de su clave", "Respuesta de Google Gemini." in pregunta() and ia.pedido["gemini"][-1]["model"] == "gemini-4-hydrogen" and lista(pagina())[0][2] == "Contesta ahora")
        ia.contesta["gemini"] = {"error": "credit"}
        t = pregunta()
        b.ok("Sin saldo le releva el siguiente, y su tarjeta lo dice aunque la clave estuviera comprobada", "Respuesta de OpenAI." in t and re.search(r"id='ia-gemini'>(?:(?!</article>).)*Sin saldo", pagina(), re.S))

        # ── un proveedor propio en una función ──
        ana.post(IA, {"op": "usos", "u.asistente": "anthropic", "m.asistente": "sonnet", "u.agentes": "openai"})
        t = pagina()
        b.ok("El proveedor propio de una función queda elegido, con su modelo, y se dice que detrás va la lista", elegidos(t).get("asistente") == "anthropic" and "name='m.asistente' maxlength=160 value='sonnet'" in t and "Detrás de Anthropic (Claude) va la lista de la empresa." in t)
        b.ok("Elegir para una función a uno que ya está en la lista no se confunde con «la lista»", elegidos(t).get("agentes") == "openai" and "Detrás de OpenAI va la lista de la empresa." in t)
        b.ok("Contesta él primero", "Respuesta de Anthropic (Claude)." in pregunta() and ia.pedido["anthropic"][-1]["model"] == "sonnet")
        ia.contesta["anthropic"] = {"error": "auth"}
        b.ok("Si falla, contesta la lista", "Respuesta de OpenAI." in pregunta())
        b.contiene("El aviso nombra también al elegido para una función, aunque no esté en la lista", ana.get(CONTROL), "Anthropic (Claude) no acepta la clave · contesta OpenAI")
        b.contiene("…y la pantalla explica qué hacer", visible(pagina()), "no acepta la clave: revísala")
        ia.contesta["anthropic"] = dice("Anthropic (Claude)")
        ana.post(IA, dict(op="reanudar", p="anthropic"))

        # ── los agentes ──
        t = ana.get("/agentes").text
        b.contiene("Al elegir proveedor, el agente avisa de quién contesta si falla y de que recibe los mismos datos", t, "Si no puede contestar, lo hace la lista de la empresa, que recibe los mismos datos: Google Gemini → OpenAI.")
        def crea(nombre, kind, modelo=""):
            r = ana.post("/agentes", dict(op="save", id=0, revision=0, name=nombre, kind=kind, model=modelo, secret="", job="informe", instructions="Resume.", mode="manual", metrics="on", scope=""))
            return re.search(r"bot-(\d+)", r.headers.get("location", "bot-0"))[1]
        def corre(ident):
            tarjeta = lambda: re.search(rf"<article id='bot-{ident}'>.*?</article>", ana.get("/agentes").text, re.S)[0]
            ana.post("/agentes", dict(op="run", id=ident, revision=re.search(rf"name=id value={ident}><input type=hidden name=revision value=(\d+)", tarjeta())[1]))
            return espera(lambda: (x := tarjeta()) and "Completado" in x and x)
        suyo = crea("ZX Anthropic (Claude)", "central:anthropic", "opus")
        t = corre(suyo) or ""
        b.ok("Un agente puede tener su proveedor, con su modelo, y no se dice nada si contesta él", "Texto de Anthropic (Claude)." in t and "en lugar de" not in t and ia.pedido["anthropic"][-1]["model"] == "opus", visible(t)[-300:])
        pago = crea("ZX Google Gemini", "central:gemini")
        t = corre(pago) or ""
        b.contiene("Si contesta otro, la ejecución lo dice", visible(t), "Texto de OpenAI.", "Contestó OpenAI en lugar de Google Gemini.")
        lista_ = crea("ZX Lista", "central:empresa")
        t = visible(corre(lista_) or "")
        b.ok("Un agente puede seguir la lista de la empresa, y dice quién contestó", "Contestó OpenAI." in t and "en lugar de" not in t, t[-300:])
        ana.post(IA, {"op": "usos", "u.asistente": "anthropic", "m.asistente": "sonnet"})
        nuevo = ana.get("/agentes").text
        b.ok("Es lo que se propone al crear un agente", re.search(r"<option value='central:empresa' selected>", nuevo.split("name=id value=0", 1)[-1][:4000]) is not None)
        r = ana.post("/agentes", dict(op="save", id=0, revision=0, name="ZX Lista con modelo", kind="central:empresa", model="x-1", secret="", job="informe", instructions="Resume.", mode="manual", metrics="on", scope=""))
        b.ok("Y el modelo lo dice la lista, no el agente", r.status == 400 and "ZX Lista con modelo" not in ana.get("/agentes").text, r.status)

        ana.post("/guardar", dict(op="nota", id=1, text="ZXNOTAPRIVADA"))
        b.ok("Con una nota guardada en una ficha…", "ZXNOTAPRIVADA" in json.dumps(c.ficha(1)["history"]), c.ficha(1)["history"][-2:])
        guarda = lambda nombre, **mas: ana.post("/agentes", dict(op="save", id=0, revision=0, name=nombre, kind="central:empresa", model="", secret="", instructions="Resume.", mode="manual", scope="", **mas))
        r = guarda("ZX Lee fichas", job="informe", contacts="on", mail="on")
        t = corre(re.search(r"bot-(\d+)", r.location)[1]) or ""
        x = ia.pedido["openai"][-1]["prompt"]
        b.ok("…el agente recibe la ficha sin ella, y sin módulo de correo aunque el formulario lo pida", "Marta Ferrer" in x and "ZXNOTAPRIVADA" not in x and '"correo"' not in x and "· 1 módulo " in visible(t) + " ", x[-300:])
        b.estado("Para redactar un correo basta con darle los contactos", guarda("ZX Redacta", job="correo", contacts="on"), 303)
        b.estado("y sin ellos no se guarda", guarda("ZX Redacta a nadie", job="correo", mail="on"), 400)

        # ── el correo ──
        empresa = lambda **mas: ana.post("/ajustes/correo", dict(op="empresa", undo=10, max_send=15, max_att=20, cache=512, firma="", **mas))
        ana.post(IA, {"op": "usos"})
        orden(("openai", ""))
        t = ana.get("/ajustes/correo").text
        b.contiene("Con un solo proveedor, Correo lo nombra", visible(t), "El contenido se enviaría a OpenAI . ")
        empresa(ai=1)
        b.contiene("Autorizada, la pantalla de IA dice quién puede recibirlo", visible(pagina()), "está autorizada por la empresa. Pueden recibirlo: OpenAI .")
        visto = dict(ai_para=html.unescape(re.search(r"name=ai_para value='([^']*)'", ana.get("/ajustes/correo").text)[1]))
        orden(("openai", ""), ("anthropic", ""), ("gemini", ""))
        t = visible(pagina())
        b.contiene("Al añadir reservas, la pantalla dice que la IA del correo se ha parado y nombra a todos", t, "La IA sobre el correo está parada: han cambiado los proveedores que pueden recibirlo. Ahora serían OpenAI, Anthropic (Claude) y Google Gemini")
        t = ana.get("/ajustes/correo").text
        b.contiene("…y Ajustes → Correo también", visible(t), "Podrían recibirlo todos estos proveedores: OpenAI, Anthropic (Claude) y Google Gemini", "los autorizas a todos", "está parada hasta que vuelvas a marcarla")
        b.ok("…con la casilla sin marcar", not re.search(r"name=ai value=1 checked", t))
        r = empresa(ai=1, **visto)
        b.ok("Autorizar desde una página abierta antes del cambio no vale para los nuevos", "está parada" in visible(pagina()), r.location)
        empresa(ai=1)
        b.sin("Al volver a autorizarla, el aviso se va", visible(pagina()), "está parada")

        # ── retirar una clave ──
        ana.post(IA, {"op": "usos", "u.asistente": "gemini"})
        r = ana.post(IA, dict(op="retirar", p="gemini", confirmar="si"))
        t = pagina()
        b.ok("Retirar una clave la saca de la lista y de las funciones que la usaban", aviso(r) == "Clave retirada" and puestos(t) == [("openai", ""), ("anthropic", "")] and "value='gemini'" not in seccion(t) and not elegidos(t), (puestos(t), elegidos(t)))
        orden(("openai", ""))
        ia.contesta["openai"] = {"error": "limit", "until": hasta}
        n = len(ia.pedido["anthropic"])
        r = ana.post("/chat", dict(id=0, q="Hola"))
        b.ok("Con uno solo en la lista no hay relevo, y se explica por qué no contesta", len(ia.pedido["anthropic"]) == n and f"OpenAI: sin cuota hasta el {fecha}" in visible(r.text), visible(r.text)[-300:])
        b.contiene("…y el aviso dice que nadie contesta en su lugar", ana.get(CONTROL), f"OpenAI sin cuota hasta el {fecha} · nadie contesta en su lugar")
        b.igual("Las claves no están en claro en ningún archivo", [x for k in CLAVES.values() for x in en_disco(c, k)], [])
        ia.cierra()
