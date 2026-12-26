"""Bloque 13 · Facturación de principio a fin, la batería de importación y la copia de seguridad,
íntegra y alterada."""
from marco import *
from demo import PERFILES

IMPORTACION = RAIZ / "tests/importacion.py"
hoy = lambda: time.strftime("%Y-%m-%d")
# Lo que se compara de cada persona del directorio entre una copia y su restauración.
persona = lambda u: (u["id"], u["login"], u["name"], u["surname"], u["role"], u["status"], json.dumps(u["custom"], sort_keys=True), json.dumps(u["fields"], sort_keys=True))


def lanzar(guion, *args, **entorno):
    """Ejecuta otra batería del repositorio con el mismo binario. Devuelve (código, salida)."""
    env = dict(os.environ, BIN=BIN, **entorno)
    r = subprocess.run([sys.executable, str(guion), *args], env=env, capture_output=True, text=True, timeout=900)
    return r.returncode, (r.stdout + r.stderr).strip()


def restaurar(datos):
    """Restaura una copia en un directorio vacío. Devuelve (instancia sin arrancar, proceso de `restore`)."""
    n = Empresa(vacia=True)
    n.setup = ""  # nadie ha pedido un enlace en el servidor: solo están los de la copia
    r = subprocess.run([n.exe, "restore"], input=datos, cwd=n.dir, env=n.env(), capture_output=True, timeout=120)
    return n, r


def ejecutar(b):
    facturacion(b)
    importacion(b)
    copias(b)


