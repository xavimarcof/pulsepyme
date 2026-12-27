"""Bloque 23 · Lo que se ve cuando algo no se puede: páginas de error, formularios que vuelven con lo
escrito y pantallas de quien solo mira."""
from marco import *
from bloque_accesos import DATOS
from demo import ORIGIN

NAVEGADOR = {"accept": "text/html,application/xhtml+xml"}
# Un guion, que no espera una página.
GUION = {"accept": "*/*"}
# Lo que escribe el servidor web o el propio Rust, y no se enseña nunca.
AJENO = ("deserialize", "Failed", "Cannot parse", "invalid digit", "cannot parse", "expected", "`")
POLITICA = "frame-ancestors 'none'"


def ejecutar(b):
    k = Catalogo()
    with Empresa() as c:
        ana, carlos, nora = c.como("ana"), c.como("carlos"), c.como("nora")
        ve = lambda quien, ruta, **h: quien.get(ruta, headers=dict(NAVEGADOR, **h))
        manda = lambda quien, ruta, datos, **h: quien.post(ruta, datos, headers=dict(NAVEGADOR, **h))
        propia = lambda r: "<style>" in r.text and "<h1>" in r.text and not any(x in r.text for x in AJENO) and POLITICA in r.headers.get("content-security-policy", "")

        # ── con sesión: la página propia, con su menú y el código de siempre ──
        for nombre, quien, ruta, codigo, dice in (
            ("una dirección que no existe", ana, "/no-existe", 404, "No encontrado"), ("una ficha que no existe", ana, "/f/99999", 404, "No encontrado"),
            ("una dirección mal escrita", ana, "/f/abc", 400, "Dirección no válida"), ("un parámetro mal escrito", ana, "/chat?id=abc", 400, "Dirección no válida"),
            ("una pantalla que su perfil no abre", carlos, "/ajustes/equipo", 403, "Sin permiso"), ("la ficha de otro", carlos, "/f/2", 404, "No encontrado"),
        ):
            r = ve(quien, ruta)
            b.ok(f"Con sesión, {nombre} da su página, con el menú y el código {codigo}", r.status == codigo and propia(r) and dice in r.text and menu(r.text) == menu(quien.get("/agenda").text), (r.status, resumen(r)))
            b.igual("y a quien no pide una página, el código y nada más", (quien.get(ruta, headers=GUION).status, quien.get(ruta, headers=GUION).text), (codigo, ""))

        # ── sin sesión o de fuera: nada de la empresa ──
        desnuda = lambda r: not menu(r.text) and not any(x in r.text for x in DATOS + ["Talleres Demo", "Ana García"])
        fuera = "nadie@otro.example"
        for ruta in ("", "/f/1", "/no-existe", "/ajustes/equipo"):
            r = c.get(ruta, who=fuera, headers=NAVEGADOR)
            b.ok(f"A quien no es del equipo «/crm{ruta}» le dice que no puede entrar, sin menú ni el nombre de la empresa", r.status == 403 and propia(r) and "Sin acceso" in r.text and desnuda(r), (r.status, resumen(r)))
        r = c.post("/guardar", dict(op="nota", id=1, text="x"), who=fuera, headers=NAVEGADOR)
        b.ok("y lo mismo si intenta escribir", r.status == 403 and "Sin acceso" in r.text and desnuda(r), (r.status, resumen(r)))
        r = c.post("/guardar", dict(op="nota", id=1, text="x"), who=OWNER, cookie="nada=1", headers=NAVEGADOR)
        b.ok("Sin sesión, lo que se envía contesta que ha caducado, con el enlace para entrar y sin menú", r.status == 401 and propia(r) and "Tu sesión ha caducado" in r.text and "href='/crm/acceso'" in r.text and not menu(r.text), (r.status, resumen(r)))
        b.igual("y una dirección cualquiera sigue llevando a la entrada", (c.get("/no-existe", who=OWNER, cookie="nada=1", headers=NAVEGADOR).status, c.get("/no-existe", who=OWNER, cookie="nada=1").location), (303, "/acceso"))

        # ── un formulario con algo mal vuelve a donde estaba, con lo escrito ──
        antes = c.estado()
        nota = lambda r: visible("".join(re.findall(r"<div class='note bad wide'.*?</div></div>", r.text, re.S)))
        mal = lambda r: [visible(x) for x in re.findall(r"<small class='wide fielderr'[^>]*>(.*?)</small>", r.text)]
        valor = lambda r, campo: [html.unescape(x) for x in re.findall(rf"name={campo}\b[^>]* value='([^']*)'", r.text)]
        concepto = dict(op="presupuesto", id=1, index=0, text="Diseño <b>'nuevo'</b>", qty=2, price="1.452,00 €")
        casos = [
            ("el IVA en blanco", ana, "/guardar", dict(concepto, rate=""), "/f/1", 422, "Falta este dato.", {"text": "Diseño <b>'nuevo'</b>", "price": "1.452,00 €", "qty": "2"}),
            ("un precio que no se entiende", ana, "/guardar", dict(concepto, price="mil", rate=21), "/f/1", 400, "No se entiende el importe. Escríbelo como 1200,50 o 1.200,50.", {"text": "Diseño <b>'nuevo'</b>", "price": "mil"}),
            ("una nota demasiado larga", ana, "/guardar", dict(op="nota", id=1, text="ñ" * 1001), "/f/1", 400, "Es demasiado largo: caben 1000 letras y hay 1001.", {"text": "ñ" * 1001}),
            ("una llamada sin hora", ana, "/guardar", dict(op="tarea", id=1, text="Llamar", date="2030-01-10", tipo="Llamada", hora="", duracion="", lugar="Despacho", aviso="auto"), "/f/1", 400, "Indica la hora de la llamada o reunión. La duración requiere una hora.", {"text": "Llamar", "date": "2030-01-10", "lugar": "Despacho"}),
            ("un correo que ya tiene ficha", ana, "/guardar", dict(op="alta", id=0, name="Eva", company="", email=c.ficha(1)["email"], phone="600"), "?new=1", 400, "Este correo ya tiene ficha.", {"name": "Eva", "phone": "600"}),
            ("un cobro mayor que el saldo", ana, "/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=1, amount="99.999,00", note="Transferencia", op="pay"), "/cobros", 400, "Tiene que ser mayor que cero y no superar el saldo.", {"amount": "99.999,00", "note": "Transferencia"}),
            ("una entrega anterior al inicio", ana, "/proyectos", dict(op="create", key="", rev=0, back="card", title="Al revés", client=0, assigned="", phase=0, priority=0, start="2030-02-01", due="2030-01-01", tag="", brief=""), "/proyectos?open=new", 400, "La entrega no puede ser anterior al inicio.", {"title": "Al revés", "start": "2030-02-01", "due": "2030-01-01"}),
            ("un límite en blanco", ana, "/ajustes/control", dict(limit="", budget="30", rate="0,10"), "/ajustes/control", 422, "Falta este dato.", {"budget": "30", "rate": "0,10"}),
            ("un grupo con un objetivo que no es un importe", ana, "/ajustes/equipo/grupos", dict(op="grupo_crear", tipo="equipo", miembros=1, nombre="Nuevo", responsable=0, descripcion="Prueba", color="azul", padre=0, objetivo="mucho"), "/ajustes/equipo/grupos", 400, "No se entiende el importe. Escríbelo como 1200,50 o 1.200,50.", {"nombre": "Nuevo", "objetivo": "mucho"}),
        ]
        for nombre, quien, ruta, datos, pantalla, codigo, motivo, escrito in casos:
            r = manda(quien, ruta, datos, referer=ORIGIN + "/crm" + pantalla)
            b.ok(f"Con {nombre}, vuelve a su pantalla con el código {codigo} y el motivo junto al campo", r.status == codigo and propia(r) and mal(r) == [motivo] and "No se ha guardado." in nota(r) and len(re.findall(r" autofocus", r.text)) == 1, (r.status, nota(r), mal(r)))
            b.igual("con lo que se había escrito", {x: y in valor(r, x) for x, y in escrito.items()}, {x: True for x in escrito})
            b.ok("y es la pantalla de verdad: con su menú y su política", menu(r.text) == menu(quien.get(pantalla).text) and r.headers["content-security-policy"] == quien.get(pantalla).headers["content-security-policy"], r.headers.get("content-security-policy"))
        r = manda(ana, "/guardar", dict(concepto, rate=""))
        b.ok("Si el navegador no dice de dónde viene, vuelve a la ficha que toca", mal(r) == ["Falta este dato."] and "<h1>Marta Ferrer" in r.text, resumen(r))
        r = manda(ana, "/guardar", dict(concepto, rate="", _de="/crm/f/1"), referer=ORIGIN + "/crm/guardar")
        b.ok("y a la segunda también, aunque la dirección ya sea la del formulario", mal(r) == ["Falta este dato."] and "name=_de value='/crm/f/1'" in r.text, resumen(r))
        for ajena in ("https://otro.example/crm/f/1", ORIGIN + "//otro.example", ORIGIN + "/crm/salir"):
            r = manda(ana, "/guardar", dict(concepto, rate=""), referer=ajena)
            b.ok(f"No se vuelve a donde no toca ({ajena})", "<h1>Marta Ferrer" in r.text and "otro.example" not in r.text, resumen(r))
        r = ana.post("/guardar", dict(concepto, price="mil", rate=21), headers=GUION)
        b.ok("Quien no pide una página recibe el mismo código y el motivo, sin texto ajeno", r.status == 400 and "No se entiende el importe" in r.text and not any(x in r.text for x in AJENO), (r.status, resumen(r)))
        b.igual("El IVA en blanco, el mismo código y nada más", (ana.post("/guardar", dict(concepto, rate=""), headers=GUION).status, ana.post("/guardar", dict(concepto, rate=""), headers=GUION).text), (422, ""))
        r = manda(carlos, "/guardar", dict(op="nota", id=2, text="x"), referer=ORIGIN + "/crm/f/2")
        b.ok("Volver no enseña una pantalla que la persona no puede abrir", r.status == 400 and "Jordi Puig" not in r.text and "Ficha inexistente" in r.text, resumen(r))
        r = manda(ana, "/guardar", dict(op="hecho", id=1, index=99), referer=ORIGIN + "/crm/agenda")
        b.ok("Un botón suelto que falla lo dice arriba de la misma pantalla", r.status == 400 and "Tarea inexistente" in nota(r) and "<h1>Agenda</h1>" in r.text, resumen(r))
        b.igual("Nada de lo anterior ha cambiado los datos", {x: c.estado()[x] for x in ("contacts", "dashboard")}, {x: antes[x] for x in ("contacts", "dashboard")})
        r = manda(ana, "/guardar", dict(op="nota", id=1, text="ñ" * 1000), referer=ORIGIN + "/crm/f/1")
        b.ok("Mil letras justas caben, aunque lleven tilde o eñe", r.status == 303 and "ñ" * 1000 in ana.get("/f/1").text, (r.status, resumen(r)))
        b.contiene("El IVA de un concepto nuevo ya viene puesto y es obligatorio", ana.get("/f/1"), "name=rate min=0 max=100 value=21 required")

        # ── quien solo mira ──
        envios = lambda pagina: {x for x in re.findall(r"<form(?=[^>]* method=post)[^>]*? action='?([^'\s>]+)", re.search(r"<main[^>]*>(.*)</main>", pagina, re.S)[1]) if x not in ("/crm/vista-previa", "/crm/apariencia")}
        pantallas = [ruta for ruta in ("", "/f/1", "/p/1/0", "/tablero", "/agenda", "/contactos", "/documentos", "/contratos", "/cobros", "/facturas/P-0001-001", "/proyectos", "/proyectos?open=P-0001-001", "/catalogo", "/informe", "/ajustes/empresa", "/ajustes/control", "/ajustes/objetivo", "/ajustes/automatizaciones", "/agentes", "/ajustes/equipo", f"/ajustes/equipo/usuarios/{c.ids['carlos']}", "/ajustes/equipo/roles/comercial", "/ajustes/equipo/grupos", "/ajustes/integraciones", "/ajustes/ia", "/ajustes/mcp", "/datos", "/buzon", "/ajustes/correo")]
        abre = {x: nora.get(x) for x in pantallas}
        abre = {x: r.text for x, r in abre.items() if r.status == 200}
        b.ok(f"Solo lectura abre {len(abre)} pantallas y en ninguna hay un formulario que envíe algo", len(abre) >= 8 and not any(envios(x) for x in abre.values()), {x: envios(y) for x, y in abre.items() if envios(y)})
        b.ok("ni uno apagado", not any(re.search(r"<fieldset[^>]* disabled|<input[^>]* disabled|<select[^>]* disabled", x) for x in abre.values()))
        x = principal(abre["/proyectos?open=P-0001-001"])
        b.contiene("En su lugar ve los datos del proyecto", x, "Detalles", "Columna", "Prioridad", "Plan de trabajo", "Arquitectura y contenidos" if "Arquitectura y contenidos" in ana.get("/proyectos?open=P-0001-001").text else "Plan de trabajo")
        sesion = c.sessions[OWNER]
        for perfil in (f"u{c.ids['carlos']}", "r.administrador", "r.solo-lectura"):
            como = {x: c.get(x, who=OWNER, cookie=sesion + f"; pul_vista={perfil}") for x in pantallas}
            como = {x: re.sub(r"<script>.*?</script>", "", r.text, flags=re.S) for x, r in como.items() if r.status == 200}
            hace = {x: envios(y) or [z for z in ("/crm?new=1", "open=new", "/usuarios/nuevo", "/datos/importar", "/buzon/redactar", "/crm/pdf/") if z in re.search(r"<main[^>]*>(.*)</main>", y, re.S)[1]] for x, y in como.items()}
            b.ok(f"En «Ver como» {perfil}, ninguna de sus {len(como)} pantallas ofrece algo que no se pueda hacer", len(como) >= 8 and not any(hace.values()), {x: y for x, y in hace.items() if y})
        x = principal(c.get("/ajustes/empresa", who=OWNER, cookie=sesion + "; pul_vista=r.administrador").text)
        b.contiene("y los datos de una pantalla que es un formulario se leen", x, "Nombre comercial", "Talleres Demo")

        # ── lo peligroso, siempre igual ──
        peligro = lambda ruta, op: [f for f in re.findall(r"<details[^>]*><summary>(?:(?!<summary>).)*?</form></details>", ana.get(ruta).text, re.S) if op in f]
        for nombre, ruta, op in (
            ("archivar un producto", "/catalogo", "value=activar"),
            ("archivar un rol", "/ajustes/equipo/roles/comercial", "value=rol_archivar"), ("archivar a una persona", f"/ajustes/equipo/usuarios/{c.ids['carlos']}", "value=archivar"),
            ("eliminar un equipo", f"/ajustes/equipo/grupos/{c.grupos['Producción']}", "value=grupo_borrar"), ("el abono total", "/facturas/P-0002-001", "value=credit"),
        ):
            f = peligro(ruta, op)
            b.ok(f"Para {nombre} hay que abrirlo, marcar que se confirma y pulsar un botón rojo", bool(f) and all("type=checkbox" in x and "required" in x and re.search(r"<button class=danger", x) for x in f), f[:1] or ruta)
        f = peligro("/proyectos?open=P-0001-001", "value='archive'")
        b.ok("Archivar un proyecto se puede deshacer: hay que abrirlo y pulsar un botón rojo, sin casilla", bool(f) and all("checkbox" not in x and "<button class=danger" in x for x in f), f[:1])
