"""Bloque 21 · El mismo rol del bloque 20, «Ver: toda la empresa; acciones: solo los suyos», en los buzones.

Dos correos en el buzón compartido, uno de un cliente de Carlos y otro de uno de Laura, y otros dos de
gente sin ficha, uno asignado a Carlos. Los ve todos; cada acción de la bandeja y del panel se manda igual
sobre el suyo y sobre el ajeno. Los proveedores se simulan (`tests/correo`): no sale nada.
"""
from marco import *

sys.path.insert(0, str(AQUI.parent / "correo"))
from arnes import Correo  # noqa: E402
from prueba_envio import PDF, accion, aviso, busca, entrega, fallo, pide  # noqa: E402
from bloque_ajenos import ops, rol_corto  # noqa: E402

HOLA = f"hola@{D}"
# Lo que no se prueba sobre los dos correos, con el motivo.
APARTE = {"deshacer": "deshace lo último de uno mismo", "carpeta": "prueba unitaria de `act::may_move`: el buzón simulado no tiene carpetas propias"}


class Buzones(Correo):
    copia, estado, usuario, ficha = Empresa.copia, Empresa.estado, Empresa.usuario, Empresa.ficha

    def mensaje(self, asunto):
        """Lo que una persona cambia de un mensaje guardado: sus marcas, su carpeta, su ficha y sus notas. Lo
        que anota la sincronización, que va por detrás, no cuenta."""
        for l in self.copia().split(b"\n")[1:]:
            if asunto.encode() in l and l.startswith(b'{"m":'):
                m = json.loads(l)
                return {**{k: m["m"].get(k) for k in ("folder", "flags", "cat", "labels", "contact", "link", "assigned")}, "notas": (m["b"] or {}).get("notes")}


