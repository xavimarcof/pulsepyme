"""Bloque 36 · Repaso de lo de cada día: pestañas abiertas antes, renglones que se perdían, tablas de Excel con
porcentajes, proyectos que van de una instalación a otra y WhatsApp a un teléfono corregido.

Cada comprobación reproduce algo que fallaba con datos corrientes."""
from marco import *
from meta_falso import CLAVE, CUENTA, SECRETO, TELEFONO, Meta, firma

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "importacion"))
import crm as imp  # noqa: E402
from crm import Asistente, forms, leer_csv, setv  # noqa: E402

LARGA = "Cliente de la feria de alimentación ecológica de Zaragoza"


def g(cli, **d):
    return cli.post("/guardar", d)


def alta(cli, **d):
    return int(re.search(r"/f/(\d+)", g(cli, **dict(dict(op="alta", company="", email="", phone=""), **d)).location)[1])


def envia(cli, f, **d):
    return cli.post(f["action"], setv(f["data"], **d))


def importa(c, tipo, datos, name):
    a = Asistente(c, OWNER if isinstance(c, Empresa) else imp.OWNER)
    return a, a.hasta_revisar(tipo, name, raw=datos, name=name)


def suyo(cli, ruta, **campos):
    """El formulario de una página que lleva estos campos."""
    return [f for f in forms(cli.get(ruta).text) if all(dict(f["data"]).get(k) == v for k, v in campos.items())][-1]


def exporta(cli, tipo):
    r = cli.get(f"/datos/exportar/archivo?tipo={tipo}&formato=csv")
    assert r.status == 200, (tipo, r.status)
    return r.raw


def pestanas(b, c, ana):
    """Lo que se guarda desde una pestaña abierta antes no deshace lo que ha hecho otra persona."""
    g(ana, op="producto", text="Hora de taller", price="40", rate="21")
    vieja = suyo(ana, "/catalogo", text="Hora de taller")
    tarifa = lambda: [(f["Precio unitario"], f["Categoría"], f["Activo"]) for f in leer_csv(exporta(ana, "productos"))[1] if f["Nombre"] == "Hora de taller"][0]
    envia(ana, vieja, price="48,00")
    c.adelantar(sesiones=65)
    r = envia(ana, vieja, category="Taller")
    b.ok("Poner la categoría desde una pestaña vieja no devuelve el precio de antes", r.status == 400 and "48,00" in r.text and tarifa() == ("48,00", "", "Sí"), (r.status, tarifa()))
    r = envia(ana, suyo(ana, "/catalogo", text="Hora de taller"), category="Taller")
    b.igual("desde una al día, sí se pone", (r.status, tarifa()), (303, ("48,00", "Taller", "Sí")))
    g(ana, op="activar", product=dict(vieja["data"])["product"])
    c.adelantar(sesiones=65)
    b.igual("Ni reactiva la que se archivó", (envia(ana, vieja).status, tarifa()[2]), (400, "No"))

    n = alta(ana, name="Dos Pestañas")
    g(ana, op="presupuesto", id=n, text="Trabajo", qty=1, price="100", rate=21)
    vieja = suyo(ana, f"/p/{n}/0", op="condiciones")
    envia(ana, vieja, text="50 % al empezar")
    c.adelantar(sesiones=65)
    r = envia(ana, vieja, review_days="9")
    b.ok("Cambiar los días desde una pestaña vieja no borra las condiciones", r.status == 400 and c.ficha(n)["quotes"][0]["terms"] == "50 % al empezar", r.status)
    b.igual("desde una al día, sí", (envia(ana, suyo(ana, f"/p/{n}/0", op="condiciones"), review_days="9").status, c.ficha(n)["quotes"][0]["review_days"]), (303, 9))

    for t in ("Llamar", "Visitar"):
        g(ana, op="tarea", id=n, text=t, date=dia(0), tipo="Seguimiento", aviso="auto")
    vieja = [f for f in forms(ana.get(f"/f/{n}").text) if dict(f["data"]).get("op") == "hecho"][0]
    hechas = lambda: sum("Completado" in h for h in c.ficha(n)["history"])
    for _ in range(2):
        ana.post(vieja["action"], vieja["data"] + [("index", "0")])
        c.adelantar(sesiones=65)
    b.igual("Completar dos veces se apunta una", hechas(), 1)
    otro = [(k, "de-otra" if k == "reference" else v) for k, v in vieja["data"]]
    b.igual("y no completa la que haya pasado a su sitio", (ana.post(vieja["action"], otro + [("index", "1")]).status, hechas()), (400, 1))


