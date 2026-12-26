"""Bloque 2 · Roles a medida: crear, editar la matriz, duplicar, archivar y restaurar."""
from marco import *

ROLES = EQ + "/roles"


def directo(cli, rol, nombre, celdas):
    """Guarda un rol con las celdas ya convertidas (`p.<módulo>.<acción>` = alcance),
    como hace el formulario cuando vuelve de la verificación de identidad."""
    return cli.post(f"{ROLES}/{rol}", [("op", "rol_guardar"), ("id", rol), ("convertido", "1"), ("nombre", nombre)] + list(celdas))


def alcances(b, c, k, ana):
    """Los selectores «Ve», «Actúa sobre» y «Ve importes de», y guardar sin tocar."""
    ana.post(ROLES, dict(op="rol_crear", base="director-comercial", nombre="Ve todo con sus importes"))
    rid = rol_por_nombre(c, "Ve todo con sus importes")["id"]
    ruta, con = f"{ROLES}/{rid}", ("oportunidades", "presupuestos", "proyectos", "facturacion", "cobros")
    abre = lambda: tal_cual(ana.get(ruta).text, ruta)
    guarda = lambda campos: ana.post(ruta, campos + [("guardar", "1")])
    de = lambda m, *a: [celdas_rol(c, rid).get((m, x)) for x in a]
    b.igual("«Ve importes de» sale en los módulos que tienen «Importes» y alcance, y solo en ellos", sorted(n[2:] for n, _ in abre() if n.startswith("i.")), sorted(con))
    r = guardar_rol(c, "ana", rid, "Ve todo con sus importes", poner=["proyectos.importes"], alcance={f"{x}.{m}": n for m in con for x, n in (("v", 5), ("w", 1), ("i", 5))})
    b.ok("Un rol puede ver toda la empresa con todos los importes y trabajar solo lo suyo", r.status == 303 and de("oportunidades", "ver", "crear", "editar", "importes") == [5, 1, 1, 5] and de("presupuestos", "ver", "crear", "editar", "aprobar", "importes") == [5, 1, 1, 1, 5] and de("proyectos", "importes") == [5], celdas_rol(c, rid))
    b.ok("y al volver a abrirlo enseña los tres alcances guardados", {("v.presupuestos", "5"), ("w.presupuestos", "1"), ("i.presupuestos", "5")} <= set(abre()), abre())
    b.contiene("con «Ve importes de» junto a los otros dos selectores y una ayuda", visible(ana.get(ruta).text), "Actúa sobre", "Ve importes de", "nunca llega más lejos que «Ve» ni se amplía con él")
    guarda(cambia(abre(), v__presupuestos=3))
    b.igual("Los importes nunca llegan más lejos que «Ve»", de("presupuestos", "ver", "editar", "importes"), [3, 1, 3])
    guarda(cambia(abre(), v__presupuestos=5))
    b.igual("y ampliar «Ve» no los amplía", de("presupuestos", "ver", "editar", "importes"), [5, 1, 3])
    r = guarda(cambia(abre(), w__presupuestos=5))
    b.ok("Las acciones con importes siguen sin llegar más lejos que ellos, y se dice", de("presupuestos", "ver", "editar", "importes") == [5, 3, 3] and "Solo llega a «su equipo», como «Presupuestos · Importes»: Presupuestos · Crear" in visible(seguir(c, r).text), (de("presupuestos", "ver", "editar", "importes"), visible(seguir(c, r).text)[:600]))
    guarda(cambia(abre(), v__cobros=5, w__cobros=1, i__cobros=None))
    b.igual("Un formulario sin «Ve importes de» los lleva con las demás acciones, como antes", de("cobros", "ver", "importes"), [5, 1])
    directo(ana, rid, "Ve todo con sus importes", [("p.contactos.ver", "5"), ("p.facturacion.ver", "5")])
    guarda(cambia(abre(), a__presupuestos__ver="on", a__presupuestos__importes="on", a__facturacion__editar="on"))
    b.igual("En un módulo nuevo del rol, «Importes» empieza en lo suyo hasta que se elija más", de("presupuestos", "ver", "importes"), [5, 1])
    b.igual("también si se añaden porque otra casilla los necesita", de("facturacion", "ver", "editar", "importes"), [5, 1, 1])
    directo(ana, rid, "Ve todo con sus importes", [("p.contactos.ver", "5")] + [(f"p.{m}.{a}", n) for m in ("oportunidades", "proyectos") for a, n in (("ver", 5), ("importes", 1))])
    guarda(cambia(abre(), a__oportunidades__editar="on", a__proyectos__editar="on"))
    b.igual("Con solo «Ver» e «Importes» de los suyos, la acción que se marca llega hasta donde los importes, y no a toda la empresa", [de(m, "ver", "editar", "importes") for m in ("oportunidades", "proyectos")], [[5, 1, 1]] * 2)
    nora = f"{US}/{c.ids['nora']}"
    ana.post(US, dict(op="rol", id=c.ids["nora"], rol=rid))
    ana.post(nora, cambia(tal_cual(ana.get(nora).text, nora), o__proyectos__archivar="si"))
    b.igual("y a una persona de un rol que lo ve todo y trabaja solo lo suyo, «Permitir» otra acción se la da sobre lo suyo", c.usuario("nora")["custom"], {"proyectos": dict(archivar=1)})
    personales(c, "ana", "nora")
    ana.post(US, dict(op="rol", id=c.ids["nora"], rol="solo-lectura"))
    directo(ana, rid, "Ve todo con sus importes", [("p.contactos.ver", "5"), ("p.facturacion.ver", "5"), ("p.facturacion.editar", "1"), ("p.facturacion.importes", "1")])
    grupo = re.search(r"value='(\d+):1'[^>]*>Activar todo", re.search(r"<summary>Finanzas<.*", ana.get(ruta).text, re.S)[0])[1]
    r = ana.post(ruta, [(n, v) for n, v in abre() if n != "guardar"] + [("grupo", grupo + ":1")])
    dibujo = dict(tal_cual(r.text, ruta))
    b.ok("Activar un grupo sin JavaScript marca sus casillas con los alcances que se ven", tuple(dibujo.get(x) for x in ("v.cobros", "w.cobros", "i.cobros", "i.facturacion")) == ("5", "5", "1", "1") and "a.cobros.importes" in dibujo and "a.presupuestos.crear" not in dibujo, dibujo)

    # ── guardar sin tocar no cambia nada ──
    directo(ana, rid, "Ve todo con sus importes", [("p.contactos.ver", "5"), ("p.proyectos.ver", "5"), ("p.proyectos.crear", "3"), ("p.proyectos.editar", "1")])
    pagina = ana.get(ruta).text
    b.ok("Con un alcance distinto en cada acción, «Actúa sobre» dice «Según la acción» y cada una enseña el suyo", ("w.proyectos", "0") in tal_cual(pagina, ruta) and "Crear<small class=mxa>Su equipo</small>" in pagina and "Editar<small class=mxa>Solo los suyos</small>" in pagina)
    guarda(abre() + [("a.proyectos.archivar", "on")])
    b.igual("Marcar una acción más no toca las otras, y toma el alcance más corto", de("proyectos", "ver", "crear", "editar", "archivar"), [5, 3, 1, 1])
    guarda(cambia(abre(), w__proyectos=5))
    b.igual("Elegir un alcance en el selector lo pone en todas", de("proyectos", "ver", "crear", "editar", "archivar"), [5, 5, 5, 5])
    azar, cambian, mezcla = random.Random(20261224), [], 0
    for _ in range(40):
        directo(ana, rid, "Ve todo con sus importes", [(f"p.{m}.{a}", azar.choice([0, 1, 2, 3, 4, 5, 5]) if a != "ver" else azar.choice([0, 3, 5, 5, 5])) for m, a in k.rol("administrador")])
        antes, campos = celdas_rol(c, rid), abre()
        mezcla += sum(n.startswith("w.") and v == "0" for n, v in campos)
        r = guarda(campos)
        if r.status != 303 or celdas_rol(c, rid) != antes:
            cambian.append((r.status, antes, celdas_rol(c, rid)))
    b.ok("Abrir un rol y guardarlo sin tocar nada lo deja igual, con cualquier mezcla de alcances", not cambian and mezcla > 40, (len(cambian), mezcla, cambian[:1]))

    # ── lo guardado que las reglas de hoy ya no aplican ──
    b.sin("Al abrir un rol sin nada que advertir no sale ningún aviso", ana.get(ruta), "class='note warn'")
    cabeza, resto = c.copia().split(b"\n", 1)
    cabeza = json.loads(cabeza)
    viejo = next(x for x in cabeza["org"]["roles"] if x["id"] == rid)
    viejo["cells"] = {"contactos": {"ver": 5}, "presupuestos": {"ver": 5, "importes": 1, "editar": 5}, "contratos": {"ver": 5, "descargar": 5}, "agenda": {"ver": 5}}
    n = Empresa(vacia=True)
    try:
        r = subprocess.run([n.exe, "restore"], input=json.dumps(cabeza, ensure_ascii=False, separators=(",", ":")).encode() + b"\n" + resto, cwd=n.dir, env=n.env(), capture_output=True, timeout=120)
        assert r.returncode == 0, r.stderr[-300:]
        n.start()
        n.alta_2fa(OWNER)
        otra = n.como("ana")
        b.contiene("Al abrir un rol guardado con permisos que hoy no se aplican lo dice, como al guardarlo", visible(otra.get(ruta).text), "Sin efecto, porque falta «Seguimientos · Ver»: Agenda · Ver.", "Solo llega a «solo los suyos», como «Presupuestos · Importes»: Presupuestos · Editar, Contratos · Descargar.")
        antes = celdas_rol(n, rid)
        otra.post(ruta, tal_cual(otra.get(ruta).text, ruta) + [("guardar", "1")])
        b.igual("y al guardarlo queda como se ve", (antes[("presupuestos", "editar")], celdas_rol(n, rid)), (5, {("contactos", "ver"): 5, ("presupuestos", "ver"): 5, ("presupuestos", "importes"): 1, ("presupuestos", "editar"): 1, ("contratos", "ver"): 5, ("contratos", "descargar"): 1}))
        b.sin("sin nada que advertir", visible(otra.get(ruta).text), "Sin efecto", "Solo llega a")
    finally:
        n.close()
    ana.post(ROLES, dict(op="rol_archivar", id=rid))


