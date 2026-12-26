"""Bloque 27 · Cómo se entra y quién puede entrar.

La entrada con correo, contraseña y código, en la red privada y por internet (`CRM_ACCESS=internet`): el
primer acceso, la contraseña olvidada, el móvil perdido, la cuenta propia y lo que puede intentar
alguien de fuera. Y los dominios que se admiten, con las empresas de fuera y su tope."""
from bloque_accesos import DATOS, concreta, foto
from bloque_seguridad import viva
from demo import ORIGIN
from marco import *

DOM = EQ + "/dominios"
OTRA = "otra frase bien larga 71"  # la segunda contraseña de las pruebas
INTERNET = {"CRM_ACCESS": "internet"}


def fuera(c, cookie="", equipo="", cabeceras=None):
    """Un navegador cualquiera de internet: sin la cabecera de la red privada, salvo que la ponga él."""

    def pedir_(ruta, datos=None, origen=c.origen):
        h = {"accept": "text/html", "cookie": "; ".join(x for x in (cookie, equipo) if x)}
        h.update(cabeceras or {})
        if datos is not None:
            h["content-type"] = "application/x-www-form-urlencoded"
            if origen:
                h["origin"] = origen
        return Respuesta(*pedir(c.sock, "GET" if datos is None else "POST", "/crm" + ruta, h, None if datos is None else urllib.parse.urlencode(datos)))

    return pedir_


def paso1(p, correo, clave=acceso.CLAVE):
    return p("/acceso", {"action": "entrar", "correo": correo, "clave": clave})


def dentro(c, p, quien, clave=acceso.CLAVE):
    """Entra con la puerta `p`. Devuelve la respuesta del segundo paso."""
    return acceso.entrar(p, login(quien) if "@" not in quien else quien, lambda: c.codigo(quien), clave)


def recuperacion(r):
    return re.findall(r"<code>([^<]+)</code>", r.text)


def sin_correo(pagina, correo):
    """La página, sin el correo que se había escrito: para comparar lo que se contesta a dos."""
    return pagina.replace(html.escape(correo), "·")


def bloqueos(c):
    """Los bloqueos anotados. Se apuntan un segundo después de contestar, para que la espera no diga nada."""
    time.sleep(1.4)
    return [e for e in c.registro() if e["action"] == "acceso_fallido"]


def ejecutar(b):
    red_privada(b)
    instalacion(b)
    prueba_local(b)
    internet(b)
    intentos(b)
    olvidos(b)
    cuenta(b)
    dominios(b)
    externas(b)
    aguante(b)
    enlaces(b)
    miron(b)


# ───────────────────────── la red privada ─────────────────────────
def red_privada(b):
    with Empresa() as c:
        C, L = login("carlos"), login("laura")
        r = c.get("/acceso", who=C, cookie="")
        b.ok("En la red privada, la entrada pide la contraseña con el correo de esa persona ya puesto", r.status == 200 and "Entra en el CRM" in r.text and f"value='{C}'" in r.text and "autocomplete=current-password" in r.text, resumen(r))
        b.contiene("…y dice que en ese dispositivo solo puede entrar ella", visible(r.text), f"solo puede entrar {C}")
        r = c.post("/acceso", {"action": "entrar", "correo": L, "clave": acceso.CLAVE}, who=C, cookie="")
        b.ok("Con el correo y la contraseña de otra persona no se pasa del primer paso: manda la red", r.status == 401 and acceso.pase(r.text) is None, r.status)
        pase = c.con_clave(L)
        r = c.post("/acceso", {"ticket": pase, "code": c.codigo(L)}, who=C, cookie="")
        b.ok("El segundo paso de una persona no lo puede terminar otra, ni con el código bueno", r.status == 401 and "set-cookie" not in r.headers, r.status)
        r = c.post("/acceso", {"action": "crear", "clave": OTRA, "clave2": OTRA}, who=C, cookie="")
        b.ok("Quien ya tiene contraseña no puede ponerse otra desde la entrada", r.status == 401 and "Ya tienes contraseña" in r.text and c.con_clave(C) and c.con_clave(C, OTRA) is None, r.status)
        r = c.get("/acceso", who=C)
        b.ok("Con la sesión abierta, la entrada lleva dentro", r.status == 303 and r.location == "", (r.status, r.location))
        b.igual("…salvo si se pide entrar otra vez", c.get("/acceso?otra=1", who=C).status, 200)
        pase = c.con_clave(C)
        c.adelantar(sesiones=601)
        r = c.post("/acceso", {"ticket": pase, "code": c.codigo(C)}, who=C, cookie="")
        b.ok("A los diez minutos hay que empezar de nuevo, aunque el código sea bueno", r.status == 401 and "Vuelve a empezar" in r.text and "set-cookie" not in r.headers, r.status)
        b.igual("La contraseña no está en claro en ningún archivo de datos", en_disco(c, acceso.CLAVE), [])
        copia = c.copia()
        b.ok("Ni ella ni su huella viajan en la copia de seguridad", acceso.CLAVE.encode() not in copia and b"argon2" not in copia)


def arranca(env):
    """¿Arranca una instalación con ese entorno? Devuelve (arranca, lo que dice)."""
    c = Empresa(env=env)
    try:
        c.start()
        time.sleep(0.2)
        return c.proc.poll() is None, c.salida()
    except RuntimeError:
        return False, c.salida()
    finally:
        c.close()


# ───────────────────────── una instalación nueva, por internet ─────────────────────────
def enlace_del_servidor(horas=24):
    """Lo que hace `pulsepyme enlace`: (clave del enlace, valor de CRM_SETUP)."""
    clave = os.urandom(32).hex()
    return clave, f"{hashlib.sha256(clave.encode()).hexdigest()}:{int(time.time()) + horas * 3600}"


