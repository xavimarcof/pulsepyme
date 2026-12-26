"""Bloque 14 · Registro de actividad: qué se anota, con qué datos, quién lo ve, que no
guarda secretos y que no se puede alterar sin que se note."""
from marco import *
from crm import Asistente

REG = EQ + "/registro"
CAMPOS = ("seq", "at", "actor", "origin", "action", "target", "before", "after", "result", "prev", "hash")


def sello(e):
    """El mismo cálculo que hace el servidor para encadenar un apunte."""
    cuerpo = "\x1f".join([e["prev"], str(e["seq"]), str(e["at"]), e["actor"], e["origin"], e["action"], e["target"], e["before"], e["after"], e["result"]])
    return hashlib.sha256(cuerpo.encode()).hexdigest()


def ejecutar(b):
    with Empresa() as c:
        ana, bruno, carlos = c.como("ana"), c.como("bruno"), c.como("carlos")
        A, B = OWNER, login("bruno")
        inicio = len(c.registro())
        desde = time.time() - 5

        # ── quién lo ve ──
        r = ana.get(REG)
        b.ok("La propietaria abre el registro de actividad", r.status == 200 and "Comprobar integridad" in r.text, r.status)
        b.ok("El administrador también lo ve", bruno.get(REG).status == 200)
        vistos = {k: (c.como(k).get(REG).status, c.como(k).get(REG + "?formato=csv").status) for k in ("carla", "carlos", "fede", "gema", "hugo", "ines", "javi", "marta", "nora", "oscar")}
        b.ok("Ningún otro perfil de serie puede abrirlo ni descargarlo", all(v == (403, 403) for v in vistos.values()), vistos)
        b.ok("No aparece en el menú ni en los ajustes de quien no lo puede ver", "registro" not in carlos.get("/ajustes").text.lower() or "/ajustes/equipo/registro" not in carlos.get("/ajustes").text)

        # ── cada operación deja su apunte ──
        r = ana.post(US, dict(op="crear", login="rita.soler@demo.example", nombre="Rita", apellidos="Soler", cargo="Comercial", rol="comercial", modo="invitar"))
        enlace = enlace_invitacion(seguir(c, r))
        rita = c.usuario("rita.soler@demo.example")["id"]
        alta, inv = ultimo(c, "usuario_crear"), ultimo(c, "invitacion_crear")
        b.ok("Dar de alta a una persona queda anotado con quién, a quién y con qué rol", bool(alta) and alta["actor"] == A and "Rita Soler" in alta["target"] and "Comercial" in alta["after"] and alta["origin"] == "interfaz" and alta["result"] == "correcto", alta)
        b.ok("La invitación queda anotada, sin el enlace", bool(inv) and "Rita Soler" in inv["target"] and (not enlace or enlace.rsplit("/", 1)[-1] not in json.dumps(inv)), inv)

        r = ana.post(US, dict(op="rol", id=c.ids["javi"], rol="solo-lectura"))
        e = ultimo(c, "usuario_rol")
        b.ok("Un cambio de rol anota el rol anterior y el nuevo", r.status == 303 and bool(e) and "Javi Roca" in e["target"] and "Atención al cliente" in e["before"] and "Solo lectura" in e["after"], e)
        b.ok("y la lista de permisos antes y después del cambio", bool(e) and len(e["before"]) > 60 and len(e["after"]) > 30 and e["before"] != e["after"], e and (len(e["before"]), len(e["after"])))

        personales(c, "ana", "marta", [("p.contactos.exportar", "5"), ("p.leads.crear", "0")])
        e = ultimo(c, "usuario_permisos")
        b.ok("Un ajuste personal de permisos anota lo concedido y lo denegado", bool(e) and "Marta Sanz" in e["target"] and e["before"] != e["after"] and "Exportar" in e["after"], e)

        r1 = ana.post(US, dict(op="suspender", id=c.ids["laura"]))
        s = ultimo(c, "usuario_suspender")
        r2 = ana.post(US, dict(op="reactivar", id=c.ids["laura"]))
        t = ultimo(c, "usuario_reactivar")
        b.ok("Suspender y reactivar quedan anotados con el estado anterior y el nuevo", (r1.status, r2.status) == (303, 303) and bool(s) and bool(t) and "Laura Gil" in s["target"] and s["before"] != s["after"] and t["before"] != t["after"], (s, t))

        r = ana.post(US, dict(op="reasignar", id=c.ids["laura"], destino=c.ids["carlos"], tipo="leads"))
        e = ultimo(c, "registros_reasignados")
        b.ok("Una reasignación anota de quién, a quién y cuántos registros", r.status == 303 and bool(e) and "Laura Gil" in e["target"] and re.fullmatch(r"1 registro|\d+ registros", e["after"]), e)

        r = ana.post(US, dict(op="revocar", id=invitacion(c, rita)["id"]))
        e = ultimo(c, "invitacion_revocar")
        b.ok("Revocar una invitación queda anotado", r.status == 303 and bool(e) and "Rita Soler" in e["target"], e)

        r = ana.post(US, dict(op="sesiones", id=c.ids["carlos"]))
        e = ultimo(c, "sesiones_cerrar")
        b.ok("Cerrar las sesiones de alguien queda anotado", r.status == 303 and bool(e) and "Carlos Mora" in e["target"], (r.status, e))

        # ── los intentos denegados también ──
        r = bruno.post(US, dict(op="rol", id=c.ids["ana"], rol="comercial"))
        e = ultimo(c, "rol", actor=B) or ultimo(c, "usuario_rol", actor=B)
        b.ok("Un intento rechazado (el administrador quiere degradar a la propietaria) queda anotado como denegado y sin efecto",
             r.status == 403 and bool(e) and e["result"].startswith("denegado") and c.usuario("ana")["role"] == "propietario", (r.status, e))
        c.entrar(login("carlos"))  # se le acaban de cerrar las sesiones
        r = carlos.post(US, dict(op="suspender", id=c.ids["laura"]))
        e = ultimo(c, "acceso_denegado", actor=login("carlos"))
        b.ok("Intentar una operación de administración sin permiso queda anotado como acceso denegado, con la ruta",
             r.status == 403 and bool(e) and e["target"].endswith("/ajustes/equipo/usuarios") and e["result"].startswith("denegado") and c.usuario("laura")["status"] == "pending", (r.status, e, c.usuario("laura")["status"]))
        antes = len(c.registro())
        b.ok("Las lecturas denegadas (abrir una pantalla sin permiso) se rechazan sin llenar el registro", carlos.get(EQ).status == 403 and len(c.registro()) == antes)

        # ── exportaciones y descargas ──
        r = ana.get("/datos/exportar/archivo?tipo=clientes&formato=csv")
        e = ultimo(c, "exportacion") or ultimo(c, "exportar")
        b.ok("Una exportación de datos queda anotada con quién y qué", r.status == 200 and bool(e) and e["actor"] == A, (r.status, e))
        a = Asistente(c, A)
        a.hasta_revisar("clientes", "Reservado Pérez.csv", raw="Nombre;Correo electrónico\r\nPersona Importada;importada@prueba.example\r\n".encode())
        lote = a.confirmar().path.split("?")[0]
        e = ultimo(c, "importacion")
        b.ok("Una importación queda anotada con quién, qué y cuántos", bool(e) and (e["actor"], e["origin"], e["target"], e["after"]) == (A, "interfaz", "Clientes y contactos", "N.º 1 · 1 creado, 0 actualizados"), e)
        r = ana.post(lote + "/deshacer", {"confirmo": "1"})
        e = ultimo(c, "importacion")
        b.ok("y deshacerla también", r.status == 303 and bool(e) and (e["actor"], e["target"], e["after"]) == (A, "Clientes y contactos", "N.º 1 · deshecha · 1 eliminados, 0 restaurados, 0 conservados"), e)
        b.sin("sin el nombre del archivo ni los datos que traía", json.dumps(c.registro(), ensure_ascii=False), "Reservado", "Persona Importada", "importada@prueba")
        r = ana.get(REG + "?formato=csv")
        cabecera, filas = leer_csv(r.raw) if r.status == 200 else ([], [])
        e = ultimo(c, "registro_exportar")
        b.ok("El registro se descarga en CSV con sus nueve columnas", r.status == 200 and cabecera == ["Fecha", "Responsable", "Origen", "Acción", "Afectado", "Antes", "Después", "Resultado", "Número"] and len(filas) >= len(c.registro()) - 1, cabecera)
        b.ok("y la propia descarga queda anotada", bool(e) and e["actor"] == A, e)

        # ── origen: asistente ──
        _, _, sid, _ = c.preguntar("ana", "Suspende a Nora")
        e = ultimo(c, "solicitud_preparar")
        b.ok("Una propuesta preparada con el asistente queda anotada con origen «IA»", bool(sid) and bool(e) and e["origin"] == "ia" and e["actor"] == A, e)
        r = ana.post(US, dict(op="aprobar", id=sid, codigo=c.codigo()))
        e = ultimo(c, "usuario_suspender")
        b.ok("y al aprobarla, el cambio aplicado conserva el origen «IA» y quién lo aprobó", r.status == 303 and bool(e) and "Nora Díaz" in e["target"] and e["origin"] == "ia" and e["actor"] == A, (r.status, e))

        # ── forma de cada apunte ──
        todo = c.registro()
        nuevos = todo[inicio:]
        b.ok("Las operaciones de este bloque han dejado apuntes", len(nuevos) >= 14, len(nuevos))
        b.ok("Cada apunte lleva fecha, responsable, origen, acción, afectado, antes, después y resultado", all(all(k in e for k in CAMPOS) and e["actor"] and e["action"] and e["result"] for e in todo), [e for e in todo if not all(k in e for k in CAMPOS)][:1])
        b.ok("La fecha de cada apunte nuevo es la del momento en que ocurrió", all(desde <= e["at"] <= time.time() + c.real + 5 for e in nuevos), [e["at"] for e in nuevos][:3])
        b.ok("El origen es siempre uno de los previstos", {e["origin"] for e in todo} <= {"interfaz", "ia", "mcp", "automatizacion", "sistema"}, {e["origin"] for e in todo})

        # ── encadenado ──
        b.ok("Los apuntes van numerados sin saltos", [e["seq"] for e in todo] == list(range(1, len(todo) + 1)))
        b.ok("Cada apunte lleva la huella del anterior", all(e["prev"] == (todo[i - 1]["hash"] if i else "") for i, e in enumerate(todo)))
        b.ok("y su propia huella es el SHA-256 de su contenido y de la huella anterior", all(e["hash"] == sello(e) for e in todo), next((e["seq"] for e in todo if e["hash"] != sello(e)), None))
        b.contiene("«Comprobar integridad» recorre la cadena completa", ana.get(REG + "?verificar=1"), "Registro íntegro", f"{len(c.registro())} apuntes")

        # ── búsqueda y filtros ──
        r = ana.get(REG + "?q=rita")
        b.ok("Se puede buscar por persona", r.status == 200 and "Rita Soler" in r.text and "Javi Roca" not in principal(r.text))
        r = ana.get(REG + "?origen=ia")
        b.ok("y filtrar por origen", r.status == 200 and "Nora Díaz" in r.text and "Rita Soler" not in principal(r.text))

        # ── no guarda secretos ──
        texto = json.dumps(todo, ensure_ascii=False)
        token = enlace.rsplit("/", 1)[-1] if enlace else ""
        b.ok("El registro no contiene el enlace de invitación", bool(token) and token not in texto)
        b.ok("ni semillas del segundo factor, códigos de verificación o cookies de sesión",
             not any(s in texto for s in c.seeds.values()) and not any(v.split("=", 1)[-1] in texto for v in c.sessions.values() if v), "")
        b.ok("ni el teléfono o el correo de contacto de las personas (solo nombre e identidad)", "600 " not in texto and "telefono" not in texto.lower())
        b.ok("El enlace de invitación no está en claro en ningún archivo de datos (solo su huella)", not en_disco(c, token) if token else False, en_disco(c, token) if token else "sin enlace")

        # ── no se puede modificar ──
        intentos = [ana.post(REG, dict(seq=1, accion="borrar")).status, ana.post(REG + "/1", dict(op="borrar")).status,
                    ana.post(US, dict(op="registro_borrar", id=1)).status, ana.post(US, dict(op="registro_editar", id=1, after="x")).status,
                    c.req("DELETE", REG, who=OWNER).status]
        b.ok("No existe ninguna operación para editar o borrar apuntes, ni siquiera para la propietaria", all(s in (400, 403, 404, 405) for s in intentos) and c.registro()[: len(todo)] == todo, intentos)
        despues = c.registro()
        b.ok("El registro solo crece: los apuntes anteriores siguen idénticos tras seguir trabajando", despues[: len(todo)] == todo and len(despues) >= len(todo))

        # ── sobrevive a un reinicio ──
        c.reiniciar()
        b.ok("Tras reiniciar el servicio, el registro sigue entero y verifica", c.entrar(OWNER) and c.registro()[: len(todo)] == todo and "Registro íntegro" in ana.get(REG + "?verificar=1").text)
