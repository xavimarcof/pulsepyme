"""Bloque 19 · El alcance de «Consultar importes»: qué importes ve quien ve los registros de todos.

Carlos recibe un rol hecho en el editor con «Ver: toda la empresa» y las acciones y los importes, «Solo
los suyos». Se recorren las pantallas, las exportaciones, el conector y
lo que se manda al asistente: salen los importes de sus clientes y en los de los demás hay una raya o
un hueco. Las sumas de toda la empresa, tampoco: con ellas se deduce lo que falta.
"""
from marco import *
from bloque_ia import Operario, conecta, dice
from bloque_historial import importar
from bloque_importar import Prueba, hoja

FICHAS = (1, 2, 3, 4, 8, 10)
PAGINAS = ["", "/contactos", "?stage=Cliente", "?q=puig", "/tablero", "/documentos", "/contratos", "/informe", "/cobros", "/historico", "/proyectos", "/proyectos?open=P-0001-001", "/proyectos?open=P-0002-001",
           "/ajustes/equipo/grupos", "/chat"] + [f"/f/{i}" for i in FICHAS] + [f"/p/{i}/0" for i in FICHAS] + [f"/facturas/P-000{i}-001" for i in (1, 2, 8)]
EXPORTA = ("oportunidades", "presupuestos", "proyectos", "facturas", "recibos", "historico")
# Totales de los presupuestos y facturas de los demás, sus oportunidades, sus costes y su factura histórica.
AJENO = {"2904,00": "el presupuesto de Laura", "504,00": "su IVA", "907,50": "su borrador", "1089,00": "el de Carla", "786,50": "el de Óscar", "8765,43": "la oportunidad de Laura",
         "2468,64": "su factura histórica", "135,70": "la retención del cliente de Carla", "953,30": "su neto", "61,73": "el coste por hora de su proyecto"}
# Lo que suman todos, o todos menos lo suyo.
SUMAS = {"2238,50": "lo enviado", "5227,20": "lo facturado", "6316,20": "lo aceptado", "2590,64": "el histórico", "4065,60": "el pendiente de cobro"}


def plano(t):
    """El texto con los importes escritos de una sola manera: 8.765,43, 8765.43 y 876543 son 8765,43."""
    return re.sub(r"(?<=\d)\.(?=\d{3}\b)", "", html.unescape(t)).replace("\xa0", " ")


def dinero(cent):
    return f"{cent // 100},{cent % 100:02d}"


def sembrar(c):
    ana = c.como("ana")
    for i, precio in ((1, "4321,99"), (2, "8765,43")):
        assert ana.post("/guardar", dict(op="oportunidad", id=i, text=f"Ampliación {i}", price=precio, rate=50, date=dia(30))).status == 303
        assert ana.post("/guardar", dict(op="contrato", id=i, index=0, status="nuevo", text="Servicios de prueba")).status == 303
    importar(c, "ana", "facturas", "historico.csv", [
        "Número;Cliente;Fecha de emisión;Base imponible;IVA;Total;Estado de cobro;Importe cobrado",
        "H-1;Marta Ferrer;12/01/2026;100;22;122;Pendiente;0", "H-2;Jordi Puig;13/01/2026;2040,20;428,44;2468,64;Pendiente;0"])
    rev = re.search(r"name=rev value='([^']*)'", ana.get("/facturas/P-0008-001").text)[1]
    assert ana.post("/facturas/P-0008-001", dict(rev=rev, op="draft", name="Reformas Campos S.L.", tax="12345678Z", address="Calle Mayor 1, 28001 Madrid", operation=dia(0), withheld="135,70")).status == 303
    proyecto = lambda key: int((re.search(r"name=rev value=(\d+)", ana.get("/proyectos?open=" + key).text) or [0, 0])[1])
    for key, coste in (("P-0001-001", "41,97"), ("P-0002-001", "61,73")):
        assert ana.post("/proyectos", dict(op="cost", key=key, rev=proyecto(key), rate=coste, budget="0")).status == 303
        assert ana.post("/proyectos", dict(op="time", key=key, rev=proyecto(key), minutes=60, text="")).status == 303


def recorre(cli, rutas):
    """Lo que la persona puede abrir de esas direcciones: {ruta: texto con los importes a una}."""
    out = {}
    for ruta in rutas:
        r = cli.get(ruta)
        if r.status == 200:
            out[ruta] = plano(r.text)
    return out