def instalacion(b):
    for valor in ("si", "Internet", "publico", ""):
        va, dice = arranca({"CRM_ACCESS": valor})
        b.ok(f"Con CRM_ACCESS=«{valor}» no arranca: abrirlo a internet no se adivina", not va and "CRM_ACCESS" in dice, dice[-200:])
    clave, setup = enlace_del_servidor()
    for valor in ("abc:1", setup.split(":")[0], setup.upper(), clave + ":mañana"):
        va, dice = arranca(dict(INTERNET, CRM_SETUP=valor))
        b.ok(f"Con un CRM_SETUP mal escrito («{valor[:12]}…») no arranca", not va, dice[-200:])
    with Empresa(vacia=True, env=dict(INTERNET, CRM_SETUP=setup)) as c:
        p, ELLA = fuera(c), dict(ELEGIDA, nivel="experto", nombre="Ana", correo=OWNER, ir="seguir")
        for ruta in ("", "/acceso", "/contactos", "/unirse", "/unirse/" + "a" * 64, "/estreno", "/nivel"):
            r = p(ruta)
            b.ok(f"Sin el enlace, «/crm{ruta[:12]}» explica cómo sacarlo y no enseña ningún formulario", r.status == 403 and "pulsepyme enlace" in r.text and "<form" not in r.text and "set-cookie" not in r.headers, resumen(r))
        for nombre, h in (("sin decir quién es", {}), ("diciendo que es la propietaria", {"tailscale-user-login": OWNER})):
            q = fuera(c, cabeceras=h)
            quedan = [ruta for ruta, datos in (("/acceso", dict(ELEGIDA, action="crear")), ("/unirse/" + "b" * 64, ELLA), ("/estreno/empresa", dict(ir="seguir", name="Mía")), ("/nivel", dict(nivel="sencillo"))) if (lambda r: r.status != 403 or "id=seed>" in r.text or "set-cookie" in r.headers)(q(ruta, datos))]
            b.ok(f"Quien llega primero a una instalación nueva, {nombre}, no se queda con ella", not quedan, quedan)
        r = p("/unirse/" + clave)
        b.ok("El enlace creado en el servidor pregunta cómo empezar y no dice de quién es el CRM", r.status == 200 and "¿Cómo quieres empezar?" in r.text and "@" not in visible(r.text), resumen(r))
        r = p("/unirse/" + clave, ELLA, "https://otro.example")
        b.ok("Desde otra página no se puede estrenar", r.status in (401, 403) and "id=seed>" not in r.text, r.status)
        for que, mal in (("sin nombre", dict(nombre="")), ("con un correo a medias", dict(correo="ana")), ("con otra contraseña al repetirla", dict(clave2=OTRA)), ("con una contraseña corta", dict(clave="corta", clave2="corta")), ("sin decir cómo quiere empezar", dict(nivel="jefa"))):
            r = p("/unirse/" + clave, dict(ELLA, **mal))
            b.ok(f"El alta {que} no sigue", "id=seed>" not in r.text and "set-cookie" not in r.headers, resumen(r))
        r = p("/unirse/" + clave, dict(ELLA, ir="luego", action="luego"))
        b.ok("Por internet no se puede dejar la aplicación para luego: sin vincularla no hay sesión", "set-cookie" not in r.headers and "para luego" not in r.text, resumen(r))
        r = p("/unirse/" + clave, ELLA)
        pase = acceso.pase(r.text)
        b.ok("Ni pidiéndolo con el pase en la mano", "id=seed>" in r.text and (lambda q: "set-cookie" not in q.headers and q.status != 303)(p("/unirse/" + clave, {"ticket": pase, "action": "luego"})), r.status)
        b.ok("A medias sigue sin estrenar: nadie más puede entrar", p("/acceso").status == 403 and paso1(p, OWNER).status == 403)
        r, semilla = acceso.estrenar(p, clave, OWNER, lambda s: totp(s, c.ahora()))
        galleta = acceso.sesion(r)
        b.ok("Con él dice quién es, elige contraseña, vincula su aplicación y entra", r.status == 200 and bool(galleta) and len(recuperacion(r)) == 8, r.status)
        c.seeds[OWNER], c.pasos[OWNER] = semilla, c.ahora()
        r = fuera(c, galleta)("")
        b.ok("Lo primero que ve es la configuración de la empresa", r.status == 303 and r.location == "/estreno" and fuera(c, galleta)("/estreno").location == "/estreno/empresa" and "Nombre de la empresa" in fuera(c, galleta)("/estreno/empresa").text, (r.status, r.location))
        b.igual("El enlace ya no vale", (p("/unirse/" + clave).status, p("/unirse/" + clave, ELEGIDA).status), (404, 404))
        b.ok("Y ya no se puede estrenar otra vez", (lambda r: r.status == 404 and "id=seed>" not in r.text)(p("/unirse/" + clave, dict(ELLA, correo=login("carlos")))))
        e = ultimo(c, "invitacion_crear")
        b.ok("En el registro consta que lo creó el servidor, sin la clave", bool(e) and "creado en el servidor" in e["after"] and clave not in json.dumps(c.registro()), e)
        c.reiniciar()
        b.igual("Reiniciar con el mismo CRM_SETUP no lo resucita", p("/unirse/" + clave).status, 404)
        c.adelantar(sesiones=301)
        r = dentro(c, p, OWNER)
        b.ok("Vuelve a entrar con su correo, su contraseña y su código", r.status == 303 and bool(acceso.sesion(r)), r.status)
        # Lo ha perdido todo: móvil, códigos y contraseña. Quien administra el servidor le da otro enlace.
        clave2, setup2 = enlace_del_servidor()
        c.extra["CRM_SETUP"] = setup2
        c.reiniciar()
        r = p("/unirse/" + clave2)
        b.ok("Con otro enlace del servidor puede empezar de nuevo; hasta usarlo, su acceso sigue como estaba", r.status == 200 and bool(acceso.sesion(dentro(c, p, OWNER))), r.status)
        r, semilla = acceso.alta(p, lambda s: totp(s, c.ahora()), clave=OTRA, ruta="/unirse/" + clave2)
        b.ok("Al terminar entra, con otra contraseña y otra aplicación", r.status == 200 and bool(acceso.sesion(r)) and semilla != c.seeds[OWNER] and paso1(p, OWNER).status == 401 and paso1(p, OWNER, OTRA).status == 200, r.status)
        viejo = enlace_del_servidor(horas=-1)
        c.extra["CRM_SETUP"] = viejo[1]
        c.reiniciar()
        b.igual("Uno caducado no vale", p("/unirse/" + viejo[0]).status, 404)


