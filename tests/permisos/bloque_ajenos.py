"""Bloque 20 · «Ver: toda la empresa; acciones: solo los suyos»: nada de lo que se hace llega a lo ajeno.

Carlos recibe un rol con todas las casillas y ese alcance. Dos clientes con lo mismo dentro, uno suyo y
otro de Laura: cada operación se manda igual sobre los dos, y tiene que cambiar el suyo y no el otro.

`INVENTARIO` es el barrido: todas las rutas de escritura de la tabla de `perms.rs` y, en los formularios
que hacen varias cosas, cada operación que declara el código. Una nueva que no se clasifique aquí hace
fallar el bloque.
"""
from marco import *
from bloque_accesos import foto
from bloque_historial import importar
from bloque_ia import Operario, conecta

sys.path.append(str(AQUI.parent / "correo"))
from revision import Revision  # noqa: E402

YO, OTRA = login("carlos"), login("laura")
PDF = lambda t: f"%PDF-1.4\n{t}\n%%EOF".encode()


def ops(archivo, enum):
    """Las operaciones que declara un `choices!` del código."""
    s = (RAIZ / "src" / archivo).read_text(encoding="utf-8")
    cuerpo = re.search(r"enum " + enum + r" \{(.*?)\n    \}", s, re.S)[1]
    return re.findall(r"^\s+\w+ = \"([^\"]*)\",", cuerpo, re.M)


def rev_de(cli, ruta):
    return (re.search(r"name=rev value='?([0-9a-f]+)", cli.get(ruta).text) or [0, ""])[1]


def archivo(campo, nombre, datos, tipo, **otros):
    """Cuerpo multipart con un archivo, y su tipo."""
    partes = [(n, "", v.encode()) for n, v in otros.items()] + [(campo, f'; filename="{nombre}"\r\ncontent-type: {tipo}', datos)]
    cuerpo = b"".join(f'--lim\r\ncontent-disposition: form-data; name="{n}"{x}\r\n\r\n'.encode() + v + b"\r\n" for n, x, v in partes)
    return cuerpo + b"--lim--\r\n", "multipart/form-data; boundary=lim"


def propone(c, correo):
    """Llega un correo de `correo` y la IA que lo lee propone datos, un seguimiento y una respuesta."""
    if not hasattr(c, "revision"):
        c.revision = Revision(c)
    c.revision.llega(correo, "Llamadme al 600999888 para la web.", resumen="Pide una web", telefono="600999888", seguimiento="Llamar", asunto="Tu web", respuesta="Hola")


class Cliente:
    """Una ficha con de todo dentro. `q(n)` es la clave de su presupuesto n."""

    def __init__(self, c, quien, nombre):
        self.c, self.ana, self.quien, self.nombre, self.correo = c, c.como("ana"), quien, nombre, f"{nombre.lower()}@gemelas.example"
        o = lambda **d: self._ok(self.ana.post("/guardar", dict(d, id=getattr(self, "id", 0))))
        self.id = int(o(op="alta", name=nombre, email=self.correo).location.split("/")[-1])
        o(op="fase", stage="Cliente")
        o(op="asignar", name=quien)
        for n in range(8):
            o(op="presupuesto", index=0, text=f"Trabajo {n} de {nombre}", qty=1, price="100", rate=21)
            o(op="linea", index=n, text="Otro concepto", qty=1, price="10", rate=21)
            for estado in ([] if n == 1 else ["Enviado", "Aceptado"]):
                o(op="estado", index=n, status=estado)
        o(op="contrato", index=0, status="nuevo", text="Cláusulas")
        for n in range(4):
            o(op="tarea", text=f"Tarea {n} de {nombre}", date=dia(3))
        o(op="oportunidad", text="Ampliación", price="500", rate=50, date=dia(30))
        for _ in range(3):
            propone(c, self.correo)
        self.propuestas = [p["number"] for p in self.ficha()["proposals"]]
        # 3: factura simple; 4, con ficha fiscal preparada; 5, registrada desde ella; 6, para abonar; 7, con su PDF.
        for n in (3,):
            self.factura(n)
        for n in (4, 5, 6, 7):
            self.fiscal(n, "draft")
        for n in (5, 6, 7):
            self.fiscal(n, "register")
        self.fiscal(7, "credit")
        for papel in ("factura", "abono"):
            self._ok(self.pdf(self.ana, 7, papel))
        proyecto = lambda **d: self._ok(self.ana.post("/proyectos", dict(d, key=self.q(0), rev=self.rev())))
        for n in range(3):
            proyecto(op="task", task=f"Paso {n}")
        proyecto(op="link", text="Maqueta", url="https://maqueta.example/a")
        self._ok(self.adjunta(self.ana))

    @staticmethod
    def _ok(r):
        assert r.status == 303, (r.status, visible(r.text)[-300:])
        return r

    def q(self, n):
        return f"P-{self.id:04d}-{n + 1:03d}"

    def ficha(self):
        return self.c.ficha(self.id)

    def rev(self):
        return rev_de(self.ana, "/proyectos?open=" + self.q(0))

    def factura(self, n):
        return self._ok(self.ana.post("/mando", dict(op="invoice", key=self.q(n), value=f"S-{self.id}-{n}", date=dia(0))))

    def fiscal(self, n, op, cli=None, **mas):
        campos = dict(rev=rev_de(self.ana, "/facturas/" + self.q(n)), op=op, name=self.nombre, tax="12345678Z", address="Calle Mayor 1, 28001 Madrid", operation=dia(0), withheld="0",
                      reference=f"{'R' if op == 'credit' else 'F'}-{self.id}-{n}", date=dia(0), due=dia(30), amount="133,10", confirm="yes", reason="Devolución")
        r = (cli or self.ana).post("/facturas/" + self.q(n), dict(campos, **mas))
        return r if cli else self._ok(r)

    def pdf(self, cli, n, papel):
        cuerpo, tipo = archivo("file", "doc.pdf", PDF(f"{papel} {self.q(n)}"), "application/pdf", rev=rev_de(self.ana, "/facturas/" + self.q(n)), verified="yes")
        return self.c.req("POST", f"/facturas/{self.q(n)}/pdf/{papel}", cuerpo, tipo, who=cli.who)

    def adjunta(self, cli):
        cuerpo, tipo = archivo("file", "plano.pdf", PDF("plano"), "application/pdf")
        return self.c.req("POST", f"/proyectos/{self.q(0)}/adjuntar/{self.rev()}", cuerpo, tipo, who=cli.who)

    def importa(self, cli):
        eml = f"From: {self.correo}\r\nTo: hola@{D}\r\nSubject: Hola\r\nContent-Type: text/plain; charset=utf-8\r\n\r\nTexto\r\n".encode()
        cuerpo, tipo = archivo("email", "m.eml", eml, "message/rfc822")
        return self.c.req("POST", f"/importar/{self.id}", cuerpo, tipo, who=cli.who)

    def tarea(self, texto):
        """Posición e identificador del seguimiento pendiente con ese texto."""
        i = next(i for i, t in enumerate(self.ficha()["tasks"]) if t["text"].startswith(texto) and not t["done"] and not t["cancelled"])
        return dict(index=i, reference=self.ficha()["tasks"][i]["uid"])

    def huella(self):
        return self.ficha()["quotes"][0]["contract"]["hash"]


