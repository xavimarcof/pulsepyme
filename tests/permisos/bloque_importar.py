"""Bloque 16 · Importar: alcance y campos ocultos.

Un comercial que importa solo lo suyo, Marketing (importa leads y solo consulta clientes),
una persona con campos ocultos y la propietaria suben archivos cuyas filas coinciden con
fichas y oportunidades de otras personas. En ninguna pantalla del asistente, ni en el lote
que se guarda, puede salir nada de un registro que no alcanzan; tampoco puede cambiar.
Importar no salta los permisos de la ficha: quién la lleva, en qué fase nace y a cuál pasa.
"""
from marco import *
from bloque_campos import nif
from crm import Asistente, summary

NEUTRO = "No se pueden usar los datos de esta fila. Consulta con tu responsable."
BLOQUEADA = "Ya tiene ficha en el CRM y tu perfil no puede cambiarla al importar."
OCULTOS = "Tu perfil no ve estos datos y se conserva lo que haya en el CRM"
TODO = [("p.datos.ver", "5"), ("p.datos.importar", "5")]
SUYO = TODO + [(f"p.{m}.importar", "1") for m in ("leads", "contactos", "oportunidades", "proyectos")]
# Lo que solo sabe quien alcanza las fichas 2 y 4, que son de Laura.
AJENO = ["Jordi", "Talleres Puig", "Molina", "La Brasa", "Reservada 2", "Reservada 4", "SECRETO-NOTA-2", "SECRETO-NOTA-4", "SECRETO-PERSONA-2", "SECRETO-PERSONA-4", "jordi@cliente2", "600 002 002", "600002002"]


def hoja(cabecera, *filas):
    return "\r\n".join(";".join(f) for f in (cabecera, *filas)).encode("utf-8-sig")


def tarjetas(pagina):
    """Cada fila de la revisión: {número: (estado, texto, html)}."""
    out = {}
    for m in re.finditer(r"<div class='rv s(\w)' id=f(\d+)>(.*?)(?=<div class='rv s|</article>)", pagina, re.S):
        out[int(m[2])] = (m[1], visible(m[3]), m[3])
    return out


class Prueba(Asistente):
    """Un archivo recorrido por una persona, con todo lo que se le ha enseñado por el camino."""

    def __init__(self, c, quien, tipo, raw):
        super().__init__(c, login(quien))
        self.visto = {}
        self.r = self.hasta_revisar(tipo, "datos.csv", raw=raw)

    def opciones(self, *campos, **kw):
        self.r = self.revisar([("op", "opciones")] + [(k, v) for k, v in dict(dict(weak="revisar"), **kw).items()] + [("u", x) for x in campos])
        return self.r

    def decidir(self, n, accion):
        self.r = self.revisar([("op", "decidir"), ("n", str(n)), ("act", accion)])
        return tarjetas(self.r.text)[n]

    @property
    def filas(self):
        return tarjetas(self.r.text)

    def todo(self):
        """Lo que la persona puede abrir de esta importación: la revisión, sus grupos y cada fila."""
        n = sorted(self.filas)
        rutas = ["revisar"] + [f"revisar?f={g}" for g in "ERDNUWX"] + [f"fila/{i}" for i in n] + ["confirmar"]
        return "\n".join(self.c.follow(f"{self.base}/{r}", who=self.who).text for r in rutas)

    def lote(self):
        """Importa. Devuelve el resultado, el informe y lo que queda guardado del lote."""
        self.fin = self.confirmar()
        m = re.search(r"/datos/lote/(\d+)", self.fin.path)
        if not m:
            return None, ""
        informe = self.c.get(f"/datos/lote/{m[1]}/informe.csv", who=self.who).text
        diario = next(j for i, j in self.c.estado()["journals"] if i == int(m[1]))
        return int(m[1]), text(self.fin.text) + informe + json.dumps(diario, ensure_ascii=False)


def sembrar(c):
    ana = c.como("ana")
    for i in (1, 2, 4, 6):
        ana.post("/guardar", dict(op="perfil", id=i, tax=nif(i), address=f"Calle Reservada {i}00", zip="", city="", region="", country="España", site="", person=f"SECRETO-PERSONA-{i}", phone2="", source="", tags="", notes=f"SECRETO-NOTA-{i}"))
        if i != 6:  # con una oportunidad dejaría de ser un lead
            ana.post("/guardar", dict(op="oportunidad", id=i, text=f"SECRETO-VENTA-{i}", price=f"{7000 + i},25", rate=50, date=dia(30)))
    # Los identificadores externos solo entran por una importación.
    correo = {1: "marta", 2: "jordi", 4: "andres", 6: "pablo"}
    a = Prueba(c, "ana", "clientes", hoja(["Nombre", "Correo electrónico", "ID externo"], *[[c.ficha(i)["name"], f"{n}@cliente{i}.example", f"EXT-{i}"] for i, n in correo.items()]))
    a.opciones(dup="completar")
    a.lote()
    a = Prueba(c, "ana", "oportunidades", hoja(["Oportunidad", "Correo del cliente", "ID externo"], *[[f"SECRETO-VENTA-{i}", f"{n}@cliente{i}.example", f"OP-{i}"] for i, n in correo.items() if i != 6]))
    a.opciones(dup="completar")
    a.lote()


