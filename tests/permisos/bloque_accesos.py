"""Bloque 9 · Accesos no autorizados: URL directas, manipulación de identificadores, CSRF,
identidades desconocidas, cuentas sin doble factor y rutas inexistentes."""
from marco import *

ROLES, GRUPOS, SEG = EQ + "/roles", EQ + "/grupos", EQ + "/seguridad"
# Ruta concreta, con identificadores reales de la empresa ficticia, para cada patrón de la tabla de rutas.
EJEMPLOS = {
    "/crm/app/*": "/app/app.js", "/crm/unirse/*": "/unirse/" + "0" * 64, "/crm/avatar/*": "/avatar/1", "/crm/f/*": "/f/2", "/crm/p/*/*": "/p/2/0",
    "/crm/pdf/*/*": "/pdf/2/0", "/crm/contrato/*/*": "/contrato/1/0", "/crm/correo/*/*": "/correo/2/0", "/crm/importar/*": "/importar/2",
    "/crm/borrador/*/*": "/borrador/2/0", "/crm/proyectos/*/adjuntar/*": "/proyectos/P-0001-001/adjuntar/0", "/crm/proyectos/*/archivo/*": "/proyectos/P-0001-001/archivo/0",
    "/crm/facturas/*": "/facturas/P-0002-001", "/crm/facturas/*/pdf/*": "/facturas/P-0002-001/pdf/0", "/crm/invitar/*/*": "/invitar/1/0", "/crm/datos/i/*/*": "/datos/i/1/columnas",
    "/crm/datos/i/*/fila/*": "/datos/i/1/fila/1", "/crm/datos/lote/*": "/datos/lote/1", "/crm/datos/lote/*/deshacer": "/datos/lote/1/deshacer", "/crm/datos/lote/*/*": "/datos/lote/1/errores",
    "/crm/datos/plantilla/*": "/datos/plantilla/clientes", "/crm/ajustes/equipo/*": "/ajustes/equipo/roles", "/crm/ajustes/equipo/*/*": "/ajustes/equipo/usuarios/5",
    "/crm/ajustes/equipo/*/*/*": "/ajustes/equipo/usuarios/5/foto",
}
# Nombres que no deben aparecer en ninguna respuesta a quien no tiene acceso.
DATOS = ["Jordi Puig", "Marta Ferrer", "Talleres Puig", "Clínica Dental", "Lucía Navarro", "2323,20", "2.323,20", "F-2026-014", "carlos.mora@", "Carlos Mora"]


def concreta(patron):
    return EJEMPLOS.get(patron) or patron[4:].replace("*", "1")


def foto(c):
    """Estado de la empresa sin lo que cambia por el mero uso (último acceso, registro, consumo)."""
    e = c.estado()
    org = dict(e["org"], users=[{k: v for k, v in u.items() if k != "last_seen"} for u in e["org"]["users"]])
    tablero = {k: v for k, v in e["dashboard"].items() if k not in ("audit", "usage")}
    return json.dumps([e["contacts"], e.get("products"), org, tablero], sort_keys=True, ensure_ascii=False)


def imagen():
    """Cuerpo multipart con una foto PNG mínima."""
    png = b"\x89PNG\r\n\x1a\n" + bytes(40)
    cuerpo = b"--limite\r\ncontent-disposition: form-data; name=\"foto\"; filename=\"f.png\"\r\ncontent-type: image/png\r\n\r\n" + png + b"\r\n--limite--\r\n"
    return cuerpo, "multipart/form-data; boundary=limite"