def guardar(op, **d):
    return op, lambda cli, x: cli.post("/guardar", dict({k: v(x) if callable(v) else v for k, v in d.items() if k != "tarea"}, **(x.tarea(d["tarea"]) if "tarea" in d else {}), op=op, id=x.id))


def proyecto(op, **d):
    return op or "(sin operación)", lambda cli, x: cli.post("/proyectos", dict(d, op=op, key=x.q(0), rev=x.rev()))


def mando(op, n, **d):
    return op, lambda cli, x: cli.post("/mando", dict(d, op=op, key=x.q(n), value=f"S-{x.id}-{n}"))


def cobro(op, rev):
    return op, lambda cli, x: cli.post("/cobros", dict(op=op, key=x.q(5), reference=f"F-{x.id}-5", rev=rev, amount="10", note="Prueba"))


def invita(op):
    return op, lambda cli, x: cli.post(f"/invitar/{x.id}/0", dict(op=op, hash=x.huella()))


# Lo que se manda sobre las dos fichas, en orden: (descripción, (operación, petición)).
SOBRE_FICHAS = {
    "/crm/guardar": [
        ("editar los datos de contacto", guardar("editar", name="Cambiado", company="Delta", email=lambda x: x.correo)),
        ("cambiar los datos ampliados", guardar("perfil", city="Lugo")),
        ("anotar", guardar("nota", text="Nota de prueba")),
        ("pegar un correo", guardar("correo", text="Texto de un correo")),
        ("programar un seguimiento", guardar("tarea", text="Otra", date=dia(4))),
        ("completar un seguimiento", guardar("hecho", tarea="Tarea 0")),
        ("reprogramar un seguimiento", guardar("reprogramar", tarea="Tarea 1", date=dia(5), tipo="Seguimiento", aviso="auto")),
        ("cancelar un seguimiento", guardar("cancelar_actividad", tarea="Tarea 2", status="confirmar")),
        ("abrir una oportunidad", guardar("oportunidad", text="Otra venta", price="10", rate=10, date=dia(9))),
        ("ganar una oportunidad", guardar("estado_oportunidad", product=1, status="Ganada")),
        ("aceptar los datos que propone la IA", guardar("datos_ia", index=lambda x: x.propuestas[0], phone="600999888")),
        ("aceptar el seguimiento que propone la IA", guardar("tarea_ia", index=lambda x: x.propuestas[1], text="Llamar", date=dia(1))),
        ("descartar lo que propone la IA", guardar("descartar_ia", index=lambda x: x.propuestas[2])),
        ("crear un presupuesto", guardar("presupuesto", index=0, text="Nuevo", qty=1, price="1", rate=21)),
        ("añadir un concepto", guardar("linea", index=1, text="Más", qty=1, price="1", rate=21)),
        ("quitar un concepto", guardar("quitar", index=1, row=1)),
        ("cambiar las condiciones", guardar("condiciones", index=1, text="Pago a 30 días")),
        ("marcar un presupuesto como enviado", guardar("estado", index=1, status="Enviado")),
        ("preparar un contrato", guardar("contrato", index=2, status="nuevo", text="Cláusulas")),
        ("corregir un contrato", guardar("contrato", index=0, status=lambda x: x.huella(), text="Otras cláusulas")),
        ("asignar la ficha", guardar("asignar", name=lambda x: x.quien)),
        ("compartir la ficha", guardar("compartir", name=login("oscar"))),
        ("cambiar de fase", guardar("fase", stage="Oportunidad")),
        ("archivar la ficha", guardar("fase", stage="Archivado")),
        ("recuperar la ficha", guardar("fase", stage="Cliente")),
    ],
    "/crm/importar/*": [("importar un correo a la ficha", ("", lambda cli, x: x.importa(cli)))],
    "/crm/invitar/*/*": [("invitar a firmar", invita("issue")), ("revocar la invitación", invita("revoke"))],
    "/crm/proyectos": [
        ("mover el proyecto sin decir la operación", proyecto("", phase=1, due=dia(9))),
        ("moverlo y añadirle de paso una tarea", proyecto("", phase=2, due=dia(8), task="De paso")),
        ("mover el proyecto", proyecto("move", phase=1)),
        ("editar el proyecto", proyecto("edit", title="Otro nombre", phase=1)),
        ("añadir una tarea", proyecto("task", task="Una más")),
        ("completar una tarea", proyecto("task", toggle=0)),
        ("completar una tarea sin decir la operación", proyecto("", toggle=1)),
        ("comentar", proyecto("comment", text="Hola")),
        ("anotar tiempo", proyecto("time", minutes=5, text="Rato")),
        ("cambiar los costes", proyecto("cost", rate="10", budget="5")),
        ("añadir un enlace", proyecto("link", text="Otro", url="https://otro.example/a")),
        ("quitar un enlace", proyecto("unlink", remove=0)),
        ("archivar el proyecto", proyecto("archive")),
        ("reactivar el proyecto", proyecto("restore")),
    ],
    "/crm/proyectos/*/adjuntar/*": [("adjuntar un archivo al proyecto", ("", lambda cli, x: x.adjunta(cli)))],
    "/crm/mando": [
        ("registrar una factura externa", mando("invoice", 2, date=dia(0))),
        ("cambiar el vencimiento", mando("payment", 3, payment="Sin verificar", due=dia(12))),
        ("cambiar el estado de cobro", mando("payment", 3, payment="Pendiente", due=dia(12))),
        ("retirar el registro de una factura", mando("undo", 3, confirm="yes")),
    ],
    "/crm/cobros": [("anotar un cobro", cobro("pay", 0)), ("corregir un cobro", cobro("correct", 1))],
    "/crm/facturas/*": [
        ("preparar la ficha fiscal", ("draft", lambda cli, x: x.fiscal(0, "draft", cli))),
        ("corregir la ficha fiscal", ("draft", lambda cli, x: x.fiscal(4, "draft", cli, address="Calle Menor 2, 28001 Madrid"))),
        ("registrar la factura emitida", ("register", lambda cli, x: x.fiscal(4, "register", cli))),
        ("registrar un abono", ("credit", lambda cli, x: x.fiscal(6, "credit", cli))),
    ],
    "/crm/facturas/*/pdf/*": [("archivar el PDF de la factura", ("", lambda cli, x: x.pdf(cli, 6, "factura"))), ("archivar el PDF del abono", ("", lambda cli, x: x.pdf(cli, 6, "abono")))],
}
# Rutas con varias operaciones: dónde se declaran y cuáles no se prueban sobre las dos fichas, con el motivo.
OPERACIONES = {
    "/crm/guardar": ("states.rs", "Op", {
        "alta": "crea una ficha: abajo se mira de quién queda", "revisar_email": "solo el propietario", "firmar": "se prueba aparte: cierra el contrato",
        "producto": "el catálogo es de toda la empresa", "activar": "el catálogo es de toda la empresa"}),
    "/crm/proyectos": ("dashboard/kanban/ops.rs", "ProjectOp", {"create": "crea un proyecto: abajo se mira de quién queda", "columns": "el tablero es de toda la empresa"}),
    "/crm/mando": ("dashboard/ops.rs", "PanelOp", {"goal": "es de toda la empresa"}),
    "/crm/cobros": ("dashboard/work.rs", "MoveOp", {}),
    "/crm/facturas/*": ("dashboard/facturas.rs", "FiscalOp", {}),
    "/crm/invitar/*/*": ("signing.rs", "InviteOp", {}),
}
PROPIO, EMPRESA, CORREO, CHAT, DATOS = "es de la cuenta de quien lo pide", "es de toda la empresa y su permiso no tiene alcance", "bloque 21, con los buzones", "bloque 33, con sus conversaciones", "bloque 16, al importar, y 17, al deshacer"
SIN_FICHA = {
    **{x: PROPIO for x in ("/crm/acceso", "/crm/salir", "/crm/apariencia", "/crm/unirse/*", "/crm/cuenta", "/crm/cuenta/foto", "/crm/cuenta/acceso", "/crm/vista-previa", "/crm/ajustes/iphone", "/crm/agenda/calendario", "/crm/agenda/google", "/crm/chat", "/crm/buzon/devueltos", "/crm/cuenta/movil", "/crm/nivel", "/crm/ayuda")},
    **{x: EMPRESA for x in ("/crm/f/*/borrar", "/crm/ajustes/empresa", "/crm/ajustes/copias", "/crm/ajustes/ia/conectar", "/crm/datos/ejemplo", "/crm/estreno/*", "/crm/ajustes/control", "/crm/ajustes/formulario", "/crm/ajustes/avisar", "/crm/ajustes/whatsapp", "/crm/ajustes/correo", "/crm/ajustes/correo/reglas", "/crm/ajustes/correo/conectar", "/crm/ajustes/correo/retirar/*", "/crm/ajustes/correo/google", "/crm/ajustes/integraciones",
                            "/crm/ajustes/integraciones/retorno", "/crm/ajustes/ia", "/crm/ajustes/mcp", "/crm/ajustes/integraciones/*", "/crm/agentes", "/crm/ajustes/equipo", "/crm/ajustes/equipo/*", "/crm/ajustes/equipo/*/*", "/crm/ajustes/equipo/*/*/*")},
    **{x: CORREO for x in ("/crm/buzon/accion", "/crm/buzon/crm", "/crm/buzon/ia", "/crm/buzon/sincronizar", "/crm/buzon/preferencias", "/crm/buzon/busqueda", "/crm/buzon/borrador", "/crm/buzon/borrador/adjunto", "/crm/buzon/enviar", "/crm/buzon/salida/*")},
    **{x: CHAT for x in ("/crm/whatsapp", "/crm/whatsapp/*", "/crm/whatsapp/*/archivo")},
    **{x: DATOS for x in ("/crm/datos/importar", "/crm/datos/i/*/*", "/crm/datos/configuracion", "/crm/datos/lote/*/deshacer")},
}