# ───────────────────────── de prueba, en el propio ordenador ─────────────────────────
def prueba_local(b):
    """`CRM_ACCESS=local`: se puede dejar la aplicación para luego, pero solo aquí y sin abrir nada más."""
    AQUI = "http://localhost:8080"
    for origen in ("https://localhost:8080", "http://192.0.2.7:8080", "http://crm.example", "http://localhost.crm.example", "http://localhost@crm.example", "http://localhost:8080/crm", "http://127.0.0.2:8080", "http://0.0.0.0:8080", "http://LOCALHOST:8080", "http://localhost:0", "http://localhost:", ""):
        va, dice = arranca(dict(CRM_ACCESS="local", CRM_ORIGIN=origen))
        b.ok(f"El modo de prueba no arranca en «{origen}»", not va and "CRM_ORIGIN" in dice, dice[-200:])
    clave, setup = enlace_del_servidor()
    with Empresa(vacia=True, env=dict(CRM_ACCESS="local", CRM_ORIGIN=AQUI, CRM_SETUP=setup)) as c:
        def puerta(cookie="", host="localhost:8080", **mas):
            q = fuera(c, cookie, cabeceras=dict({"host": host}, **mas))
            return lambda ruta, datos=None, origen=AQUI: q(ruta, datos, origen)
        p = puerta()
        ELLA = dict(ELEGIDA, nivel="sencillo", nombre="Ana", correo=OWNER, empresa="Taller Demo", ir="seguir")
        for host in ("crm.example", "192.0.2.7:8080", "localhost:8081", "localhost", "localhost:8080.crm.example", ""):
            q = puerta(host=host)
            b.ok(f"Llamado por «{host}» no contesta, ni con el enlace", q("/unirse/" + clave).status == 403 and "id=seed>" not in q("/unirse/" + clave, ELLA).text and "set-cookie" not in q("/unirse/" + clave, ELLA).headers)
        r = puerta(host="127.0.0.1:8080")("/unirse/" + clave)
        b.ok("Por otro de los nombres del propio ordenador lleva al bueno", r.status == 307 and r.headers["location"].startswith(AQUI + "/crm/unirse/"), (r.status, r.headers.get("location")))
        r = p("/unirse/" + clave, ELLA, "http://otra.example")
        b.ok("Otra página abierta en el navegador no puede estrenarlo", r.status in (401, 403) and "set-cookie" not in r.headers, r.status)
        r = p("/unirse/" + clave, ELLA)
        galleta = acceso.sesion(r, r"PulsePyme-8080")
        cabecera = r.headers.get("set-cookie", "")
        b.ok("En lo sencillo entra con su contraseña y nada más", r.status == 303 and bool(galleta), resumen(r))
        b.ok("La cookie no lleva Secure ni prefijo, que en http no se guardaría, y sí todo lo demás", "Secure" not in cabecera and "HttpOnly" in cabecera and "SameSite=Strict" in cabecera and "Path=/crm" in cabecera, cabecera)
        d = puerta(galleta)
        r = d("")
        b.ok("Dentro se dice que es de prueba y cómo pasarlo a internet", r.status == 200 and "CRM de prueba" in r.text and "/crm/ayuda/pasar-de-la-prueba-a-internet" in r.text and "strict-transport-security" not in r.headers, resumen(r))
        b.igual("La cookie con el nombre de internet no abre nada aquí", puerta("__Secure-PulsePyme=" + galleta.split("=", 1)[1])("").status, 303)
        b.ok("Ni la cabecera de la red privada", puerta(**{"tailscale-user-login": OWNER})("/contactos").status == 303)
        b.igual("Ni la sesión, pedida por otro nombre", puerta(galleta, host="crm.example")("/contactos").status, 403)
        b.ok("Un formulario de otra página no hace nada, ni con la sesión", d("/guardar", dict(op="alta", name="Colado"), "http://otra.example").status in (401, 403))
        b.ok("Con la contraseña mal, no se entra", paso1(p, OWNER, "no es esta la buena").status == 401)
        r = paso1(p, OWNER)
        b.ok("Con la buena, sí: todavía no hay aplicación que pedirle", r.status == 303 and bool(acceso.sesion(r, "PulsePyme-8080")), r.status)
        # Lo que pide un código pide la contraseña a quien aún no tiene aplicación, y no se da por sabida.
        c.adelantar(sesiones=601)
        alta = dict(op="crear", login=login("carlos"), nombre="Carlos", rol="comercial")
        otra = int(re.search(r"/usuarios/(\d+)", d(EQ + "/usuarios", alta).location)[1])
        crear_propietario = dict(op="rol", id=otra, rol="propietario")
        r = d(EQ + "/usuarios", crear_propietario)
        b.ok("Nombrar a otro propietario pide antes la contraseña", r.status != 303 and "contraseña" in visible(r.text).lower(), resumen(r))
        r = d(EQ + "/usuarios", dict(crear_propietario, codigo="123456"))
        b.ok("…y no vale cualquier cosa", r.status != 303 and "No es tu contraseña" in visible(r.text), resumen(r))
        r = d(EQ + "/usuarios", dict(crear_propietario, codigo=acceso.CLAVE))
        b.ok("…con ella, sí", r.status == 303, resumen(r))
        c.adelantar(sesiones=601)
        r = d("/cuenta/movil")
        b.ok("Vincular la aplicación más tarde también la pide", "id=seed>" not in r.text and "Tu contraseña" in visible(r.text), resumen(r))
        r = d("/cuenta/movil", dict(codigo="no es esta"))
        b.ok("…y con otra no enseña nada", "id=seed>" not in r.text and "No es tu contraseña" in visible(r.text), resumen(r))
        # Pasarla a internet: con las sesiones de la prueba y la contraseña sola no se entra.
        c.origen = ORIGIN
        c.extra.update(CRM_ACCESS="internet", CRM_ORIGIN=ORIGIN, CRM_SETUP="")
        c.reiniciar()
        valor = galleta.split("=", 1)[1]
        abiertas = [n for n in ("PulsePyme-8080", "PulsePyme", "__Secure-PulsePyme", "PulsePyme-443") if fuera(c, f"{n}={valor}")("/contactos").status != 303]
        b.ok("Ya en internet, la sesión de la prueba no vale con ningún nombre", not abiertas, abiertas)
        q = fuera(c)
        r = paso1(q, OWNER)
        b.ok("La contraseña sola no entra ni deja vincular un móvil: manda a por un enlace", r.status == 401 and "id=seed>" not in r.text and "name=ticket" not in r.text and "set-cookie" not in r.headers and "pulsepyme enlace" in r.text, resumen(r))
        # El enlace solo se consigue en el servidor. Con él, sí se vincula.
        clave, c.extra["CRM_SETUP"] = enlace_del_servidor()
        c.reiniciar()
        q = fuera(c)
        r, semilla = acceso.alta(q, lambda s: totp(s, c.ahora()), ruta="/unirse/" + clave)
        b.ok("Con la aplicación vinculada, dentro", bool(acceso.sesion(r)) and len(recuperacion(r)) == 8 and "CRM de prueba" not in fuera(c, acceso.sesion(r))("").text, resumen(r))