def operaciones(c, solicitud):
    """Una petición bien formada por cada operación de «Equipo y permisos»: (nombre, ruta, campos).
    Enviadas en este orden por la propietaria, todas se aplican."""
    i = c.ids
    pablo = c.usuario(f"pablo.nieto@{D}")["id"]
    return [
        ("dar de alta un usuario", US, dict(op="crear", nombre="Zoe", apellidos="Alta", login=f"zoe.alta@{D}", rol="solo-lectura", modo="activar")),
        ("dar de alta con el asistente", US + "/nuevo", dict(nombre="Yago", apellidos="Asistente", login=f"yago.asistente@{D}", rol="solo-lectura", crear=1, modo="activar")),
        ("editar los datos de otra persona", US, dict(op="editar", id=i["javi"], nombre="Javier", apellidos="Roca", cargo="Soporte")),
        ("cambiar el rol de una persona", US, dict(op="rol", id=i["javi"], rol="solo-lectura")),
        ("cambiar permisos personales (operación)", US, dict(op="permisos", id=i["javi"], **{"p.informes.ver": "5"})),
        ("cambiar permisos personales (formulario de la ficha)", f"{US}/{i['javi']}", {"permisos": "1", "o.catalogo.ver": "si"}),
        ("copiar los permisos de otra persona", US, dict(op="duplicar", id=i["javi"], origen=i["marta"])),
        ("cambiar la foto de otra persona", f"{US}/{i['javi']}/foto", "FOTO"),
        ("suspender a una persona", US, dict(op="suspender", id=i["javi"])),
        ("archivar a una persona", US, dict(op="archivar", id=i["javi"])),
        ("reactivar a una persona", US, dict(op="reactivar", id=i["quique"])),
        ("generar un enlace de invitación nuevo", US, dict(op="invitar", id=pablo)),
        ("revocar una invitación", SEG, dict(op="revocar", id="INVITACION")),
        ("restablecer el acceso de una persona", US, dict(op="acceso", id=i["marta"])),
        ("cerrar todas las sesiones de una persona", US, dict(op="sesiones", id=i["gema"])),
        ("cerrar una sesión de otra persona", SEG, dict(op="sesion", id=i["gema"], sesion="abcdefghijkl")),
        ("reasignar los registros de una persona", US, [("op", "reasignar"), ("id", i["oscar"]), ("destino", i["carlos"]), ("tipo", "clientes"), ("tipo", "leads")]),
        ("operación masiva: suspender", US, [("op", "masivo"), ("ids", i["ines"]), ("accion", "suspender"), ("confirmar", "si")]),
        ("operación masiva: reactivar", US, [("op", "masivo"), ("ids", i["ines"]), ("accion", "reactivar"), ("confirmar", "si")]),
        ("operación masiva: archivar", US, [("op", "masivo"), ("ids", i["ines"]), ("accion", "archivar"), ("confirmar", "si")]),
        ("operación masiva: cambiar el rol", US, [("op", "masivo"), ("ids", i["hugo"]), ("accion", "rol"), ("rol", "trabajador"), ("confirmar", "si")]),
        ("operación masiva: añadir a un equipo", US, [("op", "masivo"), ("ids", i["hugo"]), ("accion", "equipo"), ("equipo", c.grupos["Ventas Sur"]), ("confirmar", "si")]),
        ("crear un rol", ROLES, dict(op="rol_crear", base="solo-lectura", nombre="Rol nuevo")),
        ("duplicar un rol", ROLES, dict(op="rol_duplicar", id="comercial", nombre="Comercial bis")),
        ("guardar la matriz de un rol (formulario)", f"{ROLES}/{c.rol_a_medida}", {"nombre": "Comercial sin importes", "guardar": "1", "a.contactos.ver": "on", "a.leads.ver": "on", "v.contactos": "5", "v.leads": "5"}),
        ("guardar la matriz de un rol (operación)", ROLES, [("op", "rol_guardar"), ("id", c.rol_a_medida), ("convertido", "1"), ("nombre", "Comercial sin importes"), ("p.contactos.ver", "5"), ("p.leads.ver", "5"), ("p.agenda.ver", "5"), ("p.seguimientos.ver", "5")]),
        ("devolver un rol a sus valores de fábrica", ROLES, dict(op="rol_fabrica", id="marketing")),
        ("archivar un rol", ROLES, dict(op="rol_archivar", id="atencion-cliente")),
        ("restaurar un rol", ROLES, dict(op="rol_restaurar", id="atencion-cliente")),
        ("crear un equipo", GRUPOS, dict(op="grupo_crear", tipo="equipo", nombre="Equipo nuevo")),
        ("editar un departamento y sus miembros", GRUPOS, [("op", "grupo_guardar"), ("id", c.grupos["Producción"]), ("nombre", "Producción y entregas"), ("miembros", "1"), ("miembro", i["hugo"])]),
        ("eliminar un equipo", GRUPOS, dict(op="grupo_borrar", id=c.grupos["Ventas Sur"])),
        ("rechazar una solicitud preparada por la IA", US, dict(op="rechazar", id=solicitud[0])),
        ("aprobar una solicitud preparada por la IA", US, dict(op="aprobar", id=solicitud[1])),
    ]


