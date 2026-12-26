"""Bloque 6 · Usuarios: alta directa, invitación, edición, asistente de alta, filtros y masivas."""
from marco import *

NUEVO = US + "/nuevo"


def ejecutar(b):
    k = Catalogo()
    with Empresa() as c:
        ana, carlos = c.como("ana"), c.como("carlos")
        antes = len(c.estado()["org"]["users"])

        # ── alta directa ──
        dora = f"dora.paz@{D}"
        r = ana.post(US, dict(op="crear", nombre="Dora", apellidos="Paz", login=dora, rol="comercial", modo="activar", cargo="Comercial de zona", telefono="600 123 123",
                              inicio="2026-01-10", responsable=c.ids["carla"], departamento=c.grupos["Comercial"], equipo=c.grupos["Ventas Sur"]))
        b.estado("La propietaria da de alta a una persona con activación directa", r, 303)
        u = c.usuario(dora)
        b.ok("La persona queda activa, con su rol, cargo, teléfono, fecha de inicio y responsable",
             bool(u) and (u["status"], u["role"], u["title"], u["phone"], u["start"], u["manager"]) == ("active", "comercial", "Comercial de zona", "600 123 123", "2026-01-10", c.ids["carla"]), u)
        grupos = {g["name"]: g["members"] for g in c.estado()["org"]["groups"]}
        b.ok("Queda en el departamento y en el equipo elegidos", u["id"] in grupos["Comercial"] and u["id"] in grupos["Ventas Sur"] and u["id"] not in grupos["Ventas Norte"], grupos)
        e = ultimo(c, "usuario_crear", target=dora)
        b.ok("El alta queda en el registro: quién, a quién, con qué rol y desde la interfaz", bool(e) and e["actor"] == OWNER and "Comercial" in e["after"] and e["origin"] == "interfaz" and e["result"] == "correcto", e)
        b.ok("En el alta directa no se crea ningún enlace de invitación", invitacion(c, dora) is None)
        r = c.get("/contactos", who=dora, cookie="")
        b.ok("La persona nueva todavía no tiene sesión: se le pide el doble factor", r.status == 303 and r.location == "/acceso", (r.status, r.location))
        r = c.alta_2fa(dora)
        b.ok("En su primer acceso elige contraseña, vincula su aplicación autenticadora y entra", r is not None and dora in c.sessions, r and resumen(r))
        b.ok("Entra con los permisos de su rol: abre Contactos y no «Equipo y permisos»", c.get("/contactos", who=dora).status == 200 and c.get(EQ, who=dora).status == 403)
        casos = [
            ("un correo de acceso que no es un correo", dict(nombre="X", login="sin-arroba", rol="comercial")),
            ("una identidad que ya existe (sin distinguir mayúsculas)", dict(nombre="X", login=dora.upper(), rol="comercial")),
            ("el nombre vacío", dict(nombre=" ", login=f"x1@{D}", rol="comercial")),
            ("un rol que no existe", dict(nombre="X", login=f"x2@{D}", rol="no-existe")),
            ("ningún rol", dict(nombre="X", login=f"x3@{D}")),
            ("una fecha de inicio imposible", dict(nombre="X", login=f"x4@{D}", rol="comercial", inicio="2026-02-31")),
        ]
        for nombre, campos in casos:
            r = ana.post(US, dict(campos, op="crear", modo="activar"))
            b.estado(f"No se puede dar de alta con {nombre}", r, 400)
        b.igual("Los intentos rechazados no crean a nadie", len(c.estado()["org"]["users"]), antes + 1)
        r = carlos.post(US, dict(op="crear", nombre="Intruso", login=f"intruso@{D}", rol="comercial", modo="activar"))
        b.ok("Un comercial no puede dar de alta usuarios", r.status == 403 and c.usuario(f"intruso@{D}") is None, r.status)

        # ── alta por invitación ──
        eva = f"eva.sol@{D}"
        r = ana.post(US, dict(op="crear", nombre="Eva", apellidos="Sol", login=eva, rol="facturacion"))
        b.estado("La propietaria da de alta a una persona por invitación", r, 303)
        pagina = seguir(c, r)
        enlace = enlace_invitacion(pagina)
        b.ok("El CRM enseña el enlace de un solo uso al crearla", bool(enlace), principal(pagina.text)[:300])
        b.contiene("La pantalla avisa de que solo se muestra ahora, caduca en 7 días y solo sirve a esa persona", principal(pagina.text), "Solo se muestra ahora", "Caduca en 7 días", "solo sirve a esa persona")
        b.ok("Al volver a abrir la ficha el enlace ya no aparece", enlace_invitacion(ana.get(r.location)) is None and enlace_invitacion(ana.get(EQ)) is None)
        u = c.usuario(eva)
        b.igual("La persona invitada queda pendiente", u["status"], "pending")
        inv = invitacion(c, eva)
        b.ok("La invitación caduca a los 7 días", bool(inv) and inv["expires"] - inv["created"] == 7 * 86400 and not inv["used"] and not inv["revoked"], inv)
        huella = hashlib.sha256(enlace.encode()).hexdigest()
        b.ok("Del enlace solo se guarda su huella SHA-256, no el enlace", inv["hash"] in (huella, hashlib.sha256(bytes.fromhex(enlace)).hexdigest()) and inv["hash"] != enlace, (inv["hash"], huella))
        b.igual("El enlace no está en claro en ningún archivo de datos de la instancia (crm.redb, access.redb, registro del proceso)", en_disco(c, enlace), [])
        b.ok("El enlace no está en la copia de seguridad (`snapshot`)", enlace.encode() not in c.copia() and bytes.fromhex(enlace) not in c.copia())
        b.ok("El enlace no aparece en el registro de actividad", enlace not in json.dumps(c.registro()))
        e = ultimo(c, "invitacion_crear", target=eva)
        b.ok("La invitación queda en el registro de actividad", bool(e) and e["actor"] == OWNER and "un solo uso" in e["after"], e)
        r = c.get("/contactos", who=eva, cookie="")
        b.ok("Sin aceptar la invitación no entra: cualquier pantalla la lleva al aviso de acceso pendiente", r.status == 303 and r.location == "/unirse", (r.status, r.location))
        b.contiene("El aviso explica que su acceso está pendiente", c.get("/unirse", who=eva, cookie=""), "Tu acceso está pendiente")
        r = c.post("/acceso", dict(ELEGIDA, action="crear"), who=eva, cookie="")
        b.ok("Sin su enlace no puede elegir contraseña, vincular el doble factor ni abrir sesión", "set-cookie" not in r.headers and "id=seed>" not in r.text, (r.status, resumen(r)))
        r = c.post("/guardar", dict(op="alta", name="Sonda pendiente"), who=eva, cookie="")
        b.ok("Sin aceptar la invitación no puede escribir nada", r.status in (303, 401, 403) and not any(x["name"] == "Sonda pendiente" for x in c.estado()["contacts"]), r.status)
        # El enlace solo sirve a su destinataria.
        r = c.get("/unirse/" + enlace, who=login("nora"))
        b.ok("El enlace no enseña nada a otra persona del equipo", r.status in (303, 404) and "Te han invitado" not in r.text, r.status)
        r = c.post("/unirse/" + enlace, ELEGIDA, who=login("nora"))
        b.ok("Otra persona del equipo no puede aceptar la invitación", r.status in (303, 403, 404) and c.usuario(eva)["status"] == "pending", r.status)
        r = c.post("/unirse/" + enlace, ELEGIDA, who=f"pablo.nieto@{D}", cookie="")
        b.ok("Otra persona pendiente no puede usar un enlace ajeno", r.status == 404 and c.usuario(eva)["status"] == "pending" and c.usuario(f"pablo.nieto@{D}")["status"] == "pending", r.status)
        r = c.get("/unirse/" + enlace, who=f"desconocida@{D}", cookie="")
        b.estado("Una cuenta que no está en el directorio no puede abrir el enlace", r, 403)
        falso = enlace[:-1] + ("0" if enlace[-1] != "0" else "1")
        r = c.post("/unirse/" + falso, ELEGIDA, who=eva, cookie="")
        b.ok("Un enlace alterado no se puede aceptar", r.status == 404 and "Enlace no válido" in r.text and c.usuario(eva)["status"] == "pending", r.status)
        r = c.get("/unirse/" + falso, who=eva, cookie="")
        b.ok("Un enlace alterado se anuncia como no válido al abrirlo (no solo al pulsar «Aceptar»)", r.status == 404 and "Te han invitado" not in r.text, f"GET /crm/unirse/<64 hex que no es su enlace> → {r.status} {resumen(r)[:120]}")
        r = c.get("/unirse/" + enlace, who=eva, cookie="")
        b.ok("La destinataria abre su enlace, ve a qué perfil se la invita y con qué correo entrará, y elige ella la contraseña", r.status == 200 and "Te han invitado al CRM" in r.text and "Facturación" in r.text and f"value='{eva}'" in r.text and r.text.count("type=password") == 2 and "autocomplete=current-password" not in r.text, resumen(r))
        b.igual("Abrir el enlace no lo consume", c.usuario(eva)["status"], "pending")
        r = c.post("/unirse/" + enlace, ELEGIDA, who=eva, cookie="", origin="https://otro.example")
        b.ok("La invitación no se puede aceptar desde otro origen (CSRF)", r.status == 403 and c.usuario(eva)["status"] == "pending", r.status)
        malas = [("sin contraseña", {}), ("con una de menos de diez caracteres", dict(clave="corta123", clave2="corta123")), ("escrita distinta la segunda vez", dict(ELEGIDA, clave2=acceso.CLAVE + "x")), ("con su propio correo", dict(clave=eva, clave2=eva)), ("con una de las más usadas", dict(clave="contraseña123", clave2="contraseña123"))]
        for nombre, campos in malas:
            r = c.post("/unirse/" + enlace, campos, who=eva, cookie="")
            b.ok(f"No se admite {nombre}: se dice por qué y no se pasa a la aplicación", r.status == 401 and "role=alert" in r.text and "id=seed>" not in r.text and "Te han invitado al CRM" in r.text, (r.status, resumen(r)))
        r = c.post("/unirse/" + enlace, ELEGIDA, who=eva, cookie="")
        b.ok("Con la contraseña elegida toca vincular la aplicación; hasta hacerlo sigue pendiente y el enlace no se gasta", r.status == 200 and "id=seed>" in r.text and "set-cookie" not in r.headers and c.usuario(eva)["status"] == "pending" and not invitacion(c, eva)["used"], (r.status, c.usuario(eva)["status"]))
        r = c.post("/unirse/" + enlace, {"ticket": acceso.pase(r.text), "code": "000000"}, who=eva, cookie="")
        b.ok("Con un código que no es no se activa", r.status == 401 and "set-cookie" not in r.headers and c.usuario(eva)["status"] == "pending", r.status)
        r = c.alta_2fa(eva, enlace)
        b.ok("Con el primer código de su aplicación, la cuenta se activa y entra", r is not None and r.status == 200 and eva in c.sessions and c.usuario(eva)["status"] == "active", r and (r.status, resumen(r)))
        b.ok("Recibe ocho códigos de recuperación", len(re.findall(r"<code>[^<]+</code>", r.text)) == 8)
        e = ultimo(c, "invitacion_aceptar", target=eva)
        b.ok("La aceptación queda en el registro (de Pendiente a Activo)", bool(e) and e["actor"] == eva and e["before"] == "Pendiente" and e["after"] == "Activo", e)
        b.ok("La invitación queda marcada como usada", invitacion(c, eva)["used"] > 0)
        r = c.post("/unirse/" + enlace, ELEGIDA, who=eva, cookie="")
        b.ok("El enlace es de un solo uso: la segunda vez ya no vale", r.status == 404 and "Enlace no válido" in r.text, r.status)
        c.sessions.pop(eva)
        r = c.entrar(eva)
        b.ok("La persona invitada vuelve a entrar con su contraseña y su aplicación, y con su rol (abre Facturación y cobros, no el tablero comercial ni Equipo)",
             r is not None and c.get("/cobros", who=eva).status == 200 and c.get("/tablero", who=eva).status == 403 and c.get(EQ, who=eva).status == 403, r)

        # ── revocar y renovar una invitación ──
        r = ana.post(US, dict(op="crear", nombre="Gloria", apellidos="Mas", login=f"gloria.mas@{D}", rol="trabajador"))
        gloria, gid = f"gloria.mas@{D}", c.usuario(f"gloria.mas@{D}")["id"]
        primero = enlace_invitacion(seguir(c, r))
        r = ana.post(US, dict(op="invitar", id=gid))
        segundo = enlace_invitacion(seguir(c, r))
        b.ok("Se puede generar un enlace nuevo para una persona pendiente", r.status == 303 and bool(segundo) and segundo != primero, r.status)
        r = c.post("/unirse/" + primero, ELEGIDA, who=gloria, cookie="")
        b.ok("Al generar un enlace nuevo, el anterior deja de valer", r.status == 404 and c.usuario(gloria)["status"] == "pending", r.status)
        r = carlos.post(US, dict(op="revocar", id=invitacion(c, gloria)["id"]))
        b.ok("Un comercial no puede revocar invitaciones", r.status == 403 and not invitacion(c, gloria)["revoked"], r.status)
        r = ana.post(US, dict(op="revocar", id=invitacion(c, gloria)["id"]))
        b.ok("La propietaria revoca la invitación vigente", r.status == 303 and invitacion(c, gloria)["revoked"] > 0, (r.status, resumen(r)))
        e = ultimo(c, "invitacion_revocar", target=gloria)
        b.ok("La revocación queda en el registro (de Vigente a Revocada)", bool(e) and e["before"] == "Vigente" and e["after"] == "Revocada", e)
        r = c.get("/unirse/" + segundo, who=gloria, cookie="")
        r2 = c.post("/unirse/" + segundo, ELEGIDA, who=gloria, cookie="")
        b.ok("Un enlace revocado ya no se puede aceptar", r2.status == 404 and c.usuario(gloria)["status"] == "pending", r2.status)
        b.ok("Un enlace revocado se anuncia como no válido al abrirlo (no solo al pulsar «Aceptar»)", r.status == 404 and "Te han invitado" not in r.text, f"GET /crm/unirse/<enlace revocado> → {r.status} {resumen(r)[:120]}")
        r = ana.post(US, dict(op="revocar", id=invitacion(c, gloria)["id"]))
        b.estado("No se puede revocar dos veces la misma invitación", r, 400)
        r = ana.post(US, dict(op="invitar", id=c.ids["nora"]))
        b.estado("No se puede invitar a quien ya está activo", r, 400)
        r = ana.post(US, dict(op="invitar", id=gid))
        tercero = enlace_invitacion(seguir(c, r))
        r = c.alta_2fa(gloria, tercero)
        b.ok("Tras revocar, un enlace nuevo vuelve a servir", r is not None and r.status == 200 and gloria in c.sessions and c.usuario(gloria)["status"] == "active", r and r.status)

        # ── edición ──
        nid = c.ids["nora"]
        r = ana.post(US, dict(op="editar", id=nid, nombre="Nora", apellidos="Díaz Prieto", correo=f"nora.contacto@{D}", telefono="611 222 333", cargo="Auditora", inicio="2025-09-01",
                              responsable=c.ids["bruno"], organizacion=1, departamento=c.grupos["Administración"], equipo=c.grupos["Ventas Sur"], login=f"otra@{D}", rol="propietario"))
        b.estado("La propietaria edita los datos de una persona", r, 303)
        u = c.usuario("nora")
        b.ok("Se guardan nombre, contacto, cargo, fecha de inicio y responsable",
             (u["surname"], u["email"], u["phone"], u["title"], u["start"], u["manager"]) == ("Díaz Prieto", f"nora.contacto@{D}", "611 222 333", "Auditora", "2025-09-01", c.ids["bruno"]), u)
        grupos = {g["name"]: g["members"] for g in c.estado()["org"]["groups"]}
        b.ok("Se guarda su departamento y su equipo", nid in grupos["Administración"] and nid in grupos["Ventas Sur"], grupos)
        b.ok("Editar los datos no cambia la identidad de acceso ni el rol, aunque se envíen en el formulario", u["login"] == login("nora") and u["role"] == "solo-lectura", u)
        e = ultimo(c, "usuario_editar", target=login("nora"))
        b.ok("La edición queda en el registro con lo que ha cambiado", bool(e) and all(x in e["after"] for x in ("nombre", "contacto", "cargo", "equipo y responsable")), e)
        b.estado("No se puede dejar a una persona sin nombre", ana.post(US, dict(op="editar", id=nid, nombre="")), 400)
        b.estado("No se admite una fecha de inicio imposible", ana.post(US, dict(op="editar", id=nid, nombre="Nora", inicio="2026-13-01")), 400)
        b.estado("Editar a alguien que no existe da error", ana.post(US, dict(op="editar", id=99999, nombre="Nadie")), 400)
        r = carlos.post(US, dict(op="editar", id=nid, nombre="Cambiada"))
        b.ok("Un comercial no puede editar a otras personas", r.status == 403 and c.usuario("nora")["name"] == "Nora", r.status)
        r = c.como("nora").post("/cuenta", dict(op="editar", nombre="Nora", apellidos="Díaz", correo=f"nora@{D}", telefono="622 000 111", cargo="Directora", inicio="2020-01-01", responsable=c.ids["ana"], organizacion=1, departamento=0))
        u = c.usuario("nora")
        b.ok("Cada persona puede corregir su nombre y su contacto desde «Mi cuenta»", r.status == 303 and (u["surname"], u["phone"]) == ("Díaz", "622 000 111"), (r.status, u))
        grupos = {g["name"]: g["members"] for g in c.estado()["org"]["groups"]}
        b.ok("…pero no su cargo, su fecha de inicio, su responsable ni su departamento", (u["title"], u["start"], u["manager"]) == ("Auditora", "2025-09-01", c.ids["bruno"]) and nid in grupos["Administración"], u)
        r = c.como("nora").post("/cuenta", dict(op="editar", id=c.ids["carlos"], nombre="Nora", apellidos="Díaz", correo=f"nora@{D}", telefono="622 000 111"))
        b.ok("Desde «Mi cuenta» no se puede editar a otra persona cambiando el identificador", (c.usuario("carlos")["name"], c.usuario("carlos")["phone"]) == ("Carlos", ""), r.status)

        # ── duplicar los permisos de otra persona ──
        personales(c, "ana", "laura", [("p.facturacion.ver", "5"), ("p.contactos.exportar", "0"), ("c.fiscal", "ocultar")])
        origen = c.usuario("laura")
        r = ana.post(US, dict(op="duplicar", id=nid, origen=c.ids["laura"]))
        u = c.usuario("nora")
        b.ok("«Duplicar permisos» copia el rol, los ajustes personales y los campos ocultos de otra persona", r.status == 303 and (u["role"], u["custom"], u["fields"]) == (origen["role"], origen["custom"], origen["fields"]) and u["custom"], u)
        b.ok("La copia no toca los datos personales ni la identidad", (u["name"], u["login"], u["title"]) == ("Nora", login("nora"), "Auditora"), u)
        b.estado("No se pueden copiar los permisos de una persona sobre sí misma", ana.post(US, dict(op="duplicar", id=nid, origen=nid)), 400)
        b.estado("No se pueden copiar los permisos de alguien que no existe", ana.post(US, dict(op="duplicar", id=nid, origen=99999)), 400)
        r = c.como("bruno").post(US, dict(op="duplicar", id=nid, origen=c.ids["ana"]))
        b.ok("Un administrador no puede copiar a nadie los permisos de la propietaria", r.status == 403 and c.usuario("nora")["role"] == "comercial", r.status)
        e = ultimo(c, "usuario_permisos", target=login("nora"))
        b.ok("La copia de permisos queda en el registro con el antes y el después", bool(e) and "Solo lectura" in e["before"] and "Comercial" in e["after"], e)

        # ── asistente de alta en cinco pasos ──
        total = len(c.estado()["org"]["users"])
        r = ana.get(NUEVO)
        b.ok("El asistente de alta se abre con sus cinco pasos", r.status == 200 and all(x in r.text for x in ("Datos personales", "Perfil", "Equipo y responsable", "Personalizar permisos", "Resumen e invitación")))
        b.ok("El asistente no pide ninguna contraseña", "type=password" not in r.text)
        paso = lambda pagina: visible((re.search(r"<li aria-current=step>(.*?)</li>", pagina.text, re.S) or [0, ""])[1])
        felix = f"felix.rios@{D}"
        datos = dict(nombre="Félix", apellidos="Ríos", login=felix, cargo="Técnico de montaje", telefono="600 111 222", inicio="2026-02-01")
        r = ana.post(NUEVO, dict(datos, nombre="", paso=2))
        b.ok("Paso 1: sin nombre no se avanza", r.status == 200 and paso(r).startswith("1") and "Escribe el nombre" in r.text, paso(r))
        r = ana.post(NUEVO, dict(datos, login=login("carlos"), paso=2))
        b.ok("Paso 1: una identidad repetida se detecta antes de seguir", r.status == 200 and paso(r).startswith("1") and "Ya existe una persona con esa identidad" in r.text, paso(r))
        r = ana.post(NUEVO, dict(datos, login="no-es-correo", paso=2))
        b.ok("Paso 1: el correo de acceso tiene que ser un correo", r.status == 200 and paso(r).startswith("1"), paso(r))
        r = ana.post(NUEVO, dict(datos, paso=2))
        roles = re.findall(r"<input type=radio name=rol value='([^']+)'", r.text)
        activos = [x["id"] for x in c.estado()["org"]["roles"] if not x["archived"]]
        b.ok("Paso 2: se elige entre todos los roles en uso, incluidos los hechos a medida", r.status == 200 and paso(r).startswith("2") and sorted(roles) == sorted(activos) and c.rol_a_medida in roles, (paso(r), roles))
        b.ok("Paso 2: cada rol explica lo que permite", r.text.count("Qué puede hacer") == len(roles))
        ocultos = dict(re.findall(r"<input type=hidden name='([^']+)' value='([^']*)'", r.text))
        b.ok("Los datos del paso anterior viajan con el formulario", all(html.unescape(ocultos.get(n, "")) == v for n, v in datos.items()), ocultos)
        r = ana.post(NUEVO, dict(datos, paso=3))
        b.ok("Paso 2: sin elegir rol no se avanza", r.status == 200 and paso(r).startswith("2"), paso(r))
        datos["rol"] = "trabajador"
        r = ana.post(NUEVO, dict(datos, paso=3))
        b.ok("Paso 3: se eligen departamento, responsable y equipos", r.status == 200 and paso(r).startswith("3") and all(x in r.text for x in ("name=departamento", "name=responsable", "name=equipo")) and "Producción" in r.text and "Hugo Leal" in r.text, paso(r))
        datos.update(departamento=c.grupos["Producción"], responsable=c.ids["hugo"], equipo=c.grupos["Ventas Norte"])
        r = ana.post(NUEVO, dict(datos, paso=4))
        b.ok("Paso 4: se pueden dar o quitar permisos solo a esta persona, partiendo de lo que da el rol",
             r.status == 200 and paso(r).startswith("4") and "name='o.proyectos.crear'" in r.text and "Rol: no" in r.text and "Rol: sí" in r.text and "Una denegación siempre gana al rol" in r.text and "name='c.fiscal'" in r.text, paso(r))
        datos.update({"o.proyectos.crear": "si", "o.catalogo.ver": "si", "o.tareas.crear": "no", "c.fiscal": "mostrar"})
        r = ana.post(NUEVO, dict(datos, paso=5))
        resumen_final = principal(r.text)
        b.ok("Paso 5: el resumen muestra persona, identidad, perfil, departamento, responsable y equipos",
             r.status == 200 and paso(r).startswith("5") and all(x in resumen_final for x in ("Félix Ríos", felix, "Trabajador", "Producción", "Hugo Leal", "Ventas Norte")), resumen_final[:400])
        b.ok("Paso 5: explica lo que podrá hacer y ofrece invitar (recomendado) o activar directamente", "Qué podrá hacer" in resumen_final and "Invitar con un enlace de un solo uso" in resumen_final and "Activar directamente" in resumen_final, resumen_final[-500:])
        b.ok("Paso 5: dice que la contraseña la elige esa persona, y tampoco aquí se pide", "Con él elige su contraseña" in resumen_final and "type=password" not in r.text, resumen_final[-500:])
        r = ana.post(NUEVO, dict(datos, paso=2))
        b.ok("Se puede volver atrás sin perder lo escrito", r.status == 200 and paso(r).startswith("2") and "value='Félix'" in r.text and "name='o.proyectos.crear' value='si'" in r.text and "name='o.tareas.crear' value='no'" in r.text, paso(r))
        b.ok("Recorrer los pasos no crea nada hasta pulsar «Crear usuario»", len(c.estado()["org"]["users"]) == total and c.usuario(felix) is None)
        r = carlos.post(NUEVO, dict(datos, crear=1))
        b.ok("Un comercial no puede usar el asistente de alta", r.status == 403 and c.usuario(felix) is None and carlos.get(NUEVO).status == 403, r.status)
        r = ana.post(NUEVO, dict(datos, crear=1, modo="invitar"))
        b.estado("Al pulsar «Crear usuario» el asistente crea a la persona", r, 303)
        pagina = seguir(c, r)
        enlace = enlace_invitacion(pagina)
        u = c.usuario(felix)
        b.ok("La persona creada con el asistente queda pendiente y con su enlace de invitación", bool(u) and u["status"] == "pending" and bool(enlace), u)
        b.ok("Se guardan sus datos, su rol y su responsable", bool(u) and (u["name"], u["surname"], u["title"], u["phone"], u["start"], u["role"], u["manager"]) == ("Félix", "Ríos", "Técnico de montaje", "600 111 222", "2026-02-01", "trabajador", c.ids["hugo"]), u)
        grupos = {g["name"]: g["members"] for g in c.estado()["org"]["groups"]}
        b.ok("Queda en su departamento y en su equipo", u["id"] in grupos["Producción"] and u["id"] in grupos["Ventas Norte"], grupos)
        b.ok("Se guardan sus ajustes personales: dos permisos añadidos, una denegación y un campo visible", u["custom"] == {"catalogo": {"ver": 5}, "proyectos": {"crear": 1}, "tareas": {"crear": 0}} and u["fields"] == {"fiscal": False}, (u["custom"], u["fields"]))
        c.alta_2fa(felix, enlace)
        fe = lambda ruta: c.get(ruta, who=felix).status
        b.ok("El rol Trabajador por sí solo no abre el Catálogo (la referencia de la prueba)", not k.cumple(k.exige(False, "/catalogo"), k.rol("trabajador")))
        b.ok("Al entrar, la persona tiene lo del rol (Proyectos) más su ajuste personal (Catálogo) y nada ajeno (Facturación y cobros, Contactos)",
             (fe("/proyectos"), fe("/catalogo"), fe("/cobros"), fe("/contactos")) == (200, 200, 403, 403), (fe("/proyectos"), fe("/catalogo"), fe("/cobros"), fe("/contactos")))
        filas, _, _ = efectivos(c, "ana", u["id"])
        b.ok("Sus permisos efectivos distinguen lo que viene del rol, del permiso personal y de la denegación expresa",
             filas.get(("Proyectos", "Crear"), (0, ""))[1] == "Permiso personal" and "Denegado expresamente" in filas.get(("Tareas", "Crear"), (0, ""))[1] and filas.get(("Proyectos", "Ver"), (0, ""))[1].startswith("Rol"),
             {x: filas.get(x) for x in (("Proyectos", "Crear"), ("Tareas", "Crear"), ("Proyectos", "Ver"))})
        r = ana.post(NUEVO, dict(nombre="Irene", apellidos="Cano", login=f"irene.cano@{D}", rol="marketing", crear=1, modo="activar", **{"oi.facturacion": "5"}))
        u = c.usuario(f"irene.cano@{D}")
        b.ok("El asistente también permite activar directamente, saltando los pasos opcionales", r.status == 303 and bool(u) and u["status"] == "active" and u["role"] == "marketing" and invitacion(c, u["id"]) is None, (r.status, u))
        b.contiene("y si en el paso 4 se eligió un alcance que no se aplica a nada, lo dice", visible(seguir(c, r).text), "Usuario creado.", "Sin efecto, porque falta la acción a la que se aplica: Facturación · Ve importes de.")
        r = ana.post(NUEVO, dict(nombre="Sin", login=f"sin.rol@{D}", crear=1))
        b.ok("El asistente no crea a nadie sin rol", r.status == 400 and c.usuario(f"sin.rol@{D}") is None, r.status)

        # ── búsqueda y filtros ──
        lista = lambda q: personas(ana.get(EQ + q).text)
        dire = {u["id"]: u for u in c.estado()["org"]["users"]}
        nombre = lambda u: (u["name"] + " " + u["surname"]).strip()
        por = lambda cond: sorted(nombre(u) for u in dire.values() if cond(u))
        dep = lambda g: next(x for x in c.estado()["org"]["groups"] if x["name"] == g)["members"]
        b.ok("La lista por defecto incluye a todas las personas activas y pendientes y a ninguna archivada", set(por(lambda u: u["status"] in ("active", "pending"))) <= set(lista("")) and not set(lista("")) & set(por(lambda u: u["status"] == "archived")), lista(""))
        b.contiene("El filtro de estado por defecto se llama «Sin archivar»", ana.get(EQ), "<option value='' selected>Sin archivar</option>")
        b.igual("y muestra exactamente a las personas activas, pendientes y suspendidas", sorted(lista("")), por(lambda u: u["status"] != "archived"))
        b.igual("Buscar por nombre", lista("?q=laura"), ["Laura Gil"])
        b.igual("Buscar por correo", lista("?q=gema.pons"), ["Gema Pons"])
        b.igual("Buscar por cargo", lista("?q=Contable"), ["Gema Pons"])
        b.igual("Buscar sin distinguir mayúsculas ni acentos no devuelve a otras personas", [x for x in lista("?q=OSCAR") if x != "Óscar Luna"], [])
        b.igual("Filtrar por estado: suspendidos", lista("?estado=suspendido"), ["Quique Sala"])
        b.igual("Filtrar por estado: pendientes", sorted(lista("?estado=pendiente")), por(lambda u: u["status"] == "pending"))
        b.igual("Filtrar por estado: activos", sorted(lista("?estado=activo")), por(lambda u: u["status"] == "active"))
        b.igual("Filtrar por estado: todos", sorted(lista("?estado=todos")), por(lambda u: True))
        b.igual("Filtrar por rol", sorted(lista("?rol=facturacion&estado=todos")), por(lambda u: u["role"] == "facturacion"))
        b.igual("Filtrar por un rol a medida", sorted(lista("?rol=" + c.rol_a_medida)), por(lambda u: u["role"] == c.rol_a_medida and u["status"] in ("active", "pending")))
        b.igual("Filtrar por departamento", sorted(lista(f"?dep={c.grupos['Producción']}")), sorted(nombre(dire[i]) for i in dep("Producción") if dire[i]["status"] in ("active", "pending")))
        b.igual("Combinar búsqueda, rol y departamento", lista(f"?rol=comercial&dep={c.grupos['Comercial']}&q=norte"), ["Carlos Mora"])
        r = ana.get(EQ + "?q=zzzz")
        b.ok("Una búsqueda sin resultados lo dice y ofrece quitar los filtros", personas(r.text) == [] and "Quitar filtros" in r.text, principal(r.text)[-300:])
        cifras = dict((visible(n), int(v)) for n, v in re.findall(r"<a href='/crm/ajustes/equipo\?estado=\w+'>([^<]+)<strong>(\d+)</strong>", ana.get(EQ).text))
        b.igual("Los contadores de la cabecera coinciden con el directorio",
                cifras, {"Usuarios activos": len(por(lambda u: u["status"] == "active")), "Invitaciones pendientes": len(por(lambda u: u["status"] == "pending")), "Suspendidos": len(por(lambda u: u["status"] == "suspended"))})
        b.ok("Quien no puede ver usuarios no puede usar la búsqueda de usuarios", carlos.get(EQ + "?q=ana").status == 403)

        # ── operaciones masivas ──
        m = lambda who, **campos: c.como(who).post(US, [("op", "masivo")] + [(n, v) for n, vs in campos.items() for v in (vs if isinstance(vs, list) else [vs])])
        est = lambda *quien: [c.usuario(q)["status"] for q in quien]
        b.contiene("La barra de acciones masivas exige marcar la confirmación", ana.get(EQ), "name=confirmar value=si required", "Confirmo la operación sobre todas las personas marcadas")
        r = m("ana", ids=[c.ids["javi"], c.ids["marta"]], accion="suspender")
        b.ok("Sin confirmación expresa, una operación masiva no se aplica", r.status == 400 and "Marca esta casilla para seguir" in r.text and est("javi", "marta") == ["active", "active"], (r.status, resumen(r)))
        r = m("ana", accion="suspender", confirmar="si")
        b.estado("Sin personas seleccionadas no hay operación masiva", r, 400)
        r = m("ana", ids=[c.ids["javi"]], accion="borrar", confirmar="si")
        b.ok("Solo se admiten las acciones masivas previstas", r.status == 400 and est("javi") == ["active"], r.status)
        javi_sesion = c.como("javi").get("/contactos").status
        r = m("ana", ids=[c.ids["javi"], c.ids["marta"]], accion="suspender", confirmar="si")
        b.ok("Con confirmación, se suspende a todas las personas marcadas", r.status == 303 and est("javi", "marta") == ["suspended", "suspended"], (r.status, est("javi", "marta")))
        b.contiene("El aviso dice a cuántas personas se ha aplicado", seguir(c, r), "2 personas actualizadas")
        reg = [e for e in c.registro() if e["action"] == "usuario_suspender"][-2:]
        b.ok("Cada persona afectada tiene su propio apunte en el registro", sorted(e["target"].split(" (")[0] for e in reg) == ["Javi Roca", "Marta Sanz"], reg)
        b.ok("La suspensión masiva corta la sesión de las personas afectadas", javi_sesion == 200 and c.get("/contactos", who=login("javi")).status == 403)
        r = m("ana", ids=[c.ids["javi"], c.ids["marta"], c.ids["ana"], c.ids["hugo"]], accion="archivar", confirmar="si")
        b.ok("Al archivar en bloque, la propia cuenta se omite y el resto se aplica", r.status == 303 and est("javi", "marta", "hugo", "ana") == ["archived", "archived", "archived", "active"], est("javi", "marta", "hugo", "ana"))
        b.contiene("El aviso nombra a quién se ha omitido y por qué", seguir(c, r), "Omitidas", "Ana García")
        r = m("ana", ids=[c.ids["javi"], c.ids["hugo"]], accion="reactivar", confirmar="si")
        b.ok("Reactivar en bloque deja a las personas pendientes de un enlace nuevo", r.status == 303 and est("javi", "hugo", "marta") == ["pending", "pending", "archived"], est("javi", "hugo", "marta"))
        r = m("ana", ids=[c.ids["ines"], c.ids["gema"]], accion="rol", rol="solo-lectura", confirmar="si")
        b.ok("Cambiar el rol en bloque", r.status == 303 and [c.usuario(x)["role"] for x in ("ines", "gema")] == ["solo-lectura", "solo-lectura"], r.status)
        r = m("ana", ids=[c.ids["ines"], c.ids["gema"]], accion="rol", rol="no-existe", confirmar="si")
        b.ok("Un rol inexistente no se aplica a nadie", r.status in (400, 403) and [c.usuario(x)["role"] for x in ("ines", "gema")] == ["solo-lectura", "solo-lectura"], r.status)
        r = m("ana", ids=[c.ids["ines"], c.ids["gema"]], accion="equipo", equipo=c.grupos["Ventas Sur"], confirmar="si")
        sur = dep("Ventas Sur")
        b.ok("Añadir a un equipo en bloque", r.status == 303 and c.ids["ines"] in sur and c.ids["gema"] in sur, sur)
        r = m("bruno", ids=[c.ids["ana"], c.ids["fede"]], accion="suspender", confirmar="si")
        b.ok("Un administrador no puede incluir a la propietaria en una suspensión masiva: se omite y se aplica al resto", r.status == 303 and est("ana", "fede") == ["active", "suspended"], (r.status, est("ana", "fede")))
        r = m("bruno", ids=[c.ids["ana"]], accion="suspender", confirmar="si")
        b.ok("Si no se puede aplicar a nadie, la operación masiva se rechaza", r.status == 403 and est("ana") == ["active"], r.status)
        r = m("bruno", ids=[c.ids["laura"]], accion="rol", rol="propietario", confirmar="si")
        b.ok("Un administrador no puede nombrar propietarios con una operación masiva", r.status == 403 and c.usuario("laura")["role"] == "comercial", r.status)
        r = m("carlos", ids=[c.ids["laura"]], accion="suspender", confirmar="si")
        b.ok("Un comercial no puede lanzar operaciones masivas", r.status == 403 and est("laura") == ["active"], r.status)

    # ── caducidad de la invitación (reloj de pruebas) ──
    if not hay_reloj():
        b.omitir("Una invitación caduca a los 7 días", "no hay compilador de C para el reloj de pruebas")
        return
    with Empresa(reloj=True) as c:
        ana = c.como("ana")
        r = ana.post(US, dict(op="crear", nombre="Lola", apellidos="Rey", login=f"lola.rey@{D}", rol="comercial"))
        lola, enlace = f"lola.rey@{D}", enlace_invitacion(seguir(c, r))
        c.adelantar(fechas=7 * 86400 - 120)
        r = c.get("/unirse/" + enlace, who=lola, cookie="")
        b.estado("Una invitación sigue valiendo poco antes de cumplir 7 días", r, 200)
        c.adelantar(fechas=240)
        r = c.get("/unirse/" + enlace, who=lola, cookie="")
        r2 = c.post("/unirse/" + enlace, ELEGIDA, who=lola, cookie="")
        b.ok("Pasados 7 días la invitación caduca: el enlace ya no se puede aceptar", r2.status == 404 and "ha caducado" in r2.text and c.usuario(lola)["status"] == "pending", r2.status)
        b.ok("Un enlace caducado se anuncia como no válido al abrirlo (no solo al pulsar «Aceptar»)", r.status == 404 and "Te han invitado" not in r.text, f"GET /crm/unirse/<enlace caducado> → {r.status} {resumen(r)[:120]}")
        r = ana.post(US, dict(op="revocar", id=invitacion(c, lola)["id"]))
        b.estado("Una invitación caducada ya no figura como vigente", r, 400)
        r = ana.post(US, dict(op="invitar", id=c.usuario(lola)["id"]))
        nuevo = enlace_invitacion(seguir(c, r))
        r = c.alta_2fa(lola, nuevo)
        b.ok("Con un enlace nuevo, la persona entra", r is not None and r.status == 200 and lola in c.sessions and c.usuario(lola)["status"] == "active", r and r.status)
    fotos(b)


