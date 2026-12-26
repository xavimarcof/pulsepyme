"""Empresa ficticia para probar y enseñar «Equipo y permisos».

Crea, sobre una instancia aislada del CRM, una plantilla de trece personas (una por
perfil predefinido más un rol a medida), dos departamentos, dos equipos y datos
comerciales repartidos entre ellas. Nada sale de la instancia: no hay correos,
agentes ni datos reales. Las identidades usan el dominio reservado demo.example.

    from demo import montar, EQUIPO
    with Instancia() as c:
        datos = montar(c)
"""
import json, pathlib, re, sys, time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "importacion"))
from crm import Crm, otp  # noqa: E402

D = "demo.example"
OWNER = f"ana.garcia@{D}"
ORIGIN = "https://prueba.example"
ENTORNO = {"CRM_ORIGIN": ORIGIN}



class Instancia(Crm):
    """El arnés de importación, con la propietaria y el origen de la empresa ficticia por defecto."""

    def __init__(self, env=None, **kw):
        super().__init__(env=dict(ENTORNO, **(env or {})), **kw)
        self.origen = self.extra["CRM_ORIGIN"]

    def req(self, method, path, body=None, ctype=None, who=None, origin=None, cookie=None, headers=None):
        return super().req(method, path, body, ctype, who or OWNER, self.origen if origin is None else origin, cookie, headers)

    def como(self, clave):
        """Cliente ligado a una persona de la plantilla: c.como("laura").get("/contactos")."""
        return _Como(self, login(clave) if "@" not in clave else clave)


class _Como:
    def __init__(self, c, who):
        self.c, self.who = c, who

    def get(self, path, **kw):
        return self.c.get(path, who=self.who, **kw)

    def post(self, path, data=(), **kw):
        return self.c.post(path, data, who=self.who, **kw)

    def code(self, offset=0):
        return otp(self.c.seeds[self.who], offset)


# (clave, nombre, apellidos, cargo, rol, departamento, equipos, responsable)
EQUIPO = [
    ("ana", "Ana", "García", "Directora general", "propietario", "", [], ""),
    ("bruno", "Bruno", "Vidal", "Responsable de administración", "administrador", "Administración", [], "ana"),
    ("carla", "Carla", "Ruiz", "Directora comercial", "director-comercial", "Comercial", ["Ventas Norte", "Ventas Sur"], "ana"),
    ("carlos", "Carlos", "Mora", "Comercial zona norte", "comercial", "Comercial", ["Ventas Norte"], "carla"),
    ("laura", "Laura", "Gil", "Comercial zona sur", "comercial", "Comercial", ["Ventas Sur"], "carla"),
    ("fede", "Fede", "Soto", "Técnico de facturación", "facturacion", "Administración", [], "bruno"),
    ("gema", "Gema", "Pons", "Contable", "contabilidad", "Administración", [], "bruno"),
    ("hugo", "Hugo", "Leal", "Jefe de proyectos", "responsable-proyectos", "Producción", [], "ana"),
    ("ines", "Inés", "Vera", "Diseñadora", "trabajador", "Producción", [], "hugo"),
    ("javi", "Javi", "Roca", "Atención al cliente", "atencion-cliente", "Comercial", [], "carla"),
    ("marta", "Marta", "Sanz", "Marketing", "marketing", "Comercial", [], "carla"),
    ("nora", "Nora", "Díaz", "Asesora externa", "solo-lectura", "", [], "ana"),
    ("oscar", "Óscar", "Luna", "Comercial en prácticas", "@Comercial sin importes", "Comercial", ["Ventas Norte"], "carlos"),
]
PERFILES = {
    "ana": "Propietaria", "bruno": "Administrador", "carla": "Directora comercial", "carlos": "Comercial",
    "laura": "Comercial", "fede": "Facturación", "gema": "Contabilidad", "hugo": "Responsable de proyectos",
    "ines": "Trabajadora", "javi": "Atención al cliente", "marta": "Marketing", "nora": "Solo lectura",
    "oscar": "Rol a medida · Comercial sin importes",
}