def fichas(b, c, ana):
    nombre = ("Asociación de Artesanía y Alimentación de Aragón y Cataluña " * 3)[:158].strip()
    r = g(ana, op="alta", name=nombre, company=nombre, email="", phone="")
    b.ok("Un nombre largo con tildes cabe si caben sus letras", len(nombre.encode()) > 160 and r.status == 303, r.status)
    b.igual("En el catálogo también", g(ana, op="producto", text=nombre, price="1", rate="21").status, 303)
    n = alta(ana, name="Con Etiquetas")
    perfil = lambda **d: envia(ana, suyo(ana, f"/f/{n}", op="perfil"), **d)
    r = perfil(tags=LARGA)
    b.ok("Una etiqueta que no cabe se dice, no se corta", r.status == 400 and "40 letras" in r.text, r.status)
    b.igual("ni se pierden las que pasan de veinte", perfil(tags=", ".join(f"e{i}" for i in range(21))).status, 400)
    b.igual("Veinte sí", (perfil(tags=", ".join(f"e{i}" for i in range(20))).status, len(c.ficha(n)["profile"]["tags"])), (303, 20))


def importar(b, c, ana):
    n = alta(ana, name="Cliente Importado", email="i@importado.example")
    filas = [["Oportunidad", "Cliente", "Importe", "Probabilidad"], ["Segura", "Cliente Importado", 100, 1], ["Media", "Cliente Importado", 100, 0.5]]
    a, _ = importa(c, "oportunidades", libro(filas), name="o.xlsx")
    a.confirmar()
    b.igual("Un 100 % de Excel, que lo guarda como 1, entra como 100 %", {d["name"]: d["prob"] for d in c.ficha(n)["deals"]}, {"Segura": 100, "Media": 50})
    a, p = importa(c, "clientes", f"Nombre;Etiquetas\nDe Feria;vip, {LARGA}\n".encode(), name="c.csv")
    b.ok("Al importar, la etiqueta que no cabe entera se avisa", "no se guarda entera" in p.text)


def libro(filas):
    """Un Excel mínimo, con los números como números."""
    import io, zipfile
    out = ""
    for i, f in enumerate(filas, 1):
        celdas = [(f"{chr(65 + j)}{i}", v) for j, v in enumerate(f)]
        out += f'<row r="{i}">' + "".join(f'<c r="{r}" t="inlineStr"><is><t>{v}</t></is></c>' if isinstance(v, str) else f'<c r="{r}"><v>{v}</v></c>' for r, v in celdas) + "</row>"
    m, r, p = "http://schemas.openxmlformats.org/spreadsheetml/2006/main", "http://schemas.openxmlformats.org/officeDocument/2006/relationships", "http://schemas.openxmlformats.org/package/2006"
    t = "application/vnd.openxmlformats-officedocument.spreadsheetml"
    b = io.BytesIO()
    with zipfile.ZipFile(b, "w") as z:
        z.writestr("[Content_Types].xml", f'<Types xmlns="{p}/content-types"><Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/><Override PartName="/xl/workbook.xml" ContentType="{t}.sheet.main+xml"/><Override PartName="/xl/worksheets/sheet1.xml" ContentType="{t}.worksheet+xml"/></Types>')
        z.writestr("_rels/.rels", f'<Relationships xmlns="{p}/relationships"><Relationship Id="rId1" Type="{r}/officeDocument" Target="xl/workbook.xml"/></Relationships>')
        z.writestr("xl/workbook.xml", f'<workbook xmlns="{m}" xmlns:r="{r}"><sheets><sheet name="Hoja1" sheetId="1" r:id="rId1"/></sheets></workbook>')
        z.writestr("xl/_rels/workbook.xml.rels", f'<Relationships xmlns="{p}/relationships"><Relationship Id="rId1" Type="{r}/worksheet" Target="worksheets/sheet1.xml"/></Relationships>')
        z.writestr("xl/worksheets/sheet1.xml", f'<worksheet xmlns="{m}"><sheetData>{out}</sheetData></worksheet>')
    return b.getvalue()


