"""Bloque 25 · Todos los buscadores se comportan igual, y ninguno encuentra por lo que no se ve.

Una ficha con tildes, eñe, siglas, dos teléfonos y NIF, otra con las tildes escritas aparte y el teléfono
todo junto, y sus presupuestos, factura, proyecto, seguimiento, importaciones y correos. En cada pantalla se
busca lo mismo escrito de muchas maneras: sin tildes, en otro orden, con el teléfono y el NIF en varios
formatos; y después, lo que no debe salir: palabras de más, números cortos y datos que el perfil oculta.
"""
from marco import *
from bloque_campos import nif
from bloque_historial import importar

NIF = nif(1)  # 77000211 y su letra
FURGO = "Rotulación de la furgoneta"
TELEFONOS = ["612345678", "612 345 678", "612 34 56 78", "612.34.56.78", "612-345-678", "(612) 345 678", "+34612345678", "+34 612 34 56 78", "0034 612 345 678", "34612345678", "345678", "56 78"]
NIFS = [NIF, NIF.lower(), f"{NIF[:8]}-{NIF[8]}", f"{NIF[:2]}.{NIF[2:5]}.{NIF[5:8]}-{NIF[8]}", f"{NIF[:8]} {NIF[8]}", "ES" + NIF, NIF[:8], NIF[:5]]


class Buscador:
    """Una pantalla con buscador: qué enseña cuando encuentra lo que se busca."""

    def __init__(self, b, c, nombre, ruta, marca, who="ana", campo="q"):
        self.b, self.c, self.nombre, self.ruta, self.marca, self.who, self.campo = b, c, nombre, ruta, marca, who, campo

    def sale(self, q, who=None):
        r = self.c.como(who or self.who).get(self.ruta + ("&" if "?" in self.ruta else "?") + urllib.parse.urlencode({self.campo: q}))
        assert r.status == 200, (self.nombre, q, r.status)
        return self.marca in principal(r.text)

    def prueba(self, si, no, who=None):
        faltan, sobran = [q for q in si if not self.sale(q, who)], [q for q in no if self.sale(q, who)]
        self.b.ok(f"{self.nombre}: encuentra las {len(si)} formas de escribirlo", not faltan, faltan)
        self.b.ok(f"{self.nombre}: y no lo saca con las {len(no)} que no son", not sobran, sobran)


def sembrar(c):
    ana = c.como("ana")
    alta = lambda **d: ana.post("/guardar", dict(op="alta", **d)).status == 303
    hecho = [
        alta(name="Íñigo Muñoz Peña", company="Talleres García, S.L.", email="inigo@taller-garcia.example", phone="+34 612 34 56 78"),
        # Las tildes van sueltas detrás de su letra, como las escribe un Mac.
        alta(name="Rau\u0301l Nun\u0303ez", company="Forçà Gestió", email="raul@forca.example", phone="698765432"),
        alta(name="Begoña Íñiguez", company="Muebles Peña", email="bego@muebles.example", phone="611 222 333"),
        *[ana.post("/guardar", dict(op="fase", id=i, stage="Cliente")).status == 303 for i in (11, 12, 13)],
        ana.post("/guardar", dict(op="asignar", id=11, name=login("carlos"))).status == 303,
        ana.post("/guardar", dict(op="asignar", id=13, name=login("laura"))).status == 303,
        ana.post("/guardar", dict(op="perfil", id=11, tax=NIF, country="España", phone2="93/312 34 56", address="", zip="", city="", region="", site="", person="", source="", tags="", notes="")).status == 303,
        ana.post("/guardar", dict(op="tarea", id=11, text="Llevar el catálogo a Cádiz", date=dia(1))).status == 303,
        ana.post("/guardar", dict(op="tarea", id=13, text="Enseñar el catálogo", date=dia(1))).status == 303,
        ana.post("/guardar", dict(op="presupuesto", id=11, index=0, text=FURGO, qty=1, price="500", rate=21)).status == 303,
        *[ana.post("/guardar", dict(op="estado", id=11, index=0, status=s)).status == 303 for s in ("Enviado", "Aceptado")],
        ana.post("/mando", dict(op="invoice", key="P-0011-001", value="F-2026/0099", date=dia(0))).status == 303,
        ana.post("/proyectos", dict(op="create", key="", rev=0, back="card", title="Campaña de otoño", tag="Señalética", priority=1, phase=0, start=dia(0), due=dia(9), brief="", client=0, assigned=login("ines"))).status == 303,
    ]
    importar(c, "ana", "clientes", "clientes-de-otoño.csv", ["NIF;Nombre;Correo electrónico;Ciudad;Estado comercial", "77000100X;Peluquería Añoranza;anoranza@prueba.example;Lugo;Cliente"])
    importar(c, "ana", "facturas", "facturas viejas.csv", ["Número;Cliente;NIF del cliente;Fecha de emisión;Base imponible;IVA;Total;Estado de cobro;Importe cobrado;Observaciones", "H-2024/7;Peluquería Añoranza;77000100X;10/01/2026;1000;210;1210;Pendiente;0;Entregó señal"])
    return hecho