def clientes(b, c):
    antes = {i: c.ficha(i) for i in (2, 4)}
    cab = ["Nombre", "Empresa", "Correo electrónico", "Teléfono", "NIF", "Observaciones", "ID externo", "ID PulsePyme"]
    raw = hoja(cab,
        ["Intruso A", "", "jordi@cliente2.example", "", "", "pisada", "", ""],
        ["Intruso B", "", "", "", nif(2), "pisada", "", ""],
        ["Intruso C", "", "", "", "", "pisada", "EXT-2", ""],
        ["Intruso D", "", "", "", "", "pisada", "", "2"],
        ["Marta Ferrer", "", "jordi@cliente2.example", "", "", "pisada", "EXT-1", ""],
        ["Parecido por teléfono", "", "", "600 004 004", "", "", "", ""],
        ["Marta Ferrer", "Clínica Dental Sonrisa", "marta@cliente1.example", "699 111 222", "", "mía", "", ""],
        ["Nueva de Carlos", "", "nueva@archivo.example", "", nif(50), "mía", "", ""])
    # Los datos que ya trae el archivo no son una fuga.
    secretos = [t for t in AJENO if t != "jordi@cliente2"]
    p = Prueba(c, "carlos", "clientes", raw)
    p.opciones("name", "phone", "notes", dup="actualizar")
    f = p.filas
    for n, dato in ((2, "el correo"), (3, "el NIF"), (4, "el identificador externo"), (5, "el identificador de PulsePyme"), (6, "su propia ficha y, a la vez, otra ajena")):
        b.ok(f"Un comercial que importa solo lo suyo no puede tocar una ficha ajena: por {dato}, la fila se omite con un aviso neutro", f[n][0] == "D" and NEUTRO in f[n][1] and "Coincide" not in f[n][1] and "name=act" not in f[n][2], f[n][1])
    b.ok("Parecerse a una ficha ajena (el teléfono) no se le dice: la fila sigue como nueva", f[7][0] == "N" and "Coincide" not in f[7][1], f[7][1])
    b.ok("Su propia ficha sí la compara y la actualiza", f[8][0] == "U" and "Marta Ferrer" in f[8][1] and "699" in f[8][1], f[8][1])
    s = summary(p.r.text)
    b.igual("Los contadores cuentan las ajenas como omitidas", (s["Duplicados"], s["Nuevos"], s["Se actualizarán"]), (5, 2, 1))
    pedidas = {a: p.decidir(2, a) for a in ("actualizar", "completar", "crear", "revisar")}
    b.ok("Pedir otra acción para esa fila desde el formulario no cambia nada", all(x[0] == "D" and NEUTRO in x[1] for x in pedidas.values()), pedidas)
    visto = p.todo()
    b.sin("Ninguna pantalla del asistente (revisión, grupos, cada fila, confirmación) enseña nada de las fichas ajenas", visto, *secretos, "/crm/f/2", "/crm/f/4")
    n, guardado = p.lote()
    b.ok("El lote se importa", n is not None, resumen(p.fin))
    b.sin("El informe y el diario del lote no nombran las fichas ajenas", guardado, *secretos)
    b.ok("Las fichas ajenas no han cambiado", antes == {i: c.ficha(i) for i in (2, 4)}, c.ficha(2))
    b.ok("La suya sí", c.ficha(1)["phone"].replace(" ", "").endswith("699111222") and c.ficha(1)["profile"]["notes"] == "mía", c.ficha(1))

    # Una sola fila ajena, con todo pedido para sobrescribirla.
    p = Prueba(c, "carlos", "clientes", hoja(cab[:6], ["Pisada", "", "jordi@cliente2.example", "699 000 999", "", "pisada"], ["Otra de Carlos", "", "", "", "", ""]))
    p.opciones("name", "phone", "notes", dup="actualizar", clear="1")
    p.decidir(2, "actualizar")
    n, _ = p.lote()
    b.ok("Un archivo con el correo de una ficha ajena no la sobrescribe", n is not None and c.ficha(2) == antes[2] and any(x["name"] == "Otra de Carlos" for x in c.estado()["contacts"]), (n, c.ficha(2)["name"]))

    # La propietaria, con el mismo archivo, lo ve como siempre.
    p = Prueba(c, "ana", "clientes", raw)
    p.opciones("name", dup="actualizar")
    f = p.filas
    b.ok("La propietaria compara las mismas filas con la ficha que toca, con su nombre y sus acciones", all("Coincide con Jordi Puig · Talleres Puig e Hijos" in f[n][1] and "name=act" in f[n][2] for n in (2, 3, 5)) and "fichas distintas: Marta Ferrer" in f[6][1] and NEUTRO not in p.todo(), [x[1] for x in f.values()])
    b.ok("La que se llama igual y tiene el mismo teléfono es la que importó Carlos, no la otra que lo comparte", f[7][0] == "D" and "Coincide con Parecido por teléfono por el nombre y el teléfono" in f[7][1], f[7][1])
    b.ok("Como la 5 lleva el identificador de PulsePyme de esa ficha, solo la cambia ella, y las de su correo y su NIF dicen cuál manda", "".join(f[n][0] for n in (2, 3, 5)) == "RRU" and all("La fila 5 de este archivo encaja mejor con ese registro: esta no lo cambiará." in f[n][1] for n in (2, 3)), [x[:2] for x in f.values()])
    b.ok("y la que solo lleva su identificador externo, con otro nombre, es otra y entra sin él", f[4][0] == "N" and "El identificador externo de esta fila pertenece a otra ficha y no se guardará." in f[4][1], f[4][1])
    p.cancelar()
    p = Prueba(c, "ana", "clientes", hoja(["Nombre", "ID externo"], ["Intruso C", "EXT-2"]))
    f = p.filas
    b.ok("Si ninguna otra fila es esa ficha, queda por decidir", f[2][0] == "R" and "por el identificador externo, pero no en el nombre. No es una coincidencia segura" in f[2][1] and re.findall(r"<option value='(\w*)'", f[2][2]) == ["crear", "completar", "actualizar", "omitir", ""], f[2][1])
    p.cancelar()


def oportunidades(b, c):
    antes = {i: c.ficha(i) for i in (2, 4)}
    cab = ["Oportunidad", "Cliente", "Correo del cliente", "NIF del cliente", "Importe estimado", "ID externo"]
    raw = hoja(cab,
        ["Colgada A", "", "jordi@cliente2.example", "", "10", ""],
        ["Colgada B", "", "", nif(2), "10", ""],
        ["Colgada C", "Restaurante La Brasa", "", "", "10", ""],
        ["Colgada C", "Empresa que no existe", "", "", "10", ""],
        ["Con código ajeno", "Clínica Dental Sonrisa", "", "", "10", "OP-2"],
        ["SECRETO-VENTA-1", "Clínica Dental Sonrisa", "", "", "10", "OP-1"],
        ["Venta de Carlos", "Clínica Dental Sonrisa", "", "", "10", ""])
    p = Prueba(c, "carlos", "oportunidades", raw)
    p.opciones("name", "amount", dup="actualizar")
    f = p.filas
    b.ok("Un comercial no cuelga una oportunidad de una ficha ajena citando su correo o su NIF", all(f[n][0] == "E" and "no se puede usar" in f[n][1] for n in (2, 3)), (f[2][1], f[3][1]))
    igual = lambda x: re.sub(r"Fila \d+|Restaurante La Brasa|Empresa que no existe", "", x[1])
    b.ok("Citarla por su nombre da lo mismo que un cliente que no existe", f[4][0] == f[5][0] == "E" and igual(f[4]) == igual(f[5]), (f[4][1], f[5][1]))
    b.ok("Con el identificador externo de la oportunidad de otra persona, la de un cliente suyo entra sin él, y no se nombra ni se compara", f[6][0] == "N" and "El identificador externo de esta fila no se puede usar y no se guardará." in f[6][1] and "Coincide" not in f[6][1] and "SECRETO" not in f[6][1] and "name=act" not in f[6][2], f[6][1])
    b.ok("La de su propia ficha sí la compara y la actualiza", f[7][0] == "U" and "7.001,25" in f[7][1], f[7][1])
    b.ok("y puede añadir otra a esa ficha", f[8][0] == "N", f[8][1])
    p.opciones("name", "amount", dup="actualizar", create_clients="1")
    f = p.filas
    b.ok("Ni creando las fichas que faltan se repite el correo o el NIF de una ajena", f[2][0] == f[3][0] == "E", (f[2][1], f[3][1]))
    b.sin("Nada de lo que ve en el asistente es de las oportunidades ajenas", p.todo(), "SECRETO-VENTA-2", "SECRETO-VENTA-4", "7.002,25", "7.004,25", "Jordi", "Talleres Puig", "Molina")
    p.opciones("name", "amount", dup="actualizar")
    n, guardado = p.lote()
    b.ok("Se importan las suyas", n is not None and {d["name"] for d in c.ficha(1)["deals"]} == {"SECRETO-VENTA-1", "Con código ajeno", "Venta de Carlos"} and [d.get("ext", "") for d in c.ficha(1)["deals"]] == ["OP-1", "", ""] and c.ficha(1)["deals"][0]["amount"] == 1000, c.ficha(1).get("deals"))
    b.ok("Las fichas ajenas siguen con sus oportunidades, y el lote no las nombra", antes == {i: c.ficha(i) for i in (2, 4)} and "SECRETO-VENTA-2" not in guardado and "Jordi" not in guardado, guardado[:400])