def rol_corto(c, quien="carlos", nombre="Ve todo, actúa en lo suyo"):
    """Un rol con todo marcado: «Ve: toda la empresa; actúa sobre: solo los suyos»."""
    c.como("ana").post(EQ + "/roles", dict(op="rol_duplicar", id="administrador", nombre=nombre))
    rol = rol_por_nombre(c, nombre)["id"]
    r = guardar_rol(c, "ana", rol, nombre, alcance={f"{x}.{m}": n for m, si in Catalogo().con_alcance.items() if si for x, n in (("v", 5), ("w", 1), ("i", 1))})
    assert r.status == 303, r.status
    c.como("ana").post(US, dict(op="rol", id=c.ids[quien], rol=rol))
    return rol


def barre(b, c, carlos, suya, ajena):
    """Cada operación, igual sobre la ficha de otra persona y sobre la propia."""
    for ruta, lista in SOBRE_FICHAS.items():
        coladas, rotas = [], []
        for nombre, (_, pide) in lista:
            antes = foto(c)
            r = pide(carlos, ajena)
            if r.status not in (400, 403, 404) or foto(c) != antes:
                coladas.append((nombre, r.status))
            else:
                # La propietaria lo hace por él, para que las dos fichas sigan iguales.
                x = pide(c.como("ana"), ajena)
                if x.status not in (200, 303):
                    rotas.append((nombre, "la propietaria sobre la ajena", x.status, resumen(x)[-160:]))
            antes = foto(c)
            r = pide(carlos, suya)
            # Asignarle lo que ya lleva se admite, pero no es un cambio.
            igual = nombre == "asignar la ficha"
            if r.status not in (200, 303) or (foto(c) == antes) != igual:
                rotas.append((nombre, "sobre la suya", r.status, resumen(r)[-160:]))
        b.ok(f"POST {ruta[4:]}: ninguna de las {len(lista)} operaciones cambia lo de otra persona", not coladas, coladas)
        b.ok("y las mismas peticiones valen para lo suyo", not rotas, rotas)


