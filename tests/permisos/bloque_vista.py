"""Bloque 10 · Vista previa «Ver como»: enseña el CRM como otro perfil, en solo lectura,
sin iniciar sesión como esa persona, y queda registrada."""
from marco import *
from bloque_accesos import concreta, foto

VP = "/vista-previa"


def ejecutar(b):
    k = Catalogo()
    with Empresa() as c:
        ana, carlos, bruno = c.como("ana"), c.como("carlos"), c.como("bruno")
        C, cid = login("carlos"), c.ids["carlos"]
        ana.post("/guardar", dict(op="perfil", id=1, notes="NOTA-RESERVADA-DE-PRUEBA"))
        ana.get("/cuenta"), carlos.get("/cuenta")
        sesion = c.sessions[OWNER]
        visto_antes = c.usuario("carlos")["last_seen"]
        accesos_antes = len([e for e in c.registro() if e["action"] == "acceso" and e["actor"] == C])

        # ── entrar en la vista previa ──
        b.contiene("La lista de usuarios ofrece «Ver como» junto a cada persona", ana.get(EQ), f"name=ver value='u{cid}'", "Ver como")
        r = ana.post(VP, dict(ver=f"u{cid}"))
        galleta = r.headers.get("set-cookie", "")
        b.ok("La propietaria activa la vista previa de un comercial", r.status == 303 and f"pul_vista=u{cid}" in galleta, (r.status, galleta))
        b.ok("La marca de vista previa es una cookie segura y temporal (HttpOnly, Secure, SameSite=Strict, 30 minutos)", all(x in galleta for x in ("HttpOnly", "Secure", "SameSite=Strict", "Max-Age=1800")), galleta)
        e = ultimo(c, "vista_previa")
        b.ok("La vista previa queda en el registro: quién mira, como quién y que es de solo lectura", bool(e) and e["actor"] == OWNER and "Carlos Mora" in e["target"] and "Solo lectura" in e["after"] and "Comercial" in e["after"] and e["origin"] == "interfaz", e)
        como = sesion + f"; pul_vista=u{cid}"
        ver = lambda ruta, galleta=None: c.get(ruta, who=OWNER, cookie=galleta or como)

        # ── se ve lo que ve esa persona ──
        r = ver("/contactos")
        b.ok("En vista previa se ve el CRM como esa persona: sus contactos y no los ajenos", r.status == 200 and "Marta Ferrer" in r.text and "Jordi Puig" not in r.text and "Sergio Campos" not in r.text, r.status)
        b.contiene("Una franja avisa de que es una vista previa, de quién, y de que no se puede guardar, enviar ni descargar", r, "Vista previa · ves el CRM como <b>Carlos Mora</b>", "No se puede guardar, enviar ni descargar nada", "Salir de la vista previa")
        # El nivel de ayuda es de quien mira: en la vista previa no se ofrece cambiarlo.
        b.igual("El menú es el de esa persona, no el de la propietaria", menu(r.text), menu(carlos.get("/contactos").text) - {"/crm/nivel"})
        b.ok("Las pantallas que esa persona no tiene, tampoco se abren en su vista previa (Equipo y permisos, facturación, centro de mando)", [ver(x).status for x in (EQ, "/cobros", "/mando", "/ajustes/empresa")] == [403] * 4)
        b.ok("Las fichas que esa persona no ve, tampoco se ven en su vista previa", ver("/f/2").status == 404 and ver("/f/1").status == 200)
        rutas = [concreta(ruta) for post, ruta, need in k.reglas if not post and need[0] != "open" and ruta not in ("/crm/chat",) and not ruta.endswith("/registro")
                 and not any(a in ("descargar", "exportar") for _, a in need[1]) and "/datos/" not in ruta and "/ajustes/iphone" not in ruta
                 # Su dirección secreta no la ve nadie más.
                 and ruta != "/crm/agenda/calendario"]
        difieren = [x for x in rutas if (ver(x).status == 200) != (carlos.get(x).status == 200)]
        b.ok(f"En las {len(rutas)} pantallas de consulta, la vista previa abre exactamente las que abre esa persona", not difieren, difieren)
        gid = c.ids["gema"]
        r = ana.post(VP, dict(ver=f"u{gid}"), cookie=como)
        b.ok("Desde una vista previa se puede pasar a la de otra persona", r.status == 303 and f"pul_vista=u{gid}" in r.headers.get("set-cookie", ""), r.status)
        r1, r2 = ver("/f/1", sesion + f"; pul_vista=u{gid}"), ana.get("/f/1")
        b.ok("La vista previa respeta los campos ocultos del perfil (Contabilidad no ve las notas internas)", r1.status == 200 and "NOTA-RESERVADA-DE-PRUEBA" not in r1.text and "NOTA-RESERVADA-DE-PRUEBA" in r2.text, r1.status)
        oid = c.ids["oscar"]
        ana.post(VP, dict(ver=f"u{oid}"))
        r1 = ver("/f/10", sesion + f"; pul_vista=u{oid}")
        b.ok("…y los importes ocultos (el rol a medida sin importes no ve el total del presupuesto)", r1.status == 200 and "786,50" not in r1.text and "786,50" in ana.get("/f/10").text, r1.status)

        # ── no es una sesión de esa persona ──
        b.igual("La vista previa no abre ninguna sesión a nombre de esa persona", len([e for e in c.registro() if e["action"] == "acceso" and e["actor"] == C]), accesos_antes)
        r = ana.get(EQ + "/seguridad")
        b.ok("En «Sesiones abiertas» esa persona sigue con su única sesión real", len(re.findall(rf"name='id' value='{cid}'><input type=hidden name='sesion'", r.text)) == 1, r.status)
        b.igual("No cambia su «último acceso»", c.usuario("carlos")["last_seen"], visto_antes)
        b.ok("La sesión real de esa persona no se ve afectada", carlos.get("/contactos").status == 200 and "Vista previa" not in carlos.get("/contactos").text)
        b.ok("Con la cookie de vista previa pero la identidad de esa persona no se obtiene nada", c.get("/contactos", who=C, cookie=como).status == 303)
        b.ok("En vista previa no se muestran la cuenta, el asistente ni los avisos del móvil de esa persona", [ver(x).status for x in ("/cuenta", "/chat", "/ajustes/iphone")] == [403] * 3)

        # ── solo lectura ──
        antes = foto(c)
        cuerpo = dict(op="alta", id=1, name="Alta en vista previa", nombre="Vista", login=f"vista@{D}", rol="comercial", modo="activar", text="x", confirm="yes")
        libres = ("/crm/vista-previa", "/crm/apariencia", "/crm/salir")
        fallos = []
        for post, ruta, need in k.reglas:
            if post and ruta not in libres and ruta not in ("/crm/acceso", "/crm/unirse/*"):
                r = c.post(concreta(ruta), cuerpo, who=OWNER, cookie=como)
                if r.status != 403:
                    fallos.append((ruta, r.status))
        n = len([1 for post, ruta, _ in k.reglas if post and ruta not in libres and ruta not in ("/crm/acceso", "/crm/unirse/*")])
        b.ok(f"En vista previa se rechazan las {n} rutas de escritura (todas menos salir de la vista, el aspecto y cerrar sesión)", not fallos, fallos)
        intentos = [
            ("crear un lead (algo que tanto la propietaria como el comercial pueden hacer)", "/guardar", dict(op="alta", name="Alta en vista previa")),
            ("añadir una nota a una ficha visible", "/guardar", dict(op="nota", id=1, text="Nota en vista previa")),
            ("dar de alta un usuario", US, dict(op="crear", nombre="Vista", login=f"vista@{D}", rol="comercial", modo="activar")),
            ("cambiar un rol", US, dict(op="rol", id=c.ids["nora"], rol="administrador")),
            ("editar la propia cuenta", "/cuenta", dict(op="editar", nombre="Cambiada")),
            ("cerrar las sesiones de alguien", US, dict(op="sesiones", id=cid)),
            ("registrar un cobro", "/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=0, op="pay", amount="10,00")),
            ("preguntar al asistente", "/chat", dict(id=0, q="Suspende a Laura")),
        ]
        for nombre, ruta, campos in intentos:
            r = c.post(ruta, campos, who=OWNER, cookie=como)
            b.estado(f"En vista previa no se puede {nombre}", r, 403)
        fallos = []
        for post, ruta, need in k.reglas:
            if not post and any(a in ("descargar", "exportar") for _, a in need[1]):
                r = ver(concreta(ruta))
                if r.status != 403:
                    fallos.append((ruta, r.status))
        b.ok("En vista previa no se descarga ni se exporta nada (PDF, contratos, adjuntos, CSV, exportaciones)", not fallos, fallos)
        b.ok("En vista previa no se abre ni se descarga el registro de actividad", ver(EQ + "/registro", sesion + f"; pul_vista=u{c.ids['bruno']}").status == 403 and ver(EQ, sesion + f"; pul_vista=u{c.ids['bruno']}").status == 200)
        b.igual("Nada de lo intentado en vista previa ha cambiado los datos", foto(c), antes)
        e = ultimo(c, "acceso_denegado")
        b.ok("Los intentos de escritura en vista previa quedan registrados a nombre de quien miraba, no de la persona mirada", bool(e) and e["actor"] == OWNER, e)
        b.ok("Mientras tanto, la misma sesión sin la marca de vista previa sigue funcionando con normalidad (otra pestaña o navegador)", ana.get(EQ).status == 200 and "Vista previa ·" not in ana.get(EQ).text)

        # ── salir ──
        r = c.post(VP, {}, who=OWNER, cookie=como)
        b.ok("«Salir de la vista previa» borra la marca y vuelve a Equipo y permisos", r.status == 303 and "pul_vista=;" in r.headers.get("set-cookie", "") and "Max-Age=0" in r.headers.get("set-cookie", ""), (r.status, r.headers.get("set-cookie")))
        r = ana.post("/guardar", dict(op="alta", name="Alta tras salir de la vista"))
        b.ok("Al salir, la propietaria vuelve a poder escribir", r.status == 303 and any(x["name"] == "Alta tras salir de la vista" for x in c.estado()["contacts"]), r.status)

        # ── vista previa de un rol ──
        r = ana.post(VP, dict(ver="r.solo-lectura"))
        b.ok("También se puede ver el CRM como un rol, sin elegir persona", r.status == 303 and "pul_vista=r.solo-lectura" in r.headers.get("set-cookie", ""), r.status)
        rol = sesion + "; pul_vista=r.solo-lectura"
        r = ver("/contactos", rol)
        b.ok("La franja indica el perfil y la vista es de solo lectura", r.status == 200 and "Perfil Solo lectura" in r.text and c.post("/guardar", dict(op="alta", name="x"), who=OWNER, cookie=rol).status == 403, r.status)
        b.ok("Con el rol «Solo lectura» se abren sus pantallas y no Equipo y permisos", ver(EQ, rol).status == 403 and ver("/tablero", rol).status == 200)
        e = ultimo(c, "vista_previa")
        b.ok("La vista previa de un rol también queda registrada", bool(e) and "Solo lectura" in e["target"] + e["after"], e)

        # ── quién puede usarla ──
        n_antes = len([e for e in c.registro() if e["action"] == "vista_previa"])
        for nombre, cli, valor in (
            ("Un comercial no puede ver el CRM como la propietaria", carlos, "u1"), ("Un comercial no puede ver el CRM como otro comercial", carlos, f"u{c.ids['laura']}"),
            ("Un comercial no puede ver el CRM como un rol", carlos, "r.administrador"), ("Quien solo tiene lectura no puede usar la vista previa", c.como("nora"), f"u{cid}"),
            ("Una directora comercial (sin acceso a usuarios) no puede usar la vista previa", c.como("carla"), f"u{cid}"),
            ("Nadie puede «verse como» sí mismo", ana, "u1"), ("No hay vista previa de una persona que no existe", ana, "u99999"), ("No hay vista previa de un rol que no existe", ana, "r.no-existe"),
            ("Un valor que no es ni persona ni rol se rechaza", ana, "x1"), ("Un valor con caracteres extraños se rechaza", ana, "u5;pul_vista=u1"),
        ):
            r = cli.post(VP, dict(ver=valor))
            b.ok(nombre, r.status == 403 and "pul_vista=" + valor not in r.headers.get("set-cookie", ""), (r.status, r.headers.get("set-cookie")))
        b.igual("Los intentos rechazados no figuran como vistas previas", len([e for e in c.registro() if e["action"] == "vista_previa"]), n_antes)
        # Falsificar la cookie no sirve: se valida en cada petición contra la persona real.
        falsa = c.sessions[C] + "; pul_vista=u1"
        r1, r2 = c.get(EQ, who=C, cookie=falsa), c.get("/contactos", who=C, cookie=falsa)
        b.ok("Un comercial que se fabrica la cookie de vista previa de la propietaria no gana nada: sigue viendo lo suyo", r1.status == 403 and r2.status == 200 and "Jordi Puig" not in r2.text and "Vista previa ·" not in r2.text, (r1.status, r2.status))
        falsa = c.sessions[C] + "; pul_vista=r.administrador"
        b.ok("…ni con la de un rol con más permisos", c.get(EQ, who=C, cookie=falsa).status == 403 and c.get("/cobros", who=C, cookie=falsa).status == 403)
        r = bruno.post(VP, dict(ver=f"u{cid}"))
        b.ok("Un administrador sí puede ver el CRM como un comercial", r.status == 303 and f"pul_vista=u{cid}" in r.headers.get("set-cookie", ""), r.status)
        personales(c, "ana", "bruno", [("p.facturacion.aprobar", "0")])
        for nombre, valor in (("como una persona con más permisos que él (Facturación)", f"u{c.ids['fede']}"), ("como la propietaria", "u1"), ("como el rol Propietario", "r.propietario"), ("como el rol Facturación", "r.facturacion")):
            r = bruno.post(VP, dict(ver=valor))
            b.ok(f"Un administrador con un permiso retirado no puede ver el CRM {nombre}", r.status == 403, r.status)
        galleta_b = c.sessions[login("bruno")] + "; pul_vista=u1"
        r = c.get("/cobros", who=login("bruno"), cookie=galleta_b)
        b.ok("…y si se fabrica la cookie, sigue con sus propios permisos (sin vista previa)", r.status == 200 and "Vista previa ·" not in r.text, r.status)
        r = bruno.post(VP, dict(ver="r.comercial"))
        b.ok("…pero sí como un perfil con menos permisos", r.status == 303, r.status)