def codigos(b, c):
    """El identificador externo de un registro, ante quien no ve todo lo de ese registro."""
    # Ve todas las fichas, pero solo las oportunidades de las suyas.
    personales(c, "ana", "carlos", SUYO + [("p.contactos.ver", "5"), ("p.leads.ver", "5")])
    antes = c.ficha(2)
    neutro = "El identificador externo de esta fila no se puede usar y no se guardará."
    solas = []
    for nombre in ("SECRETO-VENTA-2", "Otro nombre"):
        p = Prueba(c, "carlos", "oportunidades", hoja(["Oportunidad", "Cliente", "ID externo"], [nombre, "Clínica Dental Sonrisa", "OP-2"]))
        solas.append(p.filas[2])
        p.cancelar()
    b.ok("Si ve la ficha pero no sus oportunidades, el identificador de una no le dice que existe ni cómo se llama", all(x[0] == "N" and neutro in x[1] and "Coincide" not in x[1] for x in solas), [x[1] for x in solas])
    b.igual("y esa ficha no ha cambiado", c.ficha(2), antes)
    personales(c, "ana", "carlos", SUYO)
    # Sin ver los NIF, la fila con el identificador de una ficha suya se decide, haya lo que haya en el CRM.
    personales(c, "ana", "carla", [("c.fiscal", "ocultar")])
    vistas = []
    for n in (1, 2, 77):
        p = Prueba(c, "carla", "clientes", hoja(["Nombre", "Teléfono", "NIF", "ID externo"], ["Nombre corregido del todo", "699 000 111", nif(n), "EXT-1"]))
        vistas.append(p.filas[2])
        p.cancelar()
    b.ok("El NIF que no ve no le cierra la ficha que lleva el identificador: la decide, sin crear otra con él", all(x[0] == "R" and re.findall(r"<option value='(\w*)'", x[2]) == ["completar", "actualizar", "omitir", ""] for x in vistas), [x[1] for x in vistas])
    b.ok("y se le dice lo mismo sea de esa ficha, de otra o de nadie", vistas[0][1] == vistas[1][1] == vistas[2][1], [x[1] for x in vistas])
    personales(c, "ana", "carla")


def proyectos(b, c):
    ana = c.como("ana")
    ana.post("/proyectos", dict(op="create", key="", rev=0, back="card", title="Obra reservada", tag="", priority=0, phase=0, start="", due="", brief="", client=0, assigned=login("laura")))
    ana.post("/proyectos", dict(op="create", key="", rev=0, back="card", title="Obra de Carlos", tag="", priority=0, phase=0, start="", due="", brief="", client=0, assigned=login("carlos")))
    raw = hoja(["Proyecto", "Cliente", "NIF del cliente"], ["Obra reservada", "", ""], ["Obra de Carlos", "", ""], ["Con cliente", "", nif(2)], ["Con cliente suyo", "Clínica Dental Sonrisa", ""])
    p = Prueba(c, "carlos", "proyectos", raw)
    f = p.filas
    b.ok("Un proyecto ajeno con el mismo nombre no se le descubre; uno suyo, sí", f[2][0] == "N" and "Coincide" not in f[2][1] and f[3][0] == "D" and "Coincide con" in f[3][1], (f[2][1], f[3][1]))
    b.ok("Tampoco enlaza un proyecto con un cliente que no alcanza, y con el suyo sí", f[4][0] == "E" and "no se puede usar" in f[4][1] and f[5][0] == "N", (f[4][1], f[5][1]))
    p.cancelar()


def marketing(b, c):
    """Rol de fábrica: importa leads, los clientes solo los consulta y no ve la información fiscal."""
    antes = c.ficha(2)
    cab = ["Nombre", "Correo electrónico", "Teléfono", "NIF", "Dirección", "Observaciones"]
    raw = hoja(cab,
        ["Puig", "jordi@cliente2.example", "", "", "", "pisada"],
        ["Parecido", "", "600 002 002", "", "", ""],
        ["Por NIF", "", "", nif(6), "", ""],
        ["Pablo Serrano", "pablo@cliente6.example", "", nif(6), "Calle Nueva 1", "de marketing"],
        ["Lead nuevo", "lead@archivo.example", "", nif(60), "Calle Nueva 2", "de marketing"])
    p = Prueba(c, "marta", "clientes", raw)
    b.ok("A Marketing no se le ofrece actualizar los datos fiscales, que su perfil no ve", {"name", "phone", "notes"} <= marcas(p.r.text) and not marcas(p.r.text) & {"tax", "address", "zip", "city", "region", "country"}, marcas(p.r.text))
    p.opciones("name", "notes", "tax", "address", dup="actualizar")
    f = p.filas
    b.ok("Marketing no puede cambiar la ficha de un cliente: se le dice que ya existe, sin compararla ni nombrarla", f[2][0] == "D" and BLOQUEADA in f[2][1] and "Jordi" not in f[2][1] and "name=act" not in f[2][2], f[2][1])
    b.ok("Si un lead solo se le parece, lo crea aparte o lo omite, sin comparar ni nombrar al cliente", f[3][0] == "R" and "otra ficha del CRM" in f[3][1] and "Jordi" not in f[3][1] and "Ahora en el CRM" not in f[3][1] and re.findall(r"<option value='(\w*)'", f[3][2]) == ["crear", "omitir", ""], f[3][1])
    b.ok("Un NIF que no ve no le dice de quién es", f[4][0] == "D" and NEUTRO in f[4][1] and "Pablo" not in f[4][1], f[4][1])
    b.ok("Un lead sí lo compara, sin su NIF ni su dirección", f[5][0] == "U" and "SECRETO-NOTA-6" in f[5][1] and "Reservada" not in f[5][1] and "Calle Nueva" not in f[5][1] and f"{OCULTOS}: NIF/CIF, Dirección." in f[5][1], f[5][1])
    b.ok("y se actualiza con las opciones de siempre", re.findall(r"<option value='(\w*)'", f[5][2]) == ["omitir", "completar", "actualizar"], f[5][2][-400:])
    b.sin("Ni el nombre del cliente ni los datos fiscales salen en ninguna pantalla del asistente", p.todo(), "Jordi", "Talleres Puig", "Reservada", nif(2))
    p.lote()
    lead = c.ficha(6)
    b.ok("El lead conserva sus datos fiscales y cambia lo demás", (lead["profile"]["tax"], lead["profile"]["address"], lead["profile"]["notes"]) == (nif(6), "Calle Reservada 600", "de marketing"), lead["profile"])
    b.igual("La ficha del cliente no ha cambiado", c.ficha(2), antes)
    otra = Prueba(c, "marta", "clientes", hoja(cab[:2], ["Cambiado", "jordi@cliente2.example"]))
    b.ok("Con su correo y otro nombre, tampoco: se crea aparte o se omite, sin nombrarlo", (lambda x: x[0] == "R" and "otra ficha del CRM" in x[1] and "Jordi" not in x[1] and re.findall(r"<option value='(\w*)'", x[2]) == ["crear", "omitir", ""])(otra.filas[2]), otra.filas[2][1])
    otra.cancelar()
    nuevo = next((x for x in c.estado()["contacts"] if x["name"] == "Lead nuevo"), {})
    b.ok("En una ficha nueva sí se guardan los datos fiscales que trae el archivo", nuevo.get("profile", {}).get("tax") == nif(60) and nuevo["profile"]["address"] == "Calle Nueva 2", nuevo)


