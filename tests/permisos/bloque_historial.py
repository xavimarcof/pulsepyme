"""Bloque 17 · Historial de importaciones y otros tres sitios que enseñaban de más: las notas de
una oportunidad, el buscador del histórico y el objetivo del mes en «Alertas y límites».

La propietaria importa un archivo de cada tipo, con datos reconocibles, y otro que cambia lo
importado. Después cada persona abre la lista, las fichas, los informes y la vista previa de deshacer:
solo puede encontrar las importaciones cuyos registros ve, y en ellas ningún dato que su perfil oculta.
Después, quién deshace y qué, y que las pantallas de «Importar y exportar» solo ofrecen lo que cada uno puede importar.
"""
from marco import *
from crm import Asistente

SOL, LUNA, MAR = "77000100X", "77000211Y", "77000322W"
CAMBIO = [("op", "opciones"), ("dup", "actualizar"), ("weak", "revisar")]
LOTE = "/datos/lote/"
NO_EXISTE = 99999


def importar(c, quien, tipo, archivo, filas_, opciones=None, excluir=(), tolerante=False, actualizar=()):
    """Importa unas filas escritas aquí y devuelve el número de la importación. `actualizar`, las que quedan por decidir y se
    decide que cambien lo que ya hay."""
    a = Asistente(c, login(quien))
    a.hasta_revisar(tipo, archivo, raw="\r\n".join(filas_).encode())
    if tolerante:
        a.revisar(CAMBIO + [("lenient", "1")])
    if opciones:
        a.revisar(CAMBIO + [("u", x) for x in opciones])
    for n in excluir:
        a.revisar([("op", "excluir"), ("n", n)])
    for n in actualizar:
        a.revisar([("op", "decidir"), ("n", n), ("act", "actualizar")])
    r = a.confirmar()
    m = re.search(LOTE + r"(\d+)", r.path)
    assert m, f"no se importó {archivo}: " + text(r.text)[:600]
    return int(m[1])


def sembrar(c):
    """Los archivos de la propietaria. Devuelve {nombre: número de importación}."""
    n = {}
    n["clientes"] = importar(c, "ana", "clientes", "clientes-de-enero.csv", [
        "NIF;Nombre;Correo electrónico;Ciudad;Estado comercial;Observaciones",
        f"{SOL};Bar Sol;sol@prueba.example;Lugo;Cliente;OBS-VIEJA paga tarde",
        f"{LUNA};Bar Luna;luna@prueba.example;Lugo;Cliente;",
        f"{MAR};Bar Mar;mar@prueba.example;Lugo;Lead;",
        "7700NIFMALO;Bar Error;error@prueba.example;Lugo;Cliente;",
        "NIFSINNOMBRE;;nadie@prueba.example;Lugo;Cliente;",
    ], excluir=[6])
    n["cambios"] = importar(c, "ana", "clientes", "clientes-corregidos.csv", [
        "Nombre;Correo electrónico;NIF;Ciudad;Teléfono;Observaciones",
        "Bar Sol;sol@prueba.example;77000433K;Ourense;699000111;OBS-NUEVA avisar antes",
    ], ["tax", "city", "phone", "notes"])
    n["facturas"] = importar(c, "ana", "facturas", "facturas-de-enero.csv", [
        "Número;Cliente;NIF del cliente;Fecha de emisión;Base imponible;IVA;Total;Estado de cobro;Importe cobrado;Observaciones",
        f"H-1;Bar Luna;{LUNA};10/01/2026;1000;210;1210;Pendiente;0;OBS-FACTURA aplazada",
        f"H-2;Bar Luna;{LUNA};11/01/2026;1000;210;7777;Pendiente;0;",
    ])
    n["cobradas"] = importar(c, "ana", "facturas", "facturas-cobradas.csv", [
        "Número;Cliente;NIF del cliente;Fecha de emisión;Base imponible;IVA;Total;Estado de cobro;Importe cobrado;Observaciones",
        "H-1;Bar Luna;77000433K;10/01/2026;1000;210;1210;Pendiente;333,33;OBS-FACTURA a medias",
    ], ["tax", "paid", "notes"])
    n["oportunidades"] = importar(c, "ana", "oportunidades", "ventas-de-enero.csv", [
        "Oportunidad;Cliente;Correo del cliente;Importe estimado;Observaciones",
        "Web nueva;Marta Ferrer;marta@cliente1.example;4321;OBS-VENTA pide rebaja",
    ])
    n["ventas"] = importar(c, "ana", "oportunidades", "ventas-corregidas.csv", [
        "Oportunidad;Cliente;Correo del cliente;Importe estimado;Observaciones",
        "Web nueva;Marta Ferrer;marta@cliente1.example;5432,10;OBS-VENTA cierra en marzo",
    ], ["amount", "notes"], actualizar=[2])
    n["productos"] = importar(c, "ana", "productos", "tarifas-de-enero.csv", [
        "Referencia;Nombre;Precio unitario;IVA %", "R-1;Servicio de prueba;88;21",
    ])
    n["proyectos"] = importar(c, "ana", "proyectos", "proyectos-de-enero.csv", [
        "Proyecto;Coste por hora", "Obra de prueba;35", "Obra fallida;treinta y siete",
    ])
    return n