def pantallas(b, c):
    P = lambda *a, **k: Buscador(b, c, *a, **k)
    contactos = P("Contactos", "/contactos", "Íñigo Muñoz Peña")
    contactos.prueba(
        ["Muñoz", "munoz", "MUÑOZ", "Mun\u0303oz", "íñigo", "inigo pena", "peña muñoz íñigo", "garcia talleres", "Talleres García SL", "talleres garcia, s.l.", "inigo@", "taller-garcia", "munoz 612345678", "garcia " + NIF, *TELEFONOS, "933123456", "93 312 34 56", *NIFS],
        ["munoz lopez", "garcía motor", "612", "+34", "93", "770", "612345679", "A" + NIF[1:], "612345678 28013", "catalogo"],
    )
    P("Contactos, con las tildes aparte", "/contactos", "Forçà Gestió").prueba(["raul nunez", "Raúl Núñez", "NUÑEZ", "forca", "gestio força", "698 76 54 32", "+34 698 765 432"], ["raul munoz", "698"])
    b.ok("Tres cifras no sacan media lista: con «600», el principio de los diez teléfonos, no sale nadie", not c.como("ana").get("/contactos?q=600").text.count("class=person"))
    r = c.como("ana").get("/contactos?q=" + urllib.parse.quote("O'Brien <b>&"))
    b.ok("Lo buscado vuelve escrito en su sitio, sin convertirse en etiquetas", r.status == 200 and "value='O&#39;Brien &lt;b&gt;&amp;'" in r.text and "Quitar búsqueda" in r.text, re.findall(r"<input type=search[^>]*>", r.text))
    P("Clientes", "/contactos?stage=Cliente", "Íñigo Muñoz Peña").prueba(["munoz"], ["marta ferrer"])
    P("Leads", "/contactos?stage=Lead", "Íñigo Muñoz Peña").prueba([], ["munoz"])

    P("Presupuestos", "/documentos", "P-0011-001").prueba(["munoz", "garcia talleres", "p-0011", "P 0011 001", "F-2026/0099", "f 2026 0099", "furgoneta rotulacion", "inigo@taller", "612345678", NIF, "munoz furgoneta"], ["munoz tienda", "612", "P-0012"])
    P("Cobros", "/cobros", "P-0011-001").prueba(["munoz", "GARCIA talleres", "p-0011", "2026/0099", "rotulación munoz", "612 345 678", NIF], ["munoz tienda", "ferrer"])
    r = c.como("ana").get("/cobros?q=nadie-se-llama-asi")
    b.contiene("Cobros: sin coincidencias se dice y se ofrece ver todos", r, "Sin coincidencias", "href='/crm/cobros'>Ver todos")
    P("Proyectos", "/proyectos", "Campaña de otoño").prueba(["campana", "CAMPAÑA otono", "otoño senaletica", "señalética", "vera ines"], ["campana invierno"])
    P("Proyectos de un cliente", "/proyectos", FURGO).prueba(["munoz", "talleres garcia", "0011"], ["612345678", NIF])
    P("Agenda", "/agenda", "Llevar el catálogo a Cádiz").prueba(["cadiz", "catalogo llevar", "munoz catálogo", "talleres garcia", "612345678"], ["cadiz ferrer", "sevilla"])
    r = c.como("ana").get("/agenda?q=nadie-se-llama-asi")
    b.contiene("Agenda: sin coincidencias se dice y se ofrece ver todos", r, "Sin coincidencias", "href='/crm/agenda'>Ver todos")
    # Por su correo: el nombre sale también en «Últimas conexiones», se busque lo que se busque.
    P("Equipo", EQ, login("oscar")).prueba(["oscar", "ÓSCAR", "luna oscar", "practicas comercial", "oscar.luna@"], ["oscar solana"])
    P("Registro de actividad", EQ + "/registro?origen=interfaz", "Campaña de otoño" if "Campaña de otoño" in principal(c.como("ana").get(EQ + "/registro").text) else "Óscar Luna").prueba(["ana garcia oscar", "OSCAR luna"], ["oscar inventado"])
    P("Historial de importaciones", "/datos/historial", "clientes-de-otoño.csv").prueba(["otono", "OTOÑO clientes", "ana.garcia"], ["otono facturas", "invierno"])
    P("Facturación histórica", "/historico", "H-2024/7").prueba(["anoranza", "peluqueria", "añoranza h-2024/7", "77000100-X", "77000100", "senal entrego"], ["anoranza bar", "770"])
    datos = P("Exportación", "/datos/exportar?tipo=clientes", "1 registro coincide")
    datos.prueba(["munoz", "garcia talleres", "612345678", "345678", NIF.lower(), f"{NIF[:8]}-{NIF[8]}"], ["ferrer sonrisa munoz", "612"])