# Lo que se lee por su identificador. Con `True`, lo mide «Ver»; si no, la acción que saca el documento, que
# en ese rol solo llega a lo suyo.
LECTURAS = {
    "/crm/f/*": [("la ficha", True, lambda x: f"/f/{x.id}")],
    "/crm/p/*/*": [("el presupuesto", True, lambda x: f"/p/{x.id}/0")],
    "/crm/facturas/*": [("la ficha fiscal", True, lambda x: "/facturas/" + x.q(7))],
    "/crm/proyectos/*/archivo/*": [("el archivo del proyecto", True, lambda x: f"/proyectos/{x.q(0)}/archivo/" + x.c.estado()["dashboard"]["projects"][x.q(0)]["files"][0]["id"])],
    "/crm/pdf/*/*": [("el PDF del presupuesto", False, lambda x: f"/pdf/{x.id}/0")],
    "/crm/correo/*/*": [("el correo con el presupuesto", False, lambda x: f"/correo/{x.id}/0")],
    "/crm/contrato/*/*": [("el PDF del contrato", False, lambda x: f"/contrato/{x.id}/0")],
    "/crm/borrador/*/*": [("el borrador de la factura", False, lambda x: f"/borrador/{x.id}/4")],
    "/crm/facturas/*/pdf/*": [("el PDF de la factura", False, lambda x: f"/facturas/{x.q(7)}/pdf/factura"), ("el PDF del abono", False, lambda x: f"/facturas/{x.q(7)}/pdf/abono")],
}
LECTURAS_SIN_FICHA = {
    **{x: PROPIO for x in ("/crm/unirse/*", "/crm/ayuda/*", "/crm/datos/i/*/*", "/crm/datos/i/*/fila/*", "/crm/buzon/salida/*/a/*")},
    **{x: EMPRESA for x in ("/crm/f/*/borrar", "/crm/ajustes/copias/*", "/crm/estreno/*", "/crm/app/*", "/crm/avatar/*", "/crm/datos/plantilla/*", "/crm/ajustes/correo/cuenta/*", "/crm/ajustes/correo/retirar/*", "/crm/ajustes/integraciones/*", "/crm/ajustes/equipo/*", "/crm/ajustes/equipo/*/*", "/crm/ajustes/equipo/*/*/*")},
    **{x: CORREO for x in ("/crm/buzon/m/*", "/crm/buzon/m/*/marco", "/crm/buzon/m/*/imprimir", "/crm/buzon/m/*/a/*", "/crm/buzon/m/*/i/*", "/crm/buzon/m/*/original")},
    **{x: CHAT for x in ("/crm/whatsapp/*", "/crm/whatsapp/*/*")},
    **{x: DATOS for x in ("/crm/datos/lote/*", "/crm/datos/lote/*/deshacer", "/crm/datos/lote/*/*")},
}