def lista(cli, ruta="/datos/historial"):
    """Importaciones que se enseñan en una pantalla y texto de esta."""
    p = html.unescape(cli.get(ruta).text)
    return {int(x) for x in re.findall(r"/crm/datos/lote/(\d+)'", p)}, p


def respuesta(r, n):
    """Una respuesta entera, sin el número de importación que se ha pedido."""
    quita = lambda s: s.replace(f"{LOTE}{n}", LOTE).replace(f"n.º {n}", "n.º")
    return r.status, quita(r.location), quita(r.text)


def informes(cli, n):
    """Lo que dicen los dos informes de una importación, o sus estados si no se descargan."""
    csv_, xlsx = cli.get(f"{LOTE}{n}/informe.csv"), cli.get(f"{LOTE}{n}/informe.xlsx")
    if (csv_.status, xlsx.status) != (200, 200):
        return csv_.status, xlsx.status
    libro = Libro(xlsx.raw)
    hojas = [f for h in libro.sheets for f in libro.filas(h)]
    return "\n".join(";".join(f) for f in hojas), csv_.raw.decode("utf-8-sig")


AJENA = "No está al alcance de quien deshace la importación y se conserva."


def deshacer_lo_ajeno(b, c):
    """Deshacer mira cada ficha, como al importar: lo que ya no se alcanza se conserva y otra persona lo termina."""
    ana, carlos, marta = (c.como(x) for x in ("ana", "carlos", "marta"))
    telefono = lambda: c.ficha(1)["phone"].replace(" ", "")
    antes = telefono()
    suyos = [("p.datos.importar", "5"), ("p.datos.restaurar", "5"), ("p.contactos.importar", "1")]
    personales(c, "ana", "carlos", suyos)
    x = importar(c, "carlos", "clientes", "telefono.csv", ["Nombre;Correo electrónico;Teléfono", "Marta Ferrer;marta@cliente1.example;655444333"], ["phone"])
    ana.post("/guardar", dict(op="asignar", id=1, name=login("laura")))
    r = carlos.get(f"{LOTE}{x}/deshacer")
    b.ok("Un comercial no deshace lo que importó en una ficha que ya lleva otra persona", carlos.get("/f/1").status == 404 and r.status == 200 and AJENA in r.text and "No hay nada que puedas deshacer" in r.text, text(r.text)[-500:])
    carlos.post(f"{LOTE}{x}/deshacer", {"confirmo": "1"})
    b.ok("aunque lo confirme", telefono().endswith("655444333") and telefono() != antes, telefono())
    b.ok("y queda pendiente para quien la alcance", ana.post(f"{LOTE}{x}/deshacer", {"confirmo": "1"}).status == 303 and telefono() == antes and "Deshecha en parte" not in ana.get(f"{LOTE}{x}").text, telefono())
    ana.post("/guardar", dict(op="asignar", id=1, name=login("carlos")))
    personales(c, "ana", "carlos")
    x = importar(c, "ana", "clientes", "mezcla.csv", ["Nombre;Correo electrónico;Estado comercial", "Mezcla Lead;lead@mezcla.example;Lead", "Mezcla Cliente;cliente@mezcla.example;Cliente"])
    quedan = lambda: sorted(f["name"] for f in c.estado()["contacts"] if f["name"].startswith("Mezcla"))
    personales(c, "ana", "marta", [("p.datos.restaurar", "5")])
    r = marta.post(f"{LOTE}{x}/deshacer", {"confirmo": "1"})
    b.igual("Marketing, que solo importa leads, retira los leads de una importación y conserva los clientes", (r.status, quedan()), (303, ["Mezcla Cliente"]))
    b.contiene("con el motivo a la vista", marta.get(f"{LOTE}{x}"), AJENA, "Más abajo tienes el motivo de cada uno")
    ana.post(f"{LOTE}{x}/deshacer", {"confirmo": "1"})
    b.igual("La propietaria termina de deshacerla", quedan(), [])
    personales(c, "ana", "marta")