def conservan(b, c):
    ana = c.como("ana")
    for i in range(61):
        ana.post("/guardar", dict(op="tarea", id=12, text=f"Señal {i}", date=dia(2)))
    t = ana.get("/agenda?q=" + urllib.parse.quote("señal nuñez")).text
    m = re.search(r"href='/crm(/agenda\?[^']*)#grupo-2'>Siguiente", t)
    b.ok("La agenda conserva lo buscado al pasar de página", bool(m) and "Señal" in principal(ana.get(html.unescape(m[1])).text) and "catálogo" not in principal(ana.get(html.unescape(m[1])).text), m and m[0])
    b.ok("y su recuento es el de lo encontrado", "Próximos 7 días 61" in principal(t), principal(t)[:300])


def permisos(b, c):
    # Javi (Atención al cliente) ve todos los clientes, pero no la información fiscal.
    javi = Buscador(b, c, "Quien no ve el NIF", "/contactos", "Íñigo Muñoz Peña", who="javi")
    javi.prueba(["munoz", "612345678", "inigo@taller"], [*NIFS, "munoz " + NIF])
    pista = lambda quien: re.search(r"name=q placeholder='([^']*)' value", c.como(quien).get("/contactos").text)[1]
    b.igual("y el buscador solo nombra el NIF a quien lo ve", ["NIF" in pista("ana"), "NIF" in pista("javi")], [True, False])
    # La directora comercial, con la información fiscal oculta para ella.
    antes = [Buscador(b, c, n, r, m, who="carla") for n, r, m in [("Contactos", "/contactos", "Íñigo Muñoz Peña"), ("Presupuestos", "/documentos", "P-0011-001"), ("Exportación", "/datos/exportar?tipo=clientes", "1 registro coincide")]]
    b.igual("Con la información fiscal a la vista se encuentra por el NIF", [x.sale(NIF) for x in antes], [True] * 3)
    b.estado("Se le oculta", personales(c, "ana", "carla", [("c.fiscal", "ocultar")]), 303, 200)
    b.igual("y ya no se encuentra en ningún sitio, ni entero ni por un trozo", [q for x in antes for q in NIFS if x.sale(q)], [])
    b.igual("pero sí por el nombre", [x.sale("munoz garcia") for x in antes], [True] * 3)
    personales(c, "ana", "carla")
    # En la vista previa manda lo que ve el otro perfil.
    galleta = f"; mos_vista=u{c.ids['javi']}"
    ver = lambda q: "Íñigo Muñoz Peña" in principal(c.get("/contactos?" + urllib.parse.urlencode({"q": q}), who=OWNER, headers={"cookie": c.sessions[OWNER] + galleta}).text)
    b.igual("En la vista previa tampoco se encuentra por el NIF que ese perfil no ve", [ver("munoz"), ver(NIF)], [True, False])
    # Cada comercial, en lo suyo.
    laura = [Buscador(b, c, n, r, m, who="laura") for n, r, m in [("Contactos", "/contactos", "Íñigo Muñoz Peña"), ("Presupuestos", "/documentos", "P-0011-001"), ("Agenda", "/agenda", "Llevar el catálogo a Cádiz")]]
    b.igual("Laura no encuentra la ficha de Carlos de ninguna manera", [(x.nombre, q) for x in laura for q in ("munoz", "612345678", "cadiz", "garcia", NIF, "furgoneta", "") if x.sale(q)], [])
    b.ok("y sí la suya", Buscador(b, c, "", "/agenda", "Enseñar el catálogo", who="laura").sale("iniguez catalogo"))
    # Quien cobra pero no lleva clientes encuentra por lo que ve en la tarjeta.
    b.ok("Contabilidad encuentra una factura por su referencia y por el cliente", all(Buscador(b, c, "", "/cobros", "P-0011-001", who="gema").sale(q) for q in ("2026/0099", "munoz")))