def enviar(c, cli, ruta, campos):
    if campos == "FOTO":
        cuerpo, tipo = imagen()
        return c.req("POST", ruta, body=cuerpo, ctype=tipo, who=cli.who)
    if isinstance(campos, dict):
        campos = list(campos.items())
    campos = [(n, invitacion(c, f"pablo.nieto@{D}")["id"] if v == "INVITACION" else v) for n, v in campos]
    return cli.post(ruta, campos)


def ejecutar(b):
    k = Catalogo()
    gets = [(ruta, need) for post, ruta, need in k.reglas if not post]
    posts = [(ruta, need) for post, ruta, need in k.reglas if post]
    with Empresa() as c:
        ana, carlos = c.como("ana"), c.como("carlos")

        # ── A. Una persona sin ningún permiso (rol «Personalizado» vacío) ──
        pedro = f"pedro.vacio@{D}"
        ana.post(US, dict(op="crear", nombre="Pedro", apellidos="Vacío", login=pedro, rol="personalizado", modo="activar"))
        c.alta_2fa(pedro)
        pe = c.como(pedro)
        b.ok("Preparación: una persona activa, con doble factor y sin ningún permiso", pe.get("/cuenta").status == 200 and celdas_rol(c, "personalizado") == {})
        antes = foto(c)
        fallos, fugas, n = [], [], 0
        for ruta, need in gets:
            if need[0] == "open":
                continue
            r = pe.get(concreta(ruta))
            n += 1
            if r.status != 403:
                fallos.append((ruta, r.status))
            if any(d in r.text for d in DATOS):
                fugas.append(ruta)
        b.ok(f"Sin permisos, ninguna de las {n} pantallas y descargas protegidas se abre por URL directa (403)", not fallos, fallos)
        b.ok("…y ninguna de esas respuestas contiene datos de clientes, importes ni personas", not fugas, fugas)
        fallos, n = [], 0
        denegados = len([e for e in c.registro() if e["action"] == "acceso_denegado" and e["actor"] == pedro])
        for ruta, need in posts:
            if need[0] == "open":
                continue
            r = pe.post(concreta(ruta), dict(op="crear", id=2, nombre="Intruso", name="Intruso", login=f"intruso@{D}", rol="administrador", confirm="yes"))
            n += 1
            if r.status != 403:
                fallos.append((ruta, r.status))
        b.ok(f"Sin permisos, ninguna de las {n} rutas de escritura protegidas acepta la petición (403)", not fallos, fallos)
        b.igual("Cada intento de escritura rechazado queda en el registro como acceso denegado", len([e for e in c.registro() if e["action"] == "acceso_denegado" and e["actor"] == pedro]) - denegados, n)
        e = ultimo(c, "acceso_denegado", actor=pedro)
        b.ok("El apunte dice quién, qué ruta y que fue denegado, sin datos de la petición", bool(e) and "/crm/" in (e["target"] + e["after"] + e["before"]) and "denegado" in e["result"] and "Intruso" not in json.dumps(e, ensure_ascii=False), e)
        # Rutas abiertas a cualquier sesión: lo que hay detrás también se comprueba.
        intentos = [dict(op="alta", name="Lead intruso"), dict(op="editar", id=2, name="Cambiado", company="X"), dict(op="nota", id=2, text="Nota intrusa"), dict(op="asignar", id=2, name=pedro),
                    dict(op="fase", id=2, stage="Archivado"), dict(op="tarea", id=2, text="Tarea intrusa", date=dia(1)), dict(op="presupuesto", id=2, item="Intruso", qty=1, rate="10,00"), dict(op="compartir", id=2, name=pedro)]
        estados = [pe.post("/guardar", x).status for x in intentos]
        b.ok("Sin permisos, las operaciones sobre fichas se rechazan aunque la ruta admita a cualquier sesión", all(s in (400, 403, 404, 422) for s in estados), estados)
        estados = [pe.post("/mando", x).status for x in (dict(op="invoice", key="P-0001-001", date="", value="F-99"), dict(op="payment", key="P-0001-001", payment="Cobrada", due=""), dict(op="goal", value="1000"))]
        b.ok("Sin permisos, las operaciones del centro de mando (facturar, cobrar, objetivo) se rechazan", all(s in (400, 403, 404) for s in estados), estados)
        r = pe.post("/vista-previa", dict(ver=f"u{c.ids['ana']}"))
        b.ok("Sin permisos no se puede activar la vista previa de otra persona", r.status == 403 or f"mos_vista=u{c.ids['ana']}" not in r.headers.get("set-cookie", ""), (r.status, r.headers.get("set-cookie")))
        r = pe.get("")
        b.ok("Su página de inicio no enseña datos de la empresa", r.status in (200, 303, 403) and not any(d in r.text for d in DATOS), r.status)
        # Cuánta ayuda quiere cada persona no es un módulo: lo elige cualquiera.
        b.ok("Su menú no ofrece ningún módulo", menu(pe.get("/cuenta").text) <= {"/crm", "/crm/cuenta", "/crm/nivel"}, menu(pe.get("/cuenta").text))
        b.igual("Después de todos los intentos, los datos de la empresa no han cambiado", foto(c), antes)

        # ── B. Ver «Equipo y permisos» no permite cambiar nada ──
        ana.post(ROLES, dict(op="rol_crear", base="solo-lectura", nombre="Mira equipo"))
        mira = rol_por_nombre(c, "Mira equipo")["id"]
        ana.post(f"{ROLES}/{mira}", [("op", "rol_guardar"), ("id", mira), ("convertido", "1"), ("nombre", "Mira equipo")] + [(f"p.{m}.ver", "5") for m in ("usuarios", "roles", "equipos", "seguridad", "auditoria", "asistente")])
        ana.post(US, dict(op="rol", id=c.ids["nora"], rol=mira))
        nora = c.como("nora")
        b.ok("Preparación: una persona que solo puede CONSULTAR usuarios, roles, equipos, seguridad y registro", all(nora.get(x).status == 200 for x in (EQ, ROLES, GRUPOS, SEG, EQ + "/registro", f"{US}/{c.ids['javi']}")))
        ids = []
        for frase in ("Crea un comercial llamado Uno Prueba con el correo uno.prueba@demo.example", "Crea un comercial llamado Dos Prueba con el correo dos.prueba@demo.example"):
            ids.append(c.preguntar("ana", frase)[2])
        b.ok("Preparación: hay dos solicitudes pendientes preparadas por la propietaria con el asistente", all(ids), ids)
        c.entrar(login("gema"))
        lista = operaciones(c, ids)
        for quien, cli in (("quien solo puede consultar «Equipo y permisos»", nora), ("un comercial", carlos), ("quien no tiene ningún permiso", pe)):
            antes = foto(c)
            fallos = []
            for nombre, ruta, campos in lista:
                r = enviar(c, cli, ruta, campos)
                rechazada = r.status == 403 or (campos == "FOTO" and r.status == 303)
                if not rechazada:
                    fallos.append((nombre, r.status))
            b.ok(f"Las {len(lista)} operaciones de «Equipo y permisos» se rechazan a {quien}", not fallos, fallos)
            b.igual(f"…y no cambian nada (usuarios, roles, grupos, invitaciones, solicitudes, fichas) cuando las intenta {quien}", foto(c), antes)
        e = ultimo(c, "rol_archivar", actor=login("nora")) or ultimo(c, "rol_archivar", result="denegado")
        b.ok("Los intentos de quien puede ver pero no cambiar quedan registrados como denegados", any(x["actor"] == login("nora") and "denegado" in x["result"] for x in c.registro()))
        b.ok("La sesión de la persona a la que se intentó cerrar la sesión sigue abierta", c.get("/cuenta", who=login("gema")).status == 200)
        # Control: las mismas peticiones, enviadas por la propietaria, sí se aplican.
        fallos = []
        for nombre, ruta, campos in lista:
            r = enviar(c, ana, ruta, campos)
            if r.status != 303:
                fallos.append((nombre, r.status, resumen(r)[:120]))
        b.ok(f"Control: las mismas {len(lista)} peticiones, enviadas por la propietaria, se aplican todas", not fallos, fallos)

    with Empresa() as c:
        ana, carlos = c.como("ana"), c.como("carlos")
        ana.get("/cuenta")
        cookie = c.sessions[OWNER]

        # ── C. CSRF: toda escritura exige el origen de la propia aplicación ──
        cuerpo = dict(op="crear", id=2, nombre="Csrf", name="Csrf", login=f"csrf@{D}", rol="administrador", modo="activar", confirm="yes", ver="u5")
        antes = foto(c)
        for nombre, origen in (("sin cabecera Origin", ""), ("con el origen de otro sitio", "https://sitio-malicioso.example"), ("con «Origin: null»", "null"), ("con un origen parecido (http en vez de https)", c.origen.replace("https://", "http://")), ("con un subdominio del origen", c.origen.replace("https://", "https://x."))):
            fallos = []
            for ruta, need in posts:
                h = {"tailscale-user-login": OWNER, "cookie": cookie, "content-type": "application/x-www-form-urlencoded"}
                if origen:
                    h["origin"] = origen
                st, _, _ = pedir(c.sock, "POST", "/crm" + concreta(ruta), h, urllib.parse.urlencode(cuerpo))
                if st != 403:
                    fallos.append((ruta, st))
            b.ok(f"Las {len(posts)} rutas de escritura rechazan una petición de la propietaria {nombre} (403)", not fallos, fallos)
        for nombre, ruta, campos in (("dar de alta un administrador", US, dict(op="crear", nombre="Csrf", login=f"csrf@{D}", rol="administrador", modo="activar")), ("suspender a una persona", US, dict(op="suspender", id=c.ids["nora"])),
                                     ("crear un lead", "/guardar", dict(op="alta", name="Lead csrf")), ("cerrar la sesión", "/salir", {})):
            r = c.post(ruta, campos, origin="https://sitio-malicioso.example")
            b.estado(f"Desde otro sitio no se puede {nombre}", r, 403)
        b.igual("Ninguna de las peticiones sin origen válido ha cambiado nada", foto(c), antes)
        b.ok("La sesión de la propietaria sigue abierta tras los intentos", ana.get("/cuenta").status == 200)
        r = ana.post("/guardar", dict(op="alta", name="Lead legítimo"))
        b.ok("Control: con el origen correcto, la misma sesión sí puede escribir", r.status == 303 and any(x["name"] == "Lead legítimo" for x in c.estado()["contacts"]), r.status)

        # ── D. Identidades desconocidas ──
        antes = foto(c)
        for nombre, quien in (("una cuenta que no está en el directorio", f"desconocida@{D}"), ("una cuenta de otro dominio", "ana.garcia@otra-empresa.example")):
            fallos, fugas = [], []
            for ruta, need in gets:
                if ruta in ("/crm/app/*", "/crm/font"):
                    continue
                r = c.get(concreta(ruta), who=quien, cookie=cookie)
                if r.status != 403:
                    fallos.append((ruta, r.status))
                if any(d in r.text for d in DATOS + ["Talleres Demo"]):
                    fugas.append(ruta)
            for ruta, need in posts:
                r = c.post(concreta(ruta), cuerpo, who=quien, cookie=cookie)
                if r.status != 403:
                    fallos.append(("POST " + ruta, r.status))
            b.ok(f"Todas las rutas ({len(gets) - 2} de lectura y {len(posts)} de escritura) responden 403 a {nombre}, aunque presente una cookie válida de otra persona", not fallos, fallos)
            b.ok(f"…sin revelar el nombre de la empresa ni ningún dato a {nombre}", not fugas, fugas)
        st, _, cuerpo_r = pedir(c.sock, "GET", "/crm/contactos", {"cookie": cookie})
        b.ok("Sin cabecera de identidad no se entra, ni con una cookie válida", st in (400, 401, 403) and b"Jordi" not in cuerpo_r, st)
        st, _, cuerpo_r = pedir(c.sock, "GET", "/crm/contactos", {"tailscale-user-login": "", "cookie": cookie})
        b.ok("Con la identidad vacía tampoco", st in (400, 401, 403) and b"Jordi" not in cuerpo_r, st)
        st, _, cuerpo_r = pedir(c.sock, "GET", "/crm/contactos", {"tailscale-user-login": OWNER + ", " + f"desconocida@{D}", "cookie": cookie})
        b.ok("Una cabecera de identidad con dos cuentas no se acepta", st in (400, 401, 403) and b"Jordi" not in cuerpo_r, st)
        b.igual("Las identidades desconocidas no han cambiado nada", foto(c), antes)

        # ── E. Sin sesión, sin doble factor, suspendida o pendiente ──
        protegidas = [(ruta, need) for ruta, need in gets if ruta not in ("/crm/app/*", "/crm/font", "/crm/acceso", "/crm/unirse", "/crm/unirse/*")]
        casos = [
            ("una persona del equipo sin sesión abierta", login("carlos"), "", 303, "/acceso", 401),
            ("una persona del equipo con una cookie inventada", login("carlos"), "__Secure-Mostrador=" + "A" * 43, 303, "/acceso", 401),
            ("una persona del equipo con la cookie de otra", login("carlos"), cookie, 303, "/acceso", 401),
        ]
        sin2fa = f"sin.doblefactor@{D}"
        ana.post(US, dict(op="crear", nombre="Sin", apellidos="Doblefactor", login=sin2fa, rol="administrador", modo="activar"))
        casos.append(("una persona activa que aún no ha vinculado el doble factor (aunque sea administradora)", sin2fa, "", 303, "/acceso", 401))
        casos.append(("una persona suspendida", f"quique.sala@{D}", "", 403, "", 403))
        casos.append(("una persona pendiente de aceptar su invitación", f"pablo.nieto@{D}", "", 303, "/unirse", None))
        antes = foto(c)
        for nombre, quien, galleta, st_get, destino, st_post in casos:
            fallos, fugas = [], []
            for ruta, need in protegidas:
                r = c.get(concreta(ruta), who=quien, cookie=galleta)
                if r.status != st_get or (destino and r.location != destino):
                    fallos.append((ruta, r.status, r.location))
                if any(d in r.text for d in DATOS):
                    fugas.append(ruta)
            for ruta, need in posts:
                if ruta in ("/crm/acceso", "/crm/unirse/*"):
                    continue
                r = c.post(concreta(ruta), cuerpo, who=quien, cookie=galleta)
                if (st_post and r.status != st_post) or r.status in (200, 303) and r.location not in ("/unirse", "/acceso"):
                    fallos.append(("POST " + ruta, r.status, r.location))
            b.ok(f"Ninguna ruta atiende a {nombre}: las lecturas responden {st_get}{' hacia ' + destino if destino else ''} y las escrituras se rechazan", not fallos, fallos[:8])
            b.ok(f"…y ninguna respuesta lleva datos para {nombre}", not fugas, fugas)
        b.igual("Nada de lo anterior ha cambiado los datos", foto(c), antes)
        r = c.get("/acceso", who=sin2fa, cookie="")
        b.ok("A quien no ha vinculado el doble factor solo se le ofrece vincularlo", r.status == 200 and not any(d in r.text for d in DATOS), r.status)

        # ── F. Rutas inexistentes e identificadores imposibles ──
        raras = ["/no-existe", "/ajustes/equipo/inventado", f"{US}/99999", f"{US}/abc", f"{US}/-1", f"{US}/5/inventado", f"{ROLES}/no-existe", f"{GRUPOS}/99999", f"{GRUPOS}/abc", "/f/99999", "/f/abc", "/f/-1", "/f/2/extra",
                 "/p/2/99", "/p/99999/0", "/pdf/2/99", "/facturas/NO-EXISTE", "/facturas/P-0002-001/pdf/99", "/borrador/99999/0", "/proyectos/NO/archivo/0", "/datos/lote/99999", "/avatar/99999", "/contrato/2/99",
                 "/ajustes/equipo/usuarios/5%2F..%2F1", "/f/2%00", "/ajustes/inventado", "/admin", "/.env", "/ajustes/equipo/registro/1"]
        fallos = []
        for ruta in raras:
            r = ana.get(ruta)
            # El adjunto de un proyecto que no existe responde 403 incluso a la propietaria: se admite.
            if r.status not in ((400, 403, 404) if "/archivo/" in ruta else (400, 404)) or any(d in r.text for d in DATOS):
                fallos.append((ruta, r.status))
        b.ok(f"Las {len(raras)} rutas inexistentes o con identificadores imposibles responden 404 (o 400) a la propietaria, nunca un error interno ni datos", not fallos, fallos)
        fallos = []
        for ruta in raras:
            r = carlos.get(ruta)
            if r.status not in (400, 403, 404) or any(d in r.text for d in ("Jordi Puig", "Talleres Puig", "F-2026-014")):
                fallos.append((ruta, r.status))
        b.ok("…y a un comercial, 403 o 404", not fallos, fallos)
        fallos = []
        for metodo in ("PUT", "DELETE", "PATCH"):
            for ruta in ("/crm/contactos", "/crm/f/2", "/crm/ajustes/equipo/usuarios", "/crm/ajustes/equipo/usuarios/5"):
                st, _, _ = pedir(c.sock, metodo, ruta, {"tailscale-user-login": OWNER, "cookie": cookie, "origin": c.origen})
                if st not in (403, 404, 405):
                    fallos.append((metodo, ruta, st))
        b.ok("Los métodos que la aplicación no usa (PUT, DELETE, PATCH) no hacen nada", not fallos and c.ficha(2) is not None and c.usuario("carlos") is not None, fallos)
        for ruta in ("/", "/crm/../crm/contactos", "/crm//contactos", "/CRM/contactos", "/crm/contactos/../../etc/passwd"):
            st, _, cuerpo_r = pedir(c.sock, "GET", ruta, {"tailscale-user-login": f"desconocida@{D}"})
            b.ok(f"Una cuenta desconocida no obtiene nada con la ruta «{ruta}»", st in (301, 303, 308, 400, 403, 404) and b"Jordi" not in cuerpo_r, st)

        # ── G. Manipulación de identificadores con una sesión legítima ──
        C = login("carlos")
        ajenas = [i for i, x in ((x["id"], x) for x in c.estado()["contacts"]) if x["assigned"] != C]
        nombres = {x["id"]: x["name"] for x in c.estado()["contacts"]}
        fallos = []
        for i in ajenas:
            for plantilla in ("/f/{}", "/p/{}/0", "/pdf/{}/0", "/contrato/{}/0", "/correo/{}/0", "/borrador/{}/0", "/f/{}?ver=actividad", "/contactos?open={}"):
                r = carlos.get(plantilla.format(i))
                if (r.status == 200 and plantilla.startswith(("/f/", "/p/", "/pdf", "/contrato", "/correo", "/borrador")) and "?" not in plantilla) or nombres[i] in r.text:
                    fallos.append((plantilla.format(i), r.status))
        b.ok(f"Un comercial no abre, cambiando el identificador en la URL, ninguna de las {len(ajenas)} fichas ajenas ni sus presupuestos, PDF, contratos o correos", not fallos, fallos)
        r1, r2 = carlos.get("/f/2"), carlos.get("/f/99999")
        b.ok("La respuesta a una ficha ajena es idéntica a la de una ficha que no existe (no se puede deducir que existe)", r1.status == r2.status == 404 and visible(r1.text) == visible(r2.text), (r1.status, r2.status))
        r1, r2 = carlos.post("/guardar", dict(op="nota", id=2, text="x")), carlos.post("/guardar", dict(op="nota", id=99999, text="x"))
        b.ok("También al escribir: misma respuesta para una ficha ajena que para una inexistente", r1.status == r2.status and visible(r1.text) == visible(r2.text), (r1.status, r2.status))
        b.ok("Un comercial no abre fichas fiscales de facturas ni su histórico", [carlos.get(x).status for x in ("/facturas/P-0001-001", "/facturas/P-0002-001", "/historico", "/facturas.csv", "/facturas/P-0002-001/pdf/0")] == [403] * 5)
        personales(c, "ana", "carlos", [("p.facturacion.ver", "1"), ("p.facturacion.importes", "1"), ("p.facturacion.descargar", "1")])
        r1, r2, r3 = carlos.get("/facturas/P-0001-001"), carlos.get("/facturas/P-0002-001"), carlos.get("/facturas/P-9999-001")
        b.ok("Con permiso para ver facturas con alcance «solo los suyos», abre la factura de su cliente y no la de un cliente ajeno cambiando la clave", r1.status == 200 and r2.status == 404 and "Jordi" not in r2.text and r3.status == 404, (r1.status, r2.status, r3.status))
        r = carlos.get("/cobros")
        b.ok("…y en «Facturación y cobros» solo ve las facturas de sus clientes", r.status == 200 and "F-2026-014" in r.text and "F-2026-015" not in r.text and "Jordi Puig" not in r.text and "Sergio Campos" not in r.text, principal(r.text)[-400:])
        r = carlos.get("/facturas.csv")
        b.ok("…y no puede exportar las facturas (no tiene «Exportar»)", r.status == 403, r.status)
        personales(c, "ana", "carlos", [])
        ines = c.como("ines")
        proy = {p["title"]: clave for clave, p in c.estado()["dashboard"]["projects"].items() if p["title"]}
        r = ines.get("/proyectos?open=" + proy["Migración del alojamiento"])
        b.ok("Una trabajadora (proyectos «solo los suyos») no abre el proyecto de otra persona cambiando la clave", r.status in (200, 404) and "Migración del alojamiento" not in r.text, r.status)
        antes = foto(c)
        r = ines.post("/proyectos", dict(op="task", key=proy["Migración del alojamiento"], rev=0, text="Tarea colada"))
        b.ok("…ni escribe en él", r.status in (400, 403, 404, 409) and foto(c) == antes, r.status)
        fallos = [(u["id"], ruta) for u in c.estado()["org"]["users"] for ruta in (f"{US}/{u['id']}", f"{US}/{u['id']}?ver=permisos") if carlos.get(ruta).status != 403]
        b.ok("Un comercial no abre la ficha de usuario ni los permisos efectivos de nadie cambiando el identificador (ni los suyos)", not fallos, fallos)
        fallos = [g for g in c.grupos.values() if carlos.get(f"{GRUPOS}/{g}").status != 403]
        b.ok("Un comercial no abre ningún departamento ni equipo por su identificador", not fallos and carlos.get(GRUPOS).status == 403, fallos)
        b.ok("Un comercial no abre el registro de actividad, ni su descarga, ni la página de seguridad", [carlos.get(x).status for x in (EQ + "/registro", EQ + "/registro?formato=csv", EQ + "/registro?verificar=1", SEG)] == [403] * 4)
        personales(c, "ana", "carlos", [("p.buzon_personal.ver", "5")])
        asignado = lambda cli: re.findall(r"<option value='([^']+)'", re.search(r"<select name=asg>(.*?)</select>", cli.get("/buzon").text, re.S)[1])
        b.igual("Quien solo tiene su buzón personal no recibe las cuentas del equipo en la búsqueda avanzada: solo se elige a sí mismo", asignado(carlos), [login("carlos")])
        r = [carlos.get("/buzon?asg=" + urllib.parse.quote(x)).text for x in (login("gema"), f"inventada@{D}")]
        b.ok("ni averigua buscando si una cuenta existe o de quién es", all("Gema Pons" not in x for x in r) and login("gema") in r[0], principal(r[0])[:300])
        b.ok("Quien asigna conversaciones, y quien ve a los usuarios, eligen a cualquiera", all({login("laura"), login("gema")} <= set(asignado(x)) for x in (c.como("javi"), ana)), asignado(c.como("javi")))
        personales(c, "ana", "carlos", [])
        # Solicitudes ajenas.
        _, _, sid, _ = c.preguntar("ana", "Crea un comercial llamado Tres Prueba con el correo tres.prueba@demo.example")
        pend = lambda: next(x for x in c.estado()["org"]["requests"] if x["id"] == sid)
        for nombre, cli in (("un comercial", carlos), ("una administrativa de facturación", c.como("fede"))):
            r1, r2 = cli.post(US, dict(op="aprobar", id=sid, volver="/crm/chat")), cli.post(US, dict(op="rechazar", id=sid))
            b.ok(f"La solicitud que preparó otra persona no la puede aprobar ni rechazar {nombre}", r1.status == 403 and r2.status == 403 and pend().get("status") not in ("aprobada", "rechazada") and c.usuario(f"tres.prueba@{D}") is None, (r1.status, r2.status, pend().get("status")))
        r = carlos.get("/chat")
        b.ok("La solicitud de otra persona no aparece en el asistente de quien no la preparó", "Tres Prueba" not in r.text, r.status)
        r = ana.post(US, dict(op="aprobar", id=99999))
        b.estado("Aprobar una solicitud que no existe da error", r, 400)
