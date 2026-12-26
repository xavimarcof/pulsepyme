"""Bloque 7 · Suspender, reactivar, archivar y reasignar registros."""
from marco import *


def dispositivo(c, who, op, nombre="movil-de-prueba"):
    """Registra, consulta o quita un dispositivo de avisos (como hace la página de avisos del móvil)."""
    enc = lambda n: base64.urlsafe_b64encode(bytes(n)).decode().rstrip("=")
    cuerpo = dict(op=op, topics=[True, True, True], sub=dict(endpoint="https://web.push.apple.com/" + nombre, keys=dict(auth=enc(16), p256dh=enc(65))))
    return c.req("POST", "/ajustes/iphone", body=json.dumps(cuerpo), ctype="application/json", who=who)


def ejecutar(b):
    with Empresa() as c:
        ana, bruno, carlos = c.como("ana"), c.como("bruno"), c.como("carlos")
        L, lid = login("laura"), c.ids["laura"]

        # ── preparación: Laura con sesiones, una clave de conector, un dispositivo y trabajo propio ──
        r = personales(c, "ana", "laura", [("p.mcp.ver", "5"), ("p.mcp.configurar", "5")])
        sesion1 = c.entrar(L)
        sesion2 = c.entrar(L, guardar=False)
        laura = c.como("laura")
        clave, r2 = c.clave_mcp("laura", "Conector de Laura", ["contacts"])
        r3 = dispositivo(c, L, "save")
        b.ok("Preparación: Laura tiene dos sesiones abiertas, una clave de conector y un dispositivo de avisos",
             r.status == 303 and sesion1 and sesion2 and sesion1 != sesion2 and bool(clave) and r3.status == 200 and '"active":true' in dispositivo(c, L, "status").text.replace(" ", ""), (r.status, r2.status, r3.status))
        b.ok("Preparación: la clave de conector de Laura funciona", c.mcp(clave, "tools/list")[0] == 200)
        for i in (2, 4):
            laura.post("/guardar", dict(op="oportunidad", id=i, text=f"Ampliación {i}", price="1500,00", rate=50, date=dia(30)))
        laura.post("/guardar", dict(op="nota", id=2, text="Llamada de seguimiento hecha por Laura"))
        antes = c.estado()
        fichas = lambda e=None: {x["id"]: x for x in (e or c.estado())["contacts"]}
        suyas = sorted(i for i, x in fichas(antes).items() if x["assigned"] == L)
        # Responsable de cada oportunidad según la exportación del propio CRM.
        tratos = lambda: sorted((f["Cliente"], f["Responsable"]) for f in leer_csv(ana.get("/datos/exportar/archivo?tipo=oportunidades&formato=csv").raw)[1])
        de = lambda quien: [("Andrés Molina", quien), ("Jordi Puig", quien)]
        b.ok("Preparación: Laura lleva dos clientes, un lead y dos oportunidades abiertas (la exportación la da como responsable)", suyas == [2, 4, 6] and tratos() == de(L), (suyas, tratos()))
        apuntes_laura = len([e for e in c.registro() if e["actor"] == L])

        # ── quién puede suspender ──
        r = carlos.post(US, dict(op="suspender", id=lid))
        b.ok("Un comercial no puede suspender a nadie", r.status == 403 and c.usuario("laura")["status"] == "active", r.status)
        r = ana.post(US, dict(op="suspender", id=c.ids["ana"]))
        b.ok("Nadie puede suspenderse a sí mismo", r.status == 403 and c.usuario("ana")["status"] == "active", r.status)
        r = bruno.post(US, dict(op="suspender", id=c.ids["ana"]))
        b.ok("Un administrador no puede suspender a la propietaria", r.status == 403 and c.usuario("ana")["status"] == "active", r.status)
        r = ana.post(US, dict(op="suspender", id=99999))
        b.estado("Suspender a alguien que no existe da error", r, 400)

        # ── suspender ──
        r = ana.post(US, dict(op="suspender", id=lid))
        b.ok("La propietaria suspende a una comercial", r.status == 303 and c.usuario("laura")["status"] == "suspended", (r.status, resumen(r)))
        b.contiene("El aviso explica que sus accesos quedan invalidados y que sus registros se conservan", seguir(c, r), "queda en suspenso", "invalidados", "se conservan")
        for nombre, cookie in (("su sesión abierta", sesion1), ("su otra sesión (otro dispositivo)", sesion2)):
            r = c.get("/contactos", who=L, cookie=cookie)
            b.ok(f"Al instante, {nombre} deja de valer: la cookie ya no abre nada", r.status == 403 and "Acceso suspendido" in r.text, (r.status, resumen(r)))
        r = c.post("/guardar", dict(op="alta", name="Alta tras suspensión"), who=L, cookie=sesion1)
        b.ok("Con la cookie antigua tampoco puede escribir", r.status == 403 and not any(x["name"] == "Alta tras suspensión" for x in c.estado()["contacts"]), r.status)
        r = c.get("/f/2", who=L, cookie=sesion1)
        b.ok("Ni abrir sus propias fichas por URL directa", r.status == 403, r.status)
        r = c.get("/datos/exportar/archivo?tipo=clientes&formato=csv", who=L, cookie=sesion1)
        b.ok("Ni descargar exportaciones", r.status == 403 and b"Jordi" not in r.raw, r.status)
        b.ok("No puede abrir una sesión nueva con su doble factor", c.entrar(L, guardar=False) is None)
        st, cuerpo = c.mcp(clave, "tools/list")
        b.ok("Su clave de conector (MCP) deja de valer: 401", st == 401, (st, str(cuerpo)[:120]))
        st, cuerpo = c.mcp(clave, "tools/call", {"name": "contactos", "arguments": {}})
        b.ok("Con la clave antigua no se puede leer ningún dato", st == 401 and "Jordi" not in str(cuerpo), (st, str(cuerpo)[:120]))
        e = ultimo(c, "usuario_suspender", target=L)
        b.ok("La suspensión queda en el registro: quién, a quién, antes «Activo» y qué se ha invalidado",
             bool(e) and e["actor"] == OWNER and e["before"] == "Activo" and all(x in e["after"] for x in ("Suspendido", "sesiones", "doble factor", "conectores", "dispositivos")), e)
        ahora = c.estado()
        b.ok("Suspender no borra ni cambia sus fichas: siguen asignadas a ella, con su historial, tareas y presupuestos",
             all(fichas(ahora)[i] == fichas(antes)[i] for i in suyas), [i for i in suyas if fichas(ahora)[i] != fichas(antes)[i]])
        b.igual("Suspender no toca ninguna ficha ni proyecto de la empresa", (ahora["contacts"], ahora["dashboard"]["projects"]), (antes["contacts"], antes["dashboard"]["projects"]))
        b.igual("Sus apuntes anteriores siguen en el registro de actividad", len([e for e in c.registro() if e["actor"] == L]), apuntes_laura)
        b.ok("La persona suspendida sigue en el directorio, con su rol y sus ajustes personales", (c.usuario("laura")["role"], bool(c.usuario("laura")["custom"])) == ("comercial", True))
        b.igual("Aparece en la lista de suspendidos", sorted(personas(ana.get(EQ + "?estado=suspendido").text)), ["Laura Gil", "Quique Sala"])
        r = ana.get(f"{US}/{lid}")
        b.ok("Su ficha de usuario se sigue pudiendo consultar y ofrece reactivarla", r.status == 200 and "Suspendido" in r.text and "reactivar" in r.text, r.status)
        r = ana.get("/f/2")
        b.contiene("En la ficha del cliente sigue constando la actividad que hizo", r, "Llamada de seguimiento hecha por Laura")
        b.estado("No se puede suspender dos veces", ana.post(US, dict(op="suspender", id=lid)), 400)
        r = ana.post("/guardar", dict(op="asignar", id=9, name=L))
        b.ok("No se le pueden asignar fichas nuevas mientras está suspendida", r.status == 400 and c.ficha(9)["assigned"] == "", (r.status, resumen(r)))

        # ── una persona pendiente que se suspende pierde su invitación ──
        r = ana.post(US, dict(op="crear", nombre="Rita", apellidos="Polo", login=f"rita.polo@{D}", rol="comercial"))
        rita, enlace = f"rita.polo@{D}", enlace_invitacion(seguir(c, r))
        ana.post(US, dict(op="suspender", id=c.usuario(rita)["id"]))
        r = c.post("/unirse/" + enlace, ELEGIDA, who=rita, cookie="")
        b.ok("Suspender a una persona pendiente revoca su invitación: el enlace ya no sirve", r.status in (403, 404) and c.usuario(rita)["status"] == "suspended" and invitacion(c, rita)["revoked"] > 0, r.status)

        # ── reasignar ──
        re_ = lambda who, **campos: c.como(who).post(US, [("op", "reasignar")] + [(n, v) for n, vs in campos.items() for v in (vs if isinstance(vs, list) else [vs])])
        cid = c.ids["carlos"]
        casos = [
            ("sin marcar qué registros", dict(id=lid, destino=cid)),
            ("con un tipo de registro que no existe", dict(id=lid, destino=cid, tipo="facturas")),
            ("a la misma persona", dict(id=lid, destino=lid, tipo="clientes")),
            ("a una persona suspendida", dict(id=cid, destino=lid, tipo="clientes")),
            ("a alguien que no existe", dict(id=lid, destino=99999, tipo="clientes")),
            ("desde alguien que no existe", dict(id=99999, destino=cid, tipo="clientes")),
        ]
        for nombre, campos in casos:
            b.estado(f"No se puede reasignar {nombre}", re_("ana", **campos), 400)
        r = re_("carlos", id=lid, destino=cid, tipo=["clientes", "leads", "oportunidades"])
        b.ok("Un comercial no puede reasignarse los registros de otra persona", r.status == 403 and fichas()[2]["assigned"] == L, r.status)
        b.igual("Los intentos rechazados no mueven nada", c.estado()["contacts"], antes["contacts"])
        r = re_("ana", id=lid, destino=cid, tipo="leads")
        f = fichas()
        b.ok("Reasignar solo los leads mueve solo los leads", r.status == 303 and [f[i]["assigned"] for i in (2, 4, 6)] == [L, L, login("carlos")] and tratos() == de(L), [f[i]["assigned"] for i in (2, 4, 6)])
        r = re_("ana", id=lid, destino=cid, tipo="oportunidades")
        b.ok("Reasignar solo «Oportunidades» se acepta y no mueve las fichas de cliente", r.status == 303 and [fichas()[i]["assigned"] for i in (2, 4)] == [L, L], r.status)
        e2 = ultimo(c, "registros_reasignados")
        b.ok("Reasignar «Oportunidades» pasa a la persona elegida las oportunidades abiertas de quien se va", tratos() == de(login("carlos")),
                   f"tras reasignar «oportunidades» de Laura a Carlos la exportación sigue dando como responsable a {sorted({x[1] for x in tratos()})}; apunte: {e2 and e2['after']}; aviso: «{principal(seguir(c, r).text)[110:190]}»")
        r = re_("ana", id=lid, destino=cid, tipo="clientes")
        f = fichas()
        b.ok("Reasignar los clientes pasa las fichas a la persona elegida, y con ellas sus oportunidades",
             r.status == 303 and [f[i]["assigned"] for i in (2, 4, 6)] == [login("carlos")] * 3 and tratos() == de(login("carlos")), ([f[i]["assigned"] for i in (2, 4, 6)], tratos()))
        b.ok("El aviso confirma a quién han pasado y cuántos registros se han movido de verdad", re.search(r"Reasignación a Carlos Mora[^<]*\. Se han? movido \d+ registros?\.", seguir(c, r).text), principal(seguir(c, r).text)[:300])
        quita = lambda x: {k: v for k, v in x.items() if k not in ("assigned", "history", "deals")}
        b.ok("La reasignación conserva los datos, presupuestos y tareas de cada ficha", all(quita(f[i]) == quita(fichas(antes)[i]) for i in suyas))
        b.ok("El historial de cada ficha se conserva y añade el cambio de responsable",
             all(f[i]["history"][: len(fichas(antes)[i]["history"])] == fichas(antes)[i]["history"] and "Responsable · Carlos Mora" in f[i]["history"][-1] for i in suyas), f[2]["history"][-2:])
        b.ok("No se han movido las fichas de otras personas", all(f[i]["assigned"] == fichas(antes)[i]["assigned"] for i in f if i not in suyas))
        e1, e2 = ultimo(c, "registros_reasignar", target=L), ultimo(c, "registros_reasignados")
        b.ok("La reasignación queda en el registro: de quién, qué tipos, a quién y cuántos registros", bool(e1) and "clientes" in e1["before"] and "Carlos Mora" in e1["after"] and bool(e2) and "registros" in e2["after"] and e1["actor"] == OWNER, (e1, e2))
        b.ok("La persona que recibe los registros (con alcance «solo los suyos») ya los ve y trabaja con ellos", carlos.get("/f/2").status == 200 and carlos.get("/f/6").status == 200 and "Jordi Puig" in carlos.get("/contactos").text)
        b.contiene("Las tareas pendientes de esas fichas pasan a su agenda", carlos.get("/agenda"), "Recoger fotografías del taller")
        # Proyectos y «sin asignar».
        proy = lambda: {p["title"]: p["assigned"] for p in c.estado()["dashboard"]["projects"].values() if p["title"]}
        r = re_("ana", id=c.ids["hugo"], destino=c.ids["ines"], tipo="proyectos")
        b.ok("Reasignar proyectos pasa los proyectos de una persona a otra y no toca los demás",
             r.status == 303 and proy() == {"Migración del alojamiento": login("ines"), "Plantilla de propuestas": login("ines"), "Campaña de captación de enero": login("marta")}, proy())
        b.ok("El proyecto anota el cambio de responsable en su historial", any("Responsable · Inés Vera" in l for p in c.estado()["dashboard"]["projects"].values() if p["title"] == "Migración del alojamiento" for l in p["log"]))
        r = re_("ana", id=c.ids["oscar"], destino=0, tipo=["clientes", "leads"])
        f = fichas()
        b.ok("Se pueden dejar los registros «sin asignar»", r.status == 303 and f[7]["assigned"] == "" and f[10]["assigned"] == "" and "Responsable · Sin asignar" in f[7]["history"][-1], (f[7]["assigned"], f[10]["assigned"]))
        # Hace falta poder asignar en toda la empresa, no solo «Usuarios · Asignar».
        personales(c, "ana", "carla", [("p.usuarios.ver", "5"), ("p.usuarios.asignar", "5"), ("p.contactos.asignar", "3")])
        r = re_("carla", id=cid, destino=c.ids["carla"], tipo="clientes")
        b.ok("Quien puede reasignar usuarios pero solo asigna contactos de su equipo no puede reasignar clientes de toda la empresa", r.status == 403 and fichas()[1]["assigned"] == login("carlos"), (r.status, resumen(r)))
        personales(c, "ana", "carla", [])

        # ── reactivar ──
        r = carlos.post(US, dict(op="reactivar", id=lid))
        b.ok("Un comercial no puede reactivar a nadie", r.status == 403 and c.usuario("laura")["status"] == "suspended", r.status)
        b.estado("No se puede reactivar a quien está activo", ana.post(US, dict(op="reactivar", id=cid)), 400)
        semilla_vieja = c.seeds[L]
        r = ana.post(US, dict(op="reactivar", id=lid))
        pagina = seguir(c, r)
        enlace = enlace_invitacion(pagina)
        b.ok("Al reactivar, la persona queda pendiente y se genera un enlace nuevo de un solo uso", r.status == 303 and c.usuario("laura")["status"] == "pending" and bool(enlace) and invitacion(c, lid)["kind"] == "restablecer", (r.status, c.usuario("laura")["status"]))
        b.contiene("El aviso dice que tendrá que vincular de nuevo su aplicación", pagina, "vincular de nuevo su aplicación")
        e = ultimo(c, "usuario_reactivar", target=L)
        b.ok("La reactivación queda en el registro (de Suspendido a Pendiente)", bool(e) and e["before"] == "Suspendido" and "Pendiente" in e["after"], e)
        r = c.get("/contactos", who=L, cookie=sesion1)
        b.ok("Reactivar no resucita las sesiones antiguas", r.status == 303 and r.location == "/unirse", (r.status, r.location))
        b.ok("Reactivar no resucita la clave de conector", c.mcp(clave, "tools/list")[0] == 401)
        b.ok("Antes de abrir el enlace, su contraseña de antes no pasa del primer paso", c.con_clave(L) is None)
        r = c.con_codigo(L, totp(semilla_vieja, c.ahora()))
        b.ok("…y el doble factor antiguo no abre sesión", "set-cookie" not in r.headers, r.status)
        c.sessions.pop(L, None)
        r = c.alta_2fa(L, enlace)
        b.ok("La persona abre su enlace y vuelve a estar activa", r is not None and r.status == 200 and c.usuario("laura")["status"] == "active", r and r.status)
        b.ok("Vincula de nuevo su aplicación (semilla distinta) y entra", L in c.sessions and c.seeds[L] != semilla_vieja, r and r.status)
        b.ok("Vuelve a pasar el primer paso con la contraseña que ha elegido", c.con_clave(L) is not None)
        r = c.con_codigo(L, totp(semilla_vieja, c.ahora()))
        b.ok("Su aplicación autenticadora anterior quedó desvinculada: el código antiguo no vale", r.status == 401 and "set-cookie" not in r.headers, r.status)
        b.ok("Vuelve con su mismo rol y sus ajustes personales", (c.usuario("laura")["role"], c.usuario("laura")["custom"]) == ("comercial", antes["org"]["users"][[u["id"] for u in antes["org"]["users"]].index(lid)]["custom"]))
        b.ok("Sus registros se reasignaron mientras tanto: ya no ve las fichas que pasaron a otra persona", laura.get("/f/2").status == 404 and laura.get("/contactos").status == 200)
        b.ok("Su dispositivo de avisos quedó retirado", '"active":false' in dispositivo(c, L, "status").text.replace(" ", ""), dispositivo(c, L, "status").text[:100])
        b.ok("Su clave de conector antigua sigue sin valer tras volver", c.mcp(clave, "tools/list")[0] == 401)
        r = laura.get("/ajustes/mcp")
        b.ok("En su página de conectores ya no figura la clave antigua entre las conexiones activas", r.status == 200 and "<h2>Conector de Laura</h2>" not in r.text and "Conexiones activas · 0" in r.text, r.status)

        # ── archivar ──
        O, oid = login("oscar"), c.ids["oscar"]
        sesion = c.entrar(O)
        antes = c.estado()
        r = carlos.post(US, dict(op="archivar", id=oid))
        b.ok("Un comercial no puede archivar a nadie", r.status == 403 and c.usuario("oscar")["status"] == "active", r.status)
        r = ana.post(US, dict(op="archivar", id=oid))
        b.ok("La propietaria archiva a una persona", r.status == 303 and c.usuario("oscar")["status"] == "archived", r.status)
        r = c.get("/contactos", who=O, cookie=sesion)
        b.ok("Al archivar, su sesión deja de valer al instante", r.status == 403, r.status)
        b.ok("Una persona archivada no puede abrir sesión", c.entrar(O, guardar=False) is None)
        ahora = c.estado()
        b.igual("Archivar no borra ni cambia fichas ni proyectos", (ahora["contacts"], ahora["dashboard"]["projects"]), (antes["contacts"], antes["dashboard"]["projects"]))
        b.ok("La persona archivada sale de la lista habitual y aparece al filtrar por archivados", "Óscar Luna" not in personas(ana.get(EQ).text) and personas(ana.get(EQ + "?estado=archivado").text) == ["Óscar Luna"])
        e = ultimo(c, "usuario_archivar", target=O)
        b.ok("El archivado queda en el registro", bool(e) and e["before"] == "Activo" and "Archivado" in e["after"], e)
        r = ana.post(US, dict(op="crear", nombre="Óscar", apellidos="Luna", login=O, rol="comercial", modo="activar"))
        b.ok("No se puede volver a dar de alta la identidad de una persona archivada: hay que reactivarla", r.status == 400 and "reactívala" in r.text, (r.status, resumen(r)))
        r = ana.post(US, dict(op="archivar", id=c.ids["quique"]))
        b.ok("Una persona suspendida se puede archivar", r.status == 303 and c.usuario("quique")["status"] == "archived", r.status)
        r = ana.post(US, dict(op="reactivar", id=oid))
        b.ok("Una persona archivada se puede reactivar: queda pendiente con un enlace nuevo", r.status == 303 and c.usuario("oscar")["status"] == "pending" and bool(enlace_invitacion(seguir(c, r))), r.status)
        b.ok("Tras reactivarla conserva su rol a medida", c.usuario("oscar")["role"] == c.rol_a_medida)
        # Un rol con personas suspendidas sigue «en uso»: no se puede archivar por debajo de ellas.
        ana.post(US, dict(op="suspender", id=oid))
        r = ana.post(EQ + "/roles", dict(op="rol_archivar", id=c.rol_a_medida))
        b.ok("Un rol no se puede archivar mientras lo tenga alguna persona, aunque esté suspendida (así nadie se reactiva con un rol archivado)",
             r.status == 400 and not next(x for x in c.estado()["org"]["roles"] if x["id"] == c.rol_a_medida)["archived"], (r.status, resumen(r)))