def ofrecido(pagina, x):
    """Lo que una página ofrece hacer con esa ficha: los formularios que se envían y las descargas."""
    claves, out = {x.q(n) for n in range(9)}, set()
    for destino, dentro in re.findall(r"<form(?=[^>]* method=post)[^>]*? action='?([^'\s>]+)[^>]*>(.*?)</form>", pagina, re.S):
        campos = dict(re.findall(r"<input type=hidden name=(\w+) value='?([^'>]*)", dentro))
        campos.update((n, v) for n, v in re.findall(r"<button[^>]* name=(op) value='?([^'>]*)", dentro))
        de = campos.get("id") if destino == "/crm/guardar" else campos.get("key") if destino in ("/crm/proyectos", "/crm/mando", "/crm/cobros") else destino
        if de == str(x.id) or de in claves or re.search(rf"/({x.id}|{'|'.join(claves)})(/|$)", de or ""):
            out.add((re.sub(rf"/({x.id}|{'|'.join(claves)})(?=/|$)", "", destino), campos.get("op", "")))
    for enlace in re.findall(r"href='([^']+)'", pagina):
        if re.match(rf"/crm/(pdf|contrato|correo|borrador)/{x.id}/|/crm/facturas/({'|'.join(claves)})/pdf/", enlace):
            out.add((enlace.split("/")[2] + (" · " + enlace.split("/")[-1] if "/pdf/" in enlace[5:] and "facturas" in enlace else ""), "descarga"))
    return out


def autoriza(c, clave, quien, nombre, **args):
    """Usa una herramienta del conector y, si espera una autorización de un solo uso, la da y repite."""
    ok, r = c.usar(clave, nombre, **args)
    if "Operación pendiente" not in str(r):
        return ok, r
    pagina = c.como(quien).get("/ajustes/mcp").text
    ident = re.findall(r"<input type=hidden name=id value='([^']+)'><p>Si la autorizas", pagina)[0]
    assert c.como(quien).post("/ajustes/mcp", dict(op="allow_once", id=ident)).status == 303
    return c.usar(clave, nombre, **args)


def sin_congelar(pagina):
    """La página sin lo que sale desactivado."""
    return re.sub(r"<fieldset class=frozen disabled>.*?</fieldset>", "", pagina, flags=re.S)