def campos(b, c):
    """Quien alcanza toda la empresa, con las notas, los datos fiscales o los importes ocultos."""
    personales(c, "ana", "carla", [("c.fiscal", "ocultar"), ("c.notas", "ocultar"), ("p.oportunidades.importes", "0")])
    cab = ["Nombre", "Correo electrónico", "NIF", "Dirección", "Observaciones"]
    respuestas = {}
    for accion in ("actualizar", "completar"):
        # La ficha 4 tiene esos datos y la 8 no: lo que se le dice tiene que ser lo mismo.
        raw = hoja(cab, ["Andrés Molina", "andres@cliente4.example", nif(70), "Calle Nueva 3", "pisada"], ["Sergio Campos", "sergio@cliente8.example", nif(71), "Calle Nueva 3", "pisada"])
        antes = {i: c.ficha(i) for i in (4, 8)}
        p = Prueba(c, "carla", "clientes", raw)
        p.opciones("name", "tax", "address", "notes", dup=accion, clear="1")
        f = p.filas
        respuestas[accion] = [re.sub(r"Fila \d+|Andrés Molina|Restaurante La Brasa|Sergio Campos|Reformas Campos|\s", "", f[n][1]) for n in (2, 3)]
        b.ok(f"«{accion.capitalize()}» con campos ocultos: no se comparan ni se dice si estaban vacíos", respuestas[accion][0] == respuestas[accion][1] and "Reservada" not in p.todo() and "SECRETO-NOTA" not in p.todo() and f"{OCULTOS}: NIF/CIF, Dirección, Observaciones." in f[2][1], respuestas[accion])
        b.ok("  y no se cambian", antes == {i: c.ficha(i) for i in (4, 8)} and (f[2][0], f[3][0]) == ("D", "D"), (f[2][0], f[3][0]))
        p.cancelar()
    p = Prueba(c, "carla", "oportunidades", hoja(["Oportunidad", "Cliente", "Importe estimado", "Observaciones", "Probabilidad"], ["SECRETO-VENTA-4", "Restaurante La Brasa", "1", "pisada", "90"]))
    p.opciones("amount", "notes", "prob", dup="actualizar")
    f = p.filas
    b.ok("Sin importes ni notas, una oportunidad se compara sin ellos", f[2][0] == "U" and "50 %" in f[2][1] and "7.004,25" not in p.todo() and "Importe estimado, Observaciones." in f[2][1], f[2][1])
    p.lote()
    d = c.ficha(4)["deals"][0]
    b.ok("y se guarda solo lo demás", (d["amount"], d["prob"], d.get("notes", "")) == (700425, 90, ""), d)
    personales(c, "ana", "carla")


def cambios(b, c):
    """El permiso, o la ficha, cambian entre la revisión y la confirmación."""
    raw = hoja(["Nombre", "Correo electrónico", "Observaciones"], ["Marta Ferrer", "marta@cliente1.example", "tarde"], ["Otra nueva", "otra@archivo.example", ""])
    p = Prueba(c, "carlos", "clientes", raw)
    p.opciones("notes", dup="actualizar")
    antes, cuantas = c.ficha(1), len(c.estado()["contacts"])
    confirmar = lambda: c.follow(c.post(p.base + "/confirmar", {"confirmo": "1"}, who=p.who).location, who=p.who)
    personales(c, "ana", "carlos", [x for x in SUYO if "contactos" not in x[0]])
    r = confirmar()
    b.ok("Si pierde el permiso después de revisar, al confirmar no se importa nada y se le explica", c.ficha(1) == antes and len(c.estado()["contacts"]) == cuantas and "Tus permisos han cambiado" in r.text, resumen(r))
    r = c.follow(p.base + "/fila/2", who=p.who)
    b.ok("y la revisión que ya tenía hecha deja de enseñarse", "Ahora en el CRM" not in r.text, resumen(r))
    p.cancelar()
    personales(c, "ana", "carlos", SUYO)
    p = Prueba(c, "carlos", "clientes", raw)
    p.opciones("notes", dup="actualizar")
    c.como("ana").post("/guardar", dict(op="asignar", id=1, name=login("laura")))
    antes = c.ficha(1)
    r = confirmar()
    f = tarjetas(p.pagina("revisar").text)
    b.ok("Si la ficha pasa a otra persona, se comprueba otra vez y esa fila ya solo se puede omitir", c.ficha(1) == antes and "No se ha importado nada" in r.text and f[2][0] == "D" and NEUTRO in f[2][1], (resumen(r), f[2][1]))
    p.cancelar()
    c.como("ana").post("/guardar", dict(op="asignar", id=1, name=login("carlos")))
    # A quien lo alcanza todo no le afecta que cambie la gente de su equipo ni mirar el CRM como otro perfil.
    p = Prueba(c, "ana", "clientes", raw)
    r = c.como("ana").post(US, dict(op="crear", login=f"nueva.persona@{D}", nombre="Nueva", apellidos="Persona", cargo="", rol="comercial", modo="activar", responsable=c.ids["ana"]))
    v = c.get(p.base + "/revisar", who=OWNER, cookie=c.sessions[OWNER] + "; pul_vista=r.marketing")
    n, _ = p.lote()
    b.ok("La propietaria termina su importación aunque entre tanto cambie su equipo o use la vista previa", r.status == 303 and "Vista previa" in v.text and n is not None and any(x["name"] == "Otra nueva" for x in c.estado()["contacts"]), (r.status, resumen(p.fin)))