def login(clave):
    fila = next(f for f in EQUIPO if f[0] == clave)
    quita = str.maketrans("áéíóúñÁÉÍÓÚ", "aeiounAEIOU")
    return f"{fila[1]}.{fila[2]}".lower().translate(quita) + "@" + D


def dia(n):
    return time.strftime("%Y-%m-%d", time.localtime(time.time() + n * 86400))


def _ok(r, espera=303):
    if r.status != espera:
        raise AssertionError(f"siembra: {r.status} {re.sub('<[^>]+>', ' ', r.text)[-300:]}")
    return r


def _id(r):
    m = re.search(r"/(\d+|r\d+)(?:[?#].*)?$", r.headers.get("location", ""))
    if not m:
        raise AssertionError("siembra: sin identificador en " + r.headers.get("location", "?"))
    return m.group(1)


def montar(c, datos=True, sesiones=True):
    """Deja la empresa ficticia lista. Devuelve identificadores y semillas de segundo factor."""
    o = lambda path, form, who=OWNER, espera=303: _ok(c.post(path, form, who=who), espera)
    eq = "/ajustes/equipo"
    c.enroll(OWNER)
    o("/ajustes/empresa", dict(name="Talleres Demo", legal="Talleres Demo S.L.", tax="12345678Z", address="Calle de la Prueba 1, 28001 Madrid", signer="Ana García", site="", sender=""))
    # Quien estrena no es el número uno: el enlace con el que entra se lleva uno antes.
    ana = int(re.search(r"/usuarios/(\d+)", c.get(f"{eq}/usuarios").text)[1])
    o(f"{eq}/usuarios", dict(op="editar", id=ana, nombre="Ana", apellidos="García", cargo="Directora general"))
    # Rol a medida: copia de Comercial sin importes ni exportación.
    rol = _id(o(f"{eq}/roles", dict(op="rol_duplicar", id="comercial", nombre="Comercial sin importes", descripcion="Como Comercial, pero sin ver importes ni exportar.")))
    pagina = c.get(f"{eq}/roles/{rol}").text
    forma = [("nombre", "Comercial sin importes"), ("descripcion", "Como Comercial, pero sin ver importes ni exportar."), ("guardar", "1")]
    for m in re.finditer(r"<select name='?([vw]\.[a-z_-]+)'?[^>]*>(.*?)</select>", pagina, re.S):
        sel = re.search(r"<option value='?(\d)'? selected", m.group(2))
        if sel:
            forma.append((m.group(1), sel.group(1)))
    for m in re.finditer(r"<input type=checkbox name='?(a\.[a-z_-]+\.[a-z]+)'?[^>]*>", pagina):
        nombre = m.group(1)
        # Sin importes no se pueden preparar presupuestos: se quedan en solo lectura.
        ciego = nombre.startswith("a.presupuestos.") and not nombre.endswith(".ver")
        if " checked" in m.group(0) and not nombre.endswith((".importes", ".exportar")) and not ciego:
            forma.append((m.group(1), "on"))
    assert len(forma) > 20, "no se ha podido leer la matriz del rol"
    o(f"{eq}/roles/{rol}", forma)
    ids, grupos = {"ana": ana}, {}
    for clave, nombre, apellidos, cargo, r, _dep, _eq, jefe in EQUIPO[1:]:
        form = dict(op="crear", login=login(clave), nombre=nombre, apellidos=apellidos, cargo=cargo, rol=rol if r.startswith("@") else r, modo="activar", inicio=dia(-400), responsable=ids[jefe])
        ids[clave] = int(_id(o(f"{eq}/usuarios", form)))
    colores = iter(["azul", "verde", "ambar", "violeta", "rosa"])
    for tipo, nombre, jefe, desc in [
        ("departamento", "Comercial", "carla", "Captación, ventas y atención al cliente."),
        ("departamento", "Administración", "bruno", "Facturación, cobros y contabilidad."),
        ("departamento", "Producción", "hugo", "Proyectos y entregas."),
        ("equipo", "Ventas Norte", "carlos", "Clientes de la zona norte."),
        ("equipo", "Ventas Sur", "laura", "Clientes de la zona sur."),
    ]:
        miembros = [ids[f[0]] for f in EQUIPO if (f[5] == nombre if tipo == "departamento" else nombre in f[6])]
        form = [("op", "grupo_crear"), ("tipo", tipo), ("nombre", nombre), ("descripcion", desc), ("responsable", ids[jefe]), ("miembros", "1"), ("color", next(colores, ""))]
        grupos[nombre] = int(_id(o(f"{eq}/grupos", form + [("miembro", m) for m in miembros])))
    # Una invitación pendiente y una persona suspendida, para que las pantallas tengan de todo.
    ids["pablo"] = int(_id(o(f"{eq}/usuarios", dict(op="crear", login=f"pablo.nieto@{D}", nombre="Pablo", apellidos="Nieto", cargo="Comercial (alta en curso)", rol="comercial"))))
    ids["quique"] = int(_id(o(f"{eq}/usuarios", dict(op="crear", login=f"quique.sala@{D}", nombre="Quique", apellidos="Sala", cargo="Antiguo comercial", rol="comercial", modo="activar"))))
    o(f"{eq}/usuarios", dict(op="suspender", id=ids["quique"]))
    if sesiones:
        for clave, *_ in EQUIPO[1:]:
            c.enroll(login(clave))
    if datos:
        _datos(c, o)
    nombres = {f[0]: f"{f[1]} {f[2]}" for f in EQUIPO}
    return {"usuarios": {k: {"id": v, "login": login(k) if k in PERFILES else "", "perfil": PERFILES.get(k, ""), "nombre": nombres.get(k, "")} for k, v in ids.items()},
            "grupos": grupos, "rol_a_medida": rol, "semillas": dict(c.seeds), "sesiones": dict(c.sessions)}