def solo_lo_que_importa(b, c):
    """Tipos de datos, plantillas y configuraciones de columnas: solo los que cada perfil puede importar."""
    ana, marta, fede, gema = (c.como(x) for x in ("ana", "marta", "fede", "gema"))
    tipos = lambda cli, ruta: re.findall(r"/datos/importar\?tipo=(\w+)'", cli.get(ruta).text)
    todos = ["clientes", "productos", "oportunidades", "proyectos", "facturas"]
    b.igual("«¿Qué quieres importar?» solo ofrece lo que se puede importar", [tipos(x, "/datos/importar") for x in (marta, fede, ana)], [["clientes"], ["facturas"], todos])
    b.igual("La portada, lo mismo, y las plantillas también", [(tipos(x, "/datos"), re.findall(r"/datos/plantilla/(\w+)\.xlsx", x.get("/datos").text)) for x in (marta, fede, ana)], [(x, x) for x in (["clientes"], ["facturas"], todos)])
    b.igual("La plantilla de un tipo que no se puede importar no existe", [marta.get(f"/datos/plantilla/{x}").status for x in ("clientes.xlsx", "clientes.csv", "facturas.xlsx", "facturas.csv")], [200, 200, 404, 404])
    personales(c, "ana", "fede", [("p.facturacion.importar", "0")])
    b.ok("A quien puede importar, pero nada en concreto, se le dice", fede.get("/datos/importar").status == 200 and "Tu perfil no puede importar datos de ningún módulo." in fede.get("/datos/importar").text)
    personales(c, "ana", "fede")
    enlaces = lambda cli: re.findall(r"/crm/datos/(importar|exportar)\?tipo=(\w+)", cli.get("/historico").text)
    b.igual("En el histórico, Contabilidad exporta y no se le ofrece importar; Facturación hace las dos cosas", (enlaces(gema), enlaces(fede)), ([("exportar", "historico")], [("importar", "facturas"), ("exportar", "historico")]))

    # ── configuraciones de columnas ──
    def guarda(quien, tipo, nombre, *filas_):
        a = Asistente(c, login(quien))
        a.subir(tipo, "mapa.csv", raw="\r\n".join(filas_).encode())
        a.archivo()
        a.columnas(guardar=nombre)
        a.cancelar()

    guarda("ana", "facturas", "Programa contable", "Número;Cliente;Fecha de emisión;Total", "Z-1;Bar Sol;10/01/2026;10")
    guarda("ana", "clientes", "Lista de la feria", "Nombre;Correo electrónico", "Uno;uno@feria.example")
    nombres = lambda: sorted(x["name"] for x in c.estado().get("presets", []))
    ve = lambda cli: [x for x in ("Programa contable", "Lista de la feria") if x in cli.get("/datos").text]
    b.igual("Cada persona ve las configuraciones de columnas de lo que puede importar", [ve(x) for x in (marta, fede, ana)], [["Lista de la feria"], ["Programa contable"], ["Programa contable", "Lista de la feria"]])
    borra = lambda cli, tipo, nombre: cli.post("/datos/configuracion", dict(tipo=tipo, nombre=nombre)).status
    b.igual("No se borra la de otro tipo, ni se confirma si existe", [borra(marta, "facturas", "Programa contable"), borra(marta, "facturas", "Inventada"), borra(marta, "inventado", "Inventada"), borra(fede, "clientes", "Lista de la feria"), nombres()], [403, 403, 403, 403, ["Lista de la feria", "Programa contable"]])
    b.igual("La de lo que sí importa, como siempre", (borra(marta, "clientes", "Lista de la feria"), nombres()), (303, ["Programa contable"]))
    b.igual("y la propietaria borra cualquiera", (borra(ana, "facturas", "Programa contable"), borra(ana, "inventado", "Inventada"), nombres()), (303, 303, []))


def cuentas_del_equipo(b, c):
    """El aviso de un responsable desconocido lleva las cuentas: solo las lee quien ya las tiene."""
    x = importar(c, "ana", "clientes", "reparto.csv", ["Nombre;Correo electrónico;Responsable", "Con cuenta;con@reparto.example;laura", "Sin cuenta;sin@reparto.example;nadie-asi"])
    ana, carla = c.como("ana"), c.como("carla")
    lee = lambda cli: "\n".join([cli.get(f"{LOTE}{x}").text, *map(str, informes(cli, x))])
    aviso = "no corresponde a ninguna cuenta del equipo."
    b.ok("La propietaria lee en la importación las cuentas que había", lee(ana).count(f"{aviso} Cuentas disponibles: ") == 3 and login("gema") in lee(ana), lee(ana)[-500:])
    b.contiene("Quien ve a los usuarios, también", lee(carla), login("gema"))
    personales(c, "ana", "carla", [("p.usuarios.ver", "0"), ("p.equipos.ver", "0"), ("p.leads.asignar", "0"), ("p.contactos.asignar", "0")])
    visto = lee(carla)
    b.ok("Sin usuarios ni permiso para asignar, lee el motivo sin las cuentas, en la página y en los dos informes", visto.count(aviso) == 3 and "Cuentas disponibles" not in visto, visto[-500:])
    b.sin("y ningún correo del equipo", visto, *(login(z) for z in ("gema", "fede", "laura", "hugo")))
    personales(c, "ana", "carla")