# ───────────────────────── por internet ─────────────────────────
def internet(b):
    k = Catalogo()
    with Empresa(env=INTERNET) as c:
        p, A, C = fuera(c), OWNER, login("carlos")
        r = p("/contactos")
        b.ok("Por internet, sin haber entrado, cualquier pantalla lleva a la entrada", r.status == 303 and r.location == "/acceso", (r.status, r.location))
        mentira = fuera(c, cabeceras={"tailscale-user-login": A})
        b.ok("Decir que se es la propietaria con la cabecera de la red privada no sirve de nada", mentira("/contactos").status == 303 and A not in mentira("/acceso").text and mentira("/guardar", dict(op="alta", name="Colado")).status == 401)
        antes, abiertas, fugas = foto(c), [], []
        libres = ("/crm/acceso", "/crm/unirse", "/crm/unirse/*", "/crm/app/*", "/crm/font")
        for post, ruta, _ in k.reglas:
            if ruta in libres:
                continue
            r = p(concreta(ruta), dict(op="alta", id=1, name="Colado", text="x", confirm="yes") if post else None)
            if r.status != (401 if post else 303) or not post and r.location != "/acceso":
                abiertas.append((ruta, r.status, r.location))
            if any(d in r.text for d in DATOS):
                fugas.append(ruta)
        b.ok(f"Ninguna de las {len(k.reglas)} rutas atiende a quien no ha entrado", not abiertas, abiertas[:8])
        b.ok("…ni enseña ningún dato", not fugas, fugas)
        b.igual("…ni cambia nada", foto(c), antes)
        r = p("/unirse")
        b.ok("La página de «acceso pendiente» no dice nada de nadie", r.status == 200 and not any(d in r.text for d in DATOS) and D not in r.text, resumen(r))
        r = p("/acceso")
        b.ok("Las respuestas obligan a usar siempre HTTPS y no se guardan ni se incrustan", "max-age=" in r.headers.get("strict-transport-security", "") and "no-store" in r.headers.get("cache-control", "") and "frame-ancestors 'none'" in r.headers.get("content-security-policy", ""), r.headers)
        r = p("/acceso", {"action": "entrar", "correo": C, "clave": "x" * 9000})
        b.ok("Un formulario desmesurado se corta", r.status == 413, r.status)

        # ── lo que se contesta no dice qué correos existen ──
        suspendida, pendiente = f"quique.sala@{D}", f"pablo.nieto@{D}"
        respuestas = {}
        for quien in (C, suspendida, pendiente, f"nadie@{D}", "ni-siquiera-es-un-correo"):
            r = paso1(p, quien, "no es esta la buena")
            respuestas[quien] = (r.status, sin_correo(r.text, quien), {x: y for x, y in r.headers.items() if x not in ("date", "content-length")})
        b.ok("Se contesta exactamente lo mismo con una contraseña mala, una cuenta suspendida, una pendiente o un correo que no existe", len({json.dumps(x, sort_keys=True) for x in respuestas.values()}) == 1 and respuestas[C][0] == 401, {x: y[0] for x, y in respuestas.items()})
        b.ok("…y también si la contraseña de la suspendida o la pendiente se acierta", [paso1(p, x).status for x in (suspendida, pendiente)] == [401, 401])
        c.adelantar(sesiones=301)
        # En orden aleatorio y mezclados: lo que haga la máquina a la vez cae igual sobre los dos.
        tiempos = {True: [], False: []}
        lote = [(True, login(x)) for x in ("carla", "laura", "fede", "gema", "hugo", "ines")] * 4 + [(False, f"nadie{i}@{D}") for i in range(6)] * 4
        for existe, quien in random.Random(7).sample(lote, len(lote)):
            t = time.perf_counter()
            paso1(p, quien, "no es esta la buena")
            tiempos[existe].append(time.perf_counter() - t)
        si, no = (sorted(tiempos[x])[12] * 1000 for x in (True, False))
        b.ok("…y se tarda lo mismo", 0.5 < si / no < 2, f"{si:.0f} ms y {no:.0f} ms")

        # ── entrar y estar dentro ──
        r = paso1(p, "  " + C.upper() + " ")
        b.ok("El correo vale en mayúsculas o con espacios", r.status == 200 and bool(acceso.pase(r.text)), r.status)
        r = p("/acceso", {"ticket": acceso.pase(r.text), "code": " ".join(re.findall("...", c.codigo(C)))})
        galleta, equipo = acceso.sesion(r), acceso.sesion(r, acceso.EQUIPO)
        b.ok("Con su contraseña y su código entra, también si lo escribe separado", r.status == 303 and bool(galleta) and bool(equipo), r.status)
        suyo = fuera(c, galleta, equipo)
        r = suyo("/f/1")
        b.ok("Dentro ve lo suyo y nada más", r.status == 200 and suyo("/f/2").status == 404 and suyo(EQ).status == 403, r.status)
        cambiada = fuera(c, galleta, cabeceras={"tailscale-user-login": A})
        b.ok("Su sesión sigue siendo la suya aunque añada la cabecera de la propietaria", cambiada(EQ).status == 403 and cambiada("/f/2").status == 404)
        b.ok("Los formularios solo se aceptan desde el propio CRM", [suyo("/guardar", dict(op="nota", id=1, text="x"), origen=o).status for o in ("https://otro.example", None, c.origen + ".evil.example")] == [403] * 3 and suyo("/guardar", dict(op="nota", id=1, text="Nota desde internet")).status == 303)
        b.ok("La señal del navegador, sin la sesión, no abre nada", fuera(c, equipo=equipo)("/contactos").status == 303 and fuera(c, equipo=equipo.replace("-Equipo", ""))("/contactos").status == 303)
        r = suyo("/acceso")
        b.ok("Con la sesión abierta, la entrada lleva dentro", r.status == 303 and r.location == "", (r.status, r.location))
        r = suyo("/salir", {"logout": 1})
        b.ok("Al salir se borra la sesión, y la cookie de antes ya no abre nada", r.status == 303 and "Max-Age=0" in r.headers.get("set-cookie", "") and suyo("/contactos").status == 303, r.status)
        pase = acceso.pase(paso1(p, C).text)
        ana = fuera(c, acceso.sesion(dentro(c, p, "ana")))
        ana(US, dict(op="suspender", id=c.ids["carlos"]))
        r = p("/acceso", {"ticket": pase, "code": c.codigo(C)})
        b.ok("Si la suspenden entre la contraseña y el código, no entra", r.status == 401 and "set-cookie" not in r.headers, r.status)

        # ── una invitación, por internet ──
        eva = f"eva.sol@{D}"
        r = ana(US, dict(op="crear", nombre="Eva", apellidos="Sol", login=eva, rol="facturacion", modo="activar"))
        b.ok("Por internet nadie queda activo sin enlace, aunque se pida: no habría cómo saber quién es", r.status == 303 and c.usuario(eva)["status"] == "pending", (r.status, resumen(r)))
        pagina = ana(r.location)
        enlace = enlace_invitacion(pagina)
        b.ok("El texto para mandarle el enlace no habla de la red privada", bool(enlace) and "Tailscale" not in html.unescape(pagina.text))
        r = p("/unirse/" + enlace)
        b.ok("Quien tiene el enlace lo abre desde cualquier sitio y ve con qué correo entrará", r.status == 200 and eva in r.text, r.status)
        r, semilla = acceso.alta(p, lambda s: totp(s, c.ahora()), ruta="/unirse/" + enlace)
        c.seeds[eva], c.pasos[eva] = semilla, c.ahora()
        b.ok("Elige contraseña, vincula su aplicación y entra con su rol", r.status == 200 and fuera(c, acceso.sesion(r))("/cobros").status == 200 and fuera(c, acceso.sesion(r))(EQ).status == 403, r.status)
        b.igual("El enlace no vuelve a servir", p("/unirse/" + enlace).status, 404)
        b.ok("Vuelve a entrar con sus tres cosas", bool(acceso.sesion(dentro(c, p, eva))))

        # ── la vista previa y los conectores siguen funcionando ──
        r = ana("/vista-previa", dict(ver=f"u{c.ids['laura']}"))
        clave = r.headers.get("set-cookie", "").split(";")[0]
        vista = fuera(c, acceso.sesion(dentro(c, p, "ana")) + ("; " + clave if clave else ""))
        b.ok("«Ver como» funciona igual, y sigue siendo de solo lectura", r.status == 303 and vista(EQ).status == 403 and vista("/guardar", dict(op="alta", name="x")).status == 403, (r.status, vista(EQ).status))


# ───────────────────────── a base de probar ─────────────────────────
def intentos(b):
    with Empresa(env=INTERNET) as c:
        p, C, L = fuera(c), login("carlos"), login("laura")
        r = dentro(c, p, "carlos")
        conocido = fuera(c, equipo=acceso.sesion(r, acceso.EQUIPO))
        veces = [paso1(p, C, f"prueba numero {i}").status for i in range(7)]
        b.igual("A la sexta contraseña equivocada hay que esperar", veces, [401] * 5 + [429] * 2)
        b.igual("…también con la buena, desde un navegador en el que nunca ha entrado", paso1(p, C).status, 429)
        b.igual("…y escribiendo el correo de otra manera", paso1(p, " " + C.title()).status, 429)
        b.ok("La persona de verdad, en su navegador de siempre, entra igual", bool(acceso.sesion(dentro(c, conocido, "carlos"))))
        b.ok("El navegador de una persona no da ventaja con el correo de otra", [paso1(conocido, L, f"prueba numero {i}").status for i in range(6)] == [401] * 5 + [429] and paso1(p, L).status == 429)
        b.igual("En su navegador tampoco se puede probar sin fin", [paso1(conocido, C, f"prueba numero {i}").status for i in range(6)], [401] * 5 + [429])
        n = len(bloqueos(c))
        b.igual("Cada bloqueo de alguien del equipo queda anotado una vez", n, 3)
        for i in range(6):
            paso1(p, f"nadie@{D}", f"prueba numero {i}")
        b.igual("Los correos que no existen también se paran…", paso1(p, f"nadie@{D}", "x").status, 429)
        b.igual("…pero no llenan el registro de actividad", len(bloqueos(c)), n)
        # Cambiar de pase no da más intentos con el código.
        G = login("gema")
        pases, estados = [], []
        for _ in range(2):
            pases.append(acceso.pase(paso1(p, G).text))
            estados += [p("/acceso", {"ticket": pases[-1], "code": c.codigo_malo(G)}).status for _ in range(3)]
        b.igual("Con la contraseña buena, volver a empezar no da más intentos con el código", (estados, paso1(p, G).status), ([401] * 5 + [429], 429))
        b.igual("…ni vale ya el código bueno con los pases de antes", [p("/acceso", {"ticket": x, "code": c.codigo(G)}).status for x in pases], [429] * 2)
        c.adelantar(sesiones=301)
        b.ok("A los cinco minutos todo vuelve a la normalidad", bool(acceso.sesion(dentro(c, p, "gema"))) and bool(acceso.sesion(dentro(c, p, "laura"))))
        r = p("/acceso", {"ticket": "A" * 43, "code": c.codigo(L)})
        b.ok("Un pase inventado no lleva a nadie", r.status == 401 and "set-cookie" not in r.headers, r.status)
        r = dentro(c, p, "carlos")
        ladron = acceso.sesion(r, acceso.EQUIPO)
        yo = fuera(c, acceso.sesion(r))
        r = yo("/cuenta/acceso", dict(actual=acceso.CLAVE, clave=OTRA, clave2=OTRA))
        b.estado("Cambia su contraseña", r, 303)
        [paso1(p, C, f"prueba numero {i}") for i in range(6)]
        b.ok("El navegador donde la ha cambiado sigue siendo conocido", bool(acceso.sesion(dentro(c, fuera(c, equipo=acceso.sesion(r, acceso.EQUIPO)), "carlos", OTRA))))
        b.igual("Al cambiar la contraseña, los navegadores de antes dejan de ser conocidos", paso1(fuera(c, equipo=ladron), C, OTRA).status, 429)