def proyectos(b, c, ana):
    n = alta(ana, name="Dos SL")
    g(ana, op="presupuesto", id=n, text="Suministro e instalación de climatización por conductos " * 3, qty=1, price="1000", rate=21)
    for s in ("Enviado", "Aceptado"):
        g(ana, op="estado", id=n, index=0, status=s)
    k = c.ficha(n)["quotes"][0]["number"]
    r = envia(ana, suyo(ana, f"/proyectos?open={k}", op="edit"), due="2027-03-15")
    b.ok("Al proyecto de un presupuesto se le pone la fecha sin tener que ponerle nombre", r.status == 303 and "Suministro e instalación" in ana.get(f"/proyectos?open={k}").text, r.status)
    b.igual("Uno nuevo sí tiene que llevarlo", ana.post("/proyectos", dict(op="create", title="", client=0, assigned="", priority=1, tag="", start="", due="", brief="", phase=1)).status, 400)
    for v in ("calendar", "gantt"):
        enlaces = re.findall(r"href='([^']*month=[^']*)'", ana.get(f"/proyectos?view={v}&q=Sonrisa&filter=mine").text)
        b.ok(f"Al pasar de mes se sigue con lo que se buscaba ({v})", len(enlaces) == 2 and all("q=Sonrisa" in e and "filter=mine" in e for e in enlaces), enlaces)

    # De una instalación a otra
    r = ana.post("/proyectos", dict(op="create", title="Nave vieja", client=0, assigned="", priority=1, tag="", start="", due="2027-11-30", brief="", phase=1))
    k = re.search(r"open=(K-[0-9a-f]+)", r.location)[1]
    haz = lambda **d: ana.post("/proyectos", dict(d, key=k, back="card", rev=re.search(r"name=rev value='?(\d+)", ana.get(f"/proyectos?open={k}").text)[1]))
    for t in ("Comprar pintura; blanca y gris", "Pedir permiso"):
        haz(op="task", task=t)
    haz(op="task", toggle="1")
    haz(op="archive")
    suyas = lambda cli: [(f["Tarea"], f["Completada"]) for f in leer_csv(exporta(cli, "tareas"))[1] if "Nave vieja" in str(f)]
    fila = lambda cli: [(f["Archivado"], f["Tareas"]) for f in leer_csv(exporta(cli, "proyectos"))[1] if f["Proyecto"] == "Nave vieja"]
    de_aqui, filas_de_aqui = suyas(ana), fila(ana)
    with imp.Crm() as otra:
        otra.enroll(imp.OWNER)
        otra.post("/ajustes/empresa", dict(name="Otra", legal="Otra S.L.", tax="12345678Z", address="Calle Mayor 1", site="", sender=""))
        a, _ = importa(otra, "proyectos", exporta(ana, "proyectos"), name="p.csv")
        a.confirmar()
        b.ok("Archivado, con sus tareas enteras y las hechas hechas", filas_de_aqui and filas_de_aqui[0][0] == "Sí" and "; blanca" in filas_de_aqui[0][1], filas_de_aqui)
        b.igual("así llega a la otra instalación", (suyas(otra), fila(otra)), (de_aqui, filas_de_aqui))