def ejecutar(b):
    k = Catalogo()

    # ── el inventario está completo ──
    posts = {ruta for post, ruta, _ in k.reglas if post}
    b.igual("Todas las rutas de escritura están clasificadas", sorted(posts ^ (set(SOBRE_FICHAS) | set(SIN_FICHA))), [])
    faltan = {ruta: sorted({x or "(sin operación)" for x in ops(f, enum)} ^ ({x for _, (x, _) in SOBRE_FICHAS[ruta]} | set(fuera))) for ruta, (f, enum, fuera) in OPERACIONES.items()}
    b.ok("y cada operación de los formularios que hacen varias cosas, también", not any(faltan.values()), faltan)
    b.igual("y todas las lecturas por identificador", sorted({ruta for post, ruta, _ in k.reglas if not post and "*" in ruta} ^ (set(LECTURAS) | set(LECTURAS_SIN_FICHA))), [])

    with Empresa() as c:
        ana, carlos = c.como("ana"), c.como("carlos")
        suya, ajena = Cliente(c, YO, "Propia"), Cliente(c, OTRA, "Ajena")
        rol = rol_corto(c)
        personales(c, "ana", "oscar", [(f"p.{m}.ver", "2") for m in ("leads", "contactos")])
        b.ok("Preparación: Carlos ve las dos fichas y todo lo que llevan", all(carlos.get(x).status == 200 for y in (suya, ajena) for x in (f"/f/{y.id}", f"/p/{y.id}/0", "/facturas/" + y.q(5), "/proyectos?open=" + y.q(0))))

        # ── lo que se le ofrece ──
        paginas = lambda x: ["", "/contactos", "/tablero", "/agenda", "/revisar", "/documentos", "/contratos", "/cobros", "/proyectos", "/proyectos?open=" + x.q(0), f"/f/{x.id}"] + [f"/p/{x.id}/{n}" for n in range(8)] + ["/facturas/" + x.q(n) for n in range(8) if n != 1]
        ve = lambda cli, x: {ruta: y for ruta in paginas(x) if (y := ofrecido(cli.get(ruta).text, x))}
        todo = set().union(*ve(ana, ajena).values())
        b.ok("Control: a la propietaria las pantallas le ofrecen de todo en la ficha de Laura", {("/crm/guardar", x) for x in ("editar", "fase", "hecho", "datos_ia", "estado", "linea", "firmar")} | {("/crm/mando", x) for x in ("invoice", "payment", "undo")} | {("/crm/facturas", x) for x in ("draft", "register", "credit")}
             | {("/crm/cobros", ""), ("/crm/proyectos", "move"), ("/crm/proyectos", "task"), ("/crm/facturas/pdf/factura", ""), ("/crm/invitar/0", "issue"), ("pdf", "descarga"), ("contrato", "descarga"), ("borrador", "descarga"), ("facturas · abono", "descarga")} <= todo, sorted(todo))
        suyo, sobra = set().union(*ve(carlos, suya).values()), ve(carlos, ajena)
        b.igual("A Carlos, en la suya, lo mismo salvo lo que es solo del propietario", sorted(todo - suyo), [])
        b.ok("y en la de Laura, nada: ni en las listas ni en su ficha hay un botón que no pueda usar", not sobra, sobra)
        b.sin("La ficha fiscal ajena tampoco se lo anuncia", principal(carlos.get("/facturas/" + ajena.q(0)).text), "Preparar datos", "Guardar preparación", "Revisar empresa")
        b.ok("En Cobros, «Registrar factura externa» sale en lo suyo y no en lo de Laura", (lambda t: [len(re.findall(rf"id='{x.q(2)}'>(?:(?!</article>).)*Registrar factura externa", t, re.S)) for x in (suya, ajena)])(carlos.get("/cobros").text) == [1, 0])

        # ── lecturas y descargas ──
        for ruta, casos in LECTURAS.items():
            for nombre, basta_ver, ruta_de in casos:
                b.igual(f"GET {ruta[4:]}: {nombre} se abre en lo suyo y en lo ajeno {'también, porque lo ve' if basta_ver else 'no'}", [carlos.get(ruta_de(x)).status for x in (suya, ajena)], [200, 200 if basta_ver else 404])
        fuera = {}
        for tipo in ("clientes", "oportunidades", "presupuestos", "tareas", "proyectos", "facturas", "recibos", "historico"):
            r = carlos.get(f"/datos/exportar/archivo?tipo={tipo}&formato=csv")
            if r.status == 200 and "Ajena" in r.raw.decode("utf-8-sig"):
                fuera[tipo] = r.status
        r = carlos.get("/facturas.csv")
        b.ok("Las exportaciones llevan lo suyo y nada de Laura", not fuera and r.status == 200 and suya.q(5) in r.text and ajena.q(5) not in r.text, fuera or r.status)

        # ── lo que se crea ──
        nuevo = int(carlos.post("/guardar", dict(op="alta", name="Lead nuevo")).location.split("/")[-1])
        b.igual("Con «Leads · Crear» solo en lo suyo, el lead que crea queda a su nombre", c.ficha(nuevo)["assigned"], YO)
        importar(c, "carlos", "clientes", "leads.csv", ["Nombre;Fase", "Lead importado;Lead"])
        b.igual("como el que importa", [x["assigned"] for x in c.estado()["contacts"] if x["name"] == "Lead importado"], [YO])

        def crea(**d):
            """Quién lleva el proyecto que acaba de crear Carlos."""
            clave = carlos.post("/proyectos", dict(d, op="create", key="", rev=0, title="Interno")).location.split("open=")[-1]
            return c.estado()["dashboard"]["projects"][clave]["assigned"]

        b.igual("y el proyecto, también", crea(), YO)
        b.igual("salvo que se lo asigne a otra persona, porque puede asignar los suyos", crea(assigned=OTRA), OTRA)

        # ── el conector actúa como él ──
        s = (RAIZ / "src/mcp/tools.rs").read_text(encoding="utf-8")
        escriben = set(re.findall(r'"(\w+)"', re.search(r"let read = !matches!\(.*?Some\((.*?)\)\n        \);", s, re.S)[1]))
        sesion = lambda x, t: dict(id_contacto=x.id, id_seguimiento=x.tarea(t)["reference"], revision=0)
        ultimo = lambda x: len(x.ficha()["quotes"]) - 1  # en lo suyo, el borrador que acaba de crear
        usos = {
            "nota": lambda x: dict(id=x.id, text="Por el conector"), "tarea": lambda x: dict(id=x.id, text="Por el conector", date=dia(2)), "desde_catalogo": lambda x: dict(id=x.id, product=1, qty=1),
            "presupuesto": lambda x: dict(id=x.id, text="Por el conector", qty=1, price="10", rate=21), "linea": lambda x: dict(id=x.id, index=ultimo(x), text="Otro", qty=1, price="5", rate=21),
            "linea_catalogo": lambda x: dict(id=x.id, index=ultimo(x), product=1, qty=1), "condiciones": lambda x: dict(id=x.id, index=ultimo(x), text="Pago a 30 días"),
            "reprogramar_seguimiento": lambda x: dict(sesion(x, "Tarea 0"), tipo="Seguimiento", fecha=dia(6), hora="", duracion="", ubicacion="", aviso="auto"), "cancelar_seguimiento": lambda x: dict(sesion(x, "Tarea 3"), confirmar=True),
            "mover_proyecto": lambda x: dict(id=x.q(0), revision=int(x.rev()), columna=1), "agregar_tarea_proyecto": lambda x: dict(id=x.q(0), revision=int(x.rev()), texto="Por el conector"),
        }
        b.igual("Todas las herramientas del conector que escriben están clasificadas", sorted(escriben ^ (set(usos) | {"alta", "ejecutar_agente", "equipo_preparar_cambio"})), [])
        clave, r = c.clave_mcp("carlos", "Claude de Carlos", ["contacts", "tasks", "projects", "create", "project_edit", "reschedule", "cancel_task", "follow", "draft"])
        coladas, rotas = [], []
        for nombre, args in usos.items():
            for x, lista, espera in ((ajena, coladas, False), (suya, rotas, True)):
                antes = foto(c)
                ok, r = autoriza(c, clave, "carlos", nombre, **args(x))
                if ok != espera or (foto(c) != antes) != espera:
                    lista.append((nombre, ok, str(r)[:200]))
        b.ok("El conector de Carlos no cambia nada de Laura", not coladas, coladas)
        b.ok("y sí lo de Carlos", not rotas, rotas)

        # ── y el asistente no le propone lo que no puede confirmar ──
        c.revision.ia.cierra()
        operario = Operario(c)
        conecta(c, "openai")

        def propuesta(accion, x):
            operario.contesta["openai"] = {"text": json.dumps(dict(tipo="propuesta", respuesta="Preparado.", accion=accion, id=x.id, texto="Texto", fecha=dia(2), asunto="Asunto"))}
            carlos.post("/chat", {"id": 0, "q": f"Prepara una {accion} para {x.nombre}"})
            return "Preparado." in (pagina := carlos.get("/chat").text), {op for _, op in ofrecido(pagina, x)}

        b.igual("Una nota o una tarea que propone el asistente salen para confirmar en lo suyo", [propuesta(x, suya) for x in ("nota", "tarea")], [(True, {"nota"}), (True, {"tarea"})])
        b.igual("y no en lo de Laura", [propuesta(x, ajena) for x in ("nota", "tarea")], [(True, set())] * 2)
        operario.cierra()

        # ── cada operación de cada formulario ──
        barre(b, c, carlos, suya, ajena)
        firma = lambda cli, x: cli.post("/guardar", dict(op="firmar", id=x.id, index=0, status=x.huella(), name="Nombre Prueba", stage="acepto"))
        b.igual("La firma presencial se registra en su contrato y no en el de Laura", [firma(carlos, ajena).status, firma(carlos, suya).status], [400, 303])

    with Empresa() as c:
        ana, carlos = c.como("ana"), c.como("carlos")
        suya, ajena = Cliente(c, YO, "Propia"), Cliente(c, OTRA, "Ajena")

        # ── un permiso sin alcance no abre la puerta de otro ──
        def con(*campos):
            personales(c, "ana", "carlos", [("p.leads.ver", "5"), ("p.contactos.ver", "5"), ("p.contactos.editar", "0"), ("p.leads.editar", "0"), *campos])

        proyecto = lambda **d: carlos.post("/proyectos", dict(d, key=ajena.q(0), rev=ajena.rev())).status
        viva = lambda: sin_congelar(carlos.get("/proyectos?open=" + ajena.q(0)).text)
        ofrece = lambda t: ({op for _, op in ofrecido(t, ajena)}, "name=task>" in t, bool(re.search(r"<button name=toggle value=0 aria-pressed='\w+' >", t)))
        con(("p.proyectos.ver", "5"), ("p.proyectos.editar", "0"), ("p.proyectos.archivar", "5"), ("p.tareas.crear", "0"), ("p.tareas.editar", "0"))
        b.igual("A quien archiva proyectos y no los edita, la ficha le deja solo eso", ofrece(viva()), ({"archive"}, False, False))
        con(("p.proyectos.ver", "5"), ("p.proyectos.editar", "0"), ("p.tareas.crear", "5"), ("p.tareas.editar", "5"))
        b.igual("y a quien lleva las tareas, añadirlas y completarlas", ofrece(viva()), ({"task"}, True, True))
        fase = lambda: (lambda p: (p["phase"], p["due"]))(c.estado()["dashboard"]["projects"][ajena.q(0)])
        antes = fase()
        b.igual("Quien no edita proyectos pero sí sus tareas las añade y las completa en los que ve", [proyecto(op="task", task="Otra"), proyecto(op="task", toggle=0)], [303, 303])
        b.igual("y no mueve el proyecto de paso", ([proyecto(op="", task="Otra", phase=2, due=dia(3)), proyecto(op="", phase=2)], fase()), ([403, 403], antes))
        con(("p.proyectos.ver", "5"), ("p.proyectos.editar", "5"), ("p.proyectos.asignar", "1"))
        asignado = lambda: c.estado()["dashboard"]["projects"][ajena.q(0)]["assigned"]
        b.igual("Editar los proyectos de todos no da para reasignarlos si «Asignar» solo llega a los suyos", (proyecto(op="edit", title="Obra", assigned=YO), asignado()), (403, ""))
        b.ok("ni se le ofrece", "name=assigned" not in carlos.get("/proyectos?open=" + ajena.q(0)).text and "name=assigned" in ana.get("/proyectos?open=" + ajena.q(0)).text)
        b.igual("aunque sí para editarlos", (proyecto(op="edit", title="Obra"), asignado()), (303, ""))
        cobro = lambda **d: carlos.post("/mando", dict(d, op="payment", key=ajena.q(3), value=f"S-{ajena.id}-3"))
        finanzas = [("p.facturacion.ver", "5"), ("p.cobros.ver", "5"), ("p.cobros.importes", "5"), ("p.vencimientos.ver", "5"), ("p.vencimientos.editar", "5")]
        con(*finanzas)
        factura = lambda: (lambda i: (i["payment"], i["due"]))(c.estado()["dashboard"]["invoices"][ajena.q(3)])
        b.igual("Quien solo lleva los vencimientos los cambia en las facturas cuyos cobros ve", (cobro(payment="Sin verificar", due=dia(7)).status, factura()[1]), (303, dia(7)))
        b.igual("y no el estado de cobro", (cobro(payment="Cobrada", due=dia(7)).status, factura()[1]), (400, dia(7)))
        campos = (re.search(rf"name=key value='{ajena.q(3)}'>(?:(?!</form>).)*", carlos.get("/cobros").text.split("id=facturas>")[-1], re.S) or [""])[0]
        b.ok("En Cobros se le ofrece justo eso", "<input name=due type=date" in campos and "<select name=payment>" not in campos, campos)
        ana.post("/guardar", dict(op="producto", text="Servicio", price="10", rate=21))
        con(("p.catalogo.ver", "5"), ("p.catalogo.archivar", "5"))
        activa = lambda: carlos.post("/guardar", dict(op="activar", id=0, product=1)).status
        b.igual("Quien archiva productos no los reactiva sin «Restaurar»", [activa(), activa()], [303, 400])

        # ── lo que no se ve no existe ──
        rol = rol_corto(c)
        personales(c, "ana", "carlos")
        guardar_rol(c, "ana", rol, "Ve todo, actúa en lo suyo", alcance={f"{x}.{m}": 1 for m, si in k.con_alcance.items() if si for x in "vwi"})
        b.igual("Con «Ver» también solo en lo suyo, nada de lo ajeno se abre por su dirección", {nombre: carlos.get(ruta_de(ajena)).status for casos in LECTURAS.values() for nombre, _, ruta_de in casos if carlos.get(ruta_de(ajena)).status not in (403, 404)}, {})
        igual = lambda r, s: (r.status, visible(r.text).replace(ajena.q(2)[:6], "").replace("P-9999", "")) == (s.status, visible(s.text).replace("P-9999", "").replace(ajena.q(2)[:6], ""))
        otra = lambda q: "P-9999" + q[6:]
        delata = []
        for n in (2, 3, 4, 5, 7):
            for nombre, ruta, datos in (
                ("registrar una factura", "/mando", dict(op="invoice", value="X-1", date=dia(0))), ("cambiar un cobro", "/mando", dict(op="payment", value=f"S-{ajena.id}-{n}", payment="Pendiente", due=dia(9))),
                ("retirar una factura", "/mando", dict(op="undo", value=f"S-{ajena.id}-{n}", confirm="yes")), ("anotar un cobro", "/cobros", dict(op="pay", reference=f"F-{ajena.id}-{n}", rev=0, amount="1", note="x")),
                *((f"ficha fiscal, {op}", "/facturas/", dict(op=op, rev="x")) for op in ("draft", "register", "credit")),
            ):
                pide = lambda q: carlos.post(ruta + (q if ruta.endswith("/") else ""), dict(datos, key=q))
                if not igual(pide(ajena.q(n)), pide(otra(ajena.q(n)))):
                    delata.append((nombre, n, pide(ajena.q(n)).status, pide(otra(ajena.q(n))).status))
        b.ok("Y al escribir, una factura ajena contesta igual que una que no existe, en cualquier estado", not delata, delata)
        personales(c, "ana", "carlos", [("p.facturacion.editar", "0")])
        fiscal = [carlos.post("/facturas/" + q, dict(op="draft", rev="x")).status for q in (ajena.q(4), ajena.q(0), otra(ajena.q(4)))]
        b.igual("también a quien le falta el permiso: no averigua si ya está preparada", fiscal, [404] * 3)
        personales(c, "ana", "carlos")
        t = re.search(r"Agentes y correo.*?</article>", carlos.get("").text, re.S)[0]
        b.ok("El centro de mando le enseña el correo de sus fichas y no el de las demás", suya.correo in t and ajena.correo not in t, visible(t))

        # ── y a quien solo consulta no se le ofrece nada ──
        personales(c, "ana", "nora", [(f"p.{m}.ver", "5") for m in ("facturacion", "rectificativas", "cobros", "vencimientos", "documentos", "revision")] + [("p.facturacion.importes", "5"), ("p.cobros.importes", "5")])
        nora = c.como("nora")
        vistas = {x: nora.get(x) for x in ["/cobros", "/agenda", "/tablero", "/proyectos", "/contactos", f"/f/{ajena.id}", "/proyectos?open=" + ajena.q(0)] + ["/facturas/" + ajena.q(n) for n in (0, 2, 3, 4, 5, 6, 7)]}
        sobra = {x: y for x, r in vistas.items() if (y := ofrecido(sin_congelar(r.text), ajena))}
        b.ok("Quien solo tiene «Ver» abre las pantallas de facturación y las fichas, y no se le ofrece ningún cambio ni descarga", all(r.status == 200 for r in vistas.values()) and not sobra, sobra or {x: r.status for x, r in vistas.items()})
        b.ok("ni con palabras", not any(t in principal(r.text) for r in vistas.values() for t in ("Registrar factura", "Guardar preparación", "Preparar datos", "Archivar PDF", "Descargar PDF", "Registrar abono", "Nuevo lead", "Emitir en la AEAT")))
        b.contiene("pero sigue leyendo la ficha fiscal entera", principal(vistas["/facturas/" + ajena.q(7)].text), "Factura registrada", "Datos fiscales", "12345678Z", "Abono total", "PDF de factura")

    with Empresa() as c:
        javi = c.como("javi")
        t = javi.get("/f/2").text
        fases = re.search(r"name=stage>(.*?)</select>", t, re.S)[1]
        b.ok("Atención al cliente, que ni archiva fichas ni cancela seguimientos, no los tiene en la ficha", "Reprogramar ·" in t and "Cancelar actividad" not in t and "Oportunidad" in fases and "Archivado" not in fases, fases)