def ejecutar(b):
    with Empresa() as c:
        ana, carla, fede, gema, hugo, marta, carlos, javi = (c.como(x) for x in ("ana", "carla", "fede", "gema", "hugo", "marta", "carlos", "javi"))
        n = sembrar(c)
        todas = set(n.values())
        archivos = {n["clientes"]: "clientes-de-enero", n["cambios"]: "clientes-corregidos", n["facturas"]: "facturas-de-enero", n["cobradas"]: "facturas-cobradas",
                    n["oportunidades"]: "ventas-de-enero", n["ventas"]: "ventas-corregidas", n["productos"]: "tarifas-de-enero", n["proyectos"]: "proyectos-de-enero"}
        de = lambda *claves: {n[x] for x in claves}

        # ── la lista ──
        b.igual("La propietaria encuentra en el historial todas las importaciones", lista(ana)[0], todas)
        for cli, quien, suyas in (
            (carla, "La directora comercial, que ve todos los registros, encuentra todas", todas),
            (fede, "Facturación encuentra las de productos y facturas, que ve enteros", de("productos", "facturas", "cobradas")),
            (hugo, "El responsable de proyectos, solo la de proyectos", de("proyectos")),
            (marta, "Marketing, las de contactos y oportunidades", de("clientes", "cambios", "oportunidades", "ventas")),
        ):
            vistas, pagina = lista(cli)
            b.igual(quien, vistas, suyas)
            b.sin("y de las demás no le sale ni el nombre del archivo", pagina, *(archivos[x] for x in todas - suyas))
            portada = lista(cli, "/datos")
            b.ok("ni en la portada de «Importar y exportar»", portada[0] <= suyas and not any(archivos[x] in portada[1] for x in todas - suyas), portada[0])
            abre = {x for x in todas if cli.get(f"{LOTE}{x}").status == 200}
            b.igual("Abre las que le salen en la lista y ninguna más", abre, suyas)
            for x in sorted(todas - suyas):
                pide = lambda y: [respuesta(cli.get(f"{LOTE}{y}{z}"), y) for z in ("", "?nuevo=1", "/informe.csv", "/informe.xlsx")]
                b.ok(f"«{archivos[x]}» y sus dos informes le contestan lo mismo que si no existiera", pide(x) == pide(NO_EXISTE) and pide(x)[0][0] == 404, pide(x)[0][0])
        b.igual("Quien no puede importar sigue sin abrir el historial", [x.get(z).status for x in (carlos, gema) for z in ("/datos/historial", f"{LOTE}{n['clientes']}")], [403] * 4)

        # ── lo que se lee dentro ──
        def lee(cli, clave):
            """La ficha y los dos informes de una importación, juntos."""
            x = n[clave]
            r, i = cli.get(f"{LOTE}{x}"), informes(cli, x)
            return "\n".join([f"[{r.status}] " + text(r.text), *map(str, i)])

        cambios = lee(ana, "cambios")
        b.contiene("La propietaria lee el valor de antes y el de ahora de cada campo", cambios,
                   f"NIF/CIF: {SOL} → 77000433K · Teléfono: vacío → 699000111 · Ciudad: Lugo → Ourense · Observaciones: OBS-VIEJA paga tarde → OBS-NUEVA avisar antes",
                   f"NIF/CIF: «{SOL}» → «77000433K»; Teléfono: «» → «699000111»; Ciudad: «Lugo» → «Ourense»; Observaciones: «OBS-VIEJA paga tarde» → «OBS-NUEVA avisar antes»")
        visto = lee(marta, "cambios")
        b.contiene("Marketing, sin información fiscal, ve qué campos cambiaron y solo los valores que puede consultar, en la ficha y en los informes", visto,
                   "NIF/CIF: — · Teléfono: vacío → 699000111 · Ciudad: — · Observaciones: OBS-VIEJA paga tarde", "NIF/CIF: —; Teléfono: «» → «699000111»; Ciudad: —;")
        b.sin("y ni el NIF ni la ciudad aparecen en ninguno", visto, SOL, "77000433K", "Lugo", "Ourense")
        visto = lee(marta, "clientes")
        b.contiene("De las filas que no entraron ve cuáles y por qué grupo, sin lo que traía el archivo", visto, "Fila 5 · Bar Error", "Sin importar · con errores · —", "Fila 6 · —", "Excluida · —")
        b.sin("y no se le escapan un NIF mal escrito ni una celda suelta", visto, "7700NIFMALO", "NIFSINNOMBRE")
        b.contiene("A la propietaria le sigue saliendo el motivo entero", lee(ana, "clientes"), "«7700NIFMALO»", "Fila 6 · NIFSINNOMBRE", "Excluida a mano durante la revisión.")
        visto = lee(marta, "ventas")
        b.contiene("Marketing, sin importes de oportunidades, ve que el importe cambió y no cuánto", visto, "Importe estimado: — · Observaciones: OBS-VENTA pide rebaja → OBS-VENTA cierra en marzo")
        b.sin("ni en la ficha ni en los informes", visto, "4.321,00", "5.432,10")
        b.contiene("La directora comercial los ve", lee(carla, "ventas"), "Importe estimado: 4.321,00 € → 5.432,10 €")
        visto = lee(fede, "cobradas")
        b.contiene("Facturación ve lo cobrado y el NIF de las facturas que se volvieron a importar", visto, "Importe cobrado: 0,00 € → 333,33 €", f"NIF del cliente: {LUNA} → 77000433K", "OBS-FACTURA a medias")
        b.contiene("y los importes que no cuadraban", lee(fede, "facturas"), "1.210,00 €, pero el total indicado es 7.777,00 €")
        for cli, quien in ((hugo, "el responsable de proyectos"), (marta, "Marketing")):
            leido = "\n".join(lee(cli, x) for x in n)
            b.sin(f"En ninguna importación encuentra {quien} lo cobrado, un NIF ni una observación de factura", leido, "333,33", "7.777,00", SOL, LUNA, "77000433K", "OBS-FACTURA")
        b.contiene("El responsable de proyectos lee por qué no entró un proyecto solo si ve los costes y los datos fiscales", lee(hugo, "proyectos"), "Fila 3 · Obra fallida", "con errores · —")
        personales(c, "ana", "hugo", [("c.fiscal", "mostrar")])
        b.contiene("con ellos, lo lee entero", lee(hugo, "proyectos"), "«treinta y siete»")
        personales(c, "ana", "hugo")

        personales(c, "ana", "fede", [("c.fiscal", "ocultar"), ("c.notas", "ocultar")])
        visto = lee(fede, "cobradas") + lee(fede, "facturas")
        b.contiene("Con la información fiscal y las notas ocultas a título personal, de esos campos solo queda el nombre", visto, "NIF del cliente: — · Importe cobrado: 0,00 € → 333,33 € · Observaciones: —", "NIF del cliente: —; ")
        b.sin("y sus valores no salen en la ficha ni en los informes", visto, LUNA, "77000433K", "OBS-FACTURA")
        personales(c, "ana", "fede")
        personales(c, "ana", "carla", [("p.facturacion.importes", "0")])
        visto = lee(carla, "cobradas") + lee(carla, "facturas")
        b.contiene("Sin «Facturación · Consultar importes», lo cobrado es una raya y los avisos no citan importes", visto, "Importe cobrado: —", "Fila 3 · H-2 · Bar Luna", "con errores · —")
        b.sin("ni en la ficha ni en los informes", visto, "333,33", "7.777,00", "1.210,00")
        personales(c, "ana", "carla", [("p.contactos.ver", "4")])
        b.igual("Quien deja de ver los contactos de toda la empresa deja de abrir las importaciones que los juntan", lista(carla)[0], de("facturas", "cobradas", "productos", "proyectos"))
        personales(c, "ana", "carla")

        # ── quien solo importa lo suyo ──
        suyos = [("p.datos.importar", "5"), ("p.contactos.importar", "1")]
        personales(c, "ana", "carlos", suyos)
        b.igual("Un comercial que importa solo sus contactos no encuentra ninguna importación de otra persona", (lista(carlos)[0], [carlos.get(f"{LOTE}{x}").status for x in sorted(todas)]), (set(), [404] * len(todas)))
        b.contiene("La lista le dice que todavía no ha importado nada", lista(carlos)[1], "Todavía no has importado nada")
        n["suya"] = importar(c, "carlos", "clientes", "mis-clientes.csv", [
            "Nombre;Correo electrónico;Ciudad;NIF", "Marta Ferrer;marta@cliente1.example;Vilagarcía;", "Otra;otra@prueba.example;;7700SUYOMALO",
        ], ["city"])
        # Importó la ciudad cuando la veía; después se le oculta la información fiscal.
        personales(c, "ana", "carlos", suyos + [("c.fiscal", "ocultar")])
        visto = lee(carlos, "suya")
        b.ok("La que hace él sí la encuentra y la abre", lista(carlos)[0] == {n["suya"]} and "[200]" in visto, (lista(carlos)[0], visto[:300]))
        b.contiene("con los avisos de su propio archivo", visto, "«7700SUYOMALO»")
        b.ok("y sin los valores que su perfil no ve en la ficha del cliente", "Ciudad: —" in visto and "Vilagarcía" not in visto, visto[:600])
        b.contiene("La propietaria los ve", lee(ana, "suya"), "Ciudad: vacío → Vilagarcía")
        ana.post("/vista-previa", dict(ver=f"u{c.ids['carlos']}"))
        como = lambda ruta: c.get(ruta, who=OWNER, cookie=c.sessions[OWNER] + f"; pul_vista=u{c.ids['carlos']}")
        r = como(f"{LOTE}{n['suya']}")
        b.ok("En su vista previa se ve su importación y no las demás", r.status == 200 and como(f"{LOTE}{n['cambios']}").status == 404 and "clientes-corregidos" not in como("/datos/historial").text, r.status)
        b.ok("y tampoco lo que traía su archivo", "7700SUYOMALO" not in r.text and "Fila 3 · Otra" in text(r.text), text(r.text)[-300:])

        # ── deshacer ──
        b.igual("Sin «Restaurar» no se abre la vista previa de deshacer", [x.get(f"{LOTE}{n['clientes']}/deshacer").status for x in (carla, marta, hugo, fede)], [403] * 4)
        boton = lambda cli, x: "Deshacer esta importación" in cli.get(f"{LOTE}{x}").text
        b.igual("ni sale el botón, que llevaría a un error", [boton(x, n[y]) for x, y in ((carla, "clientes"), (marta, "clientes"), (hugo, "proyectos"), (fede, "facturas"))], [False] * 4)
        promesas = lambda cli: [x for x in ("/datos", "/datos/historial") if "deshacer" in text(cli.get(x).text).lower()]
        b.igual("ni se le dice que puede deshacer; a la propietaria, sí", (promesas(carla), boton(ana, n["clientes"]), promesas(ana)), ([], True, ["/datos/historial"]))
        personales(c, "ana", "marta", [("p.datos.restaurar", "5")])
        antes = c.estado()["past"]
        for metodo, que in ((lambda x: marta.get(f"{LOTE}{x}/deshacer"), "La vista previa de deshacer"), (lambda x: marta.post(f"{LOTE}{x}/deshacer", {"confirmo": "1"}), "y deshacerla")):
            b.igual(f"{que} una importación que no puede abrir contesta lo mismo que si no existiera", respuesta(metodo(n["cobradas"]), n["cobradas"]), respuesta(metodo(NO_EXISTE), NO_EXISTE))
        b.ok("Las facturas siguen como estaban", c.estado()["past"] == antes and "OBS-FACTURA a medias" in json.dumps(antes, ensure_ascii=False))
        vinculos, neutro = "Tiene proyectos o facturas asociados y se conserva.", "Tiene otros registros asociados y se conserva."
        venta, ver = c.ficha(1)["deals"], marta.get(f"{LOTE}{n['oportunidades']}")
        r = [marta.get(f"{LOTE}{n['oportunidades']}/deshacer"), marta.post(f"{LOTE}{n['oportunidades']}/deshacer", {"confirmo": "1"})]
        b.ok("Con «Restaurar», Marketing no deshace oportunidades, que tampoco puede importar: abre la importación sin el botón y no cambia nada", ver.status == 200 and "Deshacer esta importación" not in ver.text and [x.status for x in r] == [403, 403] and "tiene que poder importar ese tipo de datos" in r[0].text and c.ficha(1)["deals"] == venta and venta, ([x.status for x in r], c.ficha(1)["deals"]))
        b.ok("Las de contactos, sí", boton(marta, n["clientes"]))
        r = marta.get(f"{LOTE}{n['clientes']}/deshacer")
        b.ok("De una ficha con facturas, a quien no ve las facturas le dice que se conserva sin decirle que las hay", r.status == 200 and neutro in r.text and vinculos not in r.text and "Bar Luna" in r.text, text(r.text)[-500:])
        b.contiene("A la propietaria sí", ana.get(f"{LOTE}{n['clientes']}/deshacer"), vinculos)
        b.estado("La propietaria la deshace", ana.post(f"{LOTE}{n['clientes']}/deshacer", {"confirmo": "1"}), 303)
        b.ok("y lo conservado se lee igual después, en la ficha y en los informes", lee(ana, "clientes").count(vinculos) == 3 and lee(marta, "clientes").count(neutro) == 3 and vinculos not in lee(marta, "clientes"), lee(marta, "clientes")[:900])
        personales(c, "ana", "marta")

        # ── otra vez el mismo archivo ──
        filas_ = ["Nombre;Correo electrónico", "Bar Nuevo;nuevo@prueba.example"]
        x = importar(c, "ana", "clientes", "nuevo.csv", filas_)
        nueva = max(f["id"] for f in c.estado()["contacts"])
        ana.post("/guardar", dict(op="editar", id=nueva, name="Bar Cambiado", company="", email="cambiado@prueba.example", phone=""))

        def aviso(quien):
            """Lo que se avisa al volver a subir ese archivo."""
            a = Asistente(c, login(quien))
            a.hasta_revisar("clientes", "nuevo.csv", raw="\r\n".join(filas_).encode())
            pagina = a.pagina("confirmar").text
            a.cancelar()
            return (re.findall(r"Este mismo archivo ya se importó el [^(]*(\(.*?\))", pagina) or [text(pagina)[:400]])[0]

        b.igual("Al subir otra vez un archivo, el aviso lleva a la importación anterior", aviso("ana"), f"(<a href='/crm{LOTE}{x}'>importación n.º {x}</a>)")
        b.igual("salvo a quien no la puede abrir", aviso("carlos"), f"(importación n.º {x})")
        personales(c, "ana", "carlos")

        # ── las notas de una oportunidad ──
        r = ana.get("/f/1")
        b.contiene("La ficha enseña las notas de sus oportunidades", r, "OBS-VENTA cierra en marzo", "Web nueva")
        b.contiene("también al comercial que la lleva", carlos.get("/f/1"), "OBS-VENTA cierra en marzo")
        personales(c, "ana", "carlos", [("c.notas", "ocultar")])
        paginas = {x: html.unescape(carlos.get(x).text) for x in ("/f/1", "/tablero", "/contactos", "", "/agenda", "/informe", "/documentos", "/?q=OBS-VENTA", "/contactos?q=OBS-VENTA", "/datos/exportar?tipo=oportunidades", "/datos/exportar/archivo?tipo=oportunidades&formato=csv")}
        b.ok("Con las notas internas ocultas, la oportunidad sale sin ellas", "Web nueva" in paginas["/f/1"] and "5.432,10" in paginas["/f/1"] and "OBS-VENTA" not in paginas["/f/1"])
        b.ok("y no aparecen en ninguna otra pantalla", not [x for x, p in paginas.items() if "OBS-VENTA cierra" in p], [x for x, p in paginas.items() if "OBS-VENTA cierra" in p])
        personales(c, "ana", "carlos")

        # ── la facturación histórica ──
        busca = lambda cli, q: "H-1" in cli.get("/historico?q=" + urllib.parse.quote(q)).text
        b.igual("La propietaria encuentra una factura histórica por su número, su cliente, su NIF y sus observaciones", [busca(ana, q) for q in ("h-1", "bar luna", "77000433K", "a medias")], [True] * 4)
        b.igual("Contabilidad, sin notas internas, no la encuentra por las observaciones y sí por lo demás", [busca(gema, q) for q in ("bar luna", "77000433K", "a medias")], [True, True, False])
        b.contiene("y sigue viendo el NIF", gema.get("/historico"), "77000433K", "Buscar por número, cliente o NIF")
        personales(c, "ana", "gema", [("c.fiscal", "ocultar"), ("c.notas", "mostrar")])
        r = gema.get("/historico")
        b.ok("Con la información fiscal oculta, la pantalla no enseña el NIF ni ofrece buscar por él", r.status == 200 and "Bar Luna" in r.text and "77000433K" not in r.text and "Buscar por número o cliente" in r.text, principal(r.text)[:400])
        b.igual("ni lo confirma al buscarlo; con las notas a la vista, vuelve a buscar en ellas", [busca(gema, q) for q in ("bar luna", "77000433K", "a medias")], [True, False, True])
        personales(c, "ana", "gema")

        # ── el objetivo del mes en «Alertas y límites» ──
        apuntes = lambda cli: [html.unescape(x) for x in re.findall(r"<p class=klog>(.*?)</p>", cli.get("/ajustes/control").text) if " · Objetivo · " in x]
        mes = time.strftime("%Y-%m")
        mes_dicho = f"{MESES[int(mes[5:]) - 1]} de {mes[:4]}"
        b.ok("El registro de «Alertas y límites» dice a la propietaria qué objetivo se fijó", [x.split(" · ", 3)[3] for x in apuntes(ana)] == [f"Objetivo · {mes_dicho} · 6.000,00 €"], apuntes(ana))
        personales(c, "ana", "javi", [("p.automatizaciones.ver", "5")])
        b.ok("A quien no ve los importes del centro de mando le dice que se fijó, y de qué mes, sin el importe", [x.split(" · ", 3)[3] for x in apuntes(javi)] == [f"Objetivo · {mes_dicho} · —"], apuntes(javi))
        b.ok("ni que alguien ha importado algo: eso está en el registro de actividad, que no puede abrir", "mportación" not in principal(javi.get("/ajustes/control").text) and (javi.get(EQ + "/registro").status, javi.get("/datos/historial").status) == (403, 403), principal(javi.get("/ajustes/control").text)[-500:])
        b.contiene("La propietaria lo encuentra allí", ana.get(EQ + "/registro"), "Importación", "Facturación histórica", "1 creado, 0 actualizados")
        personales(c, "ana", "javi", [("p.automatizaciones.ver", "5"), ("p.mando.ver", "5"), ("p.mando.importes", "5")])
        b.igual("Con ellos, lo ve", apuntes(javi), apuntes(ana))

        # ── y en su formulario ──
        objetivo = lambda: c.estado()["dashboard"]["goals"]
        personales(c, "ana", "javi", [("p.mando.ver", "5"), ("p.mando.configurar", "5")])
        r = javi.get("/ajustes/objetivo")
        b.ok("Quien puede fijar el objetivo y no ver los importes no encuentra el formulario, que le daba una raya como valor", r.status == 200 and "El objetivo solo lo cambia quien puede ver los importes del centro de mando." in r.text and "name=value" not in r.text and "value='—'" not in r.text, principal(r.text)[:300])
        b.igual("ni lo cambia o lo quita mandándolo a mano", ([javi.post("/mando", dict(op="goal", key=mes, value=x)).status for x in ("1", "")], objetivo()), ([403, 403], {mes: 600000}))
        personales(c, "ana", "javi", [("p.mando.ver", "5"), ("p.mando.configurar", "5"), ("p.mando.importes", "5")])
        r = javi.get("/ajustes/objetivo")
        b.ok("Con los importes, lo ve y lo cambia", "name=value placeholder='Ej. 5000' value='6000,00'" in r.text and javi.post("/mando", dict(op="goal", key=mes, value="7000,50")).status == 303 and objetivo() == {mes: 700050}, objetivo())
        personales(c, "ana", "javi")

        # ── la facturación histórica de cada uno ──
        lote = importar(c, "ana", "facturas", "facturas-de-clientes.csv", [
            "Número;Cliente;Fecha de emisión;Base imponible;IVA;Total;Estado de cobro;Importe cobrado",
            "H-11;Marta Ferrer;12/01/2026;100;21;121;Pendiente;0",
            "H-12;Jordi Puig;13/01/2026;200;42;242;Pendiente;0",
            "H-13;Cliente de paso;14/01/2026;300;63;363;Pendiente;0",
        ])
        dueno = {x["number"]: x.get("client", 0) for x in c.estado()["past"]}
        b.igual("De tres facturas, una es de un cliente de Carlos, otra de uno de Laura y la última no tiene ficha", [dueno[x] for x in ("H-11", "H-12", "H-13")], [1, 2, 0])
        historico = lambda quien, que="": quien.get("/historico" + que)
        ve = lambda quien, que="": sorted(re.findall(r"<td><b>(H-\d+)</b>", historico(quien, que).text))
        suma = lambda quien: re.findall(r"(?:Importe total|Pendiente de cobro)<strong>([^<]*)", historico(quien).text)
        for cli, quien in ((ana, "La propietaria"), (carla, "La directora comercial"), (fede, "Facturación"), (gema, "Contabilidad")):
            b.igual(f"{quien}, que ve toda la facturación, las encuentra todas", ve(cli), sorted(dueno))
        b.estado("Un comercial, sin Facturación, sigue sin abrir la pantalla", historico(carlos), 403)
        alcance = lambda quien, n: personales(c, "ana", quien, [("p.facturacion.ver", str(n)), ("p.facturacion.importes", str(n))])
        for n, quien in ((1, "los suyos"), (2, "los suyos y compartidos"), (3, "los de su equipo")):
            alcance("carlos", n)
            b.igual(f"Con «Facturación · Ver» en {quien} ve la de su cliente, y no la de otra comercial ni la que no tiene ficha", ve(carlos), ["H-11"])
            b.igual("y las cifras son las de esa", suma(carlos), ["121,00 €", "121,00 €"])
        b.igual("Buscar las otras, por su número, su cliente o su importación, no se las confirma", [ve(carlos, x) for x in ("?q=H-12", "?q=Jordi", "?q=H-13", "?q=H-1", f"?lote={lote}")], [[], [], [], ["H-11"], ["H-11"]])
        b.sin("No se le ofrece exportar ni importar el histórico, que es de toda la empresa", historico(carlos), "exportar?tipo=historico", "importar?tipo=facturas")
        b.contiene("y a la propietaria sí", historico(ana), "exportar?tipo=historico", "importar?tipo=facturas")
        importar(c, "ana", "facturas", "con-nif.csv", ["Número;Cliente;NIF del cliente;Fecha de emisión;Base imponible;IVA;Total;Estado de cobro;Importe cobrado;Observaciones", "H-14;Marta Ferrer;B12345674;15/01/2026;10;2,1;12,1;Pendiente;0;la de marzo"])
        nif = lambda: ("B12345674" in historico(carlos).text, ve(carlos, "?q=B12345674"), ve(carlos, "?q=marzo"))
        b.igual("De la suya lee y busca el NIF y las observaciones, como en la ficha", nif(), (True, ["H-14"], ["H-14"]))
        personales(c, "ana", "carlos", [("p.facturacion.ver", "3"), ("p.facturacion.importes", "3"), ("c.fiscal", "ocultar"), ("c.notas", "ocultar")])
        b.igual("Si los tiene ocultos, no", nif(), (False, [], []))
        dueno = {x["number"]: x.get("client", 0) for x in c.estado()["past"]}
        alcance("carlos", 4)
        b.igual("Con las de su departamento ve también la de su compañera", ve(carlos), ["H-11", "H-12", "H-14"])
        alcance("carlos", 5)
        b.igual("Con las de toda la empresa, todas", ve(carlos), sorted(dueno))
        personales(c, "ana", "carlos")
        alcance("oscar", 1)
        b.contiene("A quien no tiene ninguna no se le propone importarlas", historico(c.como("oscar")), "Aquí salen las facturas históricas de los clientes a los que llega tu perfil.")
        personales(c, "ana", "oscar")

        for parte in (deshacer_lo_ajeno, solo_lo_que_importa, cuentas_del_equipo):
            parte(b, c)