# ───────────────────────────── facturación ─────────────────────────────
def facturacion(b):
    k = Catalogo()
    with Empresa() as c:
        ana, fede, carlos = c.como("ana"), c.como("fede"), c.como("carlos")
        F = login("fede")
        rev = lambda cli, ficha: (re.search(r"name=rev value='([^']*)'", cli.get(ficha).text) or [None, ""])[1]
        diario = lambda: c.estado()["dashboard"]["audit"]

        # Facturación (rol de serie): borrador → registrar → cobro → corrección → rectificativa
        ficha = "/facturas/P-0008-001"
        r = fede.get(ficha)
        b.ok("Facturación abre la ficha fiscal de un presupuesto aceptado sin facturar", r.status == 200 and "value=draft" in r.text, r.status)
        r = fede.post(ficha, dict(rev=rev(fede, ficha), op="draft", name="Campos Asesores S.L.", tax="12345678Z", address="Calle Mayor 8, 46001 Valencia", operation=hoy(), withheld="0"))
        b.ok("Prepara el borrador fiscal", r.status == 303 and "1.089,00 €" in fede.get(ficha).text and "Campos Asesores S.L." in fede.get(ficha).text, (r.status, resumen(r)))
        registro_f = lambda **kw: dict(dict(rev=rev(fede, ficha), op="register", reference="F-2026-016", date=hoy(), due=dia(30), amount="1089", confirm="yes"), **kw)
        r1, r2 = fede.post(ficha, registro_f(amount="1090")), fede.post(ficha, registro_f(reference="F-2026-015"))
        b.ok("No se registra con un importe que no cuadra ni con un número de factura repetido", r1.status == 400 and r2.status == 400 and "F-2026-016" not in fede.get("/cobros").text, (r1.status, r2.status))
        r = fede.post(ficha, registro_f())
        b.ok("Registra la factura", r.status == 303 and "F-2026-016" in fede.get("/cobros").text and "F-2026-016" in fede.get(ficha).text, (r.status, resumen(r)))
        b.ok("Registrar dos veces la misma factura se rechaza", fede.post(ficha, registro_f()).status == 400)
        b.ok("La operación queda en el diario a nombre de quien la hizo", any(F in x and "F-2026-016" in x for x in diario()), diario()[:3])
        cobro = dict(key="P-0008-001", reference="F-2026-016", rev=0, amount="300", note="Transferencia parcial", op="pay")
        r = fede.post("/cobros", cobro)
        b.ok("Anota un cobro parcial y el saldo baja", r.status == 303 and "Saldo 789,00 €" in fede.get(ficha).text, (r.status, resumen(r)))
        b.ok("El mismo cobro enviado dos veces no se duplica (409)", fede.post("/cobros", cobro).status == 409 and "Saldo 789,00 €" in fede.get(ficha).text)
        r = fede.post("/cobros", dict(cobro, rev=1, op="correct"))
        b.ok("Corrige (anula) el cobro y el saldo vuelve al total", r.status == 303 and "Saldo 1.089,00 €" in fede.get(ficha).text, (r.status, resumen(r)))
        abono = lambda cli=fede: dict(rev=rev(cli, ficha), op="credit", reference="R-2026-001", reason="Abono por error en el concepto", amount="1089", date=hoy(), confirm="yes")
        r = fede.post(ficha, abono())
        csv = fede.get("/facturas.csv")
        b.ok("Emite la factura rectificativa y el saldo queda a cero", r.status == 303 and "Saldo 0,00 €" in fede.get(ficha).text and "R-2026-001" in fede.get(ficha).text, (r.status, resumen(r)))
        b.ok("La rectificativa sale en el CSV fiscal con importes negativos", csv.status == 200 and '"R-2026-001"' in csv.text and "-1089,00" in csv.text and '"F-2026-016"' in csv.text, csv.text[-300:])
        b.ok("No se puede rectificar dos veces", fede.post(ficha, abono()).status in (400, 409))
        r = fede.post("/guardar", dict(op="alta", name="Lead indebido", email="indebido@cliente.example"))
        b.ok("Facturación sigue sin poder tocar usuarios ni dar de alta leads", fede.get(EQ).status == 403 and r.status in (400, 403) and not any(x["name"] == "Lead indebido" for x in c.estado()["contacts"]), (fede.get(EQ).status, r.status, resumen(r)))

        # La propietaria: registro rápido desde el centro de mando y ciclo fiscal completo
        r = ana.post("/guardar", dict(op="estado", id=3, index=0, status="Aceptado"))
        factura = dict(op="invoice", key="P-0003-001", value="F-2026-017", date=hoy())
        r1 = ana.post("/mando", factura)
        b.ok("La propietaria registra una factura desde el centro de mando", r.status == 303 and r1.status == 303 and "F-2026-017" in ana.get("/cobros").text, (r.status, r1.status, resumen(r1)))
        b.ok("No admite la misma factura dos veces", ana.post("/mando", factura).status == 400)
        r = ana.post("/mando", dict(op="undo", value="F-2026-017", key="P-0003-001", confirm="yes"))
        b.ok("Puede deshacer el registro", r.status == 303 and "F-2026-017" not in ana.get("/cobros").text, r.status)
        r = ana.post("/mando", factura)
        r1 = ana.post("/mando", dict(op="payment", key="P-0003-001", value="F-2026-017", payment="Cobrada"))
        b.ok("La vuelve a registrar y la marca como cobrada", r.status == 303 and r1.status == 303 and "Cobrada" in principal(ana.get("/cobros").text), (r.status, r1.status))
        ficha2 = "/facturas/P-0010-001"
        ana.post("/guardar", dict(op="estado", id=10, index=0, status="Aceptado"))
        pasos = [ana.post(ficha2, dict(rev=rev(ana, ficha2), op="draft", name="Rey Fisioterapia S.L.", tax="12345678Z", address="Avenida del Puerto 3, 46021 Valencia", operation=hoy(), withheld="0")).status]
        pasos.append(ana.post(ficha2, dict(rev=rev(ana, ficha2), op="register", reference="F-2026-018", date=hoy(), due=dia(30), amount="786,5", confirm="yes")).status)
        pasos.append(ana.post("/cobros", dict(key="P-0010-001", reference="F-2026-018", rev=0, amount="786,50", note="Transferencia", op="pay")).status)
        b.ok("La propietaria hace el ciclo fiscal completo: borrador, registro y cobro total", pasos == [303, 303, 303] and "Saldo 0,00 €" in ana.get(ficha2).text, (pasos, resumen(ana.get(ficha2))[-200:]))
        r = ana.post(ficha2, dict(rev=rev(ana, ficha2), op="credit", reference="R-2026-002", reason="Devolución", amount="786,5", date=hoy(), confirm="yes"))
        b.ok("Con la factura cobrada no deja emitir la rectificativa hasta corregir el cobro", r.status == 400 and "R-2026-002" not in ana.get("/facturas.csv").text, r.status)
        r1 = ana.post("/cobros", dict(key="P-0010-001", reference="F-2026-018", rev=1, amount="786,50", note="Transferencia", op="correct"))
        r = ana.post(ficha2, dict(rev=rev(ana, ficha2), op="credit", reference="R-2026-002", reason="Devolución", amount="786,5", date=hoy(), confirm="yes"))
        b.ok("Corregido el cobro, emite la rectificativa", r1.status == 303 and r.status == 303 and '"R-2026-002"' in ana.get("/facturas.csv").text, (r1.status, r.status, resumen(r)))

        # Quién puede y quién no, según su perfil
        r = [carlos.get("/facturas/P-0001-001").status, carlos.post("/facturas/P-0001-001", dict(rev="x", op="draft", name="X", tax="12345678Z", address="X", operation=hoy(), withheld="0")).status,
             carlos.post("/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=1, amount="1", note="x", op="pay")).status, carlos.post("/mando", dict(op="invoice", key="P-0001-001", value="F-X", date=hoy())).status, carlos.get("/facturas.csv").status]
        b.igual("Un comercial sigue sin facturar ni cobrar, ni siquiera a sus propios clientes", r, [403] * 5)
        for who in ("gema", "carla", "hugo", "nora", "bruno"):
            cel = k.rol(c.usuario(who)["role"])
            tiene = lambda m, a: k.puede(cel, m, a)
            # Los envíos llevan una revisión caducada o una factura repetida: quien tiene permiso llega a la validación (400/409) y nada cambia.
            intentos = [(True, "/facturas/P-0001-001", dict(rev="caducada", op="draft", name="X", tax="12345678Z", address="X", operation=hoy(), withheld="0"), tiene("facturacion", "crear")),
                        (True, "/cobros", dict(key="P-0001-001", reference="F-2026-014", rev=99, amount="1", note="x", op="pay"), tiene("cobros", "crear")),
                        (True, "/mando", dict(op="invoice", key="P-0001-001", value="F-2026-014", date=hoy()), k.cumple(k.exige(True, "/mando"), cel) and tiene("facturacion", "aprobar")),
                        (False, "/cobros", None, k.cumple(k.exige(False, "/cobros"), cel)), (False, "/facturas.csv", None, k.cumple(k.exige(False, "/facturas.csv"), cel))]
            mal, previo = [], c.estado()["dashboard"]
            for post, ruta, datos, debe in intentos:
                r = c.como(who).post(ruta, datos) if post else c.como(who).get(ruta)
                if (r.status != 403) != debe or r.status == 303:
                    mal.append((ruta, r.status, debe))
            if c.estado()["dashboard"] != previo:
                mal.append("ha cambiado la facturación")
            b.ok(f"{PERFILES[who]}: facturas, cobros y centro de mando responden según su perfil", not mal, mal)
        b.contiene("El registro de actividad sigue íntegro tras operar la facturación", ana.get(EQ + "/registro?verificar=1"), "Registro íntegro")


# ───────────────────────────── importación ─────────────────────────────
def importacion(b):
    codigo, salida = lanzar(IMPORTACION)
    final = salida.splitlines()[-1] if salida else ""
    m = re.search(r"(\d+) de (\d+) pruebas correctas", final)
    fallan = re.findall(r"^FALLA\s+(\w+)", salida, re.M)
    if codigo != 0 and fallan and len(fallan) <= 3:
        # La batería de importación sube archivos grandes y es sensible a la carga de la máquina
        # (la propia página dice «Vuelve a intentarlo dentro de un momento»). Lo que falle se repite
        # una vez, aislado; si entonces pasa se anota, y si vuelve a fallar es un fallo.
        codigo2, salida2 = lanzar(IMPORTACION, *fallan)
        if codigo2 == 0:
            b.nota(f"Importación: {', '.join(fallan)} falló dentro de la batería completa y pasó al repetirla aislada ({salida2.splitlines()[-1]}).")
            codigo, fallan = 0, []
        else:
            salida += "\n— repetición aislada —\n" + salida2
    b.ok(f"La batería de importación y exportación pasa con este binario ({final or 'sin salida'})", codigo == 0 and bool(m) and int(m[2]) >= 40 and not fallan, salida[-700:])


# ───────────────────────────── copia de seguridad ─────────────────────────────
def copias(b):
    with Empresa() as c:
        ana = c.como("ana")
        C, L = login("carlos"), login("laura")
        c.como("carlos").get("/contactos")
        ana.post(US, dict(op="suspender", id=c.ids["laura"]))
        personales(c, "ana", "carlos", [("p.facturacion.ver", "1"), ("c.fiscal", "ocultar")])
        kc, _ = c.clave_mcp("ana", "Claude de Ana", ["metrics"])
        semillas = [s for s in c.seeds.values()]
        galletas = [x.split("=", 1)[1] for x in c.sessions.values()]
        datos = c.copia()
        lineas = datos.split(b"\n")
        cab = json.loads(lineas[0])
        apuntes = [i for i, l in enumerate(lineas) if l.startswith(b'{"seq"')]
        b.ok("La copia de seguridad incluye el directorio de la empresa y el registro de actividad", cab["version"] == 1 and len(cab["org"]["users"]) == 15 and cab["audit"] == len(apuntes) > 20, (cab["version"], cab["audit"], len(apuntes)))
        secretos = [s for s in semillas + galletas + [kc] if s]
        b.ok("La copia no lleva secretos: ni semillas del segundo factor, ni cookies de sesión, ni claves de conector", not [s for s in secretos if s.encode() in datos] and b"mos_" not in datos, len(secretos))
        tokens = [i.get("token") or i.get("link") for i in cab["org"]["invites"]]
        b.ok("De las invitaciones solo viaja la huella, no el enlace", not any(tokens) and b"/crm/unirse/" not in datos, tokens)

        def variante(nombre, alterada, motivo=None):
            n, r = restaurar(alterada)
            try:
                error = r.stderr.decode("utf-8", "replace").strip()
                bien = r.returncode != 0 and (motivo is None or motivo in error)
                b.ok(nombre, bien, (r.returncode, error[-160:]))
                if bien:
                    # ¿ha quedado algo restaurado? Si alguien arranca sobre ese directorio, debería estar vacío.
                    n.start()
                    e = n.estado()
                    if e["contacts"] or e.get("audit", 0) > 1 or len(e.get("org", {}).get("users", [])) > 1:
                        dejan.append(f"{nombre.split('(')[0].strip()} → {len(e['contacts'])} fichas, {len(e['org']['users'])} personas y {e['audit']} apuntes restaurados")
            finally:
                n.close()

        dejan = []
        cambia = lambda i, a, z: [l.replace(a, z, 1) if j == i else l for j, l in enumerate(lineas)]
        medio = apuntes[len(apuntes) // 2]
        variante("Una copia con un apunte del registro alterado (el actor) no se restaura", b"\n".join(cambia(medio, b'"actor":"' + OWNER.encode(), b'"actor":"' + login("bruno").encode())), "Registro de actividad alterado")
        suspension = next(i for i in apuntes if b'"action":"usuario_suspender"' in lineas[i])
        variante("Ni con el resultado de un apunte cambiado", b"\n".join(cambia(suspension, b'"result":"correcto"', b'"result":"denegado"')), "Registro de actividad alterado")
        variante("Ni con el destino de un apunte cambiado", b"\n".join(cambia(suspension, b'"target":"', b'"target":"Otra persona - ')), "Registro de actividad alterado")
        variante("Ni si falta un apunte de en medio", b"\n".join(l for j, l in enumerate(lineas) if j != medio), "Registro de actividad")
        sin = [l for j, l in enumerate(lineas) if j != medio]
        sin[0] = json.dumps(dict(cab, audit=cab["audit"] - 1), ensure_ascii=False, separators=(",", ":")).encode()
        variante("Ni si se quita un apunte de en medio ajustando el recuento de la cabecera", b"\n".join(sin), "Registro de actividad alterado")
        cruz = list(lineas)
        cruz[apuntes[3]], cruz[apuntes[4]] = cruz[apuntes[4]], cruz[apuntes[3]]
        variante("Ni con dos apuntes cambiados de orden", b"\n".join(cruz), "Registro de actividad alterado")
        variante("Ni con un apunte inventado al final", datos.rstrip(b"\n") + b"\n" + lineas[apuntes[-1]].replace(b'"seq":%d' % cab["audit"], b'"seq":%d' % (cab["audit"] + 1)) + b"\n")
        variante("Una copia truncada no se restaura", datos[: len(datos) * 2 // 3])
        b.ok("Una copia rechazada no deja nada restaurado: el directorio de destino queda sin datos", not dejan, dejan)

        # la copia íntegra
        n, r = restaurar(datos)
        try:
            b.ok("La copia íntegra se restaura (el registro se verifica al restaurar)", r.returncode == 0, r.stderr.decode("utf-8", "replace")[-200:])
            n.start()
            e = n.estado()
            b.igual("Tras restaurar, el directorio es el mismo: personas, roles, estados y permisos personales", [persona(u) for u in e["org"]["users"]], [persona(u) for u in cab["org"]["users"]])
            b.ok("También roles, grupos y registro de actividad, apunte por apunte", all(e["org"][x] == cab["org"][x] for x in ("roles", "groups")) and e["audit"] == cab["audit"] and n.registro() == [json.loads(lineas[i]) for i in apuntes])
            sin_revocar = lambda lista: [{k: v for k, v in i.items() if k != "revoked"} for i in lista]
            b.ok("Las invitaciones se restauran, pero revocadas: un enlace anterior a la copia ya no sirve y hay que invitar de nuevo", sin_revocar(e["org"]["invites"]) == sin_revocar(cab["org"]["invites"]) and all(i["revoked"] or i["used"] for i in e["org"]["invites"]), e["org"]["invites"][:2])
            b.ok("Y los datos del CRM (fichas y tarifas)", e["contacts"] == cab["contacts"] and e["products"] == cab["products"])
            r = n.alta_2fa(OWNER)
            b.ok("En la instalación restaurada la propietaria vincula de nuevo su autenticador y entra", bool(r) and r.status in (200, 303) and n.get("/contactos").status == 200, r and r.status)
            b.contiene("La página del registro verifica la cadena completa", n.get(EQ + "/registro?verificar=1"), "Registro íntegro")
            r = n.alta_2fa(C)
            b.ok("Un comercial restaurado entra y conserva su alcance (sus fichas sí, las ajenas no)", bool(r) and n.get("/f/1", who=C).status == 200 and n.get("/f/2", who=C).status == 404 and n.get(EQ, who=C).status == 403, r and r.status)
            b.ok("Conserva también sus ajustes personales (el campo fiscal oculto)", n.usuario(C)["fields"] == {"fiscal": True} and n.usuario(C)["custom"] == c.usuario(C)["custom"], n.usuario(C)["fields"])
            b.ok("La persona suspendida sigue suspendida y la pendiente sigue pendiente de aceptar su invitación", n.get("/contactos", who=L).status == 403 and n.get("/contactos", who="pablo.nieto@demo.example").headers.get("location", "").endswith("/crm/unirse"))
            b.ok("Las claves de conector no viajan en la copia: la antigua no funciona en la instalación restaurada", n.mcp(kc, "tools/list")[0] == 401)
        finally:
            n.close()
        b.nota("La copia no va firmada: `restore` detecta cualquier alteración interna del registro, pero no puede detectar que se recorten los ÚLTIMOS apuntes ajustando el recuento, ni un cambio hecho a mano en el directorio de la cabecera (ver informe).")