def exporta(cli):
    out = {}
    for tipo in EXPORTA:
        for formato in ("csv", "xlsx"):
            r = cli.get(f"/datos/exportar/archivo?tipo={tipo}&formato={formato}")
            if r.status != 200:
                continue
            libro = Libro(r.raw) if formato == "xlsx" else None
            celda = lambda x: dinero(round(float(x) * 100)) if re.fullmatch(r"\d+(\.\d+)?", x) else x
            out[f"{tipo}.{formato}"] = plano(r.raw.decode("utf-8-sig") if formato == "csv" else "\n".join(" ".join(map(celda, f)) for h in libro.sheets for f in libro.filas(h)))
    return out


def fugas(paginas, que):
    return [(ruta, x, y) for ruta, t in paginas.items() for x, y in que.items() if x in t]


def ejecutar(b):
    k = Catalogo()
    with Empresa() as c:
        ana, carlos = c.como("ana"), c.como("carlos")
        sembrar(c)
        de_serie = {q: recorre(c.como(q), PAGINAS) for q in ("carla", "carlos", "nora")}

        # ── el rol del editor ──
        ana.post(EQ + "/roles", dict(op="rol_duplicar", id="director-comercial", nombre="Ve todo, trabaja lo suyo"))
        rol = rol_por_nombre(c, "Ve todo, trabaja lo suyo")["id"]
        alcance = {f"{x}.{m}": n for m, si in k.con_alcance.items() if si for x, n in (("v", 5), ("w", 1), ("i", 1))}
        r = guardar_rol(c, "ana", rol, "Ve todo, trabaja lo suyo", poner=["mcp.ver", "mcp.configurar", "proyectos.importes", "facturacion.descargar", "facturacion.exportar", "cobros.crear"], alcance=alcance)
        cel = celdas_rol(c, rol)
        b.ok("Un rol del editor con «Ver: toda la empresa; acciones e importes: solo los suyos» guarda los importes solo para lo suyo", r.status == 303 and all((cel[(m, "ver")], cel[(m, "importes")]) == (5, 1) for m in ("presupuestos", "oportunidades", "facturacion", "cobros", "proyectos")), cel)
        ana.post(US, dict(op="rol", id=c.ids["carlos"], rol=rol))
        b.contiene("y el resumen de los permisos de Carlos lo dice", efectivos(c, "ana", "carlos")[1], "Ve importes en: Centro de mando, Oportunidades (solo los suyos), Presupuestos (solo los suyos)")

        # ── las pantallas ──
        todo = recorre(ana, PAGINAS)
        vistos = {x for t in todo.values() for x in (*AJENO, *SUMAS) if x in t}
        b.ok("Control: en esas mismas pantallas la propietaria sí ve los importes de los demás y las sumas", {"2904,00", "504,00", "907,50", "1089,00", "786,50", "8765,43", "2468,64", "135,70", "953,30", "61,73", *SUMAS} <= vistos, sorted({*AJENO, *SUMAS} - vistos))
        ve = recorre(carlos, PAGINAS)
        b.igual("Con ese rol, Carlos abre las mismas pantallas que la propietaria", sorted(ve), sorted(todo))
        b.ok(f"y en ninguna de las {len(ve)} sale un importe de los clientes de otras personas", not fugas(ve, AJENO), fugas(ve, AJENO))
        b.ok("ni la suma de los de toda la empresa", not fugas(ve, SUMAS), fugas(ve, SUMAS))
        for ruta, lo_suyo in {
            "/contactos": ["1452,00 €"], "/tablero": ["1452,00 €</span> en espera"], "/documentos": ["2323,20 €", "1452,00 €", "Saldo 1161,60 €"], "/informe": ["1452,00 €"],
            "/cobros": ["2323,20 €", "1161,60 €"], "/historico": ["122,00 €", "100,00 €"], "": ["Saldo 1161,60 €"],
            "/f/1": ["2323,20 €", "4321,99 €"], "/f/3": ["1452,00 €"], "/p/1/0": ["2323,20 €", "1920,00 €", "403,20 €", "60,00 €"], "/facturas/P-0001-001": ["2323,20 €", "Saldo 1161,60 €"],
            "/proyectos?open=P-0001-001": ["1920,00 €", "41,97 €", "1878,03 €"],
        }.items():
            b.contiene(f"Lo suyo sí sale en {ruta or 'el inicio'}", ve[ruta], *lo_suyo)
        for ruta, raya in {"/f/2": "Ampliación 2", "/p/2/0": "Total</span> <span class=num>—", "/facturas/P-0002-001": "Saldo —", "/historico": "H-2", "/cobros": "F-2026-015", "/documentos": "P-0002-001"}.items():
            b.contiene(f"y lo ajeno sigue saliendo en {ruta}, con una raya", ve[ruta], raya, "—")
        b.sin("En el proyecto de un cliente ajeno no se le ofrece el apartado de costes", ve["/proyectos?open=P-0002-001"], "Rentabilidad")
        rev = int(re.search(r"name=rev value=(\d+)", c.como("ana").get("/proyectos?open=P-0002-001").text)[1])
        ana.post(f"{US}/{c.ids['carlos']}", [("convertido", "1"), ("p.proyectos.editar", "5")])
        r = carlos.post("/proyectos", dict(op="cost", key="P-0002-001", rev=rev, rate="1", budget="0"))
        b.ok("ni los cambia aunque pueda editar ese proyecto", r.status == 403 and c.estado()["dashboard"]["projects"]["P-0002-001"]["rate"] == 6173, r.status)
        personales(c, "ana", "carlos")
        x = re.search(r"id=objetivo>.*?</div>", carlos.get("").text, re.S)[0]
        b.ok("En el centro de mando, sin lo facturado por toda la empresa tampoco sale el avance del objetivo", "€" not in x and "%" not in x and "<progress" not in x and "Objetivo · —" in x, x)

        # ── documentos y exportaciones ──
        sirve = lambda cli, *rutas: [cli.get(x).status for x in rutas]
        docs = lambda i: (f"/pdf/{i}/0", f"/correo/{i}/0", f"/contrato/{i}/0", f"/borrador/{i}/0")
        b.igual("Descarga los documentos de su cliente", sirve(carlos, *docs(1)), [200] * 4)
        b.igual("y no los de otra persona, que llevan los importes", sirve(carlos, *docs(2)), [404] * 4)
        b.contiene("El correo con su presupuesto dice el total", plano(carlos.get("/correo/1/0").text), "por un total de 2323,20 € con IVA")
        ve = exporta(carlos)
        b.ok("Sus exportaciones no llevan importes ajenos", {"oportunidades.csv", "presupuestos.csv", "proyectos.csv"} <= set(ve) and not fugas(ve, {**AJENO, **SUMAS}), fugas(ve, {**AJENO, **SUMAS}))
        b.ok("y sí los suyos", "4321,99" in ve["oportunidades.csv"] and "2323,20" in ve["presupuestos.csv"] and "41,97" in ve["proyectos.csv"], sorted(ve))

        # ── el conector y el asistente ──
        clave, _ = c.clave_mcp("carlos", "Claude de Carlos", ["quotes", "metrics", "finance", "payments"])
        totales = {q["numero"]: q["centimos"] for q in c.usar(clave, "presupuestos")[1]}
        b.igual("El conector le da todos los presupuestos, y el importe solo de los suyos", totales, {"P-0001-001": 232320, "P-0002-001": None, "P-0003-001": 145200, "P-0004-001": None, "P-0008-001": None, "P-0010-001": None})
        informe = c.usar(clave, "informe")[1]
        b.igual("En su informe las sumas salen vacías", (informe["aceptado_centimos"], informe["pendiente_centimos"]), (None, None))
        b.ok("y los totales de facturación, que son de toda la empresa, no se le ofrecen", "facturacion" not in c.herramientas(clave) and not c.usar(clave, "facturacion")[0], c.herramientas(clave))
        b.igual("Los vencimientos, solo los de sus clientes", {x["referencia"] for x in c.usar(clave, "listar_vencimientos")[1]["registros"]}, {"F-2026-014"})
        operario = Operario(c, openai=dice("OpenAI"))
        conecta(c, "openai")
        for quien, ficha in ((carlos, 0), (carlos, 2)):
            quien.post("/chat", {"id": ficha, "q": "¿Qué hay pendiente?"})
        b.igual("El asistente contesta a las dos preguntas", len(operario.pedido["openai"]), 2)
        general, de_dos = (p["prompt"] for p in operario.pedido["openai"])
        b.ok("Lo que se le manda no lleva los importes ajenos ni las sumas", not any(str(n) in t for t in (general, de_dos) for n in (290400, 90750, 108900, 78650, 223850, 631620)) and '"aceptado_centimos":null' in general and '"pendiente_centimos":null' in general, general[-1500:])
        b.ok("aunque sí los presupuestos, y el importe de los suyos", "P-0002-001" in general and "232320" in general and "145200" in general and "P-0002-001" in de_dos, general[-1500:])
        carla = c.como("carla")
        carla.post("/chat", {"id": 0, "q": "¿Qué hay pendiente?"})
        b.ok("De la directora, que los ve todos, van todos y sus sumas", all(x in operario.pedido["openai"][-1]["prompt"] for x in ("290400", "232320", '"pendiente_centimos":223850', '"aceptado_centimos":631620')), operario.pedido["openai"][-1]["prompt"][-1500:])
        operario.cierra()

        # ── importar oportunidades ──
        personales(c, "ana", "carlos", [("p.datos.ver", "5"), ("p.datos.importar", "5"), ("p.oportunidades.importar", "5")])
        p = Prueba(c, "carlos", "oportunidades", hoja(["Oportunidad", "Correo del cliente", "Importe estimado", "Probabilidad"], ["Ampliación 1", "marta@cliente1.example", "4400", "60"], ["Ampliación 2", "jordi@cliente2.example", "1", "70"]))
        p.opciones("amount", "prob", dup="actualizar")
        # Con otro importe puede ser otra venta: se decide. El de la ajena no lo ve, y no se le pregunta por él.
        b.igual("Con otro importe se pregunta en la suya, y en la ajena no se le dice", [p.filas[n][0] for n in (2, 3)], ["R", "U"])
        p.decidir(2, "actualizar")
        f, visto = p.filas, plano(p.todo())
        b.ok("Al importar compara el importe de la suya", f[2][0] == "U" and "4321,99" in plano(f[2][1]) and "4400,00" in plano(f[2][1]), f[2][1])
        b.ok("y de la ajena, todo menos el importe, y lo avisa", f[3][0] == "U" and "50 %" in f[3][1] and "8765,43" not in visto and "se conserva lo que haya en el CRM: Importe estimado." in f[3][1], f[3][1])
        lote, visto = p.lote()
        ventas = {i: c.ficha(i)["deals"][0] for i in (1, 2)}
        b.igual("Se guarda lo que ha podido ver", [(v["amount"], v["prob"]) for v in ventas.values()], [(440000, 60), (876543, 70)])
        otro = importar(c, "ana", "oportunidades", "ventas.csv", ["Oportunidad;Correo del cliente;Importe estimado", "Ampliación 1;marta@cliente1.example;4500", "Ampliación 2;jordi@cliente2.example;8800"], ["amount"], actualizar=[2, 3])
        cambios = lambda cli: {n: v for n, v in re.findall(r"<b>Ampliación (\d) · [^<]*</b><small>[^<]*(Importe estimado: [^<]*)</small>", html.unescape(cli.get(f"/datos/lote/{otro}").text))}
        b.igual("En el historial, el importe que cambió se lee entero si es de todos los que se ven", cambios(ana), {"1": "Importe estimado: 4.400,00 € → 4.500,00 €", "2": "Importe estimado: 8.765,43 € → 8.800,00 €"})
        b.igual("y si no, solo el de lo suyo", cambios(carlos), {"1": "Importe estimado: 4.400,00 € → 4.500,00 €", "2": "Importe estimado: —"})
        malo = importar(c, "ana", "oportunidades", "malas.csv", ["Oportunidad;Correo del cliente;Importe estimado", "Mal escrita;jordi@cliente2.example;7.777 y pico"], tolerante=True)
        b.igual("Un importe mal escrito de una ficha ajena, que solo está en el informe, tampoco sale", ["7.777 y pico" in html.unescape(x.get(f"/datos/lote/{malo}{y}").text) for x in (ana, carlos) for y in ("", "/informe.csv")], [True, True, False, False])
        ana.post(f"/datos/lote/{malo}/deshacer", {"confirmo": "1"})
        b.ok("El informe que se descarga dice lo mismo", all("8765,43" not in t and "8800,00" not in t and "4500,00" in t for t in [plano(carlos.get(f"/datos/lote/{otro}/informe.csv").text)]))

        # ── deshacer: lo que no se ve tampoco se cambia ──
        dinero_de = lambda: [c.ficha(i)["deals"][0]["amount"] for i in (1, 2)]
        personales(c, "ana", "carlos", [("p.datos.ver", "5"), ("p.datos.importar", "5"), ("p.datos.restaurar", "5"), ("p.oportunidades.importar", "5")])
        aviso = "Tu perfil no ve estos datos y se conservan tal como están (Importe estimado)."
        b.contiene("Al deshacer, la vista previa avisa de que el importe ajeno se queda como está", carlos.get(f"/datos/lote/{otro}/deshacer"), aviso)
        r = carlos.post(f"/datos/lote/{otro}/deshacer", {"confirmo": "1"})
        b.igual("Vuelve el importe de lo suyo y no el ajeno", (r.status, dinero_de()), (303, [440000, 880000]))
        ana.post(f"/datos/lote/{otro}/deshacer", {"confirmo": "1"})
        b.igual("Quien lo ve termina de deshacerlo", dinero_de(), [440000, 876543])

        # ── lo que importó en una ficha que ya no lleva ──
        personales(c, "ana", "carlos", [("p.oportunidades.ver", "1"), ("p.datos.ver", "5"), ("p.datos.importar", "5"), ("p.oportunidades.importar", "1")])
        suyo = importar(c, "carlos", "oportunidades", "mia.csv", ["Oportunidad;Correo del cliente;Importe estimado", "Ampliación 1;marta@cliente1.example;4600"], ["amount"], actualizar=[2])
        lee = lambda: "4.600,00" in carlos.get(f"/datos/lote/{suyo}").text
        antes = lee()
        ana.post("/guardar", dict(op="asignar", id=1, name=login("laura")))
        b.igual("El importe de lo que importó deja de salirle cuando la ficha pasa a otra persona", (antes, lee()), (True, False))
        ana.post("/guardar", dict(op="asignar", id=1, name=login("carlos")))
        ana.post(f"/datos/lote/{suyo}/deshacer", {"confirmo": "1"})

        # ── permisos puestos a mano: acciones en toda la empresa e importes solo en lo suyo ──
        amplio = [(f"p.{m}.{a}", "5") for m in ("presupuestos", "contratos", "oportunidades", "facturacion", "cobros", "proyectos") for a in k.existe[m] if a != "importes"]
        amplio += [(f"p.{m}.importes", "1") for m in ("presupuestos", "oportunidades", "facturacion", "cobros", "proyectos")] + [("p.datos.ver", "5"), ("p.datos.exportar", "5")]
        personales(c, "ana", "carlos", amplio)
        ve = recorre(carlos, PAGINAS)
        b.ok("Aunque las demás acciones lleguen a toda la empresa, los importes ajenos y las sumas siguen sin salir", not fugas(ve, {**AJENO, **SUMAS}), fugas(ve, {**AJENO, **SUMAS}))
        b.igual("ni se descargan sus documentos", sirve(carlos, *docs(2)), [404] * 4)
        b.igual("y sí los propios", sirve(carlos, *docs(1)), [200] * 4)
        ofrece = lambda i: ["Firma remota" in ve[f"/p/{i}/0"]] + [f"/crm/borrador/{i}/0" in ve[x] for x in ("/cobros", "/documentos")]
        b.igual("El borrador de factura y la firma remota se le ofrecen en lo suyo", ofrece(1), [True] * 3)
        b.igual("y no en lo de otra persona, donde no los puede usar", ofrece(2), [False] * 3)
        b.igual("ni el borrador en la ficha fiscal de una factura ajena por emitir, donde la propietaria sí lo tiene", ["/crm/borrador/8/0" in x["/facturas/P-0008-001"] for x in (ve, todo)], [False, True])
        invita = lambda i: carlos.post(f"/invitar/{i}/0", dict(op="issue", hash=re.search(r"name=hash value='([^']*)'", ana.get(f"/p/{i}/0").text)[1])).status
        b.igual("La invitación a firmar sale para su cliente y se deniega para el de otra persona", [invita(1), invita(2)], [200, 404])
        ve = exporta(carlos)
        b.ok("ni salen en las exportaciones, donde las oportunidades y los proyectos ajenos van con el hueco", not fugas(ve, {**AJENO, **SUMAS}) and "Ampliación 2" in ve["oportunidades.csv"] and "Tienda online de recambios" in ve["proyectos.csv"] and "4400,00" in ve["oportunidades.csv"] and "41,97" in ve["proyectos.csv"], (fugas(ve, {**AJENO, **SUMAS}), sorted(ve)))
        antes = c.ficha(4)
        r = [carlos.post("/guardar", d).status for d in (dict(op="estado", id=4, index=0, status="Enviado"), dict(op="linea", id=4, index=0, text="A ciegas", qty=1, price="10", rate=21))]
        b.ok("Un presupuesto cuyo importe no ve tampoco lo cambia, como quien no ve ninguno", r == [400, 400] and c.ficha(4) == antes, r)
        filas, _, _ = efectivos(c, "ana", "carlos")
        b.ok("y «Permisos efectivos» sigue dando por concedidas las acciones, que valen para lo suyo", filas[("Presupuestos", "Descargar")][0] and filas[("Contratos", "Descargar")][0], {x: v for x, v in filas.items() if x[0] in ("Presupuestos", "Contratos")})
        r = carlos.post("/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=1, amount="10,07", note="A cuenta", op="pay"))
        b.ok("El cobro que anota en su factura queda en el registro con su importe", r.status == 303 and "Cobro · F-2026-014 · 10,07 €" in html.unescape(ana.get("/ajustes/control").text), r.status)
        r = carlos.post("/cobros", dict(key="P-0002-001", reference="F-2026-015", rev=0, amount="1,00", note="Sondeo", op="pay"))
        b.estado("y en la de otra persona no puede anotarlo", r, 404)

        # ── lo que es de un módulo no se enseña con el de otro ──
        ver = [("p.mando.ver", "5"), ("p.mando.importes", "5")]
        personales(c, "ana", "nora", ver + [("p.facturacion.ver", "5"), ("p.cobros.ver", "5"), ("p.presupuestos.importes", "0")])
        nora = c.como("nora")
        x = recorre(nora, [""])
        b.ok("Con los importes del centro de mando y sin los de Presupuestos ni Facturación, el panel no da ninguna cifra de ellos", "F-2026-014" in x[""] and not fugas(x, {**AJENO, **SUMAS, "2323,20": "el de Carlos", "1452,00": "el de Lucía"}), fugas(x, {**AJENO, **SUMAS, "2323,20": "", "1452,00": ""}))
        personales(c, "ana", "nora", ver + [("p.facturacion.ver", "5"), ("p.facturacion.importes", "5"), ("p.cobros.ver", "5"), ("p.cobros.importes", "5")])
        b.contiene("y con ellos, todas", recorre(nora, [""])[""], "5227,20 €", "2238,50 €", "1089,00 €", "4055,53 €")
        personales(c, "ana", "nora")
        ana.post("/guardar", dict(op="estado", id=10, index=0, status="Aceptado"))
        ana.post("/guardar", dict(op="contrato", id=10, index=0, status="nuevo", text="Servicios de prueba"))
        oscar = c.como("oscar")
        b.ok("Quien no ve importes lee el contrato de su cliente, pero no lo descarga: el PDF lleva los del presupuesto", "Servicios de prueba" in oscar.get("/p/10/0").text and sirve(oscar, "/contrato/10/0") == [403] and sirve(ana, "/contrato/10/0") == [200], sirve(oscar, "/p/10/0", "/contrato/10/0"))
        b.igual("ni se le ofrece", ["/crm/contrato/10/0" in cli.get(x).text for cli in (ana, oscar) for x in ("/contratos", "/p/10/0", "/documentos")], [True] * 3 + [False] * 3)

        # ── y «Permisos efectivos» explica por qué ──
        origen = lambda *campos: (personales(c, "ana", "carla", campos), {x: v for x, v in efectivos(c, "ana", "carla")[0].items()})[1]
        x = origen(("p.presupuestos.importes", "1"))
        b.igual("Con los importes solo de lo suyo, «Permisos efectivos» dice qué limita las demás acciones", [x[("Presupuestos", "Descargar")], x[("Contratos", "Descargar")], x[("Contratos", "Editar")]], [(True, "Rol Director comercial, limitado al alcance de «Consultar importes»")] * 2 + [(True, "Rol Director comercial")])
        x = origen(("p.presupuestos.importes", "0"))
        b.igual("y sin importes, qué falta", x[("Presupuestos", "Editar")], (False, "El rol lo concede, pero queda sin efecto: le falta «Consultar importes» en este módulo o en uno del que depende"))
        x = origen(("p.presupuestos.ver", "1"))
        b.igual("Si lo que limita es «Ver», lo sigue diciendo", x[("Presupuestos", "Editar")], (True, "Rol Director comercial, limitado al alcance de «Ver»"))
        personales(c, "ana", "carla")

        # ── y los roles de serie no notan nada ──
        ana.post(US, dict(op="rol", id=c.ids["carlos"], rol="comercial"))
        personales(c, "ana", "carlos")
        b.contiene("Al volver al rol Comercial, ve los importes de sus fichas y su suma", plano(carlos.get("/informe").text), f"Aceptado<strong>{dinero(232320)} €", f"En espera<strong>{dinero(145200)} €")
        b.igual("y las mismas pantallas que antes", sorted(recorre(carlos, PAGINAS)), sorted(de_serie["carlos"]))
        x = de_serie["nora"]
        b.ok("Solo lectura ve los importes de todos los presupuestos y oportunidades, y sus sumas", all(y in x["/informe"] for y in ("6316,20 €", "2238,50 €")) and "8765,43 €" in x["/f/2"] and "2904,00 €" in x["/documentos"])
        b.ok("y la directora comercial, los de facturación", all(y in de_serie["carla"][""] for y in ("5227,20 €", "2238,50 €", "1089,00 €")) and "2904,00" in de_serie["carla"]["/facturas/P-0002-001"])

        # ── en la vista previa «Ver como», tampoco los que no ve quien mira ──
        ana.post("/guardar", dict(op="estado", id=4, index=0, status="Enviado"))
        personales(c, "ana", "laura", [("p.mando.ver", "5"), ("p.mando.importes", "5"), ("p.facturacion.ver", "1"), ("p.facturacion.importes", "1")])
        ana.post(EQ + "/roles", dict(op="rol_duplicar", id="administrador", nombre="Administra y trabaja lo suyo"))
        rol = rol_por_nombre(c, "Administra y trabaja lo suyo")["id"]
        guardar_rol(c, "ana", rol, "Administra y trabaja lo suyo", alcance=alcance)
        ana.post(US, dict(op="rol", id=c.ids["carlos"], rol=rol))

        def como_laura(quien):
            r = c.como(quien).post("/vista-previa", dict(ver=f"u{c.ids['laura']}"))
            assert r.status == 303, (quien, r.status)
            galleta = c.sessions[login(quien)] + f"; pul_vista=u{c.ids['laura']}"
            return {x: plano(c.get(x, who=login(quien), cookie=galleta).text) for x in ("", "/informe", "/historico", "/f/2", "/documentos")}

        cifra = lambda t, nombre: re.search(rf"{nombre}(?:</small><b>|<strong>)([^<]*)<", t)[1]
        cifras = lambda v: [cifra(v[x], n) for x, n in (("/informe", "Aceptado"), ("/informe", "En espera"), ("/historico", "Importe total"), ("/historico", "Pendiente de cobro"), ("", "En espera de aceptación"))]
        suyas = ["2904,00 €", "907,50 €", "2468,64 €", "2468,64 €", "907,50 €"]
        for quien in ("ana", "bruno"):
            b.igual(f"Al ver el CRM como Laura, {quien.capitalize()}, que ve todos los importes, lee las sumas de ella", cifras(como_laura(quien)), suyas)
        ve = como_laura("carlos")
        b.ok("Carlos, que ve los registros de todos y solo sus propios importes, abre las mismas pantallas", all(x in ve[y] for x, y in (("Vista previa", ""), ("P-0002-001", "/documentos"), ("H-2", "/historico"), ("Ampliación 2", "/f/2"))))
        b.igual("y las sumas de Laura le salen con una raya", cifras(ve), ["—"] * 5)
        b.ok("como los importes de cada una de sus fichas", not fugas(ve, {**AJENO, "8800,00": "la oportunidad de Laura"}), fugas(ve, {**AJENO, "8800,00": "la oportunidad de Laura"}))