# ───────────────────────── lo que se olvida y lo que se pierde ─────────────────────────
def olvidos(b):
    for nombre, env in (("en la red privada", {}), ("por internet", INTERNET)):
        with Empresa(env=env) as c:
            L, lid = login("laura"), c.ids["laura"]
            p = c.puerta(L)
            r = p("/acceso?olvido=1", None)
            b.ok(f"Quien ha olvidado la contraseña tiene cómo cambiarla ({nombre})", r.status == 200 and "Elige otra contraseña" in r.text and "He olvidado la contraseña" in p("/acceso", None).text, resumen(r))
            c.entrar(L)
            r = c.post("/cuenta/acceso", {"que": "codigos"}, who=L)
            codigos = recuperacion(r)
            b.ok("Puede pedir ocho códigos de recuperación nuevos desde su cuenta", r.status == 200 and len(codigos) == 8, r.status)
            galleta = c.sessions[L]
            datos = dict(action="olvido", correo=L, clave=OTRA, clave2=OTRA)
            sigue = lambda: c.con_clave(L) is not None and c.con_clave(L, OTRA) is None and viva(c, L, galleta)
            r1 = p("/acceso", dict(datos, code=c.codigo(L), recuperacion="inventado"))
            r2 = p("/acceso", dict(datos, code=c.codigo_malo(L), recuperacion=codigos[0]))
            r3 = p("/acceso", dict(datos, correo=f"nadie@{D}", code=c.codigo_malo(L), recuperacion=codigos[0]))
            b.ok("Hacen falta los dos códigos, el de la aplicación y el de recuperación: con uno solo no cambia nada", (r1.status, r2.status) == (401, 401) and sigue(), (r1.status, r2.status))
            b.ok("…y no se dice cuál falla ni si el correo existe", len({sin_correo(sin_correo(x.text, L), f"nadie@{D}") for x in (r1, r2, r3)}) == 1)
            c.adelantar(sesiones=301)  # en la red privada, los tres fallos han sido suyos
            r = p("/acceso", dict(datos, clave=L, clave2=L, code=c.codigo(L), recuperacion=codigos[0]))
            b.ok("Tampoco vale una contraseña que se adivina", r.status == 401 and "Se parece demasiado a tu correo" in r.text and sigue(), r.status)
            r = p("/acceso", dict(datos, code=c.codigo(L), recuperacion=codigos[0]))
            b.ok("Con los dos la cambia y entra", r.status == 303 and bool(acceso.sesion(r)), (r.status, resumen(r)))
            b.ok("Las sesiones abiertas con la anterior se cierran, y la anterior deja de valer", not viva(c, L, galleta) and c.con_clave(L) is None and c.con_clave(L, OTRA) is not None)
            r = p("/acceso", dict(datos, clave=acceso.CLAVE, clave2=acceso.CLAVE, code=c.codigo(L), recuperacion=codigos[0]))
            b.ok("El código de recuperación se ha gastado", r.status == 401 and c.con_clave(L) is None, r.status)
            b.ok("Queda en el registro, sin la contraseña", bool(ultimo(c, "contrasena", target=L)) and OTRA not in json.dumps(c.registro()), [e["action"] for e in c.registro()[-4:]])

            # ── ha perdido el móvil ──
            c.adelantar(sesiones=301)
            vieja = c.seeds[L]
            pase = c.con_clave(L, OTRA)
            r = p("/acceso", dict(action="replace", ticket=pase, code=codigos[0]))
            b.ok("Con el móvil perdido, un código ya gastado no vale", r.status == 401 and "id=seed>" not in r.text, r.status)
            r = p("/acceso", dict(action="replace", ticket=pase, code=codigos[1]))
            b.ok("Con la contraseña y un código de recuperación vincula otra aplicación", r.status == 200 and "id=seed>" in r.text, r.status)
            r = p("/acceso", dict(action="replace", code=codigos[2]))
            b.ok("Sin la contraseña, un código de recuperación no lleva a nada", r.status == 401 and "id=seed>" not in r.text, r.status)
            r = p("/acceso", dict(action="replace", ticket=c.con_clave(L, OTRA), code=codigos[2]))
            nueva = acceso.semilla(r.text)
            r = p("/acceso", {"ticket": acceso.pase(r.text), "code": totp(nueva, c.ahora())})
            c.seeds[L], c.pasos[L] = nueva, c.ahora()
            b.ok("La nueva entra y la de antes ya no", r.status == 200 and bool(acceso.sesion(r)) and nueva != vieja and c.con_codigo(L, totp(vieja, c.ahora() + 1), OTRA).status == 401, r.status)

            # ── no tiene los códigos: se la restablece quien administra ──
            ana = c.como("ana")
            r = c.como("carlos").post(US, dict(op="contrasena", id=lid))
            b.estado("Un comercial no puede crear un enlace para la contraseña de otra persona", r, 403)
            r = ana.post(US, dict(op="contrasena", id=lid))
            enlace = enlace_invitacion(seguir(c, r))
            b.ok("La propietaria crea un enlace para que elija otra; mientras tanto sigue entrando con la suya", r.status == 303 and bool(enlace) and c.con_clave(L, OTRA) is not None and c.usuario("laura")["status"] == "active", (r.status, resumen(r)))
            r = p("/unirse/" + enlace, None)
            b.ok("El enlace pide la contraseña nueva y un código de su aplicación", r.status == 200 and "Elige otra contraseña" in r.text and "name=code" in r.text, resumen(r))
            r = p("/unirse/" + enlace, dict(ELEGIDA, code=c.codigo_malo(L)))
            b.ok("Quien tenga el enlace sin el móvil no pasa", r.status == 401 and "set-cookie" not in r.headers and c.con_clave(L) is None, r.status)
            r = p("/unirse/" + enlace, dict(ELEGIDA, code=c.codigo(L)))
            b.ok("Con los dos la cambia y entra", r.status == 303 and bool(acceso.sesion(r)) and c.con_clave(L) is not None and c.con_clave(L, OTRA) is None, r.status)
            b.igual("El enlace se ha gastado", p("/unirse/" + enlace, dict(ELEGIDA, code=c.codigo(L))).status, 404)
            b.igual("Nadie más ve cambiar su acceso", (c.usuario("laura")["role"], c.usuario("carlos")["status"]), ("comercial", "active"))