def lo_suyo(b, c):
    """Lo que crea al importar quien no ve toda la empresa queda a su cargo: puede volver sobre ello."""
    yo = login("carlos")
    de = lambda nombre: [x["assigned"] for x in c.estado()["contacts"] if x["name"] == nombre]
    cab = ["Nombre", "Correo electrónico", "Teléfono", "Responsable"]
    p = Prueba(c, "carlos", "clientes", hoja(cab, ["Vacío Suyo", "vacio@suyo.example", "", ""], ["Yo Suyo", "yo@suyo.example", "", "yo"], ["Cuenta Suya", "cuenta@suyo.example", "", yo]))
    p.lote()
    b.igual("Una ficha importada sin responsable, con «yo» o con su cuenta queda a su cargo", [de(x) for x in ("Vacío Suyo", "Yo Suyo", "Cuenta Suya")], [[yo]] * 3)
    p = Prueba(c, "carlos", "clientes", hoja(cab, ["Vacío Suyo", "vacio@suyo.example", "611222333", ""]))
    p.opciones("phone", dup="actualizar")
    b.ok("y puede volver a importarla corregida", p.filas[2][0] == "U", p.filas[2])
    p.cancelar()
    for mes in ("enero", "febrero"):
        p = Prueba(c, "carlos", "oportunidades", hoja(["Oportunidad", "Cliente"], [f"Reforma de {mes}", "Bar Recién Creado"]))
        p.opciones(create_clients="1")
        p.lote()
    b.igual("El cliente que se crea de paso también es suyo, y la segunda vez no se repite", de("Bar Recién Creado"), [yo])
    for vez in (1, 2):
        p = Prueba(c, "carlos", "proyectos", hoja(["Proyecto", "Etiqueta"], ["Obra interna", f"vez {vez}"]))
        estado = p.filas[2][0]
        if vez == 1:
            p.lote()
        else:
            p.cancelar()
    b.igual("Un proyecto interno repetido se reconoce, y no se crea otra vez", estado, "D")
    # El de una ficha lo decide lo que ve de las fichas, aunque vea e importe los proyectos de todos.
    personales(c, "ana", "carlos", [x for x in SUYO if "proyectos" not in x[0]] + [("p.proyectos.ver", "5"), ("p.proyectos.importar", "5")])
    p = Prueba(c, "carlos", "proyectos", hoja(["Proyecto", "Cliente"], ["Obra de paso", "Cliente de paso"]))
    p.opciones(create_clients="1")
    p.lote()
    hecha = next((x["id"] for x in c.estado()["contacts"] if x["name"] == "Cliente de paso"), 0)
    b.igual("El cliente creado de paso con un proyecto queda a su cargo y puede abrirlo", (de("Cliente de paso"), c.como("carlos").get(f"/f/{hecha}").status), ([yo], 200))
    personales(c, "ana", "carlos", SUYO)
    p = Prueba(c, "ana", "clientes", hoja(cab, ["De la empresa", "empresa@suyo.example", "", "yo"], ["Sin nadie", "nadie@suyo.example", "", ""]))
    p.lote()
    b.igual("Lo de quien ve toda la empresa sigue quedando sin responsable", [de("De la empresa"), de("Sin nadie")], [[""], [""]])


def correo_por_revisar(b, c):
    """Quien solo ve parte de las fichas propone correos; no los pone, tampoco importando."""
    ana, carlos = c.como("ana"), c.como("carlos")
    aviso = "El correo de esta fila queda pendiente hasta que lo apruebe un propietario."
    correo = lambda n: (c.ficha(n)["email"], c.ficha(n).get("pending_email", ""))
    de = lambda nombre: [x for x in c.estado()["contacts"] if x["name"] == nombre]
    resuelve = lambda n, status: ana.post("/guardar", dict(op="revisar_email", id=n, email=correo(n)[1], text=correo(n)[0], status=status)).status
    suyo = correo(1)[0]
    carlos.post("/guardar", dict(op="editar", id=1, name="Marta Ferrer", company="Clínica Dental Sonrisa", phone="600 001 001", email="a.mano@revisar.example"))
    b.igual("A mano, el correo que cambia un comercial queda pendiente", correo(1), (suyo, "a.mano@revisar.example"))
    archivo = hoja(["Nombre", "Correo electrónico", "Teléfono", "ID externo"], ["Marta Ferrer", "importado@revisar.example", "", "EXT-1"], ["Lead por revisar", "nuevo@revisar.example", "", ""])
    p = Prueba(c, "carlos", "clientes", archivo)
    p.opciones("email", dup="actualizar")
    f = p.filas
    b.ok("Importando también, en una ficha que ya está y en una nueva, y se le avisa", (f[2][0], f[3][0]) == ("U", "N") and aviso in f[2][1] and aviso in f[3][1], (f[2][1], f[3][1]))
    n, _ = p.lote()
    nueva = (de("Lead por revisar") or [{}])[0]
    b.igual("El correo de antes sigue valiendo y la última propuesta sustituye a la anterior", correo(1), (suyo, "importado@revisar.example"))
    b.igual("La ficha nueva nace con el suyo por revisar", (nueva.get("email"), nueva.get("pending_email")), ("", "nuevo@revisar.example"))
    p = Prueba(c, "carlos", "clientes", hoja(["Nombre", "Correo electrónico", "Teléfono"], ["Marta Ferrer", "importado@revisar.example", ""], ["Lead por revisar", "nuevo@revisar.example", "611 000 111"]))
    p.opciones("email", "phone", dup="actualizar")
    f = p.filas
    b.ok("Al volver a importarlas las reconoce por el correo que propuso, y no lo pide otra vez", (f[2][0], f[3][0]) == ("D", "U") and aviso not in f[2][1] + f[3][1], (f[2][1], f[3][1]))
    p.cancelar()
    for vez in (1, 2):
        p = Prueba(c, "carlos", "oportunidades", hoja(["Oportunidad", "Cliente", "Correo del cliente"], [f"Venta {vez}", "Bar por Revisar", "bar@revisar.example"]))
        p.opciones(create_clients="1")
        b.igual(f"El cliente que se crea de paso, igual ({vez})", aviso in p.filas[2][1], vez == 1)
        p.lote()
    b.igual("y no se repite", [(x["email"], x.get("pending_email"), len(x["deals"])) for x in de("Bar por Revisar")], [("", "bar@revisar.example", 2)])
    b.igual("La propietaria lo aprueba", (resuelve(nueva["id"], "aprobar"), correo(nueva["id"])), (303, ("nuevo@revisar.example", "")))
    ana.post(f"/datos/lote/{n}/deshacer", {"confirmo": "1"})
    b.igual("Deshacer la importación devuelve la propuesta que había", correo(1), (suyo, "a.mano@revisar.example"))
    b.igual("que la propietaria descarta", (resuelve(1, "descartar"), correo(1)), (303, (suyo, "")))
    b.igual("y conserva la ficha del correo aprobado", len(de("Lead por revisar")), 1)
    p = Prueba(c, "ana", "clientes", archivo)
    p.opciones("email", dup="actualizar")
    b.ok("A quien las ve todas no le cambia nada", aviso not in p.todo() and p.filas[2][0] == "U", p.filas[2][1])
    p.cancelar()