def conectores(b, c):
    ana, _ = c.clave_mcp("ana", "Claude de Ana", ["contacts"])
    for who in ("carla", "laura"):
        personales(c, "ana", who, [("p.mcp.ver", "5"), ("p.mcp.configurar", "5")])
    carla, _ = c.clave_mcp("carla", "Claude de Carla", ["contacts"])
    laura, _ = c.clave_mcp("laura", "Claude de Laura", ["contacts"])
    busca = lambda clave, q: [x["id"] for x in c.usar(clave, "buscar", q=q)[1]]
    b.igual("Conector: encuentra sin tildes, en otro orden y con el teléfono en cualquier formato", [busca(k, q) for k in (ana, carla) for q in ("munoz", "garcia talleres", *TELEFONOS)], [[11]] * 2 * (2 + len(TELEFONOS)))
    b.igual("Conector: no confirma un NIF, que tampoco recibe", [q for q in NIFS if busca(carla, q)], [])
    b.ok("y en efecto la ficha que recibe no lo lleva", NIF[:8] not in json.dumps(c.usar(carla, "ficha", id=11)[1]))
    b.igual("Conector: solo devuelve lo de su titular", [busca(laura, q) for q in ("munoz", "612345678", "iniguez")], [[], [], [13]])
    b.igual("La clave de la propietaria sí encuentra por el NIF", busca(ana, NIF), [11])
    b.igual("Sin nada que buscar, los últimos", [x["id"] for x in c.usar(ana, "buscar")[1]][:3], [14, 13, 12])


def correo(b):
    sys.path.insert(0, str(AQUI.parent / "correo"))
    from bloque_correo_ajeno import Buzones, HOLA
    from prueba_envio import aviso, entrega, filas, pide

    with Buzones() as c:
        c.preparar()
        cuentas, c.ids = c.ids, {k: v["id"] for k, v in c.datos["usuarios"].items()}
        c.como("ana").post("/guardar", dict(op="alta", name="Íñigo Muñoz Peña", company="Talleres García, S.L.", email="inigo@taller-garcia.example", phone="612 34 56 78"))
        ficha = max(x["id"] for x in c.estado()["contacts"])
        asunto = "Reunión en Logroño"
        entrega(c, HOLA, asunto, ("Begoña Ibáñez", "begona@norte.example"), texto="Buenos días. " + "Relleno para que el extracto no lo cuente todo. " * 8 + "Mi teléfono es el 612 34 56 78 y el diseño del ro\u0301tulo va aparte. NIF B-12.345.678.")
        c.sincronizar(cuentas[HOLA])
        sale = lambda **f: asunto in [x["asunto"] for x in filas(c, cuentas[HOLA], "entrada", **f)]
        si = ["logrono", "LOGROÑO reunión", "ibanez begoña", "begona@norte", "diseno rotulo", "rótulo ibáñez logroño", "612345678", "+34 612 345 678", "b12345678", "B-12345678", "de:ibanez", "de:begoña logrono", "asunto:logrono", "para:hola"]
        b.igual("Bandeja: encuentra por el remitente, el asunto y el cuerpo, se escriba como se escriba", [q for q in si if not sale(q=q)], [])
        b.igual("Bandeja: y no lo saca con lo que no lleva", [q for q in ("logrono madrid", "3456", "612345679", "de:logrono", "asunto:ibanez") if sale(q=q)], [])
        b.igual("Búsqueda avanzada: remitente y asunto, con las palabras en cualquier orden", [sale(de="ibáñez begona"), sale(asunto="logroño reunion"), sale(de="logrono")], [True, True, False])
        gente = lambda q: [x["a"] for x in json.loads(pide(c, "GET", "/buzon/destinatarios?" + urllib.parse.urlencode({"q": q})).text)]
        b.igual("Al redactar se sugiere a quien se busca, sin tildes y en cualquier orden", [gente(q) for q in ("munoz inigo", "garcia talleres")], [["inigo@taller-garcia.example"]] * 2)
        m = next(x["id"] for x in filas(c, cuentas[HOLA], "entrada", asunto="logrono") if x["asunto"] == asunto)
        r = pide(c, "POST", "/buzon/crm", dict(op="vincular", m=m, busca="talleres garcia munoz"))
        b.ok("y la ficha con la que se vincula un correo, igual", c.mensaje(asunto).get("contact") == ficha, (aviso(r), c.mensaje(asunto)))


def ejecutar(b):
    with Empresa() as c:
        hecho = sembrar(c)
        b.ok("Se preparan las fichas, el presupuesto, la factura, el proyecto y las importaciones", all(hecho), hecho)
        pantallas(b, c)
        permisos(b, c)
        conectores(b, c)
        conservan(b, c)
    correo(b)
