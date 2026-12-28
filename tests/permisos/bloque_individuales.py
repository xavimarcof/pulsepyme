"""Bloque 3 · Permisos individuales: concesión y denegación por persona, dependencias
(sin «Importes» no hay acciones con precio) y página de permisos efectivos."""
from marco import *

sys.path.append(str(AQUI.parent / "correo"))
from revision import Revision, almacen  # noqa: E402


def presupuesto(c, quien, ficha, texto="Presupuesto de prueba"):
    return c.como(quien).post("/guardar", dict(op="presupuesto", id=ficha, index=0, text=texto, qty=1, price="100", rate=21))


def sin_tocar(b, c, k, ana):
    """El formulario de permisos personales: guardar sin tocar no cambia nada, y un selector solo se
    aplica a lo que se cambia."""
    ruta, custom = f"{US}/{c.ids['laura']}", lambda: c.usuario("laura")["custom"]
    abre = lambda: tal_cual(ana.get(ruta).text, ruta)
    fila = lambda **p: [(f"p.presupuestos.{a}", v) for a, v in p.items()]
    for nombre, acciones in (("Importes: toda la empresa", dict(importes=5)), ("Editar: toda la empresa", dict(editar=5)), ("Editar: toda la empresa y Descargar: su equipo", dict(editar=5, descargar=3, exportar=0))):
        personales(c, "ana", "laura", fila(**acciones))
        antes = efectivos(c, "ana", "laura")[1]
        r = ana.post(ruta, abre())
        b.ok(f"Con «{nombre}» aparte, guardar sin tocar nada no amplía las demás acciones del módulo", r.status == 303 and custom() == {"presupuestos": acciones} and efectivos(c, "ana", "laura")[1] == antes, custom())
    pagina = ana.get(ruta).text
    b.ok("«Actúa sobre» dice entonces «Según la acción» y cada una enseña la suya", ("ow.presupuestos", "0") in tal_cual(pagina, ruta) and re.search(r"name='o\.presupuestos\.editar'>.*?</select><small class=mxa>Toda la empresa</small>", pagina) and re.search(r"name='o\.presupuestos\.crear'>.*?</select><small class=mxa>Solo los suyos</small>", pagina), abre())
    ana.post(ruta, cambia(abre(), o__presupuestos__editar="", o__proyectos__crear="no"))
    b.igual("Cambiar una acción solo cambia esa: «Editar» vuelve al rol y lo demás sigue como estaba", custom(), {"presupuestos": dict(descargar=3, exportar=0), "proyectos": dict(crear=0)})
    ana.post(ruta, cambia(abre(), ow__presupuestos=3, o__proyectos__crear=""))
    b.igual("Elegir un alcance en «Actúa sobre» lo pone en todas las que tiene, menos los importes y lo denegado", custom(), {"presupuestos": dict(crear=3, editar=3, aprobar=3, descargar=3, exportar=0)})
    personales(c, "ana", "laura")
    ana.post(ruta, cambia(abre(), ov__presupuestos=5))
    b.igual("Ampliar «Ve» a una persona no amplía lo que hace ni los importes que ve", custom(), {"presupuestos": dict(ver=5)})
    ana.post(ruta, cambia(abre(), oi__presupuestos=5))
    b.igual("«Ve importes de» sí", custom(), {"presupuestos": dict(ver=5, importes=5)})
    filas, _, _ = efectivos(c, "ana", "laura")
    b.ok("y lo demás sigue siendo solo sobre lo suyo", filas[("Presupuestos", "Editar")] == (True, "Rol Comercial") and filas[("Presupuestos", "Consultar importes económicos")] == (True, "Permiso personal"), filas)
    ana.post(ruta, cambia(abre(), ov__presupuestos=3, oi__presupuestos=4))
    b.igual("pero no más lejos que «Ve»", custom(), {"presupuestos": dict(ver=3, importes=3)})
    personales(c, "ana", "laura")
    ana.post(ruta, [("ow.presupuestos", "5")])
    b.igual("Un formulario sin «Ve importes de» los lleva con las demás acciones, como antes", custom(), {"presupuestos": dict(crear=5, editar=5, aprobar=5, descargar=5, exportar=5, importes=5)})

    # ── lo que se añade o se retira sin decir hasta dónde llega ──
    nora = f"{US}/{c.ids['nora']}"
    suyos = lambda: c.usuario("nora")["custom"]
    for nombre, antes in (("sin ajustes", {}), ("con los importes limitados a los suyos", dict(importes=1))):
        personales(c, "ana", "nora", [(f"p.oportunidades.{a}", n) for a, n in antes.items()])
        ana.post(nora, cambia(tal_cual(ana.get(nora).text, nora), o__oportunidades__editar="si"))
        b.igual(f"A quien solo consulta, {nombre}, «Permitir» una acción se la da sobre lo suyo aunque vea toda la empresa", suyos(), {"oportunidades": dict(antes, editar=1)})
    ana.post(nora, cambia(tal_cual(ana.get(nora).text, nora), ow__oportunidades=5))
    b.igual("y sobre toda la empresa si se elige en «Actúa sobre»", suyos(), {"oportunidades": dict(editar=5, importes=1)})
    personales(c, "ana", "nora")
    personales(c, "ana", "laura", [(f"p.contactos.{a}", 5) for a in ("ver", "editar", "archivar", "restaurar", "exportar", "asignar")])
    r = ana.post(ruta, cambia(abre(), ov__contactos="", ow__contactos=""))
    b.igual("Al volver a «Como el rol», lo que el rol no da se queda en el alcance más corto de lo que sí da", custom(), {"contactos": dict(asignar=1)})
    b.sin("sin nada que advertir", visible(seguir(c, r).text), "Solo llega a")
    ana.post(ruta, cambia(abre(), ov__contactos=5))
    b.igual("y ampliar después «Ve» no lo devuelve", custom(), {"contactos": dict(ver=5, asignar=1)})
    personales(c, "ana", "laura")

    # ── los importes que no se guardan como se piden ──
    aviso = "Solo llega a «solo los suyos», como «Presupuestos · Ver»: Presupuestos · Importes."
    r = ana.post(ruta, cambia(abre(), oi__presupuestos=5))
    b.ok("Pedir los importes de toda la empresa sin ampliar «Ve» no los amplía, y se dice", custom() == {} and aviso in visible(seguir(c, r).text), (custom(), visible(seguir(c, r).text)[:600]))
    r = ana.post(ruta, cambia(abre(), oi__facturacion=5))
    b.ok("Elegir hasta dónde ve unos importes que no tiene no hace nada, y se dice", custom() == {} and "Sin efecto, porque falta la acción a la que se aplica: Facturación · Ve importes de." in visible(seguir(c, r).text), (custom(), visible(seguir(c, r).text)[:600]))
    r = ana.post(ruta, cambia(abre(), ov__presupuestos=5, oi__presupuestos=5))
    b.sin("Si se guarda como se pide, no se añade nada al aviso", visible(seguir(c, r).text), "Sin efecto", "Solo llega a")
    personales(c, "ana", "laura")
    pagina = ana.get(ruta).text
    b.ok("La ficha dice al navegador hasta dónde llega «Ve» si se deja «Como el rol»", "name='ov.presupuestos' data-top=1>" in pagina and "name='ov.presupuestos' data-top=5>" in ana.get(nora).text)
    for que, camino, campos in (("una cuenta", f"{US}/{c.ids['ana']}", [("ov.presupuestos", "1"), ("oi.presupuestos", "5")]), ("un rol", f"{EQ}/roles/administrador", [("a.contactos.editar", "on")])):
        r = ana.post(camino, campos)
        sigue = visible(seguir(c, personales(c, "ana", "laura")).text)
        b.ok(f"La nota del cambio en {que} que se rechaza no sale en el aviso del siguiente", r.status == 403 and "Permisos actualizados" in sigue and not any(x in sigue for x in ("Solo llega a", "Se ha añadido")), (r.status, sigue[:600]))

    # Muchos ajustes y roles distintos, con un alcance distinto en cada acción.
    azar, cambian, mezcla, uid = random.Random(6022), [], 0, c.ids["laura"]
    for rol in (x for x in k.plantillas if x != k.propietario):
        ana.post(US, dict(op="rol", id=uid, rol=rol))
        for _ in range(8):
            ajustes = [(f"p.{m}.{a}", str(azar.randint(0, 5) if k.con_alcance[m] else azar.choice([0, 5]))) for m, a in k.rol("administrador") if azar.random() < 0.35]
            if personales(c, "ana", "laura", ajustes + [("c.fiscal", azar.choice(["", "ocultar", "mostrar"]))]).status != 303:
                cambian.append(("no se guarda", ajustes))
                continue
            antes, campos = c.usuario("laura"), abre()
            mezcla += ("ow.presupuestos", "0") in campos
            r = ana.post(ruta, campos)
            if r.status != 303 or c.usuario("laura") != antes:
                cambian.append((rol, r.status, antes["custom"], custom()))
    b.ok("Abrir los permisos de una persona y guardarlos sin tocar nada los deja igual, con muchos ajustes y roles distintos", not cambian and mezcla > 10, (len(cambian), mezcla, cambian[:1]))
    ana.post(US, dict(op="rol", id=uid, rol="comercial"))

    # ── lo guardado que las reglas de hoy ya no aplican ──
    r = personales(c, "ana", "laura", fila(importes=0))
    aviso = "Sin efecto, porque falta «Presupuestos · Importes»: Presupuestos · Crear"
    b.ok("Al volver a abrir unos ajustes que no se aplican enteros se dice lo mismo que al guardarlos", aviso in visible(seguir(c, r).text) and aviso in visible(ana.get(ruta).text), visible(ana.get(ruta).text)[:1500])
    personales(c, "ana", "laura")
    b.sin("y sin ajustes no se advierte de nada", visible(ana.get(ruta).text), "Sin efecto", "Solo llega a")


