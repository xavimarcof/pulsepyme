"""Bloque 8 · Sesiones y seguridad: sesiones remotas, restablecer acceso, verificación con
doble factor en operaciones críticas, protección del propietario y límites del administrador."""
from marco import *

SEG = EQ + "/seguridad"
ROLES = EQ + "/roles"


def abiertas(pagina, uid):
    """Identificadores de las sesiones de una persona que enseña una página."""
    return re.findall(rf"name='id' value='{uid}'><input type=hidden name='sesion' value='([^']+)'", pagina)


def viva(c, who, cookie):
    return c.get("/cuenta", who=who, cookie=cookie).status == 200


def ejecutar(b):
    k = Catalogo()
    with Empresa() as c:
        ana, bruno, carlos = c.como("ana"), c.como("bruno"), c.como("carlos")
        L, lid, aid, bid = login("laura"), c.ids["laura"], c.ids["ana"], c.ids["bruno"]
        rol = lambda quien: c.usuario(quien)["role"]

        # ── ver y cerrar sesiones ──
        s1, s2 = c.entrar(L), c.entrar(L, guardar=False)
        ana.get("/cuenta")
        r = ana.get(SEG)
        suyas = abiertas(r.text, lid)
        b.ok("La página de seguridad lista las sesiones abiertas de cada persona", r.status == 200 and len(suyas) == 2 and len(abiertas(r.text, aid)) == 1 and "esta sesión" in r.text, (r.status, suyas))
        secretos = [x.split("=", 1)[1] for x in (s1, s2, c.sessions[OWNER])]
        b.ok("La página no enseña las cookies de sesión: cada sesión tiene un identificador distinto", not any(x in r.text for x in secretos) and not any(x in " ".join(secretos) for x in suyas))
        b.ok("La ficha de la persona también lista sus sesiones", sorted(abiertas(ana.get(f"{US}/{lid}").text, lid)) == sorted(suyas))
        b.estado("Un comercial no puede abrir la página de seguridad", carlos.get(SEG), 403)
        r = carlos.post(US, dict(op="sesiones", id=lid))
        b.ok("Un comercial no puede cerrar las sesiones de otra persona", r.status == 403 and viva(c, L, s1) and viva(c, L, s2), r.status)
        r = ana.post(US, dict(op="sesion", id=lid, sesion=""))
        b.estado("Cerrar una sesión sin identificador da error", r, 400)
        r = ana.post(SEG, dict(op="sesion", id=lid, sesion=suyas[0]))
        vivas = [viva(c, L, s1), viva(c, L, s2)]
        b.ok("La propietaria cierra a distancia una sesión concreta: esa cookie deja de valer y la otra sigue", r.status == 303 and sorted(vivas) == [False, True], (r.status, vivas))
        muerta, activa = (s1, s2) if vivas[1] else (s2, s1)
        r = c.get("/contactos", who=L, cookie=muerta)
        b.ok("Con la sesión cerrada, se le vuelve a pedir el doble factor", r.status == 303 and r.location == "/acceso", (r.status, r.location))
        r = c.post("/guardar", dict(op="alta", name="Alta con sesión cerrada"), who=L, cookie=muerta)
        b.ok("Con la sesión cerrada no se puede escribir", r.status == 401 and not any(x["name"] == "Alta con sesión cerrada" for x in c.estado()["contacts"]), r.status)
        e = ultimo(c, "sesiones_cerrar", target=L)
        b.ok("El cierre queda en el registro («Una sesión»)", bool(e) and e["actor"] == OWNER and e["after"] == "Una sesión", e)
        s3 = c.entrar(L, guardar=False)
        r = ana.post(US, dict(op="sesiones", id=lid))
        b.ok("La propietaria cierra a distancia todas las sesiones de una persona", r.status == 303 and not viva(c, L, activa) and not viva(c, L, s3), r.status)
        e = ultimo(c, "sesiones_cerrar", target=L)
        b.ok("El cierre total queda en el registro («Todas sus sesiones»)", bool(e) and e["after"] == "Todas sus sesiones", e)
        b.ok("Cerrar sesiones no suspende: la persona sigue activa y puede volver a entrar con su doble factor", c.usuario("laura")["status"] == "active" and c.entrar(L) is not None)
        # Cada persona gestiona las suyas desde «Mi cuenta».
        s4 = c.entrar(L, guardar=False)
        laura = c.como("laura")
        r = laura.get("/cuenta")
        mias = re.findall(r"name='sesion' value='([^']+)'", r.text)
        b.ok("Cada persona ve sus sesiones abiertas en «Mi cuenta»", r.status == 200 and len(mias) == 2 and "esta sesión" in r.text, mias)
        sesion_ana = abiertas(ana.get(SEG).text, aid)[0]
        r = laura.post("/cuenta", dict(op="sesion", id=aid, sesion=sesion_ana))
        b.ok("Desde «Mi cuenta» no se puede cerrar la sesión de otra persona, aunque se conozca su identificador", viva(c, OWNER, c.sessions[OWNER]), r.status)
        r = laura.post("/cuenta", dict(op="sesiones", id=aid))
        b.ok("«Cerrar todas mis sesiones» cierra las propias y nunca las de otra persona, aunque se cambie el identificador",
             r.status == 303 and viva(c, OWNER, c.sessions[OWNER]) and not viva(c, L, s4) and not viva(c, L, c.sessions[L]), r.status)
        c.sessions.pop(L, None)
        r = laura.post("/cuenta", dict(op="rol", rol="administrador"))
        b.ok("«Mi cuenta» solo admite editar los datos propios y cerrar sesiones: no cambia roles", r.status == 403 and rol("laura") == "comercial", r.status)
        cookie = c.entrar(L, guardar=False)
        r = c.post("/salir", {}, who=L, cookie=cookie)
        b.ok("Al salir, la cookie deja de valer (y con ella el resto de sesiones de esa persona)", r.status in (200, 303) and not viva(c, L, cookie) and not viva(c, L, c.sessions[L]), r.status)
        c.sessions.pop(L, None)

        # ── restablecer el acceso ──
        clave_ok = personales(c, "ana", "laura", [("p.mcp.ver", "5"), ("p.mcp.configurar", "5")]).status == 303
        clave, _ = c.clave_mcp("laura", "Conector de Laura", ["contacts"])
        sesion = c.sessions[L]
        vieja = c.seeds[L]
        r = carlos.post(US, dict(op="acceso", id=lid))
        b.ok("Un comercial no puede restablecer el acceso de nadie", r.status == 403 and c.usuario("laura")["status"] == "active", r.status)
        r = ana.post(US, dict(op="acceso", id=aid))
        b.ok("Nadie restablece su propio acceso desde aquí", r.status == 403 and c.usuario("ana")["status"] == "active", r.status)
        r = ana.post(US, dict(op="acceso", id=c.ids["quique"]))
        b.estado("No se restablece el acceso de una persona suspendida: primero hay que reactivarla", r, 400)
        r = ana.post(US, dict(op="acceso", id=lid))
        pagina = seguir(c, r)
        enlace = enlace_invitacion(pagina)
        b.ok("La propietaria restablece el acceso de una persona: queda pendiente con un enlace nuevo de un solo uso",
             clave_ok and bool(clave) and r.status == 303 and c.usuario("laura")["status"] == "pending" and bool(enlace) and invitacion(c, lid)["kind"] == "restablecer", (r.status, c.usuario("laura")["status"]))
        b.contiene("El aviso deja claro que la contraseña la elige esa persona: no hay ninguna que comunicar", pagina, "con él elegirá su contraseña")
        b.ok("El restablecimiento cierra sus sesiones y revoca sus conectores", not viva(c, L, sesion) and c.mcp(clave, "tools/list")[0] == 401)
        b.igual("El enlace de restablecimiento tampoco se guarda en claro", en_disco(c, enlace), [])
        e = ultimo(c, "acceso_restablecer", target=L)
        b.ok("El restablecimiento queda en el registro sin el enlace", bool(e) and e["actor"] == OWNER and "Olvidadas" in e["after"] and enlace not in json.dumps(c.registro()), e)
        r = c.post("/unirse/" + enlace, ELEGIDA, who=f"pablo.nieto@{D}", cookie="")
        b.ok("El enlace de restablecimiento no le sirve a otra persona", r.status == 404 and c.usuario("laura")["status"] == "pending", r.status)
        r = c.post("/unirse/" + enlace, {"clave": acceso.CLAVE, "clave2": acceso.CLAVE, "code": totp(vieja, c.ahora())}, who=L, cookie="")
        b.ok("Al abrir el enlace, su aplicación anterior ya no vale: tiene que vincularla de nuevo", r.status == 200 and "id=seed>" in r.text and "set-cookie" not in r.headers and c.usuario("laura")["status"] == "pending", r.status)
        c.sessions.pop(L, None)
        r = c.alta_2fa(L, enlace)
        r2 = c.con_codigo(L, totp(vieja, c.ahora()))
        b.ok("…y después tampoco abre sesión con ella", c.usuario("laura")["status"] == "active" and r2.status == 401 and "set-cookie" not in r2.headers, r2.status)
        b.ok("Vincula una aplicación nueva y entra con su mismo rol", r is not None and L in c.sessions and c.seeds[L] != vieja and rol("laura") == "comercial" and laura.get("/contactos").status == 200)

        # ── protección del propietario ──
        r = ana.post(US, dict(op="rol", id=aid, rol="administrador"))
        b.ok("La propietaria no puede cambiarse el rol a sí misma (no se queda la empresa sin propietario)", r.status == 403 and rol("ana") == "propietario", r.status)
        for op in ("suspender", "archivar"):
            r = ana.post(US, dict(op=op, id=aid))
            b.ok(f"La propietaria no puede {op} su propia cuenta", r.status == 403 and c.usuario("ana")["status"] == "active", r.status)
        r = ana.post(US, [("op", "masivo"), ("ids", aid), ("accion", "archivar"), ("confirmar", "si")])
        b.ok("Tampoco con una operación masiva", r.status == 403 and c.usuario("ana")["status"] == "active", r.status)
        olga = f"olga.prat@{D}"
        r = ana.post(US, dict(op="crear", nombre="Olga", apellidos="Prat", login=olga, rol="propietario", modo="activar"))
        oid = (c.usuario(olga) or {}).get("id")
        b.ok("Una propietaria puede nombrar a otra propietaria", r.status == 303 and rol(olga) == "propietario", r.status)
        c.alta_2fa(olga)
        ol = c.como(olga)
        intentos = [
            ("cambiarle el rol", dict(op="rol", id=aid, rol="comercial")),
            ("suspenderla", dict(op="suspender", id=aid)),
            ("archivarla", dict(op="archivar", id=aid)),
            ("restablecer su acceso", dict(op="acceso", id=aid)),
            ("copiarle los permisos de otra persona", dict(op="duplicar", id=aid, origen=c.ids["nora"])),
        ]
        for nombre, campos in intentos:
            r = ol.post(US, campos)
            u = c.usuario("ana")
            b.ok(f"Ni siquiera otra propietaria puede {nombre} a la propietaria de la instalación", r.status == 403 and (u["role"], u["status"]) == ("propietario", "active"), (r.status, resumen(r)))
        r = ol.post(US, [("op", "masivo"), ("ids", aid), ("accion", "suspender"), ("confirmar", "si")])
        b.ok("Tampoco suspenderla con una operación masiva", r.status == 403 and c.usuario("ana")["status"] == "active", r.status)
        b.ok("La propietaria de la instalación sigue entrando con normalidad", ana.get(EQ).status == 200)
        r = ol.post(US, dict(op="rol", id=oid, rol="comercial"))
        b.ok("Una propietaria no puede retirarse a sí misma el rol", r.status == 403 and rol(olga) == "propietario", r.status)

        # ── el administrador y los propietarios ──
        cookie_ana = c.sessions[OWNER]
        sesion_ana = abiertas(ana.get(SEG).text, aid)[0]
        intentos = [
            ("editar sus datos", dict(op="editar", id=aid, nombre="Cambiada")),
            ("cambiarle el rol", dict(op="rol", id=aid, rol="comercial")),
            ("ponerle permisos personales", dict(op="permisos", id=aid, **{"p.facturacion.ver": "0"})),
            ("copiarle los permisos de otra persona", dict(op="duplicar", id=aid, origen=c.ids["nora"])),
            ("suspenderla", dict(op="suspender", id=aid)),
            ("archivarla", dict(op="archivar", id=aid)),
            ("restablecer sus credenciales", dict(op="acceso", id=aid)),
            ("cerrar todas sus sesiones", dict(op="sesiones", id=aid)),
            ("cerrar una de sus sesiones", dict(op="sesion", id=aid, sesion=sesion_ana)),
        ]
        antes = c.usuario("ana")
        for nombre, campos in intentos:
            r = bruno.post(US, campos)
            b.ok(f"Un administrador no puede tocar a la propietaria: {nombre}", r.status == 403 and c.usuario("ana") == antes and viva(c, OWNER, cookie_ana), (r.status, resumen(r)))
        r = bruno.post(f"{US}/{aid}", [("convertido", "1"), ("p.facturacion.ver", "0")])
        b.ok("Tampoco desde el formulario de ajustes personales de su ficha", r.status == 403 and c.usuario("ana") == antes, r.status)
        r = bruno.post(US, [("op", "masivo"), ("ids", aid), ("ids", oid), ("accion", "rol"), ("rol", "comercial"), ("confirmar", "si")])
        b.ok("Ni degradar a las propietarias con una operación masiva", r.status == 403 and rol("ana") == rol(olga) == "propietario", r.status)
        r = bruno.post(US, dict(op="suspender", id=oid))
        b.ok("Un administrador tampoco puede suspender a otra propietaria", r.status == 403 and c.usuario(olga)["status"] == "active", r.status)
        e = ultimo(c, "suspender", result="denegado", actor=login("bruno"))
        b.ok("Los intentos rechazados quedan en el registro como denegados, con quién lo intentó, sobre quién y el motivo", bool(e) and "Olga Prat" in e["target"] and "propietario" in e["result"], e)
        # Hacerse propietario o nombrar propietarios.
        intentos = [
            ("cambiándose el rol", US, dict(op="rol", id=bid, rol="propietario")),
            ("copiándose los permisos de la propietaria", US, dict(op="duplicar", id=bid, origen=aid)),
            ("con una operación masiva sobre sí mismo", US, [("op", "masivo"), ("ids", bid), ("accion", "rol"), ("rol", "propietario"), ("confirmar", "si")]),
            ("desde «Mi cuenta»", "/cuenta", dict(op="rol", id=bid, rol="propietario")),
            ("editando sus datos con un campo de rol", "/cuenta", dict(op="editar", nombre="Bruno", apellidos="Vidal", rol="propietario", role="propietario")),
        ]
        for nombre, ruta, campos in intentos:
            r = bruno.post(ruta, campos)
            b.ok(f"Un administrador no puede hacerse propietario {nombre}", rol("bruno") == "administrador" and (r.status == 403 or ruta == "/cuenta"), (r.status, resumen(r)))
        r = bruno.post(US, dict(op="permisos", id=bid, **{"p.copias.ver": "5"}))
        b.ok("Un administrador no puede cambiarse sus propios permisos personales", r.status == 403 and not c.usuario("bruno")["custom"], r.status)
        nid = c.ids["nora"]
        intentos = [
            ("cambiando el rol de otra persona", US, dict(op="rol", id=nid, rol="propietario")),
            ("copiando a otra persona los permisos de la propietaria", US, dict(op="duplicar", id=nid, origen=aid)),
            ("dando de alta a alguien como propietario", US, dict(op="crear", nombre="Testaferro", login=f"testaferro@{D}", rol="propietario", modo="activar")),
            ("con el asistente de alta", US + "/nuevo", dict(nombre="Testaferro", login=f"testaferro@{D}", rol="propietario", crear=1, modo="activar")),
        ]
        for nombre, ruta, campos in intentos:
            r = bruno.post(ruta, campos)
            b.ok(f"Un administrador no puede nombrar propietarios {nombre}", r.status == 403 and rol("nora") == "solo-lectura" and c.usuario(f"testaferro@{D}") is None, (r.status, resumen(r)))
        r = bruno.post(f"{ROLES}/propietario", [("op", "rol_guardar"), ("id", "propietario"), ("convertido", "1"), ("nombre", "Propietario"), ("p.contactos.ver", "5")])
        b.ok("Un administrador no puede modificar el rol Propietario", r.status in (400, 403) and celdas_rol(c, "propietario") == k.rol("propietario"), r.status)
        # Lo que sí puede hacer.
        r = bruno.post(US, dict(op="rol", id=nid, rol="comercial"))
        b.ok("Un administrador sí gestiona al resto: cambia el rol de una persona", r.status == 303 and rol("nora") == "comercial", r.status)
        r = bruno.post(US, dict(op="crear", nombre="Sara", apellidos="Gil", login=f"sara.gil@{D}", rol="administrador", modo="activar"))
        b.ok("Un administrador puede dar de alta a otro administrador (no concede más de lo que tiene)", r.status == 303 and rol(f"sara.gil@{D}") == "administrador", r.status)
        # Invitación de una propietaria pendiente.
        r = ana.post(US, dict(op="crear", nombre="Petra", apellidos="Lago", login=f"petra.lago@{D}", rol="propietario"))
        petra = f"petra.lago@{D}"
        enlace = enlace_invitacion(seguir(c, r))
        r = bruno.post(US, dict(op="invitar", id=c.usuario(petra)["id"]))
        b.ok("Un administrador no puede generar un enlace nuevo para una propietaria pendiente", r.status == 403, r.status)
        r = bruno.post(SEG, dict(op="revocar", id=invitacion(c, petra)["id"]))
        b.ok("Un administrador no puede revocar la invitación de una propietaria", r.status == 403 and not invitacion(c, petra)["revoked"],
                   f"bruno (administrador) POST /crm/ajustes/equipo/seguridad op=revocar&id=<invitación de la propietaria pendiente> → {r.status}; invitación revocada: {bool(invitacion(c, petra)['revoked'])}")

        # ── el administrador no concede lo que no tiene ──
        r = personales(c, "ana", "bruno", [("p.facturacion.aprobar", "0"), ("c.notas", "ocultar")])
        b.ok("Preparación: la propietaria retira al administrador «Facturación · Aprobar» y le oculta las notas internas", r.status == 303 and c.usuario("bruno")["custom"] == {"facturacion": {"aprobar": 0}}, c.usuario("bruno")["custom"])
        gid = c.ids["gema"]
        ines, iid = c.usuario("ines"), c.ids["ines"]
        intentos = [
            ("un permiso personal que él no tiene", US, dict(op="permisos", id=iid, **{"p.facturacion.ver": "5", "p.facturacion.importes": "5", "p.facturacion.aprobar": "5", "c.notas": "ocultar"})),
            ("un rol que incluye lo que él no tiene (Facturación)", US, dict(op="rol", id=iid, rol="facturacion")),
            ("los permisos de otra persona que tiene más que él", US, dict(op="duplicar", id=iid, origen=c.ids["fede"])),
            ("un alta con un rol que incluye lo que él no tiene", US, dict(op="crear", nombre="Nuevo", login=f"nuevo.fact@{D}", rol="facturacion", modo="activar")),
            ("ver un campo que él tiene oculto (notas internas)", US, dict(op="permisos", id=iid, **{"c.notas": "mostrar"})),
        ]
        for nombre, ruta, campos in intentos:
            r = bruno.post(ruta, campos)
            b.ok(f"El administrador no puede conceder a otra persona {nombre}", r.status == 403 and c.usuario("ines") == ines and c.usuario(f"nuevo.fact@{D}") is None, (r.status, resumen(r)))
        b.contiene("El rechazo explica el motivo y nombra el permiso que falta", bruno.post(US, dict(op="rol", id=iid, rol="facturacion")), "No puedes conceder permisos que tú no tienes", "Facturación")
        r = bruno.post(US, dict(op="permisos", id=bid))
        b.ok("El administrador no puede quitarse la restricción que le ha puesto la propietaria", r.status == 403 and c.usuario("bruno")["custom"] == {"facturacion": {"aprobar": 0}}, r.status)
        r = bruno.post(f"{US}/{bid}", [("convertido", "1")])
        b.ok("Tampoco desde el formulario de su propia ficha", r.status == 403 and c.usuario("bruno")["custom"] == {"facturacion": {"aprobar": 0}}, r.status)
        for nombre, campos in (("suspender", dict(op="suspender", id=c.ids["fede"])), ("cambiar el rol", dict(op="rol", id=c.ids["fede"], rol="solo-lectura")), ("restablecer el acceso", dict(op="acceso", id=c.ids["fede"]))):
            r = bruno.post(US, campos)
            b.ok(f"El administrador no puede {nombre} a una persona con más permisos que él", r.status == 403 and (c.usuario("fede")["status"], rol("fede")) == ("active", "facturacion"), (r.status, resumen(r)))
        r = bruno.post(f"{ROLES}/{c.rol_a_medida}", [("op", "rol_guardar"), ("id", c.rol_a_medida), ("convertido", "1"), ("nombre", "Comercial sin importes"), ("p.contactos.ver", "5"), ("p.facturacion.ver", "5"), ("p.facturacion.importes", "5"), ("p.facturacion.aprobar", "5")])
        b.ok("No puede añadir a un rol un permiso que él no tiene", r.status == 403 and ("facturacion", "aprobar") not in celdas_rol(c, c.rol_a_medida), r.status)
        r = bruno.post(f"{ROLES}/facturacion", [("op", "rol_guardar"), ("id", "facturacion"), ("convertido", "1"), ("nombre", "Facturación"), ("p.contactos.ver", "5")])
        b.ok("No puede modificar un rol que tiene más permisos que él", r.status == 403 and celdas_rol(c, "facturacion") == k.rol("facturacion"), r.status)
        r = bruno.post(f"{ROLES}/administrador", [("op", "rol_guardar"), ("id", "administrador"), ("convertido", "1"), ("nombre", "Administrador"), ("p.contactos.ver", "5")])
        b.ok("No puede cambiar los permisos de su propio rol", r.status == 403 and celdas_rol(c, "administrador") == k.rol("administrador"), r.status)
        r = bruno.post(ROLES, dict(op="rol_duplicar", id="facturacion", nombre="Facturación bis"))
        copia = rol_por_nombre(c, "Facturación bis")
        b.ok("Si duplica un rol con más permisos, la copia nace recortada a lo que él puede delegar", r.status == 303 and bool(copia) and "aprobar" not in copia["cells"].get("facturacion", {}) and "notas" in copia["hidden"], copia and copia["cells"].get("facturacion"))
        r = bruno.post(ROLES, dict(op="rol_crear", base="propietario", nombre="Casi propietario"))
        copia = rol_por_nombre(c, "Casi propietario")
        b.ok("Una copia del rol Propietario hecha por un administrador tampoco lleva lo que él no tiene", r.status == 303 and bool(copia) and "aprobar" not in copia["cells"].get("facturacion", {}) and not copia["system"], copia and copia["cells"].get("facturacion"))
        personales(c, "ana", "bruno", [])

        # ── nadie se eleva gestionando roles o usuarios ──
        r = ana.post(ROLES, dict(op="rol_crear", base="solo-lectura", nombre="Gestora de accesos"))
        gestor = rol_por_nombre(c, "Gestora de accesos")["id"]
        propias = [("p.contactos.ver", "5"), ("p.leads.ver", "5"), ("p.usuarios.ver", "5"), ("p.usuarios.asignar", "5"), ("p.usuarios.crear", "5"), ("p.usuarios.archivar", "5"), ("p.roles.ver", "5"), ("p.roles.editar", "5"), ("p.roles.crear", "5"), ("p.seguridad.ver", "5"), ("p.seguridad.configurar", "5")]
        ana.post(f"{ROLES}/{gestor}", [("op", "rol_guardar"), ("id", gestor), ("convertido", "1"), ("nombre", "Gestora de accesos")] + propias)
        ana.post(US, dict(op="rol", id=nid, rol=gestor))
        nora = c.como("nora")
        b.ok("Preparación: una persona con un rol a medida que gestiona usuarios y roles pero no factura", nora.get(EQ).status == 200 and nora.get(ROLES).status == 200 and nora.get("/cobros").status == 403)
        celdas = celdas_rol(c, gestor)
        r = nora.post(f"{ROLES}/{gestor}", [("op", "rol_guardar"), ("id", gestor), ("convertido", "1"), ("nombre", "Gestora de accesos")] + propias + [("p.facturacion.ver", "5"), ("p.cobros.ver", "5")])
        b.ok("No puede ampliar su propio rol", r.status == 403 and celdas_rol(c, gestor) == celdas and nora.get("/cobros").status == 403, (r.status, resumen(r)))
        r = nora.post(f"{ROLES}/{c.rol_a_medida}", [("op", "rol_guardar"), ("id", c.rol_a_medida), ("convertido", "1"), ("nombre", "Comercial sin importes"), ("p.contactos.ver", "5")])
        b.ok("No puede modificar un rol que tiene permisos que ella no tiene", r.status == 403, (r.status, resumen(r)))
        for nombre, campos in (
            ("darse a sí misma el rol Administrador", dict(op="rol", id=nid, rol="administrador")),
            ("darse permisos personales", dict(op="permisos", id=nid, **{"p.facturacion.ver": "5"})),
            ("copiarse los permisos del administrador", dict(op="duplicar", id=nid, origen=bid)),
        ):
            r = nora.post(US, campos)
            b.ok(f"No puede {nombre}", r.status == 403 and rol("nora") == gestor and not c.usuario("nora")["custom"], (r.status, resumen(r)))
        for nombre, campos, quien in (
            ("dar a otra persona el rol Administrador", dict(op="rol", id=c.ids["javi"], rol="administrador"), "javi"),
            ("dar a otra persona permisos que ella no tiene", dict(op="permisos", id=c.ids["javi"], **{"p.facturacion.ver": "5", "p.facturacion.importes": "5"}), "javi"),
            ("dar de alta a un cómplice como administrador", dict(op="crear", nombre="Cómplice", login=f"complice@{D}", rol="administrador", modo="activar"), None),
            ("gestionar a quien tiene más permisos que ella (suspender al administrador)", dict(op="suspender", id=bid), "bruno"),
            ("cerrar las sesiones del administrador", dict(op="sesiones", id=bid), "bruno"),
        ):
            previo = c.usuario(quien) if quien else None
            r = nora.post(US, campos)
            b.ok(f"No puede {nombre}", r.status == 403 and (c.usuario(quien) == previo if quien else c.usuario(f"complice@{D}") is None), (r.status, resumen(r)))
        r = nora.post(ROLES, dict(op="rol_duplicar", id="administrador", nombre="Mi administrador"))
        copia = rol_por_nombre(c, "Mi administrador")
        b.ok("Si duplica el rol Administrador, la copia solo lleva lo que ella ya tiene", r.status == 303 and bool(copia) and {(m, a) for m, f in copia["cells"].items() for a in f} <= set(celdas), copia and sorted(copia["cells"]))

    # ── verificación con doble factor (necesita el reloj de pruebas) ──
    if not hay_reloj():
        for nombre in ("Las operaciones críticas piden un código cuando la última verificación tiene más de 10 minutos", "Cinco códigos fallidos bloquean cinco minutos", "La sesión caduca a los 30 minutos de inactividad y a las 8 horas"):
            b.omitir(nombre, "no hay compilador de C para el reloj de pruebas")
        return
    with Empresa(reloj=True) as c:
        ana, bruno = c.como("ana"), c.como("bruno")
        nid, lid = c.ids["nora"], c.ids["laura"]
        r = ana.post(US, dict(op="rol", id=nid, rol="comercial"))
        b.ok("Con la verificación reciente (menos de 10 minutos desde el doble factor), una operación crítica no vuelve a pedir código", r.status == 303 and c.usuario("nora")["role"] == "comercial", r.status)
        ana.post(US, dict(op="rol", id=nid, rol="solo-lectura"))
        ana.post(EQ + "/roles", dict(op="rol_crear", base="solo-lectura", nombre="Rol de prueba"))
        rid = rol_por_nombre(c, "Rol de prueba")["id"]
        ana.post("/chat", {"id": 0, "q": "Crea un comercial llamado Víctor Sanz con el correo victor.sanz@demo.example"})
        pendientes = [x for x in c.estado()["org"]["requests"] if x.get("status", "pendiente") in ("pendiente", "pending", "")]
        solicitud = pendientes[-1]["id"] if pendientes else None
        c.adelantar(sesiones=601)
        b.ok("Pasados 10 minutos la sesión sigue abierta para el trabajo normal", ana.get(EQ).status == 200 and ana.post(US, dict(op="editar", id=nid, nombre="Nora", apellidos="Díaz", cargo="Asesora")).status == 303)
        nuevo = f"admin.nuevo@{D}"
        criticas = [
            ("cambiar el rol de una persona", US, dict(op="rol", id=nid, rol="comercial"), lambda: c.usuario("nora")["role"]),
            ("cambiar los permisos personales de una persona", US, dict(op="permisos", id=nid, **{"p.facturacion.ver": "5"}), lambda: c.usuario("nora")["custom"]),
            ("cambiar los permisos personales desde el formulario de la ficha", f"{US}/{nid}", {"permisos": "1", "o.cobros.ver": "si"}, lambda: c.usuario("nora")["custom"]),
            ("copiar los permisos de otra persona", US, dict(op="duplicar", id=nid, origen=lid), lambda: (c.usuario("nora")["role"], c.usuario("nora")["custom"])),
            ("guardar la matriz de un rol", f"{EQ}/roles/{rid}", [("op", "rol_guardar"), ("id", rid), ("convertido", "1"), ("nombre", "Rol de prueba"), ("p.contactos.ver", "5"), ("p.leads.ver", "5")], lambda: celdas_rol(c, rid)),
            ("devolver un rol a sus valores de fábrica", f"{EQ}/roles", dict(op="rol_fabrica", id="comercial"), lambda: len(c.registro())),
            ("restablecer el acceso de una persona", US, dict(op="acceso", id=lid), lambda: c.usuario("laura")["status"]),
            ("dar de alta a un administrador", US, dict(op="crear", nombre="Admin", apellidos="Nuevo", login=nuevo, rol="administrador", modo="activar"), lambda: bool(c.usuario(nuevo))),
            ("dar de alta a alguien con permisos personales", US + "/nuevo", {"nombre": "Con", "apellidos": "Ajustes", "login": f"con.ajustes@{D}", "rol": "comercial", "o.facturacion.ver": "si", "crear": "1", "modo": "activar"}, lambda: (c.usuario(f"con.ajustes@{D}") or {}).get("custom")),
        ]
        if solicitud:
            criticas.append(("aprobar un cambio preparado por el asistente de IA", US, dict(op="aprobar", id=solicitud), lambda: bool(c.usuario(f"victor.sanz@{D}"))))
        else:
            b.ok("Preparación: el asistente deja una solicitud pendiente para comprobar su aprobación", False, c.estado()["org"]["requests"][-2:])
        for nombre, ruta, campos, estado in criticas:
            campos = list(campos.items()) if isinstance(campos, dict) else list(campos)
            antes = estado()
            r = ana.post(ruta, campos)
            b.ok(f"Sin verificación reciente, {nombre} pide el código y no aplica nada", r.status == 200 and "Confirma que eres tú" in r.text and estado() == antes, (r.status, resumen(r)))
            f = forms(r.text)[0] if r.status == 200 and forms(r.text) else None
            r = ana.post(ruta, campos + [("codigo", c.codigo_malo("ana"))])
            b.ok(f"… con un código erróneo, {nombre} no se aplica", r.status == 200 and "El código no es válido" in r.text and estado() == antes, (r.status, resumen(r)))
            # El código correcto se envía con el formulario de la propia pantalla de verificación.
            if f:
                r = ana.post(f["action"], [(n, v) for n, v in f["data"] if n != "codigo"] + [("codigo", c.codigo("ana"))])
            b.ok(f"… con el código correcto en la pantalla de verificación, {nombre} se aplica tal como se pidió", bool(f) and r.status == 303 and estado() != antes, (r.status, resumen(r), f and f["action"]))
            c.adelantar(sesiones=601)
        f = forms(ana.post(f"{US}/{lid}", {"permisos": "1", "oi.presupuestos": "5"}).text)[0]
        r = ana.post(f["action"], [(n, v) for n, v in f["data"] if n != "codigo"] + [("codigo", c.codigo("ana"))])
        b.contiene("Lo que no se guarda como se pide se dice también después de pedir el código", visible(seguir(c, r).text), "Permisos actualizados.", "Solo llega a «solo los suyos», como «Presupuestos · Ver»: Presupuestos · Importes.")
        # Si se deja a medias en la pantalla del código, su nota se va con ella.
        for que, camino, campos in (("unos permisos", f"{US}/{lid}", {"permisos": "1", "oi.presupuestos": "5"}), ("un rol", f"{EQ}/roles/{rid}", {"nombre": "Rol de prueba", "a.contactos.editar": "on"})):
            c.adelantar(sesiones=601)
            r = ana.post(camino, campos)
            sigue = visible(seguir(c, ana.post(US, dict(op="editar", id=nid, nombre="Nora", apellidos="Díaz", cargo="Asesora"))).text)
            b.ok(f"Al abandonar {que} en la pantalla del código, su nota no sale en el aviso de lo siguiente", "Confirma que eres tú" in r.text and "Datos guardados." in sigue and not any(x in sigue for x in ("Solo llega a", "Se ha añadido")), (r.status, sigue[:600]))
            f = forms(r.text)[0]
            r = ana.post(f["action"], [(n, v) for n, v in f["data"] if n != "codigo"] + [("codigo", c.codigo("ana"))])
            b.contiene(f"y si se vuelve a ella y se confirma, el aviso de {que} la lleva", visible(seguir(c, r).text), "Solo llega a" if que == "unos permisos" else "Se ha añadido «Ver»")
        c.adelantar(sesiones=601)
        usado = c.codigo("ana")
        r = ana.post(US, dict(op="rol", id=nid, rol="solo-lectura", codigo=usado))
        c.adelantar(sesiones=601)
        r2 = ana.post(US, dict(op="rol", id=nid, rol="comercial", codigo=usado))
        b.ok("Un código ya usado no vale por segunda vez", r.status == 303 and r2.status == 200 and "ya se ha usado" in r2.text and c.usuario("nora")["role"] == "solo-lectura", (r.status, r2.status))
        r = ana.post(US, dict(op="rol", id=nid, rol="comercial", codigo="12345"))
        b.ok("Un código que no tiene seis cifras no vale", r.status == 200 and c.usuario("nora")["role"] == "solo-lectura", r.status)
        r = ana.post(US, dict(op="rol", id=nid, rol="comercial", codigo=c.codigo("ana")))
        r2 = ana.post(US, dict(op="rol", id=nid, rol="solo-lectura"))
        b.ok("Tras verificar con un código, las operaciones críticas siguientes no lo vuelven a pedir durante 10 minutos", r.status == 303 and r2.status == 303 and c.usuario("nora")["role"] == "solo-lectura", (r.status, r2.status))
        c.adelantar(sesiones=601)
        r = ana.post(US, dict(op="suspender", id=nid))
        b.nota("Suspender y archivar no piden código aunque la verificación sea antigua (no están entre las operaciones críticas): " + ("comprobado, se aplican sin código" if r.status == 303 else f"respuesta {r.status}"))
        ana.post(US, dict(op="reactivar", id=nid))
        # Clave de conector con permisos de administración.
        clave, r = c.clave_mcp("ana", "Conector de administración", ["team_read"])
        b.ok("Sin verificación reciente, crear una clave de conector con permisos de administración exige el código", clave is None and r.status == 400 and "código" in r.text, (r.status, resumen(r)))
        clave, r = c.clave_mcp("ana", "Conector de administración", ["team_read"], codigo=c.codigo_malo("ana"))
        b.ok("… con un código erróneo no se crea", clave is None, r.status)
        clave, r = c.clave_mcp("ana", "Conector de administración", ["team_read"], codigo=c.codigo("ana"))
        b.ok("… con el código correcto se crea", bool(clave), (r.status, resumen(r)))
        # Bloqueo por intentos.
        c.sessions.pop(login("bruno"), None)
        bruno.get(EQ)
        c.adelantar(sesiones=601)
        for _ in range(5):
            bruno.post(US, dict(op="rol", id=nid, rol="comercial", codigo=c.codigo_malo("bruno")))
        r = bruno.post(US, dict(op="rol", id=nid, rol="comercial", codigo=c.codigo("bruno")))
        b.ok("Tras cinco códigos erróneos, ni el código correcto vale durante cinco minutos", r.status == 200 and c.usuario("nora")["role"] == "solo-lectura", (r.status, c.usuario("nora")["role"]))
        c.adelantar(sesiones=301)
        r = bruno.post(US, dict(op="rol", id=nid, rol="comercial", codigo=c.codigo("bruno")))
        b.ok("Pasados los cinco minutos, el código correcto vuelve a valer", r.status == 303 and c.usuario("nora")["role"] == "comercial", r.status)

        # ── acceso con doble factor ──
        J = login("javi")
        c.sessions.pop(J, None)
        bueno = c.codigo("javi")
        r = c.post("/acceso", {"code": bueno}, who=J, cookie="")
        b.ok("Con el código correcto y sin la contraseña no se abre sesión", r.status == 401 and "set-cookie" not in r.headers, r.status)
        r = c.con_codigo(J, bueno, clave=acceso.CLAVE + "x")
        b.ok("Con el código correcto y otra contraseña, tampoco", r.status == 401 and "set-cookie" not in r.headers, r.status)
        r = c.post("/acceso", {"action": "entrar", "correo": J, "clave": acceso.CLAVE}, who=J, cookie="")
        b.ok("Con la contraseña correcta no se entra todavía: se pide el código", r.status == 200 and "Código de verificación" in r.text and "set-cookie" not in r.headers, r.status)
        r = c.con_codigo(J, c.codigo_malo("javi"))
        b.ok("Con un código erróneo no se abre sesión", r.status == 401 and "set-cookie" not in r.headers, r.status)
        r = c.con_codigo(J, bueno)
        cookie = acceso.sesion(r)
        b.ok("Con la contraseña y el código correctos se abre sesión, y las cookies son seguras (HttpOnly, Secure, SameSite)", bool(cookie) and all(x in linea.lower() for linea in r.headers["set-cookie"].split("\n") for x in ("httponly", "secure", "samesite=strict", "path=/crm;")), r.headers.get("set-cookie", "")[:300])
        r = c.con_codigo(J, bueno)
        b.ok("El mismo código no abre una segunda sesión", "set-cookie" not in r.headers, r.status)
        r = c.get("/contactos", who=login("marta"), cookie=cookie or "")
        b.ok("La cookie de una persona no sirve con la identidad de otra", r.status == 303 and r.location == "/acceso", (r.status, r.location))
        G = login("gema")
        antes_del_fallo = c.con_clave(G)
        for _ in range(5):
            c.post("/acceso", {"ticket": antes_del_fallo, "code": c.codigo_malo("gema")}, who=G, cookie="")
        r = c.post("/acceso", {"ticket": antes_del_fallo, "code": c.codigo("gema")}, who=G, cookie="")
        b.ok("Cinco fallos seguidos bloquean el acceso cinco minutos, incluso con el código correcto", r.status == 429 and "set-cookie" not in r.headers, r.status)
        r = c.post("/acceso", {"action": "entrar", "correo": G, "clave": acceso.CLAVE}, who=G, cookie="")
        b.ok("…y también con la contraseña correcta: volver a empezar no se salta la pausa", r.status == 429 and acceso.pase(r.text) is None, r.status)
        time.sleep(1.4)  # se anota un segundo después de contestar
        e = ultimo(c, "acceso_fallido", actor=G)
        b.ok("El bloqueo queda en el registro de actividad", bool(e) and "bloqueado" in e["result"], e)
        c.adelantar(sesiones=301)
        r = c.con_codigo(G, c.codigo("gema"))
        b.ok("Pasados cinco minutos, vuelve a entrar con su contraseña y su código", "set-cookie" in r.headers, r.status)

        # ── caducidad de la sesión ──
        cookie = c.entrar(J, guardar=False)
        c.adelantar(sesiones=1700)
        vive = viva(c, J, cookie)
        c.adelantar(sesiones=1700)
        b.ok("La sesión se mantiene mientras hay actividad (dos tramos de 28 minutos con una visita entre medias)", vive and viva(c, J, cookie))
        c.adelantar(sesiones=1801)
        r = c.get("/contactos", who=J, cookie=cookie)
        b.ok("Tras 30 minutos de inactividad la sesión caduca y se vuelve a pedir el doble factor", r.status == 303 and r.location == "/acceso", (r.status, r.location))
        cookie = c.entrar(J, guardar=False)
        vivas = []
        for _ in range(18):
            c.adelantar(sesiones=1680)
            vivas.append(viva(c, J, cookie))
        b.ok("Aunque haya actividad continua, la sesión caduca a las 8 horas (viva a las 7 h 56 min, caducada a las 8 h 24 min)", all(vivas[:17]) and not vivas[17], vivas)