# ───────────────────────── la cuenta propia ─────────────────────────
def cuenta(b):
    with Empresa() as c:
        J = login("javi")
        c.entrar(J)
        otra = c.entrar(J, guardar=False)
        javi = c.como("javi")
        cambia = lambda **x: javi.post("/cuenta/acceso", dict(dict(actual=acceso.CLAVE, clave=OTRA, clave2=OTRA), **x))
        b.contiene("«Mi cuenta» tiene dónde cambiar la contraseña y pedir otros códigos", javi.get("/cuenta"), "Cambiar la contraseña", "Códigos de recuperación nuevos")
        for nombre, campos, dice in (("la actual mal escrita", dict(actual="no es la mia"), "No es tu contraseña actual"), ("la nueva escrita distinta la segunda vez", dict(clave2=OTRA + "x"), "no coinciden"), ("una nueva demasiado corta", dict(clave="corta", clave2="corta"), "al menos 10"), ("su propio correo", dict(clave=J, clave2=J), "Se parece demasiado")):
            r = cambia(**campos)
            b.ok(f"No se cambia con {nombre}, y dice por qué", r.status in (400, 422) and dice in html.unescape(r.text) and c.con_clave(J) is not None, (r.status, resumen(r)))
            b.ok("…sin devolver escritas las contraseñas", OTRA not in r.text and acceso.CLAVE not in r.text)
        c.adelantar(sesiones=601)
        r = cambia()
        b.ok("Pasados diez minutos desde el último código, pide otro", r.status in (400, 422) and "Escribe el código" in html.unescape(r.text) and c.con_clave(J, OTRA) is None, r.status)
        r = cambia(codigo=c.codigo(J))
        b.ok("Con él, la contraseña cambia", r.status == 303 and c.con_clave(J, OTRA) is not None and c.con_clave(J) is None, (r.status, resumen(r)))
        b.ok("Sigue dentro aquí y se cierran sus otras sesiones", viva(c, J, c.sessions[J]) and not viva(c, J, otra))
        e = ultimo(c, "contrasena", actor=J)
        b.ok("Queda en el registro, sin la contraseña", bool(e) and OTRA not in json.dumps(c.registro()), e)
        r = javi.post("/cuenta/acceso", dict(actual=OTRA, clave=acceso.CLAVE, clave2=acceso.CLAVE), origin="https://otro.example")
        b.ok("No se puede cambiar desde otra web", r.status == 403 and c.con_clave(J, OTRA) is not None, r.status)
        estados = [cambia(actual=f"prueba numero {i}").status for i in range(7)]
        r = cambia(actual=OTRA, clave=acceso.CLAVE, clave2=acceso.CLAVE)
        b.ok("Quien encuentre la sesión abierta no puede probar contraseñas sin fin", r.status in (400, 422) and "Demasiados intentos" in html.unescape(r.text) and c.con_clave(J, OTRA) is not None, (estados, r.status))
        c.adelantar(sesiones=301)
        viejos = recuperacion(javi.post("/cuenta/acceso", dict(que="codigos", codigo=c.codigo(J))))
        nuevos = recuperacion(javi.post("/cuenta/acceso", dict(que="codigos")))
        gasta = lambda x: c.puerta(J)("/acceso", dict(action="replace", ticket=c.con_clave(J, OTRA), code=x)).status
        b.ok("Los códigos nuevos sustituyen a los de antes", len(viejos) == len(nuevos) == 8 and gasta(viejos[0]) == 401 and gasta(nuevos[0]) == 200, (len(viejos), len(nuevos)))


# ───────────────────────── qué dominios se admiten ─────────────────────────
def dominios(b):
    with Empresa() as c:
        ana, bruno, carlos = c.como("ana"), c.como("bruno"), c.como("carlos")
        alta = lambda correo, rol="comercial", **x: ana.post(US, dict(dict(op="crear", nombre="Prueba", login=correo, rol=rol, modo="activar"), **x))
        r = ana.get(DOM)
        b.ok("De entrada se admite cualquier dominio, y la pantalla lo dice", r.status == 200 and "cualquier dominio" in visible(r.text) and c.estado()["org"].get("entry") in (None, {}, {"domains": [], "partners": []}), resumen(r))
        b.estado("Se puede dar de alta a alguien de cualquier dominio", alta("lola@otraempresa.example"), 303)
        lola = "lola@otraempresa.example"
        c.alta_2fa(lola)
        clave, _ = c.clave_mcp("ana", "Portátil", ["contacts"])
        for quien, cli in (("Un comercial", carlos), ("Una directora comercial", c.como("carla"))):
            b.igual(f"{quien} no abre «Quién puede entrar» ni cambia los dominios", (cli.get(DOM).status, cli.post(DOM, dict(op="dominios", dominios="evil.example")).status), (403, 403))
        for malo in ("empresa", "https://empresa.es", "ana@demo.example", "-mala.es", "empresa..es", "empresa.123", "<b>.es", "emp resa.es"):
            r = ana.post(DOM, dict(op="dominios", dominios=malo))
            b.ok(f"No se admite «{malo}» como dominio", r.status == 400 and not (c.estado()["org"].get("entry") or {}).get("domains"), r.status)
        r = bruno.post(DOM, dict(op="dominios", dominios="otraempresa.example", confirmar="si"))
        b.ok("Nadie puede dejarse fuera a sí mismo, ni confirmándolo", r.status == 403 and "Te quedarías fuera" in html.unescape(r.text) and not (c.estado()["org"].get("entry") or {}).get("domains"), (r.status, resumen(r)))
        r = ana.post(DOM, dict(op="dominios", dominios=f"@{D.upper()}"))
        b.ok("Si alguien con cuenta dejaría de entrar, se avisa con su nombre y no se guarda sin confirmarlo", r.status == 400 and "Dejarían de entrar: Prueba" in html.unescape(r.text) and c.get("/contactos", who=lola).status == 200, (r.status, resumen(r)))
        r = ana.post(DOM, dict(op="dominios", dominios=f"@{D.upper()}", confirmar="si"))
        b.ok("Al confirmarlo se guarda, en minúsculas y sin la arroba", r.status == 303 and c.estado()["org"]["entry"]["domains"] == [D], (r.status, resumen(r)))
        r = c.get("/contactos", who=lola)
        b.ok("Quien se ha quedado fuera sale en ese instante", r.status == 403 and "Jordi" not in r.text, r.status)
        b.ok("…y no puede volver a entrar", c.con_clave(lola) is None and c.entrar(lola, guardar=False) is None)
        b.contiene("Su ficha dice por qué", ana.get(f"{US}/{c.usuario(lola)['id']}"), "Su dominio no se admite")
        e = ultimo(c, "dominios")
        b.ok("El cambio queda en el registro, con quién deja de entrar", bool(e) and e["actor"] == OWNER and "Cualquier dominio" in e["before"] and D in e["after"] and "Prueba" in e["after"], e)
        b.ok("Los demás siguen igual", carlos.get("/contactos").status == 200 and c.mcp(clave, "tools/list")[0] == 200)
        for correo in ("eva@gmail.com", f"eva@sub.{D}", f"eva@{D}.evil.example", f"eva@evil{D}", f"eva@{D}@evil.example", f"eva@{D}.", f"eva@{D} ,x@evil.example"):
            r = alta(correo)
            b.ok(f"No se puede dar de alta a «{correo}»", r.status == 400 and c.usuario(correo.lower()) is None, r.status)
        for correo in (f"nueva@{D}", f"OTRA@{D.upper()}"):
            b.ok(f"Sí a «{correo}»", alta(correo).status == 303 and c.alta_2fa(correo.lower()) is not None and correo.lower() in c.sessions)
        b.ok("Las mayúsculas del correo dan igual al entrar", c.con_clave(f"Otra@{D}") is not None and c.get("/contactos", who=f"OTRA@{D}", cookie=c.sessions[f"otra@{D}"]).status == 200)
        b.ok("…y al dar de alta: no hay dos cuentas del mismo correo", alta(f"otra@{D}").status == 400)
        r = bruno.post(US, dict(op="crear", nombre="X", login="x@gmail.com", rol="comercial", modo="activar"))
        b.ok("Tampoco un administrador, y se le dice de qué dominios sí", r.status == 400 and D in html.unescape(r.text) and "Quién puede entrar" in html.unescape(r.text), (r.status, resumen(r)))
        r = ana.post(US + "/nuevo", dict(nombre="Ana", login="x@gmail.com", rol="comercial", crear=1, modo="invitar"))
        b.ok("Ni con el asistente de alta", c.usuario("x@gmail.com") is None, r.status)
        lid = c.usuario(lola)["id"]
        b.igual("No se le puede invitar, restablecer ni dar otra contraseña a quien está fuera", [ana.post(US, dict(op=op, id=lid)).status for op in ("invitar", "acceso", "contrasena")], [400] * 3)
        ana.post(US, dict(op="suspender", id=lid))
        b.ok("Ni reactivarle", ana.post(US, dict(op="reactivar", id=lid)).status == 400 and c.usuario(lola)["status"] == "suspended")
        r = ana.post(DOM, dict(op="dominios", dominios=f"{D}, gmail.com"))
        b.ok("Con un dominio de correo gratuito se avisa de que lo puede tener cualquiera", r.status == 303 and "gratuito que puede tener cualquiera" in html.unescape(seguir(c, r).text), r.status)
        r = c.get("/acceso", who="cualquiera@gmail.com", cookie="")
        b.igual("Estar en un dominio admitido no da acceso: sigue haciendo falta el alta", r.status, 403)
        r = ana.post(DOM, dict(op="dominios", dominios=""))
        b.ok("Se puede volver a admitir cualquiera", r.status == 303 and c.estado()["org"].get("entry") in (None, {}, {"domains": [], "partners": []}), r.status)
        copia = c.copia()
        ana.post(DOM, dict(op="dominios", dominios=D))
        c.reiniciar()
        b.ok("Los dominios se conservan al reiniciar y viajan en la copia de seguridad", c.estado()["org"]["entry"]["domains"] == [D] and copia != c.copia())