def ejecutar(b):
    k = Catalogo()
    with Empresa() as c:
        ana, bruno = c.como("ana"), c.como("bruno")

        # ── crear desde una plantilla ──
        r = ana.post(ROLES, dict(op="rol_crear", base="solo-lectura", nombre="Auditor externo", descripcion="Consulta sin modificar."))
        b.estado("La propietaria crea un rol a medida a partir de «Solo lectura»", r, 303)
        rol = rol_por_nombre(c, "Auditor externo")
        b.ok("El rol nuevo existe, no es de sistema y no está archivado", bool(rol) and not rol["system"] and not rol["archived"], rol)
        rid = rol["id"]
        b.igual("El rol nuevo parte exactamente de las celdas de su plantilla", celdas_rol(c, rid), k.rol("solo-lectura"))
        b.ok("La creación del rol queda en el registro de actividad", ultimo(c, "rol_crear", target="Auditor externo") is not None)
        r = ana.post(ROLES, dict(op="rol_crear", base="solo-lectura", nombre="auditor EXTERNO"))
        b.estado("No se admite otro rol con el mismo nombre (sin distinguir mayúsculas)", r, 400)
        r = ana.post(ROLES, dict(op="rol_crear", base="no-existe", nombre="Rol sin base"))
        b.estado("No se puede crear un rol sin una plantilla de partida válida", r, 400)

        # ── editar la matriz desde el formulario ──
        r = guardar_rol(c, "ana", rid, "Auditor externo", poner=["facturacion.ver", "facturacion.importes", "facturacion.descargar", "c.notas"], quitar=["tablero.ver", "oportunidades.importes"], alcance={"v.contactos": 3, "w.contactos": 3, "i.facturacion": 5})
        b.estado("La propietaria guarda la matriz del rol a medida", r, 303)
        cel = celdas_rol(c, rid)
        b.ok("Las casillas marcadas quedan concedidas (Facturación: ver, importes y descargar)", all(cel.get(("facturacion", a)) == 5 for a in ("ver", "importes", "descargar")), cel)
        b.ok("Las casillas desmarcadas quedan retiradas (Tablero · Ver, Oportunidades · Importes)", ("tablero", "ver") not in cel and ("oportunidades", "importes") not in cel, cel)
        b.igual("El alcance elegido se guarda (Contactos: su equipo)", cel.get(("contactos", "ver")), 3)
        b.igual("El campo sensible marcado queda oculto en el rol (notas internas)", next(x for x in c.estado()["org"]["roles"] if x["id"] == rid)["hidden"], ["notas"])
        e = ultimo(c, "rol_editar", target="Auditor externo")
        b.ok("El cambio de matriz queda en el registro con el antes y el después", bool(e) and e["after"] and e["origin"] == "interfaz", e)
        # Dependencias al guardar: una acción sin «Ver» añade «Ver»; sin «Importes» no hay acciones con importes.
        r = guardar_rol(c, "ana", rid, "Auditor externo", poner=["cobros.crear"])
        cel = celdas_rol(c, rid)
        b.ok("Al marcar una acción sin «Ver» se añade «Ver» y, en módulos con importes, «Importes» (Cobros · Crear)", r.status == 303 and all(cel.get(("cobros", a)) for a in ("ver", "crear", "importes")), cel)
        aviso = seguir(c, r)
        b.contiene("El aviso explica que se ha añadido «Ver» porque otras casillas lo necesitaban", aviso, "Se ha añadido «Ver»")
        fila = lambda m: visible(re.search(rf"<tr><th scope=row><b>{m}</b>.*?(?=<td data-l)", ana.get(f"{ROLES}/{rid}").text, re.S)[0])
        b.ok("Un módulo sin alcance propio dice de cuál lo toma", fila("Vencimientos").endswith("Como en Cobros") and fila("Tareas").endswith("Como en Proyectos") and fila("Catálogo").endswith("Toda la empresa"), [fila(x) for x in ("Vencimientos", "Tareas", "Catálogo")])
        # Lo que ni así se puede conceder se dice, con el motivo, y no se añade sin preguntar.
        r = guardar_rol(c, "ana", rid, "Auditor externo", poner=["presupuestos.ver", "contratos.ver", "contratos.editar", "contratos.descargar", "contratos.enviar"], quitar=["presupuestos.importes"])
        cel = celdas_rol(c, rid)
        b.ok("«Contratos · Descargar» y «Enviar» sin los importes de Presupuestos no se conceden, y «Editar» sí", r.status == 303 and [cel.get(("contratos", a)) for a in ("editar", "descargar", "enviar")] == [5, None, None] and ("presupuestos", "importes") not in cel, cel)
        b.contiene("y el aviso dice qué se ha quitado y qué falta", visible(seguir(c, r).text), "Sin efecto, porque falta «Presupuestos · Importes»: Contratos · Enviar, Contratos · Descargar.")
        r = directo(ana, rid, "Auditor externo", [("p.contactos.ver", "5"), ("p.presupuestos.ver", "5"), ("p.presupuestos.importes", "1"), ("p.presupuestos.descargar", "5"), ("p.contratos.ver", "5"), ("p.contratos.descargar", "5")])
        b.contiene("Si solo se rebaja, dice hasta dónde queda y qué lo limita", visible(seguir(c, r).text), "Solo llega a «solo los suyos», como «Presupuestos · Importes»: Presupuestos · Descargar, Contratos · Descargar.")
        b.igual("y así se guarda", [celdas_rol(c, rid)[(m, "descargar")] for m in ("presupuestos", "contratos")], [1, 1])
        r = guardar_rol(c, "ana", rid, "Auditor externo", poner=["presupuestos.importes"], alcance={"w.presupuestos": 5, "i.presupuestos": 5})
        b.sin("Con los importes ya no hay nada que advertir", visible(seguir(c, r).text), "Sin efecto", "Solo llega a")
        r = guardar_rol(c, "ana", rid, "Auditor externo", quitar=["cobros.crear", "cobros.ver", "cobros.importes"])
        b.ok("Se pueden volver a quitar", r.status == 303 and not any(m == "cobros" for m, _ in celdas_rol(c, rid)))
        r = directo(ana, rid, "Auditor externo", [("p.presupuestos.ver", "5"), ("p.presupuestos.crear", "5"), ("p.contactos.ver", "5")])
        cel = celdas_rol(c, rid)
        b.ok("Guardar «Presupuestos · Crear» sin «Importes» no concede crear (dependencia de importes)", r.status == 303 and cel.get(("presupuestos", "ver")) == 5 and ("presupuestos", "crear") not in cel, cel)
        r = directo(ana, rid, "Auditor externo", [("p.presupuestos.crear", "5")])
        b.ok("Guardar una acción sin «Ver» en su módulo no concede nada", r.status == 303 and celdas_rol(c, rid) == {}, celdas_rol(c, rid))
        r = directo(ana, rid, "", [("p.contactos.ver", "5")])
        b.estado("Un rol no se puede guardar sin nombre", r, 400)
        r = directo(ana, rid, "Comercial", [("p.contactos.ver", "5")])
        b.estado("Un rol no puede tomar el nombre de otro", r, 400)
        r = directo(ana, rid, "Auditor externo", [("p.contactos.ver", "5"), ("p.agenda.ver", "5"), ("p.seguimientos.ver", "5"), ("p.inventado.ver", "5"), ("p.contactos.volar", "5"), ("p.mando.ejecutar", "5")])
        cel = celdas_rol(c, rid)
        b.ok("Los módulos y acciones que no existen se ignoran al guardar", r.status == 303 and set(cel) == {("contactos", "ver"), ("agenda", "ver"), ("seguimientos", "ver")}, cel)

        alcances(b, c, k, ana)

        # ── el cambio de un rol tiene efecto inmediato en quien lo tiene ──
        r = ana.post(US, dict(op="rol", id=c.ids["nora"], rol=rid))
        b.estado("La propietaria asigna el rol a medida a una persona", r, 303)
        nora = c.como("nora")
        b.ok("La persona con el rol a medida abre lo que el rol concede (Contactos) y no lo demás (Tablero, Informe)",
             nora.get("/contactos").status == 200 and nora.get("/tablero").status == 403 and nora.get("/informe").status == 403)
        directo(ana, rid, "Auditor externo", [("p.contactos.ver", "5"), ("p.informes.ver", "5")])
        b.ok("Al cambiar la matriz, el acceso de esa persona cambia en la siguiente petición, sin volver a entrar", nora.get("/informe").status == 200 and nora.get("/agenda").status == 403)

        # ── duplicar ──
        r = ana.post(ROLES, dict(op="rol_duplicar", id=rid, nombre="Auditor interno"))
        b.estado("La propietaria duplica el rol a medida", r, 303)
        copia = rol_por_nombre(c, "Auditor interno")
        b.ok("La copia tiene las mismas celdas que el original y es independiente", bool(copia) and copia["id"] != rid and celdas_rol(c, copia["id"]) == celdas_rol(c, rid))
        r = ana.post(ROLES, dict(op="rol_duplicar", id="facturacion"))
        copia2 = rol_por_nombre(c, "Copia de Facturación")
        b.ok("Duplicar sin nombre crea «Copia de …» con las celdas de la plantilla", r.status == 303 and bool(copia2) and celdas_rol(c, copia2["id"]) == k.rol("facturacion"))

        # ── archivar y restaurar ──
        r = ana.post(ROLES, dict(op="rol_archivar", id=rid))
        b.ok("Un rol con personas asignadas no se puede archivar", r.status == 400 and re.search(r"Hay \d+ personas? con este rol", r.text), f"{r.status} {resumen(r)}")
        aid = copia["id"]
        r = ana.post(ROLES, dict(op="rol_archivar", id=aid))
        b.ok("Un rol sin personas se archiva", r.status == 303 and next(x for x in c.estado()["org"]["roles"] if x["id"] == aid)["archived"])
        b.ok("El archivado queda en el registro", ultimo(c, "rol_archivar", target="Auditor interno") is not None)
        r = ana.post(US, dict(op="rol", id=c.ids["nora"], rol=aid))
        b.ok("Un rol archivado no se puede asignar a una persona existente", r.status == 400 and c.usuario("nora")["role"] == rid, f"{r.status} {resumen(r)}")
        r = ana.post(US, dict(op="crear", login=f"rita.archivo@{D}", nombre="Rita", apellidos="Archivo", rol=aid, modo="activar"))
        b.ok("Un rol archivado no se puede asignar al dar de alta", r.status == 400 and c.usuario(f"rita.archivo@{D}") is None, f"{r.status} {resumen(r)}")
        r = ana.post(US, dict(op="masivo", ids=str(c.ids["nora"]), accion="rol", rol=aid, confirmar="si"))
        b.ok("Un rol archivado no se puede asignar con una operación masiva", c.usuario("nora")["role"] == rid, f"{r.status} {resumen(r)}")
        asistente = ana.get(US + "/nuevo")
        b.sin("El asistente de alta no ofrece el rol archivado", asistente, f"value='{aid}'")
        r = ana.post(ROLES, dict(op="rol_restaurar", id=aid))
        b.ok("El rol archivado se puede restaurar", r.status == 303 and not next(x for x in c.estado()["org"]["roles"] if x["id"] == aid)["archived"])
        r = ana.post(US, dict(op="rol", id=c.ids["nora"], rol=aid))
        b.ok("Una vez restaurado, vuelve a poder asignarse", r.status == 303 and c.usuario("nora")["role"] == aid, f"{r.status} {resumen(r)}")
        b.ok("La restauración queda en el registro", ultimo(c, "rol_restaurar", target="Auditor interno") is not None)

        # ── roles protegidos ──
        for quien, cli in (("La propietaria", ana), ("El administrador", bruno)):
            for protegido in ("propietario", "administrador"):
                antes = celdas_rol(c, protegido)
                r = directo(cli, protegido, "Otro nombre", [("p.contactos.ver", "5")])
                b.ok(f"{quien} NO puede editar el rol «{k.nombres[protegido]}»", r.status == 403 and celdas_rol(c, protegido) == antes, f"{r.status} {resumen(r)}")
                r = cli.post(ROLES, dict(op="rol_archivar", id=protegido))
                b.ok(f"{quien} NO puede archivar el rol «{k.nombres[protegido]}»", r.status == 403 and not next(x for x in c.estado()["org"]["roles"] if x["id"] == protegido)["archived"], f"{r.status} {resumen(r)}")
                r = cli.post(ROLES, dict(op="rol_fabrica", id=protegido))
                b.estado(f"{quien} NO puede «restablecer de fábrica» el rol «{k.nombres[protegido]}»", r, 403)
        b.ok("Los intentos sobre roles protegidos quedan registrados como denegados", ultimo(c, result="denegado") is not None, [e for e in c.registro()][-3:])

        # ── nadie crea un rol con más permisos que los suyos ──
        # Un gestor con permiso para crear y editar roles, pero con pocos permisos propios.
        r = ana.post(ROLES, dict(op="rol_crear", base="personalizado", nombre="Gestor de roles"))
        gid = rol_por_nombre(c, "Gestor de roles")["id"]
        directo(ana, gid, "Gestor de roles", [(f"p.roles.{a}", "5") for a in ("ver", "crear", "editar", "archivar", "restaurar")] + [("p.contactos.ver", "5"), ("p.usuarios.ver", "5")])
        mias = celdas_rol(c, gid)
        r = ana.post(US, dict(op="rol", id=c.ids["javi"], rol=gid))
        b.estado("La propietaria nombra a un gestor de roles con pocos permisos propios", r, 303)
        javi = c.como("javi")
        b.estado("El gestor abre la página de roles", javi.get(ROLES), 200)
        r = javi.post(ROLES, dict(op="rol_duplicar", id="propietario", nombre="Casi propietario"))
        casi = rol_por_nombre(c, "Casi propietario")
        if b.ok("Duplicar «Propietario» da, como mucho, lo que ya tiene quien lo duplica", r.status == 303 and bool(casi) and all(mias.get(par, 0) >= v for par, v in celdas_rol(c, casi["id"]).items()), casi and casi["cells"]):
            b.ok("La copia no es el rol de propietario ni un rol de sistema", casi["id"] not in ("propietario", "administrador") and not casi["system"])
            r = directo(javi, casi['id'], "Casi propietario", [("p.roles.ver", "5"), ("p.contactos.ver", "5"), ("p.facturacion.ver", "5"), ("p.facturacion.importes", "5"), ("p.usuarios.ver", "5"), ("p.usuarios.crear", "5")])
            cel = celdas_rol(c, casi["id"])
            b.ok("El gestor NO puede ampliar esa copia con permisos que él no tiene (Facturación, crear usuarios)", r.status == 403 and ("facturacion", "ver") not in cel and ("usuarios", "crear") not in cel, f"{r.status} {resumen(r)} {cel}")
        r = javi.post(ROLES, dict(op="rol_duplicar", id="director-comercial", nombre="Director bis"))
        bis = rol_por_nombre(c, "Director bis")
        b.ok("Duplicar un rol con más permisos que los propios también se recorta a los del gestor", r.status == 303 and bool(bis) and all(mias.get(par, 0) >= v for par, v in celdas_rol(c, bis["id"]).items()), bis and bis["cells"])
        antes = celdas_rol(c, "facturacion")
        r = directo(javi, "facturacion", "Facturación", [("p.contactos.ver", "5")])
        b.ok("El gestor NO puede modificar un rol que tiene más permisos que él", r.status == 403 and celdas_rol(c, "facturacion") == antes, f"{r.status} {resumen(r)}")
        antes = celdas_rol(c, gid)
        r = directo(javi, gid, "Gestor de roles", [(f"p.{m}.{a}", "5") for (m, a) in k.rol("administrador")])
        b.ok("El gestor NO puede cambiar los permisos de su propio rol", r.status == 403 and celdas_rol(c, gid) == antes, f"{r.status} {resumen(r)}")
        r = javi.post(ROLES, dict(op="rol_fabrica", id="facturacion"))
        b.estado("El gestor NO puede restablecer de fábrica un rol con más permisos que él", r, 403)

        # ── valores de fábrica ──
        directo(ana, "marketing", "Marketing", [("p.contactos.ver", "5")])
        b.igual("Un rol predefinido (Marketing) se puede recortar", celdas_rol(c, "marketing"), {("contactos", "ver"): 5})
        r = ana.post(ROLES, dict(op="rol_fabrica", id="marketing"))
        b.ok("«Valores de fábrica» devuelve un rol predefinido a su plantilla", r.status == 303 and celdas_rol(c, "marketing") == k.rol("marketing"), f"{r.status} {resumen(r)}")
        r = ana.post(ROLES, dict(op="rol_fabrica", id=rid))
        b.estado("Un rol a medida no tiene valores de fábrica", r, 400)

        # ── quién puede tocar roles ──
        for clave, nombre in (("carla", "La directora comercial (sin permisos de roles)"), ("carlos", "Un comercial")):
            cli = c.como(clave)
            n = len(c.estado()["org"]["roles"])
            malos = [
                cli.post(ROLES, dict(op="rol_crear", base="solo-lectura", nombre=f"Rol de {clave}")),
                cli.post(ROLES, dict(op="rol_duplicar", id="propietario", nombre=f"Copia de {clave}")),
                directo(cli, rid, "Auditor externo", [("p.contactos.ver", "5")]),
                cli.post(ROLES, dict(op="rol_archivar", id=copia2["id"])),
                cli.post(ROLES, dict(op="rol_restaurar", id=copia2["id"])),
                cli.post(ROLES, dict(op="rol_fabrica", id="marketing")),
            ]
            b.ok(f"{nombre} NO puede crear, duplicar, editar, archivar, restaurar ni restablecer roles", all(r.status == 403 for r in malos) and len(c.estado()["org"]["roles"]) == n, [r.status for r in malos])