def ejecutar(b):
    enum = ops("mail/act.rs", "MailOp"), ops("mail/link/actions.rs", "LinkOp")
    with Buzones() as c:
        c.preparar()
        cuentas, c.ids = c.ids, {k: v["id"] for k, v in c.datos["usuarios"].items()}
        correos = {"suyo": ("AJ suyo", ("Marta", "marta@cliente1.example")), "ajeno": ("AJ ajeno", ("Jordi", "jordi@cliente2.example")), "asignado": ("AJ asignado", ("Uno", "uno@nadie.example")), "libre": ("AJ libre", ("Dos", "dos@nadie.example"))}
        for asunto, de in correos.values():
            entrega(c, HOLA, asunto, de)
        c.sincronizar(cuentas[HOLA])
        ids = {k: busca(c, cuentas[HOLA], asunto)[0]["id"] for k, (asunto, _) in correos.items()}
        b.igual("No se asigna a quien no ve ese buzón", accion(c, "asignar", [ids["asignado"]], persona=login("carlos"))[1].get("n"), 0)
        rol_corto(c)
        b.igual("y a quien ya lo ve, sí", accion(c, "asignar", [ids["asignado"]], persona=login("carlos"))[1].get("n"), 1)
        carlos, dato = c.como("carlos"), lambda k: c.mensaje(correos[k][0])
        b.ok("Preparación: Carlos ve los cuatro correos, y dos son suyos", all(pide(c, "GET", f"/buzon/m/{i}?parcial=2", who="carlos").status == 200 for i in ids.values()) and [dato(k).get("contact") for k in ids] == [1, 2, None, None], {k: dato(k) for k in ids})

        # ── la bandeja ──
        bandeja = [("destacar", {}), ("nodestacar", {}), ("leido", {}), ("noleido", {}), ("categoria", dict(cat="factura")), ("etiquetar", dict(etiqueta="obra")), ("quitar", dict(quitar="obra")),
                   ("asignar", dict(persona=login("ana"))), ("asignar", dict(persona="")), ("archivar", {}), ("recuperar", {}), ("papelera", {}), ("recuperar", {}), ("spam", {}), ("recuperar", {})]
        b.igual("Todas las acciones de la bandeja están clasificadas", sorted(set(enum[0]) ^ ({x for x, _ in bandeja} | set(APARTE))), [])
        coladas, rotas = [], []
        for op, extra in bandeja:
            antes = dato("ajeno")
            _, r = accion(c, op, [ids["ajeno"]], who="carlos", **extra)
            if r.get("n") or dato("ajeno") != antes:
                coladas.append((op, r))
            accion(c, op, [ids["ajeno"]], **extra)  # la propietaria, para dejar los dos igual
            _, r = accion(c, op, [ids["suyo"]], who="carlos", **extra)
            if r.get("n") != 1:
                rotas.append((op, r))
        b.ok(f"Ninguna de las {len(bandeja)} acciones cambia el correo del cliente de Laura", not coladas, coladas)
        b.ok("y todas valen con el del suyo", not rotas, rotas)

        # ── el panel de la ficha ──
        crm = lambda who, k, op, **d: aviso(pide(c, "POST", "/buzon/crm", dict(d, op=op, m=ids[k]), who=who)) or "(nada)"
        panel = [("nota", dict(texto="Nota interna"), ""), ("vincular", dict(ficha=5), ""), ("desvincular", {}, ""), ("tarea", dict(texto="Llamar", fecha=dia(2)), "ficha"), ("oportunidad", dict(texto="Venta", importe="10"), "ficha"), ("lead", dict(nombre="Nuevo"), "alta"),
                 ("guardar", dict(adjunto=0, proyecto="P-0001-001"), "proyecto")]
        b.igual("y las del panel, también", sorted(set(enum[1]) ^ {x for x, *_ in panel}), [])
        coladas, rotas = [], []
        for op, d, sobre in panel:
            ajeno, suyo = {"alta": ("libre", "asignado")}.get(sobre, ("ajeno", "suyo"))
            if sobre == "ficha":
                pide(c, "POST", "/buzon/crm", dict(op="vincular", m=ids["ajeno"], ficha=2))
                pide(c, "POST", "/buzon/crm", dict(op="vincular", m=ids["suyo"], ficha=1))
            foto = lambda: (dato(ajeno), c.estado()["contacts"], c.estado()["dashboard"]["projects"])
            antes = foto()
            datos = dict(d, proyecto="P-0002-001") if sobre == "proyecto" else d
            r = crm("carlos", ajeno, op, **datos)
            if foto() != antes:
                coladas.append((op, r))
            if sobre == "proyecto":
                continue  # estos correos no traen adjuntos: lo que se comprueba es que no llega al proyecto
            antes = (dato(suyo), c.estado()["contacts"])
            r = crm("carlos", suyo, op, **d)
            if (dato(suyo), c.estado()["contacts"]) == antes:
                rotas.append((op, r))
        b.ok("Desde el panel tampoco cambia el correo ni la ficha de Laura", not coladas, coladas)
        b.ok("y sí los suyos", not rotas, rotas)

        # ── lo que se le ofrece ──
        def botones(k):
            t = pide(c, "GET", f"/buzon/m/{ids[k]}?parcial=1", who="carlos").text
            return set(re.findall(r"name=op value=(\w+)", t))

        pide(c, "POST", "/buzon/crm", dict(op="vincular", m=ids["ajeno"], ficha=2))
        b.ok("Al abrir el suyo se le ofrecen los cambios y al abrir el ajeno ninguno", {"archivar", "papelera", "asignar", "nota", "tarea"} <= botones("suyo") and not botones("ajeno"), (botones("suyo"), botones("ajeno")))

        # ── originales, exportación y documentos ──
        b.igual("Descarga el original del suyo y no del ajeno", [pide(c, "GET", f"/buzon/m/{ids[k]}/original", who="carlos").status for k in ("suyo", "ajeno")], [200, 403])
        t = pide(c, "GET", "/buzon/exportar?v=todos&c=" + str(cuentas[HOLA]), who="carlos").raw.decode("utf-8-sig")
        b.ok("y la exportación lleva solo los suyos", "AJ suyo" in t and "AJ ajeno" not in t and "AJ libre" not in t, t[:400])
        formulario = lambda **d: dict(dict(b=0, n=os.urandom(12).hex(), c=cuentas[HOLA], ct=1, para="marta@cliente1.example", asunto="Documentos", html="Hola"), **d)
        borrador = lambda **d: pide(c, "POST", "/buzon/borrador", formulario(**d), who="carlos", js=True)
        ident = json.loads(borrador().text)["id"]
        c.como("ana").post("/guardar", dict(op="contrato", id=2, index=0, status="nuevo", text="Cláusulas"))
        adjuntos = lambda: next(json.loads(l) for l in c.copia().split(b"\n")[1:] if l.startswith(b"{") and b'"subject":"Documentos"' in l and json.loads(l).get("id") == ident)["atts"]
        r = [borrador(b=ident, op="documento", documento=x).status for x in ("p:2:0", "c:2:0", "f:P-0002-001")]
        b.ok("Al redactar no adjunta el presupuesto, el contrato ni la factura de Laura", all(x != 200 for x in r) and not adjuntos(), (r, adjuntos()))
        b.ok("y sí el presupuesto de su cliente", borrador(b=ident, op="documento", documento="p:1:0").status == 200 and len(adjuntos()) == 1, adjuntos())

        # ── los archivos de un proyecto, por el redactor, con el permiso de la descarga ──
        cuerpo = b"--lim\r\ncontent-disposition: form-data; name=\"file\"; filename=\"plano.pdf\"\r\ncontent-type: application/pdf\r\n\r\n%PDF-1.4\n%%EOF\r\n--lim--\r\n"
        rev = re.search(r"name=rev value=(\d+)", c.como("ana").get("/proyectos?open=P-0001-001").text)[1]
        assert c.req("POST", f"/proyectos/P-0001-001/adjuntar/{rev}", cuerpo, "multipart/form-data; boundary=lim").status == 303
        plano = c.estado()["dashboard"]["projects"]["P-0001-001"]["files"][0]["id"]
        pega = lambda: (borrador(b=ident, op="documento", documento=f"a:P-0001-001:{plano}").status, f"/crm/proyectos/P-0001-001/archivo/{plano}" in carlos.get("/proyectos?open=P-0001-001").text, len(adjuntos()))
        personales(c, "ana", "carlos", [("p.documentos.descargar", "0")])
        b.igual("Sin «Documentos · Descargar» no se saca un archivo del proyecto adjuntándolo a un borrador", (pega(), plano in pide(c, "GET", f"/buzon/redactar?b={ident}", who="carlos").text), ((422, False, 1), False))
        personales(c, "ana", "carlos")
        b.igual("y con él, sí", pega(), (200, True, 2))

        # ── los de un correo que se reenvía, también ──
        falso = b"MZ\x90\x00" + b"\0" * 200
        entrega(c, HOLA, "AJ adjuntos", correos["ajeno"][1], atts=[dict(name=n, mime="application/pdf", data=base64.b64encode(x).decode()) for n, x in (("plano.pdf", PDF), ("factura.pdf", falso))])
        c.sincronizar(cuentas[HOLA])
        ident = busca(c, cuentas[HOLA], "AJ adjuntos")[0]["id"]
        baja = lambda i, who="carlos": pide(c, "GET", f"/buzon/m/{ident}/a/{i}", who=who).status
        marcados = lambda who="carlos": re.findall(r"name=fw value=(\d+)", pide(c, "GET", f"/buzon/redactar?rv={ident}", who=who).text)

        def reenvia(ruta="/buzon/borrador", who="carlos", **d):
            """Reenvía el correo: qué responde, qué avisa y qué adjuntos se pueden bajar de lo que ha guardado."""
            asunto = "RV " + os.urandom(6).hex()
            # El botón «Enviar» dice que lo es: sin eso, esa dirección solo guarda.
            boton = "enviar" if ruta.endswith("/enviar") else "guardar"
            r = pide(c, "POST", ruta, formulario(origen=ident, tipo="reenvio", asunto=asunto, op=boton, **d), who=who, js=True)
            hay = [o for l in c.copia().split(b"\n")[1:] if asunto.encode() in l and (o := json.loads(l)).get("subject") == asunto]
            dice = json.loads(r.text)
            return r.status, dice.get("aviso") or dice.get("error") or "", [pide(c, "GET", f"/buzon/salida/{o['id']}/a/{i}", who=who).raw for o in hay for i, _ in enumerate(o["atts"])]

        personales(c, "ana", "carlos", [("p.buzon_lectura.descargar", "0")])
        b.igual("Sin «Lectura de mensajes · Descargar», ni se descarga el adjunto de un correo ni se ofrece reenviarlo", (baja(0), marcados()), (403, []))
        b.igual("ni sale marcándolo en un borrador o en un envío", [reenvia(x, fw=0) for x in ("/buzon/borrador", "/buzon/enviar")], [(x, "Un adjunto no se reenvía: no puedes descargarlo.", []) for x in (200, 422)])
        b.contiene("El redactor avisa de que no van", pide(c, "GET", f"/buzon/redactar?rv={ident}", who="carlos").text, "Los adjuntos del mensaje original no se reenvían")
        b.igual("y el correo se reenvía sin ellos", reenvia(), (200, "", []))
        personales(c, "ana", "carlos")
        fallo(c, HOLA, "network", ["attachment"])
        estado, dice, van = reenvia("/buzon/enviar", fw=0)
        b.ok("Si el buzón no entrega el adjunto, el reenvío no sale sin decirlo", (estado, van) == (422, []) and dice.startswith("Un adjunto no se reenvía: "), (estado, dice, van))
        b.igual("Con el permiso se le ofrecen, y van", (marcados(), reenvia(fw=0)), (["0", "1"], (200, "", [PDF])))
        falta = "«factura.pdf» no se reenvía: El contenido es un programa ejecutable."
        b.igual("El que está en cuarentena no lo reenvía nadie, tampoco la propietaria, y se dice antes de enviar", [reenvia(x, who=y, fw=1) for y in ("carlos", "ana") for x in ("/buzon/borrador", "/buzon/enviar")], [(x, falta, []) for x in (200, 422)] * 2)
        b.igual("Desde entonces tampoco se descarga ni se ofrece", [(baja(1, x), marcados(x)) for x in ("carlos", "ana")], [(403, ["0"])] * 2)
        r = pide(c, "POST", "/buzon/enviar", formulario(origen=ident, tipo="reenvio", asunto="RV con falta", html="<p>Lo escrito</p>", fw=1, op="enviar"))
        b.ok("y al volver al redactor está lo escrito, con el aviso", falta in aviso(r) and "Lo escrito" in html.unescape(pide(c, "GET", r.headers["location"].removeprefix("/crm")).text), r.headers.get("location"))

        # ── quien solo ve lo suyo responde a quien se lo pide, aunque sea en dos direcciones ──
        nombre = "Solo ve lo suyo"
        c.como("ana").post(EQ + "/roles", dict(op="rol_duplicar", id="administrador", nombre=nombre))
        rol = rol_por_nombre(c, nombre)["id"]
        guardar_rol(c, "ana", rol, nombre, alcance={f"{x}.{m}": 1 for m, si in Catalogo().con_alcance.items() if si for x in "vwi"})
        c.como("ana").post(US, dict(op="rol", id=c.ids["laura"], rol=rol))
        entrega(c, HOLA, "AJ dos respuestas", correos["ajeno"][1], reply_to="uno@y.example, dos@y.example")
        c.sincronizar(cuentas[HOLA])
        ident = busca(c, cuentas[HOLA], "AJ dos respuestas")[0]["id"]
        responde = lambda para: pide(c, "POST", "/buzon/enviar", formulario(ct=2, origen=ident, tipo="respuesta", op="enviar", para=para, asunto="Re: AJ dos respuestas"), who="laura", js=True).status
        b.igual("Quien solo ve lo suyo responde a las dos direcciones que se lo piden, y a ninguna más", (responde("uno@y.example, tres@y.example"), responde("uno@y.example, dos@y.example")), (403, 200))