# ───────────────────────── una empresa de fuera, con su tope ─────────────────────────
def externas(b):
    with Empresa(env=INTERNET) as c:
        ana, bruno, carlos = c.como("ana"), c.como("bruno"), c.como("carlos")
        ana.post(DOM, dict(op="dominios", dominios=D))
        crea = lambda who=ana, **x: who.post(DOM, dict({"op": "externa_crear", "nombre": "Gestoría Luna", "direcciones": "gestoria-luna.example\nmaria.luna@gmail.com", "m.facturacion": "ver", "m.documentos": "ver", "m.contactos": "ver", "alcance": "todas", "importes": "si"}, **x))
        b.igual("Un comercial no puede abrir el CRM a una empresa de fuera", crea(carlos).status, 403)
        for nombre, campos in (("sin nombre", dict(nombre="")), ("sin correos", dict(direcciones="")), ("con un dominio de correo gratuito entero", dict(direcciones="gmail.com")), ("con el dominio de la propia empresa", dict(direcciones=D)), ("sin elegir nada", {"m.facturacion": "", "m.documentos": "", "m.contactos": ""})):
            r = crea(**campos)
            b.ok(f"No se crea {nombre}", r.status == 400 and not c.estado()["org"]["entry"].get("partners"), (r.status, resumen(r)))
        r = crea(**{"m.usuarios": "trabajar", "m.seguridad": "trabajar", "m.roles": "trabajar", "m.agentes": "trabajar"})
        socio = (c.estado()["org"]["entry"].get("partners") or [{}])[0]
        b.ok("La propietaria abre unos módulos a su gestoría", r.status == 303 and socio.get("addresses") == ["gestoria-luna.example", "maria.luna@gmail.com"], (r.status, resumen(r)))
        celdas = celdas_rol(c, socio["role"]) or {}
        b.ok("La administración del CRM no se abre a nadie de fuera, aunque se mande en el formulario", {m for m, _ in celdas} <= {"facturacion", "documentos", "contactos"} and ("facturacion", "ver") in celdas, sorted(celdas))
        e = ultimo(c, "empresa_externa")
        b.ok("Queda en el registro con lo que se le abre", bool(e) and e["actor"] == OWNER and "gestoria-luna.example" in e["after"], e)
        b.ok("El dominio de fuera solo vale para su gente: por sí solo no entra nadie", c.con_clave("pepe@gestoria-luna.example") is None)

        maria = "maria.luna@gmail.com"
        r = ana.post(US, dict(op="crear", nombre="María", apellidos="Luna", login=maria, rol="administrador"))
        b.ok("A su gente no se le puede dar un rol de la empresa", r.status in (400, 403) or c.usuario(maria)["role"] == socio["role"], (r.status, c.usuario(maria) and c.usuario(maria)["role"]))
        if not c.usuario(maria):
            r = ana.post(US, dict(op="crear", nombre="María", apellidos="Luna", login=maria, rol=socio["role"]))
        r = c.alta_2fa(maria, enlace_invitacion(seguir(c, r)))
        b.ok("Con su invitación entra por internet como los demás: correo, contraseña y código", r is not None and r.status == 200 and maria in c.sessions, r and r.status)
        m = c.como(maria)
        k = Catalogo()
        tope = {(x, y): 5 for x, y in celdas}
        abiertas, cerradas = [], []
        for post, ruta, need in k.reglas:
            if post or ruta in ("/crm/acceso", "/crm/unirse", "/crm/unirse/*", "/crm/app/*", "/crm/font"):
                continue
            st = m.get(concreta(ruta)).status
            (abiertas if st == 200 else cerradas).append(ruta)
            if st == 200 and not k.cumple(need, tope):
                b.ok(f"No debería abrir {ruta}", False, st)
        b.ok("Solo abre las pantallas de lo que se le ha abierto", "/crm/cobros" in abiertas and "/crm/contactos" in abiertas and not {"/crm/ajustes/equipo", "/crm/proyectos", "/crm/buzon", "/crm/ajustes/empresa", "/crm/mando", "/crm/ajustes/mcp"} & set(abiertas), abiertas)
        r = m.post("/guardar", dict(op="nota", id=1, text="NOTA-DE-FUERA"))
        b.ok("No puede escribir en lo que solo puede ver", r.status in (400, 403) and "No tienes permiso" in html.unescape(r.text) and "NOTA-DE-FUERA" not in json.dumps(c.estado()), (r.status, resumen(r)))
        mid = c.usuario(maria)["id"]
        r = ana.post(US, dict(op="permisos", id=mid, **{"p.usuarios.ver": "5", "p.proyectos.ver": "5", "p.catalogo.ver": "5"}))
        b.ok("Un ajuste personal no la saca de su tope", m.get("/proyectos").status == 403 and m.get(EQ).status == 403 and m.get("/catalogo").status == 403, (r.status, resumen(r)))
        r = ana.post(US, dict(op="rol", id=mid, rol="administrador"))
        b.ok("Ni cambiarle el rol", m.get(EQ).status == 403 and m.get("/proyectos").status == 403, (r.status, resumen(r)))
        r = ana.post(US, dict(op="duplicar", id=mid, origen=c.ids["bruno"]))
        b.ok("Ni copiarle los permisos de otra persona", m.get(EQ).status == 403 and m.get("/proyectos").status == 403, r.status)
        r = m.post(DOM, dict(op="dominios", dominios="", confirmar="si"))
        b.igual("Ella no puede tocar quién entra", r.status, 403)
        b.contiene("En su ficha y en la pantalla se ve de qué empresa es", ana.get(f"{US}/{mid}"), "De fuera · Gestoría Luna")
        b.contiene("La pantalla enseña qué puede usar y quién entra", ana.get(DOM), "Gestoría Luna", "María Luna", "Qué puede usar")

        # ── un tope que se cambia ──
        guardar_rol(c, OWNER, socio["role"], "Externo · Gestoría Luna", quitar=("facturacion.ver", "facturacion.importes", "facturacion.descargar"))
        b.igual("Quitar un módulo de su rol se lo quita a su gente en el acto", m.get("/cobros").status, 403)
        r = ana.post(DOM, dict(op="externa_guardar", id=socio["id"], nombre="Gestoría Luna", direcciones="gestoria-luna.example"))
        b.ok("No se pueden borrar las direcciones de alguien que sigue de alta: pasaría por gente de la empresa", r.status == 400 and "María Luna" in html.unescape(r.text), (r.status, resumen(r)))
        r = ana.post(DOM, dict(op="externa_guardar", id=socio["id"], nombre="Luna Asesores", direcciones="gestoria-luna.example maria.luna@gmail.com"))
        b.ok("Sí cambiar el nombre", r.status == 303 and c.estado()["org"]["entry"]["partners"][0]["name"] == "Luna Asesores", (r.status, resumen(r)))
        galleta = c.sessions[maria]
        r = ana.post(DOM, dict(op="externa_quitar", id=socio["id"]))
        b.ok("Al quitar la empresa, su gente deja de entrar en ese instante", r.status == 303 and c.usuario(maria)["status"] == "suspended" and m.get("/contactos", cookie=galleta).status in (303, 403) and c.con_clave(maria) is None, (r.status, resumen(r)))
        b.ok("…y no se la puede reactivar mientras su correo no se admita", ana.post(US, dict(op="reactivar", id=mid)).status == 400)