def nif_oculto(b, c):
    """Quien no ve los NIF no puede usarlos sin saberlo ni repetirlos."""
    p = Prueba(c, "hugo", "proyectos", hoja(["Proyecto", "Cliente", "NIF del cliente"], ["Cruce", "Reformas Campos", nif(2)], ["Sin NIF", "Reformas Campos", ""]))
    f = p.filas
    aviso = "tu perfil no ve los NIF"
    b.ok("Si el archivo trae el NIF del cliente, se le avisa de que se ha buscado por su nombre", aviso in f[2][1] and "Reformas Campos" in f[2][1] and aviso not in f[3][1], f[2][1])
    p.cancelar()
    antes = len(c.estado()["contacts"])
    p = Prueba(c, "marta", "clientes", hoja(["Nombre", "Correo electrónico", "NIF"], ["Copia con NIF ajeno", "pablo@cliente6.example", nif(2)]))
    p.decidir(2, "crear")
    b.ok("Con un NIF que no ve no puede crear otra ficha a partir de una que ya existe", p.filas[2][0] in ("D", "U") and len(c.estado()["contacts"]) == antes, p.filas[2][0])
    p.cancelar()


def descartado(b, c):
    """Lo que un archivo trae mal escrito no acaba en las observaciones si tiene su propio permiso."""
    fiscal, importe = ("87654321A", "SECRETO-CP"), "SECRETO-IMPORTE"
    p = Prueba(c, "ana", "clientes", hoja(["Nombre", "Correo electrónico", "NIF", "Código postal", "Teléfono"], ["Lead Descuidado", "descuidado@archivo.example", *fiscal, "SIN-TELEFONO"]))
    p.opciones(lenient="1")
    n, visto = p.lote()
    b.ok("La propietaria importa una fila con el NIF y el código postal mal escritos, y su informe los conserva", bool(n) and all(x in visto for x in fiscal), visto[:600])
    ficha = next((x for x in c.estado()["contacts"] if x["name"] == "Lead Descuidado"), {})
    b.igual("En la ficha solo se anota lo que puede leer cualquiera que la vea", ficha.get("profile"), {"notes": "No importado · Teléfono: SIN-TELEFONO"})
    p = Prueba(c, "ana", "oportunidades", hoja(["Oportunidad", "Cliente", "Importe estimado"], ["Venta Descuidada", "Marta Ferrer", importe]))
    p.opciones(lenient="1")
    v, visto = p.lote()
    b.ok("Un importe mal escrito, tampoco en la oportunidad", bool(v) and importe in visto and importe not in json.dumps(c.estado()["contacts"]), visto[:600])
    marta = c.como("marta")
    b.sin("Marketing no los lee en las fichas", marta.get(f"/f/{ficha.get('id')}").text + marta.get("/f/1").text, *fiscal, importe)
    leido = "\n".join(marta.get(f"/datos/lote/{x}{y}").text for x in (n, v) for y in ("", "/informe.csv"))
    b.ok("ni en las importaciones, donde le salen con una raya", leido.count("No importado · —") == 2 and "Lead Descuidado" in leido, leido[-600:])
    b.sin("en ninguna de sus pantallas", leido, *fiscal, importe)


def equipo(quien):
    """Las cuentas de los demás: lo que no debe salir a quien no puede asignar."""
    return [x for x in [login(f[0]) for f in EQUIPO] + [f"pablo.nieto@{D}", f"quique.sala@{D}"] if x != login(quien)]


def marcas(pagina):
    """Campos que se ofrece actualizar."""
    return set(re.findall(r"name='u' value='(\w+)'", pagina))


def asignar(b, c):
    """El responsable del archivo solo vale para quien podría ponerlo en la ficha."""
    laura, carlos = login("laura"), login("carlos")
    aviso = "Responsable: tu perfil no puede asignar este registro a otra persona y este dato no se usa."
    conserva = "Tu perfil no puede cambiar estos datos y se conserva lo que haya en el CRM: Responsable."
    de = lambda nombre: [x["assigned"] for x in c.estado()["contacts"] if x["name"] == nombre]
    cab = ["Nombre", "Correo electrónico", "Responsable"]
    archivo = lambda quien: hoja(cab, *([f"Reparto {quien} {n}", f"{n}@{quien}.example", x] for n, x in enumerate(("laura", "nadie-asi", "gema", ""))))
    for quien, dueño in (("marta", ""), ("carlos", carlos)):
        p = Prueba(c, quien, "clientes", archivo(quien))
        f = p.filas
        igual = {(f[n][0], aviso in f[n][1], "Cuentas disponibles" in f[n][1]) for n in (2, 3, 4)}
        b.ok(f"A {quien}, que no puede asignar, le contesta lo mismo exista o no la cuenta, y la fila entra sin ese dato", igual == {("N", True, False)} and aviso not in f[5][1], [f[n][1] for n in f])
        b.sin("y en ninguna pantalla le salen las cuentas del equipo", p.todo(), *equipo(quien))
        b.ok("«Responsable» no se ofrece entre los campos que se pueden actualizar", "name" in marcas(p.r.text) and "assigned" not in marcas(p.r.text), marcas(p.r.text))
        n, visto = p.lote()
        b.igual("Las fichas quedan como en un alta a mano", [de(f"Reparto {quien} {i}") for i in range(4)], [[dueño]] * 4)
        b.ok("y el informe dice qué responsable traía cada fila", n and visto.count("No importado · Responsable: laura") >= 1, visto[-600:])
    for quien, ficha, raw in (
        ("marta", 6, hoja(cab, ["Pablo Serrano", "pablo@cliente6.example", "yo"])),
        ("marta", 6, hoja(cab, ["Pablo Serrano", "pablo@cliente6.example", ""])),
        ("carlos", 1, hoja(cab, ["Marta Ferrer", "marta@cliente1.example", "laura"])),
    ):
        antes = c.ficha(ficha)["assigned"]
        p = Prueba(c, quien, "clientes", raw)
        p.opciones("name", "assigned", dup="actualizar", clear="1")
        p.decidir(2, "actualizar")
        p.lote()
        b.ok(f"{quien.capitalize()} no cambia el responsable de una ficha que ya existe, tampoco vaciándolo", antes and c.ficha(ficha)["assigned"] == antes, c.ficha(ficha)["assigned"])
        p.cancelar()
    for quien in ("ana", "carla"):
        p = Prueba(c, quien, "clientes", archivo(quien))
        f = p.filas
        b.ok(f"{quien.capitalize()}, que puede asignar, sigue viendo las cuentas disponibles cuando una no existe", (f[2][0], f[3][0], f[4][0]) == ("N", "E", "N") and "Cuentas disponibles: " in f[3][1] and laura in f[3][1] and "assigned" in marcas(p.r.text), f[3][1])
        p.lote()
        b.igual("y reparte las fichas", [de(f"Reparto {quien} {i}") for i in (0, 2, 3)], [[laura], [login("gema")], [""]])
    # Con el permiso, un comercial reparte lo suyo. Si lo pierde después de revisar, hay que comprobarlo otra vez.
    asigna = SUYO + [("p.contactos.asignar", "1")]
    personales(c, "ana", "carlos", asigna)
    p = Prueba(c, "carlos", "clientes", hoja(cab, ["Marta Ferrer", "marta@cliente1.example", "laura"]))
    p.opciones("assigned", dup="actualizar")
    personales(c, "ana", "carlos", SUYO)
    r = c.follow(c.post(p.base + "/confirmar", {"confirmo": "1"}, who=p.who).location, who=p.who)
    b.ok("Si pierde «Asignar» después de revisar, al confirmar no cambia nada y se le explica", c.ficha(1)["assigned"] == carlos and "Tus permisos han cambiado" in r.text, resumen(r))
    p.cancelar()
    personales(c, "ana", "carlos", asigna)
    p = Prueba(c, "carlos", "clientes", hoja(cab, ["Marta Ferrer", "marta@cliente1.example", "laura"], ["Lead repartido", "lead@reparto.example", "laura"]))
    p.opciones("assigned", dup="actualizar")
    f = p.filas
    b.ok("Con «Asignar» solo en Contactos, cambia el de su cliente y no el de un lead nuevo", f[2][0] == "U" and conserva not in f[2][1] and aviso in f[3][1], (f[2][1], f[3][1]))
    p.lote()
    b.igual("y así se guarda", (c.ficha(1)["assigned"], de("Lead repartido")), (laura, [carlos]))
    c.como("ana").post("/guardar", dict(op="asignar", id=1, name=carlos))
    personales(c, "ana", "carlos", SUYO)
    # Un proyecto interno, que además da acceso a quien lo lleva.
    proyecto = lambda titulo: [x["assigned"] for x in c.estado()["dashboard"]["projects"].values() if x["title"] == titulo]
    for quien, titulo, queda in (("carlos", "Obra repartida", carlos), ("hugo", "Obra asignada", laura)):
        p = Prueba(c, quien, "proyectos", hoja(["Proyecto", "Responsable"], [titulo, "laura"]))
        b.ok(f"Un proyecto con responsable, importado por {quien}", p.filas[2][0] == "N" and (aviso in p.filas[2][1]) == (quien == "carlos"), p.filas[2][1])
        p.lote()
        b.igual("lleva el que le toca", proyecto(titulo), [queda])
    # Una oportunidad pide lo de su ficha.
    ventas = lambda n: {d["name"]: d.get("owner", "") for d in c.ficha(n)["deals"]}
    for quien, nombre, queda in (("carlos", "Venta repartida", ""), ("carla", "Venta asignada", laura)):
        p = Prueba(c, quien, "oportunidades", hoja(["Oportunidad", "Cliente", "Correo del cliente", "Responsable"], [nombre, "Marta Ferrer", "marta@cliente1.example", "laura"]))
        b.ok(f"Una oportunidad con responsable, importada por {quien}", p.filas[2][0] == "N" and (aviso in p.filas[2][1]) == (quien == "carlos"), p.filas[2][1])
        p.lote()
        b.igual("lleva el que le toca", ventas(1).get(nombre), queda)