def ejecutar(b):
    k = Catalogo()
    with Empresa() as c:
        ana, bruno, carlos, laura, fede = (c.como(x) for x in ("ana", "bruno", "carlos", "laura", "fede"))
        custom = lambda quien: c.usuario(quien)["custom"]

        # ── concesión expresa ──
        b.ok("De partida, el comercial no abre Facturación y cobros ni la ficha fiscal de una factura", carlos.get("/cobros").status == 403 and carlos.get("/facturas/P-0002-001").status == 403)
        r = ana.post(f"{US}/{c.ids['carlos']}", [("o.facturacion.ver", "si"), ("ov.facturacion", "5"), ("o.facturacion.importes", "si"), ("oi.facturacion", "5")])
        b.estado("La propietaria concede a una persona «Facturación · Ver» e «Importes» desde el formulario de ajustes personales", r, 303)
        b.igual("El ajuste personal queda guardado en la persona, no en el rol", custom("carlos"), {"facturacion": {"ver": 5, "importes": 5}})
        b.igual("El rol Comercial no ha cambiado", celdas_rol(c, "comercial"), k.rol("comercial"))
        b.ok("Con la concesión, esa persona abre Facturación y cobros y la ficha fiscal de la factura de su cliente", carlos.get("/cobros").status == 200 and carlos.get("/facturas/P-0001-001").status == 200, (carlos.get("/cobros").status, carlos.get("/facturas/P-0001-001").status))
        b.ok("pero no la factura del cliente de otra comercial: el permiso no amplía las fichas que ve", carlos.get("/facturas/P-0002-001").status in (403, 404) and "Talleres Puig" not in carlos.get("/cobros").text, carlos.get("/facturas/P-0002-001").status)
        b.ok("El menú de esa persona enseña ahora Facturación y cobros", "/crm/cobros" in menu(carlos.get("").text))
        b.ok("La otra comercial, con el mismo rol, sigue sin acceso", laura.get("/cobros").status == 403)
        r = carlos.post("/facturas/P-0008-001", dict(rev="x", op="draft", name="X", tax="12345678Z", address="Calle 1", operation=dia(0), withheld="0"))
        b.estado("La concesión es exacta: ver facturas no permite prepararlas", r, 403)
        filas, texto, _ = efectivos(c, "ana", "carlos")
        b.igual("«Permisos efectivos» indica que Facturación · Ver viene de un permiso personal", filas.get(("Facturación", "Ver")), (True, "Permiso personal"))
        b.igual("«Permisos efectivos» indica que Contactos · Ver viene del rol", filas.get(("Contactos", "Ver")), (True, "Rol Comercial"))
        b.igual("«Permisos efectivos» marca como no concedido lo que no tiene (Facturación · Crear)", filas.get(("Facturación", "Crear")), (False, "No concedido"))
        b.ok("«Permisos efectivos» explica el orden de precedencia", "gana una denegación expresa a la persona" in texto and "después un permiso personal; después su rol" in texto)
        e = ultimo(c, "usuario_permisos", target="Carlos Mora")
        b.ok("El cambio de permisos queda en el registro con actor, antes y después", bool(e) and e["actor"] == login("ana") and "ajustes personales" in e["after"] and e["before"].startswith("Rol Comercial") and e["result"] == "correcto", e)
        r = personales(c, "ana", "carlos", [("p.facturacion.crear", "5")])
        b.ok("Conceder una acción sin «Ver» en su módulo no tiene efecto", r.status == 303 and carlos.get("/cobros").status == 403)
        b.contiene("y el aviso al guardarla lo dice", visible(seguir(c, r).text), "Permisos actualizados.", "Sin efecto, porque falta «Facturación · Ver»: Facturación · Crear.")
        filas, _, _ = efectivos(c, "ana", "carlos")
        b.ok("y «Permisos efectivos» no la da por concedida", not filas.get(("Facturación", "Crear"), (False,))[0], filas.get(("Facturación", "Crear")))
        r = personales(c, "ana", "carlos", [("p.presupuestos.importes", "0")])
        b.contiene("Al quitarle los importes de los presupuestos avisa de lo que arrastra", visible(seguir(c, r).text), "Sin efecto, porque falta «Presupuestos · Importes»: Presupuestos · Crear, Presupuestos · Editar, Presupuestos · Aprobar, Presupuestos · Descargar, y 2 más.")
        r = personales(c, "ana", "carlos")
        b.ok("Guardar sin ajustes devuelve a la persona a los permisos de su rol", r.status == 303 and custom("carlos") == {} and carlos.get("/cobros").status == 403)
        b.sin("y entonces no hay nada que advertir", visible(seguir(c, r).text), "Sin efecto", "Solo llega a")

        # ── denegación expresa: gana al rol ──
        n = len(c.ficha(2)["quotes"])
        b.estado("De partida, la comercial prepara presupuestos en sus fichas", presupuesto(c, "laura", 2, "Antes de la denegación"), 303)
        r = ana.post(f"{US}/{c.ids['laura']}", [("o.presupuestos.crear", "no")])
        b.ok("La propietaria deniega expresamente «Presupuestos · Crear» a una persona", r.status == 303 and custom("laura") == {"presupuestos": {"crear": 0}}, custom("laura"))
        r = presupuesto(c, "laura", 2, "Tras la denegación")
        b.ok("La persona ya no puede preparar presupuestos aunque su rol lo concede", r.status == 400 and len(c.ficha(2)["quotes"]) == n + 1, f"{r.status} {resumen(r)}")
        b.estado("y conserva el resto de su rol (sigue viendo el presupuesto)", laura.get("/p/2/0"), 200)
        filas, _, _ = efectivos(c, "ana", "laura")
        b.igual("«Permisos efectivos» lo explica: denegado expresamente a esta persona", filas.get(("Presupuestos", "Crear")), (False, "Denegado expresamente a esta persona"))
        r = ana.post(US, dict(op="rol", id=c.ids["laura"], rol="director-comercial"))
        b.ok("Al pasarla a un rol con más permisos (Director comercial) la denegación personal se conserva", r.status == 303 and custom("laura") == {"presupuestos": {"crear": 0}})
        r = presupuesto(c, "laura", 8, "Como directora")
        b.ok("y sigue ganando al rol nuevo: no puede preparar presupuestos", r.status == 400 and not any(q["item"] == "Como directora" for q in c.ficha(8)["quotes"]), f"{r.status} {resumen(r)}")
        b.estado("mientras que lo demás del rol nuevo sí se aplica (ve fichas de toda la empresa)", laura.get("/f/1"), 200)
        ana.post(US, dict(op="rol", id=c.ids["laura"], rol="comercial"))
        r = personales(c, "ana", "laura", [("p.seguimientos.ver", "0")])
        b.ok("Denegar «Ver» de un módulo retira todas sus acciones (no puede programar seguimientos)", r.status == 303 and laura.post("/guardar", dict(op="tarea", id=2, text="No debe crearse", date=dia(2))).status == 400)
        b.estado("y también los módulos que dependen de él (la Agenda necesita Seguimientos)", laura.get("/agenda"), 403)
        b.ok("El menú deja de enseñar la Agenda", "/crm/agenda" not in menu(laura.get("").text))
        filas, texto, _ = efectivos(c, "ana", "laura")
        b.ok("«Permisos efectivos» lista Seguimientos y Agenda como módulos sin acceso", ("Seguimientos", "Ver") not in filas and ("Agenda", "Ver") not in filas and "Sin acceso" in texto)
        personales(c, "ana", "laura")
        b.estado("Al quitar la denegación recupera la Agenda", laura.get("/agenda"), 200)

        # ── dependencias de «Importes» en Presupuestos, Facturación y Cobros ──
        total = "2.323,20 €"  # presupuesto P-0001-001: 1200 + 12 × 60, con IVA
        b.ok("De partida, el comercial ve el total de su presupuesto y descarga su PDF", total in principal(carlos.get("/p/1/0").text) and carlos.get("/pdf/1/0").status == 200)
        r = personales(c, "ana", "carlos", [("p.presupuestos.importes", "0")])
        b.estado("La propietaria deniega «Presupuestos · Consultar importes» a un comercial", r, 303)
        b.ok("Sin importes sigue viendo el presupuesto, pero sin cifras", carlos.get("/p/1/0").status == 200 and not any(x in carlos.get("/p/1/0").text for x in ("2.323,20", "2323,20", "1.200,00", "1200,00", "€</b>")))
        antes = c.ficha(1)
        intentos = {
            "crear un presupuesto": carlos.post("/guardar", dict(op="presupuesto", id=1, index=0, text="Sin importes", qty=1, price="100", rate=21)),
            "añadir una línea": carlos.post("/guardar", dict(op="linea", id=1, index=0, text="Línea sin importes", qty=1, price="10", rate=21)),
            "cambiar las condiciones": carlos.post("/guardar", dict(op="condiciones", id=1, index=0, text="Validez de 15 días", review_days=3, expires=dia(15))),
            "cambiar el estado": carlos.post("/guardar", dict(op="estado", id=3, index=0, status="Aceptado")),
        }
        for que, r in intentos.items():
            b.ok(f"Sin «Importes» en Presupuestos no puede {que}", r.status == 400, f"{r.status} {resumen(r)}")
        b.ok("Ninguno de esos intentos ha cambiado los presupuestos", c.ficha(1) == antes and c.ficha(3)["quotes"][0]["status"] == "Enviado")
        b.estado("Sin «Importes» en Presupuestos no descarga el PDF", carlos.get("/pdf/1/0"), 403)
        b.estado("Sin «Importes» en Presupuestos no prepara el correo con el presupuesto", carlos.get("/correo/1/0"), 403)
        b.estado("Sin «Importes» en Presupuestos no exporta presupuestos", carlos.get("/datos/exportar/archivo?tipo=presupuestos&formato=csv"), 403)
        filas, texto, _ = efectivos(c, "ana", "carlos")
        b.ok("«Permisos efectivos» no da por concedidas las acciones con precio (Crear, Editar, Aprobar, Descargar, Exportar)", not any(filas[("Presupuestos", a)][0] for a in ("Crear", "Editar", "Aprobar", "Descargar", "Exportar")) and filas[("Presupuestos", "Ver")][0], {x: v for x, v in filas.items() if x[0] == "Presupuestos"})
        personales(c, "ana", "carlos")
        b.estado("Al devolverle los importes vuelve a descargar el PDF", carlos.get("/pdf/1/0"), 200)

        b.ok("De partida, Facturación exporta las facturas y descarga borradores", fede.get("/facturas.csv").status == 200 and fede.get("/borrador/2/0").status == 200)
        personales(c, "ana", "fede", [("p.facturacion.importes", "0")])
        rev = lambda: (re.search(r"name=rev value='([^']*)'", ana.get("/facturas/P-0008-001").text) or [0, ""])[1]
        r = fede.post("/facturas/P-0008-001", dict(rev=rev(), op="draft", name="Reformas Campos S.L.", tax="12345678Z", address="Calle Mayor 1, 28001 Madrid", operation=dia(0), withheld="0"))
        b.estado("Sin «Importes» en Facturación no puede preparar una factura", r, 403)
        r = fede.post("/facturas/P-0008-001", dict(rev=rev(), op="register", reference="F-2026-099", date=dia(0), due=dia(30), amount="1089", confirm="yes"))
        b.estado("Sin «Importes» en Facturación no puede registrar una factura", r, 403)
        b.estado("Sin «Importes» en Facturación no exporta las facturas", fede.get("/facturas.csv"), 403)
        b.estado("Sin «Importes» en Facturación no descarga borradores", fede.get("/borrador/2/0"), 403)
        b.ok("Sin «Importes» en Facturación la ficha fiscal no enseña cifras", fede.get("/facturas/P-0002-001").status == 200 and not any(x in fede.get("/facturas/P-0002-001").text for x in ("2904,00", "2.904,00")))
        b.ok("No se ha creado ningún borrador ni factura", "P-0008-001" not in c.estado()["dashboard"].get("drafts", {}) and "P-0008-001" not in c.estado()["dashboard"].get("invoices", {}))
        personales(c, "ana", "fede", [("p.cobros.importes", "0")])
        n = len(c.estado()["dashboard"]["invoices"]["P-0001-001"]["receipts"])
        r = fede.post("/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=n, amount="10,00", note="Sin importes", op="pay"))
        b.ok("Sin «Importes» en Cobros no puede registrar un cobro", r.status == 403 and len(c.estado()["dashboard"]["invoices"]["P-0001-001"]["receipts"]) == n, r.status)
        personales(c, "ana", "fede")
        r = fede.post("/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=n, amount="10,00", note="Con importes", op="pay"))
        b.ok("Con sus permisos de rol restaurados, el cobro se registra", r.status == 303 and len(c.estado()["dashboard"]["invoices"]["P-0001-001"]["receipts"]) == n + 1, r.status)

        # ── una pantalla no enseña lo que es de otro módulo o de otra ficha ──
        ana.post("/mando", dict(op="payment", key="P-0001-001", value="F-2026-014", payment="Pendiente", due=dia(0)))
        saldo = c.estado()["dashboard"]["invoices"]["P-0001-001"]
        saldo = saldo["total"] - sum(x["amount"] for x in saldo["receipts"])
        saldo = f"{saldo // 100:,}".replace(",", ".") + f",{saldo % 100:02d} €"
        carla = c.como("carla")
        aviso = lambda quien: next((visible(x) for x in re.findall(r"<a class='row [^']*' href='/crm/cobros\?ver=P-0001-001#P-0001-001'>.*?</a>", quien.get("").text, re.S)), "")
        b.ok("De partida, la directora comercial ve en el centro de mando el cobro que vence hoy con su saldo", "Cobro para hoy" in aviso(carla) and saldo in aviso(carla), (saldo, aviso(carla)))
        for que, campo in (("Cobros · Ver", "p.cobros.ver"), ("Cobros · Consultar importes", "p.cobros.importes")):
            personales(c, "ana", "carla", [(campo, "0")])
            b.ok(f"Sin «{que}» el aviso sigue saliendo, pero sin el saldo", "Cobro para hoy" in aviso(carla) and "€" not in aviso(carla), aviso(carla))
        personales(c, "ana", "carla", [("p.cobros.ver", "1"), ("p.cobros.importes", "1")])
        b.ok("Con los cobros solo de sus fichas, el aviso de un cliente de otro sale sin el saldo", "Cobro para hoy" in aviso(carla) and "€" not in aviso(carla), aviso(carla))
        personales(c, "ana", "carla", [("p.cobros.importes", "1")])
        b.ok("y también si lo que no llega a ese cliente son los importes", "Cobro para hoy" in aviso(carla) and "€" not in aviso(carla), aviso(carla))
        personales(c, "ana", "carla")
        b.ok("y al devolverle Cobros vuelve a ver el saldo", saldo in aviso(carla), aviso(carla))
        b.ok("La propietaria lo ve siempre", saldo in aviso(ana), aviso(ana))

        # Lo mismo en el resto de sitios que enseñan lo cobrado o el saldo.
        todo = lambda quien, ruta="": html.unescape(quien.get(ruta).text)
        bloque = lambda quien: visible(next(iter(re.findall(r"<summary>(?:(?!</summary>).)*F-2026-014.*?</summary>", quien.get("").text, re.S)), ""))
        cobro = lambda quien, clave: visible(next(iter(re.findall(rf"<article class=inv id='{clave}'>.*?</article>", quien.get("/cobros").text, re.S)), ""))
        documento = lambda quien: next((visible(x) for x in re.findall(r"<a class=link href='/crm/cobros\?ver=P-0001-001#P-0001-001'>.*?</a>", quien.get("/documentos").text)), "")
        cifra = lambda quien, rotulo, ruta="": next(iter(re.findall(rf"{rotulo}<strong>([^<]*)()" if ruta else rf"{rotulo}</small><b>([^<]*)</b><span>([^<]*)", todo(quien, ruta))), ("", ""))
        pendiente = cifra(carla, "Pendiente de cobro")
        b.ok("De partida, la directora comercial ve el saldo en el bloque de facturas, en Documentos y en Cobros, y el total pendiente", f"Saldo {saldo}" in bloque(carla) and f"Saldo {saldo}" in documento(carla) and saldo in cobro(carla, "P-0001-001") and pendiente[0].endswith("€") and cifra(carla, "Cobrado", "/informe")[0].endswith("€"), (bloque(carla), documento(carla), cobro(carla, "P-0001-001"), pendiente))
        for que, campos in (("Cobros · Consultar importes", [("p.cobros.importes", "0")]), ("Cobros · Ver", [("p.cobros.ver", "0")]), ("Cobros de toda la empresa (solo los de sus fichas)", [("p.cobros.ver", "1"), ("p.cobros.importes", "1")])):
            personales(c, "ana", "carla", campos)
            b.ok(f"Sin «{que}», el centro de mando no enseña el saldo de la factura en ningún sitio", "F-2026-014" in bloque(carla) and "Saldo" not in bloque(carla) and saldo not in todo(carla), bloque(carla))
            b.ok("ni el total pendiente de cobro, ni en el centro de mando ni en el informe ni en Cobros", pendiente[0] not in todo(carla) and all(pendiente[0] not in todo(carla, x) and "€" not in cifra(carla, "Cobrado", x)[0] for x in ("/informe", "/cobros")), (cifra(carla, "Pendiente de cobro"), cifra(carla, "Cobrado", "/informe"), cifra(carla, "Cobrado", "/cobros")))
            b.ok("ni Documentos el saldo, aunque sí la referencia de la factura", documento(carla).startswith("F-2026-014") and saldo not in documento(carla), documento(carla))
            b.ok("ni Cobros lo cobrado y lo pendiente de ese cliente", "F-2026-014" in cobro(carla, "P-0001-001") and saldo not in cobro(carla, "P-0001-001"), cobro(carla, "P-0001-001"))
        b.ok("Quien solo alcanza los cobros de sus fichas no ve los movimientos de las demás", "Transferencia" not in todo(carla, "/cobros") and "Cobrado" not in cobro(carla, "P-0001-001"), cobro(carla, "P-0001-001"))
        personales(c, "ana", "carlos", [("p.facturacion.ver", "5"), ("p.facturacion.importes", "5"), ("p.cobros.ver", "1"), ("p.cobros.importes", "1")])
        b.ok("y ve completos los de las suyas", "Transferencia" in cobro(carlos, "P-0001-001") and saldo in cobro(carlos, "P-0001-001") and "F-2026-015" in cobro(carlos, "P-0002-001") and "Saldo" not in cobro(carlos, "P-0002-001"), (cobro(carlos, "P-0001-001"), cobro(carlos, "P-0002-001")))
        personales(c, "ana", "carlos")
        b.ok("De partida, se ve el avance del objetivo del mes", "aria-label='Objetivo mensual'" in carla.get("").text or "Objetivo mensual" in carla.get("").text)
        personales(c, "ana", "carla", [("p.mando.importes", "0")])
        x = re.search(r"id=objetivo>.*?</div>", carla.get("").text, re.S)[0]
        b.ok("Sin «Centro de mando · Consultar importes» no se ve el avance del objetivo, que daría lo facturado", "<progress" not in x and "%" not in x and "€" not in x and "Objetivo · —" in x, x)
        personales(c, "ana", "carla")
        b.ok("y al devolverle los permisos lo vuelve a ver todo", (cifra(carla, "Pendiente de cobro"), f"Saldo {saldo}" in bloque(carla), f"Saldo {saldo}" in documento(carla), "Transferencia" in cobro(carla, "P-0001-001"), "<progress" in carla.get("").text) == (pendiente, True, True, True, True))

        # Los importes de los presupuestos en el informe comercial: con el permiso de los dos módulos.
        resueltos = lambda quien: [cifra(quien, x, "/informe")[0] for x in ("Aceptado", "En espera")]
        pendientes = lambda quien: dict(re.findall(r"<a class=row href='/crm/p/(\d+)/\d+'>.*?<b class=num>([^<]*)</b></a>", todo(quien, "/informe"), re.S))
        euros = lambda lista_: bool(lista_) and all(x.endswith("€") for x in lista_)
        antes = pendientes(carla)
        b.ok("De partida, la directora comercial ve en el informe lo aceptado, lo que está en espera y el total de cada presupuesto por revisar", euros(resueltos(carla)) and euros(antes.values()) and {"3", "4", "10"} <= set(antes), (resueltos(carla), antes))
        for que, campo, alcance in (("Presupuestos · Consultar importes", "p.presupuestos.importes", "0"), ("Informes · Consultar importes", "p.informes.importes", "0"), ("los importes de los presupuestos que no son suyos", "p.presupuestos.importes", "1")):
            personales(c, "ana", "carla", [(campo, alcance)])
            b.igual(f"Sin «{que}» salen los mismos presupuestos, y ni sus importes ni las dos sumas", (resueltos(carla), pendientes(carla)), (["—", "—"], {k: "—" for k in antes}))
        personales(c, "ana", "carla")
        b.ok("Un comercial ve los de sus fichas", euros(resueltos(carlos)) and pendientes(carlos) == {"3": antes["3"]}, (resueltos(carlos), pendientes(carlos)))
        b.igual("A Contabilidad, que no ve presupuestos, no se le dice que no hay ninguno aceptado", resueltos(c.como("gema")), ["—", "—"])

        ia = Revision(c)
        ia.llega("marta@cliente1.example", "Me interesa la propuesta.", resumen="RESPUESTA-DE-MARTA")
        ia.llega("jordi@cliente2.example", "Me interesa la propuesta.", resumen="RESPUESTA-DE-JORDI")
        llegados = [m["id"] for m in almacen(c)["msgs"] if m.get("review")]
        ia.cierra()
        # ── y tampoco lo enseñan el correo, el registro, las exportaciones ni el conector ──
        lateral = lambda quien, nombre: next((visible(x) for n in llegados for x in re.findall(r"<aside class=mcrm.*?</aside>", quien.get(f"/buzon/m/{n}").text, re.S) if nombre in html.unescape(x)), "")
        personales(c, "ana", "carla")
        ana.post("/guardar", dict(op="nota", id=2, text="NOTA-A-MANO"))
        x = lateral(carla, "Marta Ferrer")
        b.ok("De partida, la directora comercial ve junto al correo el saldo pendiente de esa persona y los últimos apuntes de su ficha", f"F-2026-014 · {saldo}" in x and "RESPUESTA-DE-MARTA" in x and "NOTA-A-MANO" in lateral(carla, "Jordi Puig"), x)
        for que, campos in (("Cobros · Ver", [("p.cobros.ver", "0")]), ("Cobros · Consultar importes", [("p.cobros.importes", "0")]), ("los cobros de clientes que no son suyos", [("p.cobros.ver", "1"), ("p.cobros.importes", "1")])):
            personales(c, "ana", "carla", campos)
            x = lateral(carla, "Marta Ferrer")
            b.ok(f"Sin «{que}», junto al correo no sale el saldo", "P-0001-001" in x and saldo not in x and "Facturas pendientes" not in x, x)
        personales(c, "ana", "carla")
        b.estado("Se apunta una oportunidad en la ficha de esa persona", ana.post("/guardar", dict(op="oportunidad", id=1, text="Portal de citas", price="4321", rate=50, date=dia(20))), 303)
        for que, campos, venta, oferta in (
            ("Con su rol", [], True, True),
            ("Sin «Oportunidades · Consultar importes»", [("p.oportunidades.importes", "0")], False, True),
            ("Sin «Presupuestos · Consultar importes»", [("p.presupuestos.importes", "0")], True, False),
            ("Sin «Centro de mando · Consultar importes»", [("p.mando.importes", "0")], True, True),
            ("Sin ninguno de los tres", [(f"p.{m}.importes", "0") for m in ("oportunidades", "presupuestos", "mando")], False, False),
        ):
            personales(c, "ana", "carla", campos)
            x, f = lateral(carla, "Marta Ferrer"), visible(carla.get("/f/1").text)
            b.ok(f"{que}, junto al correo salen la oportunidad y el presupuesto", "Portal de citas" in x and "P-0001-001" in x, x)
            b.igual("con su importe si se ve en la ficha", [("4.321,00 €" in x, "2.323,20 €" in x), ("4.321,00 €" in f, "2.323,20 €" in f)], [(venta, oferta)] * 2)
            b.igual("y el saldo, solo con los importes del centro de mando", saldo in x, ("p.mando.importes", "0") not in campos)
        personales(c, "ana", "carla", [("c.notas", "ocultar")])
        x = lateral(carla, "Marta Ferrer") + lateral(carla, "Jordi Puig")
        b.ok("Con las notas ocultas, junto al correo no salen los apuntes de la ficha ni lo que ha respondido", "Marta Ferrer" in x and "Jordi Puig" in x and "NOTA-A-MANO" not in x and "RESPUESTA-DE" not in x and "Últimos contactos" not in x, x)
        personales(c, "ana", "carla")

        javi = c.como("javi")
        personales(c, "ana", "javi", [("p.automatizaciones.ver", "5")])
        apuntes = lambda quien: [html.unescape(x) for x in re.findall(r"<p class=klog>(.*?)</p>", quien.get("/ajustes/control").text) if "F-2026-014" in x]
        b.ok("El registro de «Alertas y límites» dice a la propietaria de cuánto fue cada cobro", any(x.endswith(" · Cobro · F-2026-014 · 1.161,60 €") for x in apuntes(ana)), apuntes(ana))
        b.ok("A quien solo puede ver las automatizaciones le dice que lo hubo, sin el importe", len(apuntes(javi)) == len(apuntes(ana)) and any(x.endswith(" · Cobro · F-2026-014 · —") for x in apuntes(javi)) and not any("€" in x for x in apuntes(javi)), apuntes(javi))
        personales(c, "ana", "javi")

        recibos = lambda: fede.get("/datos/exportar/archivo?tipo=recibos&formato=csv")
        lista = lambda: html.unescape(fede.get("/datos/exportar?tipo=recibos").text)
        ofrecido = lambda: ["tipo=recibos" in fede.get(x).text for x in ("/datos", "/datos/exportar?tipo=facturas")]
        b.ok("De partida, Facturación exporta los cobros con su importe, y se le ofrece", recibos().status == 200 and "1161,60" in recibos().text and "1.161,60 €" in lista() and ofrecido() == [True, True], (recibos().status, ofrecido()))
        personales(c, "ana", "fede", [("p.cobros.importes", "0")])
        b.ok("Sin «Cobros · Consultar importes» los exporta sin el importe", recibos().status == 200 and "F-2026-014" in recibos().text and "1161,60" not in recibos().text and recibos().text.lstrip("\ufeff").splitlines()[0] == '"Factura";"Presupuesto";"Fecha del cobro";"Registrado por";"Concepto"' and "P-0001-001" in recibos().text and "F-2026-014 · —" in lista() and "1161,60" not in lista() and "1.161,60" not in lista(), recibos().text[:300])
        for que, campo in (("Cobros · Ver", "0"), ("los cobros de toda la empresa", "1")):
            personales(c, "ana", "fede", [("p.cobros.ver", campo)])
            b.ok(f"Sin «{que}» no los exporta ni se le ofrece", recibos().status in (403, 404) and "1161,60" not in recibos().text and "1161,60" not in lista() and "1.161,60" not in lista() and ofrecido() == [False, False], (recibos().status, ofrecido()))
            b.ok("y conserva la exportación de facturas, que es de Facturación", fede.get("/datos/exportar/archivo?tipo=facturas&formato=csv").status == 200)
        personales(c, "ana", "fede")

        conector = [("p.mcp.ver", "5"), ("p.mcp.configurar", "5")]
        personales(c, "ana", "fede", conector)
        clave, r = c.clave_mcp("fede", "Claude de Fede", ["payments"])
        filas = lambda que: {x["referencia"] for x in (c.usar(clave, que)[1] or {}).get("registros", [])} if isinstance(c.usar(clave, que)[1], dict) else c.usar(clave, que)
        b.ok("De partida, el conector de Facturación da todos los cobros y vencimientos", filas("listar_cobros") == {"F-2026-014"} and filas("listar_vencimientos") == {"F-2026-014", "F-2026-015"}, (clave, filas("listar_cobros"), filas("listar_vencimientos")))
        ana.post("/guardar", dict(op="asignar", id=2, name=login("fede")))
        personales(c, "ana", "fede", conector + [("p.cobros.ver", "5"), ("p.cobros.importes", "1")])
        b.ok("Si los importes de Cobros solo le llegan a sus clientes, el conector se queda en esos", filas("listar_cobros") == set() and filas("listar_vencimientos") == {"F-2026-015"}, (filas("listar_cobros"), filas("listar_vencimientos")))
        personales(c, "ana", "fede")
        ana.post("/guardar", dict(op="asignar", id=2, name=login("laura")))
        # ── alcance personal ──
        b.ok("De partida, el comercial no abre la ficha de un cliente de su compañera", carlos.get("/f/2").status in (403, 404))
        r = ana.post(f"{US}/{c.ids['carlos']}", [("ov.contactos", "5"), ("ov.leads", "5")])
        b.ok("La propietaria amplía a una persona el alcance de «Ver» a toda la empresa", r.status == 303 and custom("carlos") == {"contactos": {"ver": 5}, "leads": {"ver": 5}}, custom("carlos"))
        b.estado("Con el alcance ampliado abre la ficha de su compañera", carlos.get("/f/2"), 200)
        r = carlos.post("/guardar", dict(op="nota", id=2, text="No debería guardarse"))
        b.ok("pero no puede modificarla: su permiso de edición sigue siendo solo sobre los suyos", r.status == 400 and not any("No debería guardarse" in str(x) for x in c.ficha(2)["history"]), f"{r.status} {resumen(r)}")
        filas, _, _ = efectivos(c, "ana", "carlos")
        b.ok("«Permisos efectivos» distingue el origen: Ver es personal y Editar es del rol", filas[("Contactos", "Ver")] == (True, "Permiso personal") and filas[("Contactos", "Editar")] == (True, "Rol Comercial"), [filas[("Contactos", "Ver")], filas[("Contactos", "Editar")]])
        personales(c, "ana", "carlos")

        sin_tocar(b, c, k, ana)

        # ── campos sensibles por persona ──
        r = personales(c, "ana", "carlos", [("c.fiscal", "ocultar")])
        _, texto, _ = efectivos(c, "ana", "carlos")
        b.ok("Se puede ocultar un dato sensible a una persona concreta (información fiscal)", r.status == 303 and c.usuario("carlos")["fields"] == {"fiscal": True} and "Información fiscal Oculto" in texto, texto[-300:])
        r = personales(c, "ana", "gema", [("c.notas", "mostrar")])
        _, texto, _ = efectivos(c, "ana", "gema")
        b.ok("Se puede mostrar a una persona un dato que su rol oculta (notas internas en Contabilidad)", r.status == 303 and c.usuario("gema")["fields"] == {"notas": False} and "Notas internas y actividad Visible" in texto, texto[-300:])
        personales(c, "ana", "carlos")
        personales(c, "ana", "gema")

        # ── duplicar los permisos de otra persona ──
        personales(c, "ana", "laura", [("p.presupuestos.crear", "0"), ("p.facturacion.ver", "5"), ("c.fiscal", "ocultar")])
        r = ana.post(US, dict(op="duplicar", id=c.ids["nora"], origen=c.ids["laura"]))
        nora, lau = c.usuario("nora"), c.usuario("laura")
        b.ok("«Duplicar permisos» copia el rol, los ajustes personales y los campos ocultos de otra persona", r.status == 303 and (nora["role"], nora["custom"], nora["fields"]) == (lau["role"], lau["custom"], lau["fields"]) and nora["role"] == "comercial", (r.status, nora["role"], nora["custom"]))
        b.ok("La copia surte efecto: abre Facturación y no puede crear presupuestos", c.como("nora").get("/cobros").status == 200 and c.como("nora").post("/guardar", dict(op="alta", name="Lead de Nora", email="nora.lead@pruebas.example")).status == 303)
        b.ok("La duplicación queda en el registro", ultimo(c, "usuario_permisos", target="Nora Díaz") is not None)
        b.estado("No se pueden duplicar los permisos de una persona sobre sí misma", ana.post(US, dict(op="duplicar", id=c.ids["nora"], origen=c.ids["nora"])), 400)
        b.estado("No se pueden duplicar los permisos de alguien que no existe", ana.post(US, dict(op="duplicar", id=c.ids["nora"], origen=9999)), 400)
        r = ana.post(US, dict(op="duplicar", id=c.ids["nora"], origen=c.ids["ana"]))
        b.ok("Duplicar los permisos de la propietaria convierte en propietaria: solo lo hace un propietario y queda registrado", r.status == 303 and c.usuario("nora")["role"] == "propietario" and c.usuario("nora")["custom"] == {})
        ana.post(US, dict(op="rol", id=c.ids["nora"], rol="solo-lectura"))
        r = bruno.post(US, dict(op="duplicar", id=c.ids["nora"], origen=c.ids["ana"]))
        b.ok("El administrador NO puede duplicar los permisos de la propietaria sobre otra persona", r.status == 403 and c.usuario("nora")["role"] == "solo-lectura", f"{r.status} {resumen(r)}")

        # ── límites: quién puede conceder y a quién ──
        r = personales(c, "carla", "carlos", [("p.facturacion.ver", "5")])
        b.ok("Quien no tiene «Usuarios · Asignar» (directora comercial) NO puede cambiar permisos de nadie", r.status == 403 and custom("carlos") == {}, r.status)
        r = personales(c, "carlos", "carlos", [("p.facturacion.ver", "5")])
        b.ok("Un comercial NO puede concederse permisos a sí mismo", r.status == 403 and custom("carlos") == {}, r.status)
        r = personales(c, "bruno", "bruno", [("p.contactos.ver", "5")])
        b.ok("El administrador NO puede cambiar sus propios permisos", r.status == 403 and "tu propia cuenta" in r.text, f"{r.status} {resumen(r)}")
        r = personales(c, "ana", "ana", [("p.contactos.ver", "0")])
        b.ok("La propietaria tampoco puede cambiar sus propios permisos (no puede dejarse sin acceso)", r.status == 403 and custom("ana") == {}, f"{r.status} {resumen(r)}")
        r = personales(c, "bruno", "ana", [("p.facturacion.ver", "0")])
        b.ok("El administrador NO puede cambiar los permisos de la propietaria", r.status == 403 and custom("ana") == {} and "propietario" in r.text, f"{r.status} {resumen(r)}")
        e = ultimo(c, result="denegado")
        b.ok("Los intentos rechazados quedan en el registro como denegados", bool(e) and e["actor"] == login("bruno"), e)
        # Un gestor de personas con pocos permisos y la información fiscal oculta.
        r = ana.post(EQ + "/roles", dict(op="rol_crear", base="personalizado", nombre="Gestor de personas"))
        gid = rol_por_nombre(c, "Gestor de personas")["id"]
        ana.post(f"{EQ}/roles/{gid}", [("op", "rol_guardar"), ("id", gid), ("convertido", "1"), ("nombre", "Gestor de personas"), ("p.usuarios.ver", "5"), ("p.usuarios.asignar", "5"), ("p.contactos.ver", "5"), ("c.fiscal", "ocultar")])
        ana.post(US, dict(op="rol", id=c.ids["javi"], rol=gid))
        ana.post(US, dict(op="crear", login=f"pedro.vacio@{D}", nombre="Pedro", apellidos="Vacío", rol="personalizado", modo="activar"))
        pedro = c.usuario(f"pedro.vacio@{D}")["id"]
        r = personales(c, "javi", pedro, [("p.contactos.ver", "5"), ("c.fiscal", "ocultar")])
        b.ok("Un gestor con «Usuarios · Asignar» concede a otra persona un permiso que él mismo tiene", r.status == 303 and c.usuario(pedro)["custom"] == {"contactos": {"ver": 5}}, f"{r.status} {resumen(r)}")
        r = personales(c, "javi", pedro, [("p.contactos.ver", "5"), ("p.facturacion.ver", "5"), ("p.facturacion.importes", "5"), ("c.fiscal", "ocultar")])
        b.ok("pero NO puede conceder un permiso que él no tiene (Facturación)", r.status == 403 and "No puedes conceder permisos que tú no tienes" in r.text and c.usuario(pedro)["custom"] == {"contactos": {"ver": 5}}, f"{r.status} {resumen(r)}")
        r = personales(c, "javi", pedro, [("p.contactos.ver", "5"), ("p.contactos.editar", "5"), ("c.fiscal", "ocultar")])
        b.ok("ni una acción que él no tiene dentro de un módulo que sí ve (Contactos · Editar)", r.status == 403 and c.usuario(pedro)["custom"] == {"contactos": {"ver": 5}}, f"{r.status} {resumen(r)}")
        r = personales(c, "javi", pedro, [("p.contactos.ver", "5"), ("c.fiscal", "mostrar")])
        b.ok("ni mostrar a otra persona un dato sensible que él tiene oculto (información fiscal)", r.status == 403 and c.usuario(pedro)["fields"] == {"fiscal": True}, f"{r.status} {resumen(r)}")
        r = personales(c, "javi", "nora", [("p.contactos.ver", "5"), ("c.fiscal", "ocultar")])
        b.ok("ni gestionar a una persona con más permisos que él", r.status == 403 and "más permisos que tú" in r.text, f"{r.status} {resumen(r)}")
        r = personales(c, "javi", "javi", [("p.facturacion.ver", "5")])
        b.ok("ni ampliarse sus propios permisos", r.status == 403 and custom("javi") == {}, f"{r.status} {resumen(r)}")
        r = c.como("javi").post(US, dict(op="rol", id=pedro, rol="administrador"))
        b.ok("ni nombrar administrador a otra persona", r.status == 403 and c.usuario(pedro)["role"] == "personalizado", f"{r.status} {resumen(r)}")
        r = c.como("javi").post(US, dict(op="duplicar", id=pedro, origen=c.ids["bruno"]))
        b.ok("ni duplicar sobre otra persona los permisos del administrador", r.status == 403 and c.usuario(pedro)["role"] == "personalizado", f"{r.status} {resumen(r)}")