def web(b):
    """El mensaje de una visita no se estropea por cambiarle la fecha."""
    with Empresa(env={"CRM_ACCESS": "internet"}) as c:
        ana = c.como("ana")
        ana.post("/ajustes/formulario", dict(op="crear", owner=login("laura"), policy=""))
        ruta = re.search(r"https://[^\"']*/crm(/formulario/[^\"']+)", html.unescape(ana.get("/ajustes/formulario").text))[1]
        manda = lambda **d: c.req("POST", ruta, body=urllib.parse.urlencode(dict(dict(nombre="Rosa Gil", correo="rosa@bar.example", telefono="", empresa="", acepto="1", dejar_vacio=""), **d)), cookie="", origin="https://taller.example", headers={"tailscale-user-login": ""})
        manda(mensaje="Hola.\nQuiero pintar el bar\nantes de mayo.")
        n = [x for x in c.estado()["contacts"] if x["email"] == "rosa@bar.example"][0]["id"]
        texto = lambda i: c.ficha(n)["tasks"][i]["text"]
        pagina = ana.get(f"/f/{n}").text
        f = suyo(ana, f"/f/{n}", op="reprogramar")
        b.ok("El mensaje de la web se edita en un cuadro con renglones", re.search(r"<textarea[^>]*name=text[^>]*>Contestar", pagina))
        antes = texto(0)
        r = ana.post(f["action"], [(k, v.replace("\n", "") if k == "text" else dia(3) if k == "date" else v) for k, v in f["data"]])
        b.igual("y cambiar la fecha no le pega los renglones", (r.status, texto(0)), (303, antes))
        manda(nombre="Rosa Gil de la Fuente", telefono="600 999 888", empresa="Bar Rosa y Terraza del Puerto", mensaje=("Quiero presupuesto para todo el local. " * 30)[:895])
        r = envia(ana, suyo(ana, f"/f/{n}", op="reprogramar"), date=dia(5))
        b.ok("Uno muy largo también se puede cambiar de día", len(texto(-1)) > 1000 and r.status == 303, (len(texto(-1)), r.status))


def whatsapp(b):
    """Corregido el teléfono en la ficha, se escribe al de ahora."""
    with Empresa() as c:
        ana, meta = c.como("ana"), Meta()
        meta.operario(BIN, c.dir)
        ana.post("/ajustes/whatsapp", dict(op="guardar", phone=TELEFONO, waba=CUENTA, token=CLAVE, secret=SECRETO))
        numero = lambda r: re.findall(r"\+34[ \d]+\d", visible(principal(ana.get(r.location).text)))[0].replace(" ", "")
        cambia = lambda i, **d: g(ana, **dict(dict(op="editar", id=i, company="", email=""), **d))
        n = alta(ana, name="Pedro Errata", phone="600 111 222")
        b.igual("Se empieza con su teléfono", numero(ana.post("/whatsapp", dict(id=n))), "+34600111222")
        cambia(n, name="Pedro Errata", phone="600 111 333")
        b.igual("Corregido, se escribe al nuevo", numero(ana.post("/whatsapp", dict(id=n))), "+34600111333")
        m = alta(ana, name="Rosa Cambia", phone="600 222 111")
        cuerpo = json.dumps(meta.aviso(**meta.mensaje("34600222111", "Rosa", reloj=c.real, texto="hola"))).encode()
        pedir(c.sock, "POST", "/crm/hooks/whatsapp", {"content-type": "application/json", "x-hub-signature-256": firma(cuerpo)}, cuerpo)
        cambia(m, name="Rosa Cambia", phone="600 222 999")
        pagina = visible(ana.get(f"/f/{m}").text)
        b.ok("Si ya se hablaba con el de antes, la ficha lo dice y ofrece el de ahora", "no es el teléfono de la ficha" in pagina and "Escribir al +34600222999" in pagina)
        b.igual("y el botón lleva al de ahora", numero(ana.post("/whatsapp", dict(id=m, nuevo=1))), "+34600222999")


def ejecutar(b):
    with Empresa() as c:
        ana = c.como("ana")
        pestanas(b, c, ana)
        fichas(b, c, ana)
        importar(b, c, ana)
        proyectos(b, c, ana)
    web(b)
    whatsapp(b)
