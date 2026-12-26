"""Bloque 12 · Conector remoto (MCP): cada clave actúa con los permisos de su titular, las
herramientas de administración hay que marcarlas y confirmarlas con el segundo factor, y los
cambios de usuarios solo se PREPARAN (los aprueba una persona en el CRM)."""
from marco import *

MCP = "/ajustes/mcp"
# Permisos de conector que no son de administración (los que ya existían).
HABITUALES = ["agents", "cancel_task", "contacts", "create", "draft", "finance", "follow", "history", "metrics", "payments",
              "products", "project_edit", "projects", "quotes", "reschedule", "results", "run_agents", "tasks"]
ADMIN = ["team_read", "team_prepare"]
DE_SIEMPRE = ["agenda", "agregar_tarea_proyecto", "alta", "buscar", "cancelar_seguimiento", "catalogo", "condiciones", "desde_catalogo", "ejecutar_agente",
              "estado_agente", "facturacion", "ficha", "informe", "linea", "linea_catalogo", "listar_agentes", "listar_cobros", "listar_proyectos", "listar_seguimientos",
              "listar_vencimientos", "mover_proyecto", "nota", "presupuesto", "presupuestos", "reprogramar_seguimiento", "resultado_agente", "tarea"]
EQUIPO = ["equipo_permisos", "equipo_preparar_cambio", "equipo_usuarios"]
TODA = 5


def exigido(p, alc):
    """Permiso del CRM que debe tener el titular para cada herramienta del conector
    (`p(módulo, acción)` → lo tiene; `alc(módulo, acción)` → su alcance)."""
    return {
        "informe": p("informes", "ver"),
        "buscar": p("contactos", "ver") or p("leads", "ver"),
        "ficha": p("contactos", "ver") or p("leads", "ver"),
        "listar_proyectos": p("proyectos", "ver"),
        "mover_proyecto": p("proyectos", "editar"),
        "agregar_tarea_proyecto": p("proyectos", "ver") and p("tareas", "crear"),
        "agenda": p("agenda", "ver") and p("seguimientos", "ver"),
        "listar_seguimientos": p("seguimientos", "ver"),
        "listar_vencimientos": p("vencimientos", "ver") and p("cobros", "ver") and p("cobros", "importes"),
        "listar_cobros": p("cobros", "ver") and p("cobros", "importes"),
        "catalogo": p("catalogo", "ver") and p("tarifas", "ver"),
        "presupuestos": p("presupuestos", "ver") and p("presupuestos", "importes"),
        "facturacion": alc("facturacion", "ver") == TODA and p("facturacion", "importes") and p("informes", "ver"),
        "listar_agentes": p("agentes", "ver"),
        "estado_agente": p("agentes", "ver"),
        "resultado_agente": p("agentes", "ver") and p("agentes", "informes"),
        "ejecutar_agente": p("agentes", "ejecutar"),
        "alta": p("leads", "crear"),
        "nota": p("contactos", "editar") or p("leads", "editar"),
        "tarea": p("seguimientos", "crear"),
        "reprogramar_seguimiento": p("seguimientos", "editar"),
        "cancelar_seguimiento": p("seguimientos", "eliminar"),
        "presupuesto": p("presupuestos", "crear"),
        "desde_catalogo": p("presupuestos", "crear") and p("tarifas", "ver"),
        "linea": p("presupuestos", "editar"),
        "linea_catalogo": p("presupuestos", "editar") and p("tarifas", "ver"),
        "condiciones": p("presupuestos", "editar"),
    }