def fases(b, c):
    """Una ficha se crea con el permiso del módulo de su fase, y cambia de fase como a mano."""
    cab = ["Nombre", "Correo electrónico", "Estado comercial"]
    estados = lambda p: "".join(p.filas[n][0] for n in sorted(p.filas))
    archivo = lambda quien: hoja(cab, *([f"Fase {quien} {n}", f"fase{n}@{quien}.example", x] for n, x in enumerate(("Lead", "", "Cliente", "Oportunidad", "Archivado"))))
    creadas = lambda quien: [x["stage"] for x in c.estado()["contacts"] if x["name"].startswith(f"Fase {quien} ")]
    p = Prueba(c, "marta", "clientes", archivo("marta"))
    b.igual("Marketing, que solo importa leads, no puede crear clientes, oportunidades ni archivados", estados(p), "NNEEE")
    b.contiene("Se le explica en la fila", p.filas[4][1], "Estado comercial: tu perfil solo puede crear leads al importar.")
    p.r = p.revisar([("op", "corregir"), ("n", "4"), ("f_estado", "Lead"), ("o_estado", "Cliente")])
    b.igual("y ahí mismo lo corrige", estados(p), "NNNEE")
    p.lote()
    b.igual("Solo entran leads", creadas("marta"), ["Lead"] * 3)
    for quien in ("carla", "ana"):
        p = Prueba(c, quien, "clientes", archivo(quien))
        b.igual(f"{quien.capitalize()} puede crear las cinco", estados(p), "NNNNN")
        p.lote()
        b.igual("con su fase", sorted(creadas(quien)), ["Archivado", "Cliente", "Lead", "Lead", "Oportunidad"])
    # Al revés: importa Contactos y no tiene nada en Leads.
    personales(c, "ana", "fede", [("p.contactos.importar", "5")])
    p = Prueba(c, "fede", "clientes", hoja(cab[:2], ["Lead de Fede", "lead@fede.example"], ["Cliente de Fede", "cliente@fede.example"]))
    b.ok("Con solo «Contactos · Importar» no se crean leads, que después no podría ni abrir", estados(p) == "EE" and "tu perfil no puede crear leads al importar" in p.filas[2][1], p.filas[2][1])
    campos_ = lambda n: re.findall(r"name='f_(\w+)'", c.get(f"{p.base}/fila/{n}", who=p.who).text)
    b.igual("La página de la fila también deja escribir la fase", campos_(3), ["nombre", "email", "estado"])
    p.r = p.revisar([("op", "corregir"), ("n", "3"), ("f_estado", "Cliente"), ("o_estado", "")])
    b.igual("La fase se puede indicar en la revisión aunque el archivo no traiga esa columna", estados(p), "EN")
    p.lote()
    nueva = next((x for x in c.estado()["contacts"] if x["name"] == "Cliente de Fede"), {})
    b.ok("y puede abrir la ficha que ha creado", nueva.get("stage") == "Cliente" and c.como("fede").get(f"/f/{nueva['id']}").status == 200 and not [x for x in c.estado()["contacts"] if x["name"] == "Lead de Fede"], nueva)
    personales(c, "ana", "fede")

    # Cambiar de fase una ficha que ya está.
    def cambia(quien, n, fase):
        ficha = c.ficha(n)
        p = Prueba(c, quien, "clientes", hoja(cab, [ficha["name"], ficha["email"], fase]))
        p.opciones("stage", dup="actualizar")
        texto = p.filas[2][1]
        p.lote()
        p.cancelar()
        return c.ficha(n)["stage"], "Tu perfil no puede cambiar estos datos y se conserva lo que haya en el CRM: Estado comercial." in texto

    fase = lambda n, x: c.como("ana").post("/guardar", dict(op="fase", id=n, stage=x))
    marta = c.como("marta")
    b.igual("Marketing no puede archivar un lead a mano", marta.post("/guardar", dict(op="fase", id=6, stage="Archivado")).status, 400)
    b.igual("ni importando", cambia("marta", 6, "Archivado"), ("Lead", True))
    b.igual("Sí puede pasarlo a otra fase, igual que a mano", cambia("marta", 6, "Oportunidad"), ("Oportunidad", False))
    fase(6, "Lead")
    fase(3, "Archivado")
    personales(c, "ana", "carlos", SUYO + [("p.contactos.restaurar", "0")])
    b.igual("Sin «Restaurar» no se recupera una ficha archivada", cambia("carlos", 3, "Cliente"), ("Archivado", True))
    personales(c, "ana", "carlos", SUYO)
    b.igual("Con él, sí", cambia("carlos", 3, "Cliente"), ("Cliente", False))
    fase(3, "Oportunidad")

    def gana(nombre):
        p = Prueba(c, "carlos", "oportunidades", hoja(["Oportunidad", "Cliente", "Estado"], [nombre, "Carmen Ortiz", "Ganada"]))
        avisa = "la ficha no pasa a Cliente: tu perfil no puede hacer ese cambio" in tarjetas(p.r.text)[2][1]
        p.lote()
        return c.ficha(5)["stage"], [d["name"] for d in c.ficha(5).get("deals", [])], avisa

    personales(c, "ana", "carlos", SUYO + [("p.leads.editar", "0")])
    b.igual("Sin «Editar» en Leads, un comercial no hace cliente a su lead a mano", c.como("carlos").post("/guardar", dict(op="fase", id=5, stage="Cliente")).status, 400)
    b.igual("ni importándole una oportunidad ganada, que sí se guarda, y la fila lo dice", gana("Ganada sin editar"), ("Lead", ["Ganada sin editar"], True))
    personales(c, "ana", "carlos", SUYO)
    b.igual("Con él, pasa a cliente", gana("Ganada con editar"), ("Cliente", ["Ganada sin editar", "Ganada con editar"], False))
    b.igual("La propietaria archiva importando", cambia("ana", 6, "Archivado"), ("Archivado", False))
    fase(6, "Lead")