def _datos(c, o):
    for text, price in [("Página web corporativa", "1200"), ("Tienda online", "2400"), ("Mantenimiento mensual", "60"), ("Automatización con IA", "900")]:
        o("/guardar", dict(op="producto", text=text, price=price, rate=21))
    gente = [
        ("Marta Ferrer", "Clínica Dental Sonrisa", "Cliente", "carlos"),
        ("Jordi Puig", "Talleres Puig e Hijos", "Cliente", "laura"),
        ("Lucía Navarro", "Navarro Abogados", "Oportunidad", "carlos"),
        ("Andrés Molina", "Restaurante La Brasa", "Oportunidad", "laura"),
        ("Carmen Ortiz", "Floristería Ortiz", "Lead", "carlos"),
        ("Pablo Serrano", "Gimnasio Impulso", "Lead", "laura"),
        ("Elena Vidal", "Academia Vidal", "Lead", "oscar"),
        ("Sergio Campos", "Reformas Campos", "Cliente", "carla"),
        ("Rosa Marín", "Óptica Mirada", "Lead", ""),
        ("Tomás Rey", "Fisioterapia Avance", "Oportunidad", "oscar"),
    ]
    for i, (name, company, stage, quien) in enumerate(gente, 1):
        correo = name.split()[0].lower().translate(str.maketrans("áéíóú", "aeiou")) + f"@cliente{i}.example"
        o("/guardar", dict(op="alta", name=name, company=company, email=correo, phone=f"600 {i:03d} {i:03d}"))
        if stage != "Lead":
            o("/guardar", dict(op="fase", id=i, stage=stage))
        if quien:
            o("/guardar", dict(op="asignar", id=i, name=login(quien)))

    def presupuesto(id, index, lineas, estados):
        primera, *resto = lineas
        o("/guardar", dict(op="presupuesto", id=id, index=0, text=primera[0], qty=primera[1], price=primera[2], rate=21))
        for l in resto:
            o("/guardar", dict(op="linea", id=id, index=index, text=l[0], qty=l[1], price=l[2], rate=21))
        for estado in estados:
            o("/guardar", dict(op="estado", id=id, index=index, status=estado))

    presupuesto(1, 0, [("Página web corporativa", 1, "1200"), ("Mantenimiento mensual", 12, "60")], ["Enviado", "Aceptado"])
    presupuesto(2, 0, [("Tienda online de recambios", 1, "2400")], ["Enviado", "Aceptado"])
    presupuesto(3, 0, [("Página web corporativa", 1, "1200")], ["Enviado"])
    presupuesto(4, 0, [("Carta digital y reservas", 1, "750")], [])
    presupuesto(8, 0, [("Automatización con IA", 1, "900")], ["Enviado", "Aceptado"])
    presupuesto(10, 0, [("Reserva de citas en línea", 1, "650")], ["Enviado"])
    for id, texto, cuando in [(1, "Enviar propuesta de mantenimiento ampliado", -3), (3, "Llamar para resolver dudas del presupuesto", 0), (4, "Reunión para revisar la carta digital", 0), (5, "Primera llamada de presentación", 2), (2, "Recoger fotografías del taller", 5), (7, "Enviar ejemplos de academias", 9)]:
        o("/guardar", dict(op="tarea", id=id, text=texto, date=dia(cuando)))
    o("/guardar", dict(op="nota", id=1, text="Prefiere reuniones por la tarde. Decide junto a su socia."))
    o("/guardar", dict(op="nota", id=3, text="Comparan con otra agencia. Valoran el plazo de entrega."))
    # El día con el que el CRM fecha los presupuestos.
    hoy = re.search(r"name=date min='([^']+)'", c.get("").text)[1]
    o("/mando", dict(op="goal", key=hoy[:7], value="6000"))
    o("/mando", dict(op="invoice", key="P-0001-001", value="F-2026-014", date=hoy))
    o("/mando", dict(op="payment", key="P-0001-001", value="F-2026-014", payment="Pendiente", due=dia(15)))
    o("/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=0, amount="1161,60", note="Transferencia · primer 50 %", op="pay"))
    rev = lambda: re.search(r"name=rev value='([^']*)'", c.get("/facturas/P-0002-001").text)[1]
    o("/facturas/P-0002-001", dict(rev=rev(), op="draft", name="Talleres Puig e Hijos S.L.", tax="12345678Z", address="Polígono Industrial Norte 4, 08201 Sabadell", operation=hoy, withheld="0"))
    o("/facturas/P-0002-001", dict(rev=rev(), op="register", reference="F-2026-015", date=hoy, due=dia(30), amount="2904", confirm="yes"))
    prev = lambda key: int((re.search(r"name=rev value=(\d+)", c.get("/proyectos?open=" + key).text) or [0, 0])[1])
    for tarea in ["Arquitectura y contenidos", "Diseño de la página de inicio", "Maquetación y pruebas"]:
        o("/proyectos", dict(key="P-0001-001", rev=prev("P-0001-001"), task=tarea))
    o("/proyectos", dict(key="P-0001-001", rev=prev("P-0001-001"), toggle=0))
    for titulo, etiqueta, prioridad, fase, quien in [("Campaña de captación de enero", "Marketing", 3, 0, "marta"), ("Plantilla de propuestas", "Interno", 1, 1, "ines"), ("Migración del alojamiento", "Sistemas", 2, 2, "hugo")]:
        o("/proyectos", dict(op="create", key="", rev=0, back="card", title=titulo, tag=etiqueta, priority=prioridad, phase=fase, start=dia(-6), due=dia(10), brief="Proyecto interno de demostración.", client=0, assigned=login(quien)))


if __name__ == "__main__":
    # python3 tests/permisos/demo.py /ruta/datos            → siembra y escribe demo.json
    # python3 tests/permisos/demo.py /ruta/datos --servir   → además deja la instancia en marcha
    #                                                         hasta que exista /ruta/datos/parar
    destino = pathlib.Path(sys.argv[1])
    destino.mkdir(parents=True, exist_ok=True)
    c = Instancia(dir=str(destino)).start()
    try:
        info = montar(c)
        (destino / "demo.json").write_text(json.dumps(info, ensure_ascii=False, indent=1))
        print("Empresa ficticia lista en", destino, "·", len(info["usuarios"]), "personas", flush=True)
        while "--servir" in sys.argv and not (destino / "parar").exists():
            time.sleep(0.3)
    finally:
        c.stop()