def ejecutar(b):
    with Empresa() as c:
        ana, bruno, carlos = c.como("ana"), c.como("bruno"), c.como("carlos")
        ids = c.ids
        zocalo = c.dir + "/mcp.sock"
        directorio = lambda: json.dumps([{k: v for k, v in u.items() if k != "last_seen"} for u in c.estado()["org"]["users"]], sort_keys=True)
        solicitudes = lambda: c.estado()["org"]["requests"]
        solicitud = lambda sid: next((x for x in solicitudes() if x["id"] == sid), None)
        mias = lambda who: sorted(x["id"] for x in c.estado()["contacts"] if x.get("assigned") == login(who))
        denegados = lambda: len([e for e in c.registro() if e["action"] == "acceso_denegado" and e["origin"] == "mcp"])

        def esperadas(who):
            """Herramientas de siempre que le corresponden a una persona por su rol (según el directorio)."""
            cel = celdas_rol(c, c.usuario(who)["role"])
            tabla = exigido(lambda m, a: cel.get((m, a), 0) > 0, lambda m, a: cel.get((m, a), 0))
            return sorted(t for t, vale in tabla.items() if vale)

        # ── A. la propietaria: sus conectores de siempre ──
        r = c.post(MCP, [("op", "create"), ("label", "Claude de Ana")] + [(p, "on") for p in HABITUALES], who=OWNER)
        m = re.search(r"value='(mos_[^']+)'", r.text)
        ka = m[1] if m else None
        b.ok("La propietaria crea un conector y la clave se le enseña en ese momento", r.status == 200 and bool(ka), r.status)
        b.ok("La clave solo se enseña una vez y no se guarda en claro (ni en los datos ni en la copia de seguridad)", ka not in ana.get(MCP).text and en_disco(c, ka) == [] and ka.encode() not in c.copia(), en_disco(c, ka))
        e = ultimo(c, "conector")
        b.ok("Crear un conector queda en el registro, sin la clave", bool(e) and e["actor"] == OWNER and "Claude de Ana" in e["target"] and "mos_" not in json.dumps(e), e)
        b.igual("La clave de la propietaria conserva las 23 herramientas de siempre", c.herramientas(ka), DE_SIEMPRE)
        b.ok("Por defecto no tiene ninguna herramienta de administración del equipo", not [t for t in c.herramientas(ka) if t.startswith("equipo")])
        antes = directorio()
        vistos = [c.usar(ka, "equipo_usuarios"), c.usar(ka, "equipo_permisos", id=ids["carlos"]), c.usar(ka, "equipo_preparar_cambio", titulo="Suspender", pasos=[dict(op="suspender", id=ids["laura"])])]
        b.ok("Aunque las llame por su nombre, las herramientas de equipo no están disponibles sin haberlas marcado", all(v == (False, "Herramienta no disponible") for v in vistos) and directorio() == antes and not solicitudes(), vistos)
        okk, inf = c.usar(ka, "informe")
        okb, todos = c.usar(ka, "buscar", q="")
        b.ok("Con la clave de la propietaria se sigue consultando toda la empresa", okk and okb and inf["clientes"] == 3 and len(todos) == 10, (inf, len(todos) if okb else todos))
        okf, fich = c.usar(ka, "ficha", id=2)
        b.ok("Y abre cualquier ficha", okf and fich["nombre"] == "Jordi Puig", fich)
        est, ini = c.mcp(ka, "initialize", {"protocolVersion": "2025-03-26", "capabilities": {}, "clientInfo": {"name": "prueba", "version": "1"}})
        b.ok("El saludo del protocolo (initialize) sigue funcionando", est == 200 and ini["result"]["serverInfo"]["name"] == "Talleres Demo CRM", ini)
        kl, r = c.clave_mcp("ana", "Solo lectura", ["metrics", "contacts"])
        b.igual("Una clave solo ofrece lo que se marcó al crearla", c.herramientas(kl), ["buscar", "ficha", "informe"])
        n = len(c.estado()["contacts"])
        v = c.usar(kl, "alta", name="Lead indebido", email="indebido@cliente.example")
        b.ok("Con una clave de solo lectura no se puede escribir", v == (False, "Herramienta no disponible") and len(c.estado()["contacts"]) == n, v)

        # ── B. transporte y autenticación ──
        lista = '{"jsonrpc":"2.0","id":1,"method":"tools/list"}'
        b.ok("Sin clave, o con una inventada, el conector responde 401", c.mcp(None, "tools/list")[0] == 401 and c.mcp("mos_" + "x" * 43, "tools/list")[0] == 401 and c.mcp(ka[:-1] + ("A" if ka[-1] != "A" else "B"), "tools/list")[0] == 401)
        b.ok("La clave no vale puesta en la dirección: solo en la cabecera Authorization", pedir(zocalo, "POST", "/mcp?key=" + ka, {"content-type": "application/json"}, lista)[0] == 401)
        b.ok("Un origen web desconocido se rechaza (403) aunque la clave sea buena", c.mcp(ka, "tools/list", origen="https://malo.example")[0] == 403 and c.mcp(ka, "tools/list", origen="https://prueba.example")[0] == 403)
        b.ok("Los orígenes previstos (el propio conector y claude.ai) se aceptan", c.mcp(ka, "tools/list", origen="https://claude.ai")[0] == 200 and c.mcp(ka, "tools/list", origen="https://mcp.example.org")[0] == 200)
        b.ok("Una petición que no es JSON-RPC se rechaza sin romper nada", pedir(zocalo, "POST", "/mcp", {"content-type": "application/json", "authorization": "Bearer " + ka}, "esto no es json")[0] == 400 and c.mcp(ka, "tools/list")[0] == 200)
        est, r = c.mcp(ka, "tools/call", {"name": "no_existe", "arguments": {}})
        b.ok("Una herramienta que no existe da error y no ejecuta nada", est == 200 and "error" in r, r)
        b.ok("El socket del conector no sirve las pantallas del CRM", [pedir(zocalo, "GET", x, {"tailscale-user-login": OWNER, "cookie": c.sessions[OWNER]})[0] for x in ("/crm", "/crm/contactos", "/crm/ajustes/equipo")] == [404] * 3)
        b.ok("Y el socket del CRM no acepta claves de conector", pedir(c.dir + "/web.sock", "POST", "/mcp", {"content-type": "application/json", "authorization": "Bearer " + ka}, lista)[0] != 200
             and pedir(c.dir + "/web.sock", "GET", "/crm/contactos", {"authorization": "Bearer " + ka})[0] != 200)

        # ── C. la clave de un comercial: solo lo que su rol permite y solo sus registros ──
        r = carlos.get(MCP)
        b.estado("Un comercial de serie no entra en la pantalla de conectores", r, 403)
        r = carlos.post(MCP, [("op", "create"), ("label", "De tapadillo"), ("metrics", "on")])
        e = ultimo(c, "acceso_denegado")
        b.ok("Ni puede crear un conector (403, y el intento queda registrado)", r.status == 403 and "mos_" not in r.text and bool(e) and e["actor"] == login("carlos") and MCP in e["target"], (r.status, e))
        for who in ("carlos", "oscar", "fede"):
            personales(c, "ana", who, [("p.mcp.ver", "5"), ("p.mcp.configurar", "5")])
        kc, r = c.clave_mcp("carlos", "Claude de Carlos", HABITUALES)
        b.ok("Con el permiso de conectores concedido, la comercial crea su propia clave", r.status == 200 and bool(kc), r.status)
        suyas = c.herramientas(kc)
        b.igual("Marcándolo todo, su clave solo lista las herramientas que su rol permite", suyas, esperadas("carlos"))
        b.ok("No aparecen facturación, cobros, vencimientos, catálogo ni agentes", not [t for t in ("facturacion", "listar_cobros", "listar_vencimientos", "catalogo", "listar_agentes", "ejecutar_agente", "resultado_agente", "estado_agente") if t in suyas] and len(suyas) < len(DE_SIEMPRE), suyas)
        d0 = denegados()
        vetadas = [t for t in DE_SIEMPRE if t not in suyas]
        v = [c.usar(kc, t) for t in vetadas]
        b.ok(f"Llamar a las {len(vetadas)} herramientas que no le corresponden no ejecuta nada", all(x == (False, "Herramienta no disponible") for x in v), v)
        e = ultimo(c, "acceso_denegado")
        b.ok("Cada intento queda en el registro con origen «Conector MCP», a su nombre y con el conector usado", denegados() == d0 + len(vetadas) and e["actor"] == login("carlos") and "Claude de Carlos" in e["target"] and e["result"].startswith("denegado"), (denegados() - d0, e))
        okb, lista_c = c.usar(kc, "buscar", q="")
        b.igual("Al buscar solo salen sus fichas", sorted(x["id"] for x in lista_c) if okb else lista_c, mias("carlos"))
        b.ok("Buscando por el nombre de una ficha ajena no sale nada", c.usar(kc, "buscar", q="Jordi") == (True, []) and c.usar(kc, "buscar", q="jordi@cliente2.example") == (True, []))
        okf, propia = c.usar(kc, "ficha", id=1)
        v = c.usar(kc, "ficha", id=2)
        b.ok("Abre su ficha, pero no la de una compañera", okf and propia["nombre"] == "Marta Ferrer" and v[0] is False and "Jordi" not in json.dumps(v, ensure_ascii=False), (propia, v))
        b.igual("La ficha ajena y la que no existe responden lo mismo (no se puede saber cuál existe)", v, c.usar(kc, "ficha", id=99999))
        v = c.usar(kc, "nota", id=2, text="Nota indebida por conector")
        b.ok("No puede escribir en la ficha ajena", v[0] is False and not any("Nota indebida" in h for h in c.ficha(2)["history"]), v)
        v = c.usar(kc, "nota", id=1, text="Nota por conector")
        b.ok("Sí puede anotar en la suya", v[0] is True and any("Nota por conector" in h for h in c.ficha(1)["history"]), v)
        v = c.usar(kc, "alta", name="Lead del conector", email="lead.conector@cliente.example")
        nuevo = c.ficha(v[1]["id"]) if v[0] else None
        b.ok("Un lead creado con su clave queda a su nombre", bool(nuevo) and nuevo["assigned"] == login("carlos") and nuevo["stage"] == "Lead", (v, nuevo and nuevo.get("assigned")))
        okp, pres = c.usar(kc, "presupuestos")
        prefijos = {f"P-{i:04d}-" for i in mias("carlos")}
        b.ok("Solo ve sus presupuestos", okp and bool(pres) and all(x["numero"][:7] in prefijos for x in pres), [x["numero"] for x in pres] if okp else pres)
        oki, inf_c = c.usar(kc, "informe")
        b.ok("El informe cuenta solo su cartera, no la de la empresa", oki and (inf_c["clientes"], inf_c["aceptado_centimos"]) == (1, 232320) and inf_c["aceptado_centimos"] < inf["aceptado_centimos"], inf_c)
        okp, proy = c.usar(kc, "listar_proyectos")
        b.ok("Solo ve los proyectos de sus fichas", okp and bool(proy["proyectos"]) and all(x["id"][:7] in prefijos for x in proy["proyectos"]), [x["id"] for x in proy["proyectos"]] if okp else proy)
        oka, ag = c.usar(kc, "agenda")
        oks, seg = c.usar(kc, "listar_seguimientos")
        b.ok("La agenda y los seguimientos son solo los de sus fichas", oka and oks and bool(ag) and {x["id"] for x in ag} <= set(mias("carlos")) and {x["id_contacto"] for x in seg["registros"]} <= set(mias("carlos")), (ag if not oka else len(ag), seg if not oks else len(seg["registros"])))
        r = carlos.post(MCP, [("op", "create"), ("label", "Carlos administra")] + [(p, "on") for p in HABITUALES + ADMIN])
        b.ok("Una comercial no puede marcar las herramientas de administración del equipo", r.status == 403 and "mos_" not in r.text and "Carlos administra" not in ana.get(MCP).text, r.status)
        b.ok("Las casillas de administración ni se le ofrecen", "team_read" not in carlos.get(MCP).text and "team_read" in ana.get(MCP).text)
        # sin importes
        ko, r = c.clave_mcp("oscar", "Claude de Óscar", HABITUALES)
        b.igual("Quien no ve importes no tiene la herramienta de presupuestos", c.herramientas(ko), esperadas("oscar"))
        oki, inf_o = c.usar(ko, "informe")
        b.ok("Y su informe llega sin importes", "presupuestos" not in c.herramientas(ko) and oki and inf_o["aceptado_centimos"] is None and inf_o["pendiente_centimos"] is None, inf_o)
        # facturación
        kf, r = c.clave_mcp("fede", "Claude de Fede", HABITUALES)
        b.igual("La clave de Facturación lista lo suyo (cobros, vencimientos, facturación) y nada de escritura comercial", c.herramientas(kf), esperadas("fede"))
        okc, cobros = c.usar(kf, "listar_cobros")
        b.ok("Con ella se consultan los cobros", okc and cobros["total"] >= 1 and "alta" not in c.herramientas(kf) and c.usar(kf, "alta", name="X", email="x@cliente.example")[0] is False, cobros)
        # los permisos se aplican en el momento
        personales(c, "ana", "carlos", [("p.mcp.ver", "5"), ("p.mcp.configurar", "5"), ("p.proyectos.ver", "0")])
        b.ok("Si se le quita un permiso en el CRM, la herramienta desaparece de su clave en el acto", "listar_proyectos" not in c.herramientas(kc) and c.usar(kc, "listar_proyectos") == (False, "Herramienta no disponible") and "buscar" in c.herramientas(kc), c.herramientas(kc))
        personales(c, "ana", "carlos", [("p.mcp.ver", "5"), ("p.mcp.configurar", "5")])
        b.ok("Y vuelve al devolvérselo", "listar_proyectos" in c.herramientas(kc))

        # ── D. herramientas de administración: marcarlas + segundo factor ──
        con_reloj = bool(c.archivo_reloj)
        if con_reloj:
            c.adelantar(sesiones=700)
            n = ana.get(MCP).text.count("name=op value=revoke")
            r = c.post(MCP, [("op", "create"), ("label", "Equipo")] + [(p, "on") for p in ADMIN], who=OWNER)
            b.ok("Pasados diez minutos desde el último código, marcar herramientas de administración pide el segundo factor", r.status == 400 and "código de tu aplicación autenticadora" in visible(r.text) and "mos_" not in r.text and ana.get(MCP).text.count("name=op value=revoke") == n, (r.status, resumen(r)))
            r = c.post(MCP, [("op", "create"), ("label", "Equipo"), ("codigo", c.codigo_malo())] + [(p, "on") for p in ADMIN], who=OWNER)
            b.ok("Con un código incorrecto tampoco", r.status == 400 and "mos_" not in r.text, r.status)
            ident = re.search(r"<h2>Solo lectura</h2>.*?name=id value='([^']+)'", ana.get(MCP).text, re.S)
            r = c.post(MCP, [("op", "save"), ("id", ident[1] if ident else ""), ("metrics", "on"), ("contacts", "on"), ("team_read", "on")], who=OWNER)
            b.ok("Tampoco se pueden añadir a una clave que ya existía sin el código", bool(ident) and r.status == 400 and c.herramientas(kl) == ["buscar", "ficha", "informe"], (r.status, c.herramientas(kl)))
            ke, r = c.clave_mcp("ana", "Equipo", ADMIN, codigo=c.codigo())
            b.ok("Con el código correcto se crea la clave de administración", r.status == 200 and bool(ke), (r.status, resumen(r)))
        else:
            b.omitir("Marcar herramientas de administración pide el segundo factor pasados diez minutos", "esta ejecución no usa el reloj de pruebas")
            ke, r = c.clave_mcp("ana", "Equipo", ADMIN, codigo=c.codigo())
            b.ok("Con el código se crea la clave de administración", r.status == 200 and bool(ke), r.status)
        e = ultimo(c, "conector", target="Equipo")
        b.ok("El registro deja constancia de que ese conector lleva permisos de administración", bool(e) and "administración del equipo" in (e["after"] + e["target"] + e["result"]), e)
        b.igual("La clave de administración lista las tres herramientas de equipo", c.herramientas(ke), EQUIPO)
        oku, eq = c.usar(ke, "equipo_usuarios")
        crudo = json.dumps(eq, ensure_ascii=False)
        gente = {u["id"]: u for u in eq["usuarios"]} if oku else {}
        b.ok("«equipo_usuarios» devuelve las personas con su rol y estado", oku and len(gente) == len(c.estado()["org"]["users"]) and gente[ids["carlos"]]["rol_nombre"] == "Comercial" and gente[ids["carlos"]]["estado"] == "Activo" and gente[ids["ana"]]["doble_factor"] is True, crudo[:300])
        b.ok("No incluye correos, teléfonos ni credenciales", "@" not in crudo and "demo.example" not in crudo and not re.search(r"totp|seed|semilla|secret|hash|mos_", crudo, re.I), [x for x in ("@", "totp", "seed", "secret", "hash") if x in crudo.lower()])
        e = ultimo(c, "consulta_mcp")
        b.ok("La consulta queda registrada con origen «Conector MCP», a nombre de la titular", bool(e) and e["origin"] == "mcp" and e["actor"] == OWNER and "Equipo" in e["target"] and "lista de usuarios" in e["target"], e)
        okp, per = c.usar(ke, "equipo_permisos", id=ids["marta"])
        b.ok("«equipo_permisos» explica los permisos efectivos de una persona, con alcance y origen", okp and per["nombre"] == "Marta Sanz" and per["permisos"]["Leads"]["Crear"] == {"alcance": "Toda la empresa", "origen": "Rol Marketing"} and "Información fiscal" in per["campos_ocultos"], str(per)[:300])
        v = c.usar(ke, "equipo_permisos", id=99999)
        b.ok("Pedir los permisos de alguien que no existe da error", v[0] is False, v)
        ajena = re.search(r"<h2>Equipo</h2>.*?name=id value='([^']+)'", bruno.get(MCP).text, re.S)
        r = bruno.post(MCP, [("op", "save"), ("id", ajena[1] if ajena else ""), ("metrics", "on")])
        b.ok("Otra persona, aunque administre conectores, no puede cambiar los permisos de una clave ajena", bool(ajena) and r.status == 400 and "Solo la persona titular" in visible(r.text) and c.herramientas(ke) == EQUIPO, (r.status, resumen(r)))
        r = bruno.post(MCP, [("op", "rotate"), ("id", ajena[1] if ajena else ""), ("confirm", "on")])
        b.ok("Ni regenerarla para quedarse con ella", r.status == 400 and "mos_" not in r.text and c.mcp(ke, "tools/list")[0] == 200, r.status)

        # ── E. los cambios solo se preparan ──
        antes = directorio()
        okk, sol = c.usar(ke, "equipo_preparar_cambio", titulo="Suspender a Laura por baja", pasos=[dict(op="suspender", id=ids["laura"])])
        sid = sol["solicitud"] if okk else None
        b.ok("«equipo_preparar_cambio» responde que el cambio queda pendiente y que no se ha cambiado nada", okk and "No se ha cambiado nada" in sol["estado"] and "aprobarla una persona en el CRM" in sol["estado"] and "Laura Gil" in sol["cambios"][0] and "Suspendido" in sol["cambios"][0], sol)
        s = solicitud(sid)
        b.ok("Crea una solicitud pendiente, con origen MCP y a nombre de la titular de la clave", bool(s) and (s["status"], s["origin"], s["by"]) == ("pendiente", "mcp", OWNER), s)
        b.ok("No cambia nada hasta que se apruebe: la persona sigue activa y entrando", directorio() == antes and c.usuario("laura")["status"] == "active" and c.como("laura").get("/contactos").status == 200)
        e = ultimo(c, "solicitud_preparar")
        b.ok("La preparación queda en el registro con origen «Conector MCP»", bool(e) and e["origin"] == "mcp" and e["actor"] == OWNER and "Suspender a Laura" in e["target"] and "Pendiente de aprobación humana" in e["after"], e)
        pagina = ana.get(US).text
        tarjeta = next((t for t in pagina.split("<div class='note warn'>")[1:] if re.search(rf"name='?id'? value='?{sid}\b", t[:3000])), "")[:3000]
        b.ok("La solicitud aparece en «Usuarios» diciendo que viene de un conector, con el detalle y los botones de aprobar y rechazar",
             "Cambio preparado por una aplicación conectada (MCP) · Suspender a Laura por baja" in visible(tarjeta) and "Laura Gil" in tarjeta and "No tiene efecto hasta que lo apruebes" in visible(tarjeta) and "value=aprobar" in tarjeta and "value=rechazar" in tarjeta, visible(tarjeta)[:300] or "sin tarjeta")
        rechazos = [
            ("dar el rol de propietario", [dict(op="rol", id=ids["laura"], rol="propietario")], "solo se asignan desde el CRM"),
            ("dar el rol de administrador", [dict(op="rol", id=ids["laura"], rol="administrador")], "solo se asignan desde el CRM"),
            ("crear a alguien como propietario", [dict(op="crear", login="z@demo.example", nombre="Z", rol="propietario")], "solo se asignan desde el CRM"),
            ("cambiar permisos individuales", [{"op": "permisos", "id": ids["laura"], "p.usuarios.ver": "5"}], "no se puede preparar desde un conector"),
            ("duplicar los permisos de otra persona", [dict(op="duplicar", id=ids["laura"], origen=ids["ana"])], "no se puede preparar desde un conector"),
            ("editar un rol", [dict(op="rol_guardar", id="comercial")], "no se puede preparar desde un conector"),
            ("restablecer el acceso de alguien", [dict(op="acceso", id=ids["laura"])], "no se puede preparar desde un conector"),
            ("aprobar solicitudes", [dict(op="aprobar", id=sid)], "no se puede preparar desde un conector"),
            ("acciones masivas", [dict(op="masivo", ids=str(ids["laura"]), accion="suspender", confirmar="si")], "no se puede preparar desde un conector"),
            ("un alta con activación directa (campo no admitido)", [dict(op="crear", login="z@demo.example", nombre="Z", rol="comercial", modo="activar")], "El campo «modo» no se admite"),
            ("colar permisos dentro de un cambio de rol", [{"op": "rol", "id": ids["laura"], "rol": "comercial", "p.usuarios.ver": "5"}], "no se admite"),
            ("un rol que no existe", [dict(op="crear", login="z@demo.example", nombre="Z", rol="no-hay")], "Elige un rol"),
            ("suspender la cuenta propia", [dict(op="suspender", id=ids["ana"])], "tu propia cuenta"),
            ("un paso válido junto a otro prohibido", [dict(op="suspender", id=ids["carlos"]), dict(op="rol", id=ids["laura"], rol="administrador")], "solo se asignan desde el CRM"),
        ]
        n0, d0 = len(solicitudes()), denegados()
        for nombre, pasos, texto in rechazos:
            v = c.usar(ke, "equipo_preparar_cambio", titulo="Cambio indebido", pasos=pasos)
            b.ok(f"El conector se niega a preparar: {nombre}", v[0] is False and texto in str(v[1]), v)
        v = [c.usar(ke, "equipo_preparar_cambio", titulo="", pasos=[dict(op="suspender", id=ids["carlos"])]), c.usar(ke, "equipo_preparar_cambio", titulo="Sin pasos", pasos=[]),
             c.usar(ke, "equipo_preparar_cambio", titulo="Demasiados", pasos=[dict(op="sesiones", id=ids["carlos"])] * 7)]
        b.ok("Tampoco sin título, sin pasos o con más de seis pasos", all(x[0] is False for x in v), v)
        b.ok("Ninguno de esos intentos crea solicitudes ni cambia a nadie", len(solicitudes()) == n0 and directorio() == antes, (len(solicitudes()), n0))
        b.ok("Los intentos rechazados por las reglas del equipo quedan en el registro como denegados, con origen MCP", denegados() > d0 and ultimo(c, "acceso_denegado", origin="mcp")["target"].endswith("cambio no preparado"), ultimo(c, "acceso_denegado", origin="mcp"))
        # aprobar en el CRM
        r = carlos.post(US, dict(op="aprobar", id=sid))
        b.ok("Quien no gestiona usuarios no puede aprobarla", r.status == 403 and solicitud(sid)["status"] == "pendiente" and c.usuario("laura")["status"] == "active", r.status)
        if con_reloj:
            c.adelantar(sesiones=700)
            r = ana.post(US, dict(op="aprobar", id=sid))
            b.ok("Aprobarla pide el segundo factor de quien aprueba", r.status == 200 and "Confirma que eres tú" in r.text and solicitud(sid)["status"] == "pendiente" and c.usuario("laura")["status"] == "active", (r.status, resumen(r)))
        r = ana.post(US, dict(op="aprobar", id=sid, codigo=c.codigo()))
        b.ok("Al aprobarla en el CRM con el código, el cambio se aplica", r.status == 303 and c.usuario("laura")["status"] == "suspended" and solicitud(sid)["status"] == "aprobada", (r.status, c.usuario("laura")["status"]))
        ev = [e for e in c.registro()[-4:] if e["origin"] == "mcp"]
        b.ok("El cambio aplicado queda en el registro con origen «Conector MCP» y a nombre de quien lo aprobó", [e["action"] for e in ev][-2:] == ["usuario_suspender", "solicitud_aprobar"] and all(e["actor"] == OWNER for e in ev) and "Laura Gil" in ev[-2]["target"], [(e["action"], e["actor"], e["target"]) for e in ev])
        r = ana.post(US, dict(op="aprobar", id=sid, codigo=c.codigo()))
        b.ok("Una solicitud ya aprobada no se puede aplicar otra vez", r.status in (400, 404, 409) and solicitud(sid)["status"] == "aprobada", r.status)
        okk, sol2 = c.usar(ke, "equipo_preparar_cambio", titulo="Alta de Zoe", pasos=[dict(op="crear", login="zoe.marin@demo.example", nombre="Zoe", apellidos="Marín", rol="comercial", cargo="Comercial")])
        r = ana.post(US, dict(op="rechazar", id=sol2["solicitud"] if okk else 0))
        b.ok("Al rechazar una solicitud no se aplica nada y queda como rechazada", okk and r.status == 303 and solicitud(sol2["solicitud"])["status"] == "rechazada" and c.usuario("zoe.marin@demo.example") is None, (r.status, sol2))
        r = ana.post(US, dict(op="aprobar", id=sol2["solicitud"] if okk else 0, codigo=c.codigo()))
        b.ok("Y una rechazada ya no se puede aprobar", r.status in (400, 404, 409) and c.usuario("zoe.marin@demo.example") is None, r.status)
        # el conector de un administrador no llega más lejos que él
        kb, r = c.clave_mcp("bruno", "Equipo de Bruno", ADMIN, codigo=c.codigo(login("bruno")))
        b.ok("Un administrador también puede tener su clave de administración (con su código)", r.status == 200 and bool(kb) and c.herramientas(kb) == EQUIPO, (r.status, resumen(r)))
        v = [c.usar(kb, "equipo_preparar_cambio", titulo="Contra la propietaria", pasos=[dict(op=op, id=c.ids["ana"])]) for op in ("suspender", "archivar", "sesiones")] + [c.usar(kb, "equipo_preparar_cambio", titulo="Contra la propietaria", pasos=[dict(op="rol", id=c.ids["ana"], rol="comercial")])]
        b.ok("Con ella no puede ni preparar cambios sobre la cuenta de la propietaria", all(x[0] is False and "propietario" in x[1] for x in v) and c.usuario("ana")["status"] == "active", v)
        okk, sol3 = c.usar(kb, "equipo_preparar_cambio", titulo="Cerrar sesiones de Carlos", pasos=[dict(op="sesiones", id=ids["carlos"])])
        b.ok("Sí puede preparar lo que podría hacer él en el CRM", okk and solicitud(sol3["solicitud"])["by"] == login("bruno"), sol3)
        # tope de solicitudes abiertas por persona
        hechas, v = 0, (True, None)
        for i in range(12):
            v = c.usar(ke, "equipo_preparar_cambio", titulo=f"Cerrar sesiones {i}", pasos=[dict(op="sesiones", id=ids["carlos"])])
            if not v[0]:
                break
            hechas += 1
        b.ok("Un conector no puede acumular solicitudes sin límite (tope de 10 abiertas por persona)", hechas == 10 and "demasiadas solicitudes pendientes" in str(v[1]), (hechas, v))

        # ── F. la clave depende de su titular ──
        r = ana.post(US, dict(op="rol", id=ids["bruno"], rol="comercial", codigo=c.codigo()))
        b.ok("Si el titular pierde el rol que le daba acceso, su clave de administración deja de valer en el acto", r.status == 303 and c.mcp(kb, "tools/list")[0] == 401 and c.usar(kb, "equipo_usuarios")[0] is False, (r.status, c.mcp(kb, "tools/list")[0]))
        r = ana.post(US, dict(op="suspender", id=ids["carlos"]))
        b.ok("Al suspender al titular, su clave responde 401", r.status == 303 and c.mcp(kc, "tools/list")[0] == 401 and c.usar(kc, "buscar", q="")[0] is False, (r.status, c.mcp(kc, "tools/list")))
        b.ok("Su conector desaparece de la lista de conexiones", "<h2>Claude de Carlos</h2>" not in ana.get(MCP).text and "<h2>Claude de Ana</h2>" in ana.get(MCP).text)
        ana.post(US, dict(op="reactivar", id=ids["carlos"]))
        b.ok("Reactivar a la persona no resucita la clave", c.mcp(kc, "tools/list")[0] == 401)
        b.ok("Las claves de los demás siguen funcionando", c.mcp(ka, "tools/list")[0] == 200 and c.mcp(ko, "tools/list")[0] == 200 and c.mcp(kf, "tools/list")[0] == 200)
        ident = re.search(r"<h2>Claude de Ana</h2>.*?name=id value='([^']+)'", ana.get(MCP).text, re.S)
        r = ana.post(MCP, [("op", "rotate"), ("id", ident[1]), ("confirm", "on")])
        nueva = re.search(r"value='(mos_[^']+)'", r.text)
        b.ok("Regenerar una clave invalida la anterior y da una nueva que funciona", bool(nueva) and nueva[1] != ka and c.mcp(ka, "tools/list")[0] == 401 and c.herramientas(nueva[1]) == DE_SIEMPRE, r.status)
        ident = re.search(r"<h2>Claude de Ana</h2>.*?name=id value='([^']+)'", ana.get(MCP).text, re.S)
        r = ana.post(MCP, [("op", "revoke"), ("id", ident[1]), ("confirm", "on")])
        b.ok("Revocar un conector deja su clave sin efecto (401)", r.status in (200, 303) and bool(nueva) and c.mcp(nueva[1], "tools/list")[0] == 401, r.status)
        reg = json.dumps(c.registro(), ensure_ascii=False)
        claves = [x for x in (ka, kl, kc, ko, kf, ke, kb, nueva and nueva[1]) if x]
        b.ok("Ninguna clave aparece en el registro de actividad ni en los datos guardados", "mos_" not in reg and en_disco(c, *claves) == [] and not any(x.encode() in c.copia() for x in claves), en_disco(c, *claves))

        # ── G. sin clave no hay otra entrada: ni otro socket ni otra orden ──
        sin = subprocess.run([c.exe, "mcp"], input=b'{"id":1,"method":"tools/list"}', env=c.env(), capture_output=True, timeout=60)
        b.ok("No hay un puente local que se salte la clave", sin.returncode == 1 and not sin.stdout and not os.path.exists(c.dir + "/agent.sock"), (sin.returncode, sin.stdout[:200]))

        # ── H. en los totales, lo que es de otro módulo sale con el permiso de ese módulo ──
        conector = [("p.mcp.ver", "5"), ("p.mcp.configurar", "5")]
        personales(c, "ana", "carla", conector)
        kd, _ = c.clave_mcp("carla", "Totales de Carla", ["finance", "metrics"])
        km, _ = c.clave_mcp("ana", "Totales de Ana", ["finance"])
        r = ana.post("/cobros", dict(key="P-0002-001", reference="F-2026-015", rev=0, amount="2904", note="Transferencia", op="pay"))
        cobrado = "facturas_del_mes_marcadas_cobradas_centimos"
        totales = lambda k=None: c.usar(k or kd, "facturacion")[1]
        todo = totales(km)
        b.ok("La propietaria recibe el objetivo del mes, lo facturado y lo cobrado", r.status == 303 and isinstance(todo, dict) and (todo.get("objetivo"), todo.get("facturado"), todo.get(cobrado)) == (600000, 522720, 290400), todo)
        b.igual("La directora comercial, con su rol, lo mismo", totales(), todo)
        for que, campos, falta in (
            ("Centro de mando · Consultar importes", [("p.mando.importes", "0")], "objetivo"),
            ("Centro de mando · Ver", [("p.mando.ver", "0")], "objetivo"),
            ("Cobros · Ver", [("p.cobros.ver", "0")], cobrado),
            ("Cobros · Consultar importes", [("p.cobros.importes", "0")], cobrado),
            ("los cobros de toda la empresa", [("p.cobros.ver", "1"), ("p.cobros.importes", "1")], cobrado),
        ):
            personales(c, "ana", "carla", conector + campos)
            b.igual(f"Sin «{que}» no recibe «{falta}», ni que no lo haya, y sí lo demás", totales(), {k: v for k, v in todo.items() if k != falta})
        personales(c, "ana", "carla", conector)
        b.igual("Al devolverle los permisos, vuelve a recibirlo", totales(), todo)
        informe = lambda: c.usar(kd, "informe")[1]
        todo = informe()
        b.ok("El informe del conector le da lo aceptado y lo pendiente", todo["aceptado_centimos"] > 0 and todo["pendiente_centimos"] > 0, todo)
        for que, campo, alcance in (("Presupuestos · Consultar importes", "p.presupuestos.importes", 0), ("Informes · Consultar importes", "p.informes.importes", 0), ("los importes de todos los presupuestos que ve", "p.presupuestos.importes", 1)):
            personales(c, "ana", "carla", conector + [(campo, str(alcance))])
            b.igual(f"Sin «{que}», como en la página, las dos sumas salen vacías", informe(), dict(todo, aceptado_centimos=None, pendiente_centimos=None))
        personales(c, "ana", "carla")

        r = ana.get(EQ + "/registro?verificar=1")
        b.contiene("Después de todo el bloque, la cadena del registro sigue íntegra", r, "Registro íntegro")