def crear_las_que_faltan(b, c):
    """Las fichas que se crean de paso nacen como clientes: piden «Contactos · Importar»."""
    casilla = "name='create_clients'"
    fichas = lambda nombre: [x["stage"] for x in c.estado()["contacts"] if x["name"] == nombre]
    factura = lambda n, quien: hoja(["Número", "Cliente", "Fecha de emisión", "Total"], [f"F-{n}", f"Fantasma de {quien}", "10/01/2026", "121"])
    p = Prueba(c, "fede", "facturas", factura(1, "Fede"))
    b.sin("A Facturación, que no puede crear fichas, no se le ofrece crear las que falten", p.r, casilla)
    p.opciones(create_clients="1")
    b.ok("Pedirlo a mano no sirve: la factura entra sin enlazar", p.filas[2][0] == "N" and "sin enlazar" in p.filas[2][1] and "se creará" not in p.filas[2][1], p.filas[2][1])
    p.lote()
    past = [x for x in c.estado()["past"] if x["name"] == "Fantasma de Fede"]
    b.ok("y no aparece ninguna ficha", len(past) == 1 and not past[0].get("client") and fichas("Fantasma de Fede") == [], (past, fichas("Fantasma de Fede")))
    p = Prueba(c, "hugo", "proyectos", hoja(["Proyecto", "Cliente"], ["Obra fantasma", "Fantasma de Hugo"]))
    b.sin("Al responsable de proyectos, tampoco", p.r, casilla, "marcando «Crear las fichas")
    p.opciones(create_clients="1")
    b.ok("su fila queda en error y le dice a quién pedírselo", p.filas[2][0] == "E" and "pide a tu responsable que dé de alta su ficha" in p.filas[2][1] and "Activa" not in p.filas[2][1], p.filas[2][1])
    p.cancelar()
    b.igual("sin ficha nueva", fichas("Fantasma de Hugo"), [])
    for quien in ("ana", "carlos"):
        p = Prueba(c, quien, "oportunidades", hoja(["Oportunidad", "Cliente"], ["Venta fantasma", f"Fantasma de {quien}"]))
        b.contiene(f"A {quien}, que puede crearlas, se le sigue ofreciendo", p.r, casilla)
        p.opciones(create_clients="1")
        p.lote()
        b.igual("y se crean", fichas(f"Fantasma de {quien}"), ["Cliente"])


def sin_el_tipo(b, c):
    """Quien pierde un tipo de datos con el archivo a medias no puede volver a compararlo."""
    ana, base = c.como("ana"), TODO + [("p.tarifas.ver", "0")]
    personales(c, "ana", "javi", base + [("p.catalogo.ver", "5"), ("p.catalogo.importar", "5")])
    ana.post("/guardar", dict(op="producto", text="Tarifa vigilada", price="100", rate=21, reference="VIG-1"))
    producto = next(x["id"] for x in c.estado()["products"] if x["name"] == "Tarifa vigilada")
    p = Prueba(c, "javi", "productos", hoja(["Referencia", "Nombre", "Precio unitario"], ["VIG-1", "Tarifa vigilada", "50"]))
    p.opciones("unit", dup="actualizar")
    b.contiene("Con el catálogo a su alcance, compara el precio", p.filas[2][1], "100,00 €")
    personales(c, "ana", "javi", base)
    ana.post("/guardar", dict(op="producto", product=producto, text="Tarifa vigilada", price="7777", rate=21, reference="VIG-1"))
    b.igual("Sin él, no abre el catálogo", c.como("javi").get("/catalogo").status, 403)
    r = p.columnas(guardar="Mapa de Javi")
    b.contiene("y volver a «Columnas» no lanza otra comprobación: se le explica", r, "Ya no tienes permiso para importar estos datos.")
    visto = r.text + "".join(c.follow(f"{p.base}/{x}", who=p.who).text for x in ("columnas", "revisar", "fila/2", "confirmar", "progreso"))
    b.sin("El precio nuevo no aparece en ninguna pantalla", visto, "7.777", "100,00 €")
    b.sin("ni se guarda la configuración de columnas de un tipo que ya no puede importar", c.como("ana").get("/datos"), "Mapa de Javi")
    b.ok("y puede cancelar la importación", p.cancelar().status == 303 and p.base not in c.como("javi").get("/datos").text)
    personales(c, "ana", "javi")


def ejecutar(b):
    with Empresa() as c:
        sembrar(c)
        b.ok("De partida, las fichas tienen datos reservados e identificadores externos", c.ficha(2)["profile"].get("ext") == "EXT-2" and c.ficha(2)["deals"][0].get("ext") == "OP-2", c.ficha(2))
        personales(c, "ana", "carlos", SUYO)
        for parte in (clientes, oportunidades, codigos, proyectos, marketing, campos, cambios, lo_suyo, correo_por_revisar, nif_oculto, descartado, asignar, fases, crear_las_que_faltan, sin_el_tipo):
            try:
                parte(b, c)
            except Exception as e:
                b.ok(f"La parte «{parte.__name__}» llega al final", False, f"{type(e).__name__}: {e}")
                for quien in ("ana", "carlos", "marta", "carla", "fede", "hugo", "javi"):
                    for x in set(re.findall(r"/datos/i/[0-9a-f]+", c.get("/datos", who=login(quien)).text)):
                        c.post(x + "/cancelar", {}, who=login(quien))
