"""Bloque 15 · Equipos y departamentos: crear, editar y eliminar; responsable, miembros,
color y objetivo; varias pertenencias; jerarquías sin ciclos y sin escalada de permisos."""
from marco import *

GR = EQ + "/grupos"


def ejecutar(b):
    with Empresa() as c:
        ana, bruno, carla, carlos = c.como("ana"), c.como("bruno"), c.como("carla"), c.como("carlos")
        ids = c.ids
        grupos = lambda: {g["name"]: g for g in c.estado()["org"]["groups"]}
        jefe = lambda clave: c.usuario(clave)["manager"]
        antes = set(grupos())

        # ── pantalla ──
        r = ana.get(GR)
        b.ok("La propietaria ve los equipos y departamentos con sus responsables y miembros", r.status == 200 and all(x in r.text for x in ("Ventas Norte", "Ventas Sur", "Comercial", "Producción", "Responsable:")), r.status)
        b.ok("Un comercial no abre la sección ni puede crear equipos", carlos.get(GR).status == 403 and carlos.post(GR, dict(op="grupo_crear", tipo="equipo", nombre="Equipo de Carlos")).status == 403 and "Equipo de Carlos" not in grupos())

        # ── crear ──
        r = ana.post(GR, [("op", "grupo_crear"), ("tipo", "equipo"), ("nombre", "Grandes cuentas"), ("descripcion", "Clientes de más de 20 empleados"), ("responsable", ids["carla"]),
                          ("color", "violeta"), ("objetivo", "12000"), ("miembros", "1"), ("miembro", ids["carlos"]), ("miembro", ids["laura"])])
        g = grupos().get("Grandes cuentas")
        b.ok("Se crea un equipo con nombre, descripción, responsable, miembros, color y objetivo mensual",
             r.status == 303 and bool(g) and (g["description"], g["lead"], sorted(g["members"]), g["color"], g["goal"]) == ("Clientes de más de 20 empleados", ids["carla"], sorted([ids["carlos"], ids["laura"]]), "violeta", 1200000), g)
        b.ok("La creación queda en el registro", bool(ultimo(c, "grupo_crear", target="Grandes cuentas")))
        de_carlos = sorted(x["name"] for x in grupos().values() if ids["carlos"] in x["members"])
        b.ok("Una persona puede pertenecer a varios equipos a la vez", {"Grandes cuentas", "Ventas Norte"} <= set(de_carlos), de_carlos)
        b.estado("No se admite un equipo sin nombre", ana.post(GR, dict(op="grupo_crear", tipo="equipo", nombre=" ")), 400)
        b.estado("ni dos equipos con el mismo nombre", ana.post(GR, dict(op="grupo_crear", tipo="equipo", nombre="grandes cuentas")), 400)
        b.estado("ni un objetivo que no sea un importe", ana.post(GR, dict(op="grupo_crear", tipo="equipo", nombre="Otro", objetivo="mucho")), 400)
        b.estado("ni un responsable que no existe", ana.post(GR, dict(op="grupo_crear", tipo="equipo", nombre="Otro", responsable=99999)), 400)

        # ── editar ──
        gid = g["id"]
        r = ana.post(GR, [("op", "grupo_guardar"), ("id", gid), ("nombre", "Cuentas clave"), ("descripcion", "Renombrado"), ("responsable", ids["carla"]), ("color", "verde"), ("objetivo", "15000,50"),
                          ("miembros", "1"), ("miembro", ids["carlos"])])
        g = grupos().get("Cuentas clave")
        b.ok("Se edita: nombre, descripción, color, objetivo y miembros", r.status == 303 and bool(g) and "Grandes cuentas" not in grupos() and (g["description"], g["color"], g["goal"], g["members"]) == ("Renombrado", "verde", 1500050, [ids["carlos"]]), g)
        r = ana.post(GR, [("op", "grupo_guardar"), ("id", gid), ("nombre", "Cuentas clave"), ("responsable", ids["carla"]), ("color", "verde")])
        b.ok("Guardar sin tocar la lista de miembros no la vacía", r.status == 303 and grupos()["Cuentas clave"]["members"] == [ids["carlos"]], grupos()["Cuentas clave"]["members"])
        pagina = ana.get(f"{GR}/{gid}")
        b.ok("La ficha del equipo muestra responsable, miembros y sus registros asignados", pagina.status == 200 and "Carla Ruiz" in pagina.text and "Carlos Mora" in pagina.text, pagina.status)

        # ── departamentos ──
        r = ana.post(GR, [("op", "grupo_crear"), ("tipo", "departamento"), ("nombre", "Posventa"), ("responsable", ids["javi"]), ("miembros", "1"), ("miembro", ids["javi"])])
        deps = {n: x for n, x in grupos().items() if x["kind"] == grupos()["Posventa"]["kind"]}
        b.ok("Se crea un departamento y la persona deja el que tenía: solo se pertenece a uno", r.status == 303 and ids["javi"] in deps["Posventa"]["members"] and all(ids["javi"] not in x["members"] for n, x in deps.items() if n != "Posventa"),
             {n: x["members"] for n, x in deps.items()})
        pos, com = deps["Posventa"]["id"], deps["Comercial"]["id"]
        r = ana.post(GR, [("op", "grupo_guardar"), ("id", pos), ("nombre", "Posventa"), ("padre", com)])
        b.ok("Un departamento puede depender de otro", r.status == 303 and grupos()["Posventa"]["parent"] == com)
        r = ana.post(GR, [("op", "grupo_guardar"), ("id", com), ("nombre", "Comercial"), ("padre", pos)])
        b.ok("pero no se admite un ciclo entre departamentos", r.status == 400 and grupos()["Comercial"]["parent"] != pos, r.status)
        b.estado("ni que un grupo dependa de sí mismo", ana.post(GR, [("op", "grupo_guardar"), ("id", pos), ("nombre", "Posventa"), ("padre", pos)]), 400)
        b.estado("ni que un departamento cuelgue de un equipo", ana.post(GR, [("op", "grupo_guardar"), ("id", pos), ("nombre", "Posventa"), ("padre", gid)]), 400)
        b.estado("Un grupo del que dependen otros no se puede eliminar", ana.post(GR, dict(op="grupo_borrar", id=com)), 400)

        # ── jerarquía de responsables ──
        b.ok("Punto de partida: Carlos depende de Carla y Óscar de Carlos", jefe("carlos") == ids["carla"] and jefe("oscar") == ids["carlos"], (jefe("carlos"), jefe("oscar")))
        r = ana.post(US, dict(op="editar", id=ids["carla"], nombre="Carla", apellidos="Ruiz", responsable=ids["oscar"]))
        b.ok("No se puede poner de responsable a alguien que depende de esa persona (ciclo en la jerarquía)", r.status == 400 and jefe("carla") == ids["ana"], (r.status, jefe("carla")))
        r = ana.post(US, dict(op="editar", id=ids["carlos"], nombre="Carlos", apellidos="Mora", responsable=ids["carlos"]))
        b.ok("ni que alguien sea su propio responsable", r.status == 400 and jefe("carlos") == ids["carla"], r.status)
        r = ana.post(US, dict(op="editar", id=ids["oscar"], nombre="Óscar", apellidos="Luna", responsable=ids["laura"]))
        b.ok("Un cambio de responsable válido se aplica", r.status == 303 and jefe("oscar") == ids["laura"], (r.status, jefe("oscar")))

        # ── sin escalada ──
        ve = lambda cli: sorted(i for i in range(1, 11) if cli.get(f"/f/{i}").status == 200)
        antes_carlos = ve(carlos)
        r = ana.post(GR, [("op", "grupo_guardar"), ("id", gid), ("nombre", "Cuentas clave"), ("responsable", ids["carlos"]), ("objetivo", "15000,50"), ("miembros", "1"), ("miembro", ids["carlos"]), ("miembro", ids["laura"]), ("miembro", ids["carla"])])
        b.ok("Pertenecer a un equipo, o dirigirlo, no concede permisos: un comercial con alcance «solo los suyos» sigue viendo lo mismo", r.status == 303 and ve(carlos) == antes_carlos, (antes_carlos, ve(carlos)))
        # Bruno (administrador) tiene todos los alcances a toda la empresa: añadirse no le da nada.
        # Con un rol de alcance «Su equipo», en cambio, añadirse a un equipo sí ampliaría lo que ve.
        r = ana.post(EQ + "/roles", dict(op="rol_duplicar", id="administrador", nombre="Administrador de equipo"))
        rid = rol_por_nombre(c, "Administrador de equipo")["id"]
        r = guardar_rol(c, "ana", rid, "Administrador de equipo", alcance={f"{x}.{m}": 3 for m in ("leads", "contactos", "oportunidades", "seguimientos", "presupuestos", "contratos", "proyectos") for x in "vwi"})
        ana.post(US, dict(op="rol", id=ids["bruno"], rol=rid, codigo=c.codigo()))
        sur = grupos()["Ventas Sur"]
        r = bruno.post(GR, [("op", "grupo_guardar"), ("id", sur["id"]), ("nombre", "Ventas Sur"), ("responsable", sur["lead"]), ("miembros", "1")] + [("miembro", m) for m in sur["members"]] + [("miembro", ids["bruno"])])
        b.ok("Quien tiene alcance «Su equipo» no puede añadirse a sí mismo a un equipo para ver más", r.status == 403 and ids["bruno"] not in grupos()["Ventas Sur"]["members"], r.status)
        r = bruno.post(GR, [("op", "grupo_guardar"), ("id", sur["id"]), ("nombre", "Ventas Sur"), ("responsable", ids["bruno"])])
        b.ok("ni nombrarse responsable de un equipo", r.status == 403 and grupos()["Ventas Sur"]["lead"] == sur["lead"], r.status)
        r = bruno.post(US, dict(op="editar", id=ids["laura"], nombre="Laura", apellidos="Gil", responsable=ids["bruno"]))
        b.ok("ni nombrarse responsable directo de otra persona", r.status == 403 and jefe("laura") == ids["carla"], (r.status, jefe("laura")))
        e = ultimo(c, actor=login("bruno"))
        b.ok("Esos intentos quedan en el registro como denegados", bool(e) and e["result"].startswith("denegado"), e)

        # ── objetivo visible solo con permiso de importes ──
        r = ana.get(GR)
        b.ok("El objetivo del equipo se muestra con su avance a quien puede ver importes", "aceptado este mes" in r.text and "15.000,50 €" in r.text, r.status)
        javi = c.como("javi")
        aviso = "Tiene un objetivo mensual. No tienes permiso para ver importes."
        guarda = lambda quien, **mas: quien.post(GR, dict(dict(op="grupo_guardar", id=gid, nombre="Cuentas clave", responsable=ids["carlos"]), **mas))
        cuentas = lambda: (grupos()["Cuentas clave"]["description"], grupos()["Cuentas clave"]["goal"])
        edita = [("p.usuarios.ver", "5"), ("p.equipos.ver", "5"), ("p.equipos.crear", "5"), ("p.equipos.editar", "5")]
        personales(c, "ana", "javi", edita)
        for x, que in ((javi.get(GR), "la lista"), (javi.get(f"{GR}/{gid}"), "el formulario")):
            b.ok(f"Quien edita equipos sin ver importes encuentra en {que} que hay un objetivo, y no cuál es", x.status == 200 and aviso in x.text and not any(y in x.text for y in ("15000,50", "15.000,50", "1500050", "name=objetivo", "<progress")), resumen(x))
        r = guarda(javi, descripcion="La ha cambiado Javi")
        b.ok("Cambia lo demás y el objetivo se conserva", r.status == 303 and cuentas() == ("La ha cambiado Javi", 1500050), (r.status, cuentas()))
        prueba = [guarda(javi, descripcion="Otra vez", objetivo=x) for x in ("1", "15000,50")]
        b.ok("Si manda uno se le deniega, y acertar con el que hay contesta lo mismo que fallar", [x.status for x in prueba] == [403, 403] and prueba[0].text == prueba[1].text and cuentas() == ("La ha cambiado Javi", 1500050), ([x.status for x in prueba], cuentas()))
        b.ok("Tampoco lo pone al crear un equipo", javi.post(GR, dict(op="grupo_crear", tipo="equipo", nombre="Con objetivo", objetivo="1000")).status == 403 and "Con objetivo" not in grupos())
        presupuestos_ = [("p.presupuestos.ver", "5"), ("p.presupuestos.importes", "5")]
        personales(c, "ana", "javi", edita + presupuestos_)
        x = javi.get(GR)
        b.ok("Con los importes de los presupuestos y sin los del centro de mando, la tarjeta no lleva el objetivo ni en la barra", aviso in x.text and "<progress" not in x.text and "1500050" not in x.text, re.findall(r"<progress[^>]*>", x.text))
        personales(c, "ana", "javi", edita + presupuestos_ + [("p.mando.ver", "5"), ("p.mando.importes", "5")])
        x = javi.get(f"{GR}/{gid}")
        r = guarda(javi, descripcion="Con importes", objetivo="16000")
        b.ok("Con los dos permisos lo ve y lo cambia", "name=objetivo" in x.text and "value='15000,50'" in x.text and "aceptado este mes" in javi.get(GR).text and r.status == 303 and cuentas() == ("Con importes", 1600000), (r.status, cuentas()))
        personales(c, "ana", "javi")
        r = guarda(ana, descripcion="Renombrado")
        b.ok("Un formulario sin el campo no borra el objetivo", r.status == 303 and cuentas() == ("Renombrado", 1600000), (r.status, cuentas()))
        r = guarda(ana, descripcion="Renombrado", objetivo="")
        b.ok("y dejarlo vacío lo quita", r.status == 303 and cuentas() == ("Renombrado", 0), (r.status, cuentas()))

        # ── eliminar ──
        fichas_antes = json.dumps(c.estado()["contacts"], sort_keys=True)
        gente_antes = sorted(u["login"] for u in c.estado()["org"]["users"])
        r = ana.post(GR, dict(op="grupo_borrar", id=gid))
        b.ok("Eliminar un equipo no borra personas ni registros", r.status == 303 and "Cuentas clave" not in grupos() and json.dumps(c.estado()["contacts"], sort_keys=True) == fichas_antes
             and sorted(u["login"] for u in c.estado()["org"]["users"]) == gente_antes, r.status)
        b.ok("y queda en el registro", bool(ultimo(c, "grupo_eliminar", target="Cuentas clave")))
        b.ok("Los equipos de partida siguen ahí", antes <= set(grupos()), sorted(antes - set(grupos())))