# ───────────────────────── quien insiste desde fuera ─────────────────────────
def proceso(c):
    """Memoria máxima, en MB, e hilos del programa."""
    s = pathlib.Path(f"/proc/{c.proc.pid}/status").read_text()
    dato = lambda k: int(re.search(k + r":\s+(\d+)", s)[1])
    return dato("VmHWM") // 1024, dato("Threads")


def pedir_y_colgar(c, datos):
    """Manda la petición y corta sin esperar la respuesta."""
    cuerpo = urllib.parse.urlencode(datos).encode()
    cabeza = f"POST /crm/acceso HTTP/1.1\r\nHost: x\r\nOrigin: {c.origen}\r\nAccept: text/html\r\nContent-Type: application/x-www-form-urlencoded\r\nContent-Length: {len(cuerpo)}\r\n\r\n"
    with socket.socket(socket.AF_UNIX) as s:
        s.connect(c.sock)
        s.sendall(cabeza.encode() + cuerpo)
        time.sleep(0.004)


def aguante(b):
    with Empresa(env=INTERNET) as c:
        p, C, L = fuera(c), login("carlos"), login("laura")
        paso1(p, f"nadie@{D}", "una clave cualquiera")
        antes = proceso(c)
        hilos = 0
        for i in range(60):
            pedir_y_colgar(c, {"action": "entrar", "correo": f"n{i}@x.example", "clave": "una clave cualquiera"})
            hilos = max(hilos, proceso(c)[1])
        for _ in range(20):
            hilos = max(hilos, proceso(c)[1])
            time.sleep(0.02)
        ahora = proceso(c)
        # Cada cálculo ocupa 19 MB: con sesenta a la vez pasaría de 1 GB.
        b.ok("Pedir y colgar muchas veces no junta cálculos: siguen yendo de uno en uno", ahora[0] - antes[0] < 60 and hilos - antes[1] <= 3, (antes, ahora, hilos))
        b.ok("…y después se entra con normalidad", bool(acceso.sesion(dentro(c, p, "carlos"))))

        # ── más gente de la que cabe esperando ──
        import concurrent.futures as cf

        with cf.ThreadPoolExecutor(60) as x:
            r = list(x.map(lambda i: paso1(p, L if i % 2 else f"m{i}@x.example", "una clave cualquiera").status, range(60)))
        b.ok("Con demasiada gente a la vez, a unos se les pide que vuelvan a intentarlo", set(r) <= {401, 429, 503} and 503 in r, sorted(set(r)))
        c.adelantar(sesiones=301)
        olvido = dict(action="olvido", correo=L, clave=OTRA, clave2=OTRA, code="000000", recuperacion="nada")
        llenos = []
        while 503 not in llenos and len(llenos) < 4:
            with cf.ThreadPoolExecutor(80) as x:
                otros = [x.submit(paso1, p, f"k{i}@x.example", "una clave cualquiera") for i in range(80)]
                # En cuanto a alguien se le dice que no cabe, la cola está llena.
                next((o for o in cf.as_completed(otros) if o.result().status == 503), None)
                llenos.append(p("/acceso", olvido).status)
        despues = [p("/acceso", olvido).status for _ in range(6)]
        fallos = llenos.count(401) + despues.count(401)
        b.ok("Lo que no se ha podido atender no cuenta como intento fallido", 503 in llenos and fallos == 5 and despues[-1] == 429, (llenos, despues))

    # ── en la red privada, los fallos son de quien los hace ──
    with Empresa() as c:
        C, L = login("carlos"), login("laura")
        r = [c.post("/acceso", {"action": "entrar", "correo": C, "clave": "no es esta"}, who=L, cookie="").status for _ in range(6)]
        b.igual("Quien prueba con el correo de otra persona se queda en pausa", r, [401] * 5 + [429])
        b.ok("…pero no la deja en pausa a ella, ni en un dispositivo nuevo", c.con_clave(C) is not None and c.con_clave(L) is None)


# ───────────────────────── los enlaces, por internet ─────────────────────────
def enlaces(b):
    with Empresa(env=INTERNET) as c:
        ana, bruno, L, lid = c.como("ana"), c.como("bruno"), login("laura"), c.ids["laura"]
        rol = re.search(r"/(r\d+)", ana.post(EQ + "/roles", dict(op="rol_duplicar", id="comercial", nombre="Coordinación")).location)[1]
        guardar_rol(c, OWNER, rol, "Coordinación", poner=("usuarios.ver", "usuarios.crear", "usuarios.archivar", "usuarios.restaurar"))
        ana.post(US, dict(op="rol", id=c.ids["carlos"], rol=rol))
        carlos = c.como("carlos")
        n = len(c.estado()["org"].get("invites", []))
        r1 = carlos.post(US, dict(op="suspender", id=lid))
        r2 = carlos.post(US, dict(op="reactivar", id=lid))
        r3 = carlos.post(US, dict(op="masivo", accion="reactivar", ids=lid, confirmar="si"))
        b.ok("Quien da de baja y de alta, pero no lleva la seguridad, no saca un enlace para entrar como otra persona", r1.status == 303 and (r2.status, r3.status) == (403, 403) and "Seguridad" in html.unescape(r2.text) and len(c.estado()["org"].get("invites", [])) == n, (r1.status, r2.status, r3.status, resumen(r2)))
        b.sin("…ni se le ofrece", carlos.get(f"{US}/{lid}"), "Reactivar con un enlace nuevo")
        r = ana.post(US, dict(op="reactivar", id=lid))
        enlace = enlace_invitacion(seguir(c, r))
        r = carlos.post(US, dict(op="invitar", id=lid))
        b.ok("Tampoco generando otro mientras está pendiente", r.status == 403 and bool(enlace), (r.status, resumen(r)))
        r = carlos.post(US, dict(op="crear", nombre="Nil", login=f"nil@{D}", rol="comercial"))
        nil = c.usuario(f"nil@{D}")
        r = carlos.post(US, dict(op="invitar", id=(nil or {}).get("id", 0)))
        b.ok("A quien aún no ha entrado nunca, sí puede invitarle", r.status == 303 and bool(enlace_invitacion(seguir(c, r, who=login("carlos")))), (r.status, resumen(r)))

        # ── una sesión abierta y desatendida ──
        bruno.get(US)
        c.adelantar(sesiones=601)
        r1, r2 = [bruno.post(US, dict(op=op, id=lid)) for op in ("invitar", "reactivar")]
        b.ok("Crear un enlace para entrar pide un código aunque la sesión siga abierta", all(r.status == 200 and "Confirma que eres tú" in r.text for r in (r1, r2)), (r1.status, r2.status))
        r = fuera(c)("/unirse/" + enlace)
        b.igual("La dirección de la invitación no sale de su página", (r.status, r.headers.get("referrer-policy")), (200, "strict-origin"))


# ───────────────────────── lo que ve del equipo alguien de fuera ─────────────────────────
def miron(b):
    with Empresa(env=INTERNET) as c:
        ana = c.como("ana")
        ana.post(DOM, {"op": "externa_crear", "nombre": "Colabora", "direcciones": "colabora.example", "m.contactos": "trabajar", "m.buzon": "trabajar", "alcance": "suyas"})
        socio = (c.estado()["org"]["entry"].get("partners") or [{}])[0]
        eva = "eva@colabora.example"
        r = ana.post(US, dict(op="crear", nombre="Eva", login=eva, rol=socio.get("role", "")))
        c.alta_2fa(eva, enlace_invitacion(seguir(c, r)))
        suya, nuestra = c.como(eva).get("/buzon/destinatarios?q=carl"), ana.get("/buzon/destinatarios?q=carl")
        b.ok("Al escribir un correo, alguien de fuera no ve la lista del equipo", nuestra.status == 200 and login("carlos") in nuestra.text and login("carlos") not in suya.text and suya.status in (200, 403), (nuestra.status, suya.status, suya.text[:200]))