def fotos(b):
    """Foto de usuario: quién la cambia, qué se acepta y que viaja en la copia de seguridad."""
    def cuerpo(datos, nombre="f.png", tipo="image/png"):
        return (b"--limite\r\ncontent-disposition: form-data; name=\"foto\"; filename=\"" + nombre.encode() + b"\"\r\ncontent-type: " + tipo.encode() + b"\r\n\r\n" + datos + b"\r\n--limite--\r\n",
                "multipart/form-data; boundary=limite")
    png = b"\x89PNG\r\n\x1a\n" + bytes(range(200)) * 3
    with Empresa() as c:
        ana, javi, carlos = c.como("ana"), c.como("javi"), c.como("carlos")
        jid, cid = c.ids["javi"], c.ids["carlos"]
        sube = lambda cli, ruta, datos, **kw: c.req("POST", ruta, body=cuerpo(datos, **kw)[0], ctype=cuerpo(datos, **kw)[1], who=cli.who)
        b.ok("Sin foto, la dirección de la foto no existe y la lista muestra la inicial", c.get(f"/avatar/{jid}").status == 404 and f"/crm/avatar/{jid}" not in ana.get(EQ).text)
        r = sube(ana, f"{US}/{jid}/foto", png)
        f = c.get(f"/avatar/{jid}")
        b.ok("La propietaria sube la foto de una persona y el CRM la sirve tal cual", r.status == 303 and f.status == 200 and f.raw == png and f.headers.get("content-type") == "image/png", (r.status, f.status))
        b.ok("La foto aparece en la lista de usuarios y en su ficha", f"/crm/avatar/{jid}?v=" in ana.get(EQ).text and f"/crm/avatar/{jid}?v=" in ana.get(f"{US}/{jid}").text)
        r = sube(carlos, "/cuenta/foto", png[:300])
        b.ok("Cada persona puede poner su propia foto desde «Mi cuenta»", r.status == 303 and c.get(f"/avatar/{cid}", who=login("carlos")).raw == png[:300], r.status)
        r = sube(carlos, f"{US}/{jid}/foto", png[:100])
        b.ok("pero no la de otra persona", r.status in (303, 403) and c.get(f"/avatar/{jid}").raw == png, r.status)
        r = sube(ana, f"{US}/{jid}/foto", b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>", nombre="f.svg", tipo="image/svg+xml")
        b.ok("Un archivo que no es JPEG, PNG ni WebP se rechaza aunque diga ser una imagen", c.get(f"/avatar/{jid}").raw == png and "JPEG, PNG o WebP" in seguir(c, r).text, r.status)
        r = sube(ana, f"{US}/{jid}/foto", b"\x89PNG\r\n\x1a\n" + bytes(100 * 1024))
        b.ok("Una foto de más de 100 KB se rechaza", c.get(f"/avatar/{jid}").raw == png, r.status)
        cab = c.estado()
        b.ok("Las fotos viajan en la copia de seguridad", sorted(cab.get("avatars", [])) == sorted([jid, cid]), cab.get("avatars"))
        n = Empresa(vacia=True)
        r = subprocess.run([n.exe, "restore"], input=c.copia(), cwd=n.dir, env=n.env(), capture_output=True, timeout=120)
        try:
            n.start()
            b.ok("y se recuperan al restaurarla", r.returncode == 0 and n.estado().get("avatars") == cab.get("avatars"), r.stderr.decode("utf-8", "replace")[-200:])
        finally:
            n.close()
        e = ultimo(c, "usuario_editar", target="Javi Roca") or ultimo(c, "usuario_foto")
        b.ok("Cambiar una foto queda en el registro", bool(e), e)
