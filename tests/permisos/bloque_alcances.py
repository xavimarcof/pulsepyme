"""Bloque 4 · Alcances: solo los suyos, compartidos, equipo, departamento y empresa.

Para cada persona se calcula, a partir del organigrama de la empresa ficticia y de la
definición de cada alcance, qué fichas debe ver. Después se recorren todas las
pantallas, búsquedas, exportaciones y accesos directos comprobando que aparece lo
suyo y que NO aparece ni se puede deducir nada de las fichas ajenas (nombres,
empresas, correos, teléfonos, números de presupuesto, tareas, notas, totales y
contadores).
"""
from marco import *

PAGINAS = ["", "/contactos", "?stage=Lead", "?stage=Oportunidad", "?stage=Cliente", "?stage=Archivado", "/agenda", "/revisar", "/tablero", "/documentos", "/contratos",
           "/informe", "/proyectos", "/proyectos?view=calendar", "/proyectos?view=gantt", "/proyectos?filter=mine", "/catalogo", "/chat", "/datos", "/cuenta", "/cobros", "/historico", "/mando"]
EXPORTACIONES = ["clientes", "oportunidades", "presupuestos", "tareas", "proyectos"]


def organigrama():
    """Quién alcanza a quién según demo.py: equipos, departamentos y responsables."""
    lg = {f[0]: login(f[0]) for f in EQUIPO}
    jefe = {f[0]: f[7] for f in EQUIPO}
    equipos, deptos = {}, {}
    for f in EQUIPO:
        for e in f[6]:
            equipos.setdefault(e, set()).add(f[0])
        if f[5]:
            deptos.setdefault(f[5], set()).add(f[0])
    # Los responsables de cada grupo (demo.py) cuentan como parte de él.
    for nombre, lider in (("Ventas Norte", "carlos"), ("Ventas Sur", "laura")):
        equipos[nombre].add(lider)
    for nombre, lider in (("Comercial", "carla"), ("Administración", "bruno"), ("Producción", "hugo")):
        deptos[nombre].add(lider)

    def dependen(k):
        fuera, cola = set(), [k]
        while cola:
            x = cola.pop()
            for y, j in jefe.items():
                if j == x and y not in fuera and y != k:
                    fuera.add(y)
                    cola.append(y)
        return fuera

    def alcance(k, nivel):
        """Logins de las personas cuyos registros alcanza `k` con ese nivel (None = toda la empresa)."""
        if nivel >= 5:
            return None
        quienes = {k}
        if nivel >= 3:
            quienes |= dependen(k)
            for miembros in equipos.values():
                if k in miembros:
                    quienes |= miembros
        if nivel >= 4:
            for miembros in deptos.values():
                if k in miembros:
                    quienes |= miembros
        return {lg[x] for x in quienes}

    return alcance


def marcas(x):
    """Textos que delatan una ficha."""
    m = {x["name"], x["company"], x["email"], x["phone"]}
    m |= {q["number"] for q in x["quotes"]}
    m |= {t["text"] for t in x["tasks"]}
    m |= {h.split(" · ", 2)[2] for h in x["history"] if " · Nota · " in h or h.count(" · ") >= 2 and "Nota" in h}
    return {t for t in m if t and len(t) > 5}


def ejecutar(b):
    alcance = organigrama()
    with Empresa() as c:
        ana = c.como("ana")
        # Una ficha fuera del departamento comercial y notas reconocibles en dos fichas.
        b.estado("La propietaria asigna una ficha a una persona de otro departamento", ana.post("/guardar", dict(op="asignar", id=9, name=login("hugo"))), 303)
        ana.post("/guardar", dict(op="tarea", id=9, text="Llamar a la óptica por la mañana", date=dia(1)))
        ana.post("/guardar", dict(op="tarea", id=8, text="Revisar la automatización con Sergio", date=dia(-1)))
        ana.post("/guardar", dict(op="tarea", id=10, text="Confirmar horario con el fisioterapeuta", date=dia(0)))
        ana.post("/guardar", dict(op="fase", id=6, stage="Archivado"))

        def comprobar(clave, nivel, perfil, escribe=True):
            """Recorre todo lo que la persona puede abrir y comprueba qué fichas ve."""
            cli = c.como(clave)
            quien = f"{next(f[1] for f in EQUIPO if f[0] == clave)} ({perfil})"
            est = c.estado()
            fichas = est["contacts"]
            alcanza = alcance(clave, nivel)
            suyas = [x for x in fichas if alcanza is None or x["assigned"] in alcanza]
            ajenas = [x for x in fichas if x not in suyas]
            suyas_ids = sorted(x["id"] for x in suyas)
            # Lo que no debe aparecer: marcas de fichas ajenas que no coincidan con las de una suya.
            propias = set().union(*[marcas(x) for x in suyas]) if suyas else set()
            prohibido = {t: x["id"] for x in ajenas for t in marcas(x) if t not in propias}

            # 1. Listado: están todas las suyas y ninguna ajena.
            lista = cli.get("/contactos")
            if lista.status == 200:
                vistos = sorted(int(i) for i in set(re.findall(r"/crm/f/(\d+)", lista.text)))
                b.igual(f"{quien}: el listado de contactos enseña exactamente las fichas a su alcance", vistos, suyas_ids)
                total = re.search(r"Todos\s*(\d+)", principal(lista.text))
                b.ok(f"{quien}: el contador «Todos» del listado cuenta solo sus fichas", bool(total) and int(total[1]) == len(suyas), total and total[0])

            # 2. Ninguna pantalla ni búsqueda delata fichas ajenas.
            fugas, abiertas = [], 0
            busquedas = ["?q=" + urllib.parse.quote(t.split()[0]) for x in ajenas for t in (x["name"], x["company"]) if t.strip()] + ["?q=" + urllib.parse.quote(x["email"]) for x in ajenas] + ["?q=cliente", "?q=600", "?q=P-00", "?q=a", "?q=%25", "?q=example"]
            for ruta in PAGINAS + busquedas:
                r = cli.get(ruta)
                if r.status != 200:
                    continue
                abiertas += 1
                cuerpo = html.unescape(r.text)
                # El término buscado se repite en la propia página (casilla y enlaces): se descuenta
                # y se exige aparte que la búsqueda no devuelva ninguna ficha.
                eco = urllib.parse.unquote(ruta[3:]) if ruta.startswith("?q=") else None
                for t, de in prohibido.items():
                    if t in cuerpo and not (eco and t in eco):
                        fugas.append((ruta, de, t))
            b.ok(f"{quien}: ninguna pantalla ni búsqueda enseña datos de fichas ajenas ({abiertas} páginas revisadas)", not fugas, fugas[:6])
            if ajenas and lista.status == 200:
                con_resultado = [x["id"] for x in ajenas for t in (x["name"], x["email"], x["phone"]) if t.strip() and f"/crm/f/{x['id']}" in cli.get("?q=" + urllib.parse.quote(t)).text]
                b.ok(f"{quien}: buscar el nombre, el correo o el teléfono exactos de una ficha ajena no devuelve nada", not con_resultado, con_resultado)

            # 3. Exportaciones.
            fugas, hechas = [], 0
            for tipo in EXPORTACIONES:
                for formato in ("csv", "xlsx"):
                    r = cli.get(f"/datos/exportar/archivo?tipo={tipo}&formato={formato}")
                    if r.status != 200:
                        continue
                    hechas += 1
                    if formato == "csv":
                        cuerpo = r.raw.decode("utf-8-sig", "replace")
                    else:
                        libro = Libro(r.raw)
                        cuerpo = "\n".join(" ".join(f) for hoja in libro.sheets for f in libro.filas(hoja))
                    fugas += [(tipo, formato, de, t) for t, de in prohibido.items() if t in cuerpo]
                    if tipo == "clientes" and formato == "csv":
                        _, filas = leer_csv(r.raw)
                        # Incluir fichas sin dirección activa y comprobar cada par, sin perder filas.
                        exportadas = sorted((f["Nombre"], f["Correo electrónico"]) for f in filas)
                        b.igual(f"{quien}: la exportación de clientes contiene exactamente sus fichas", exportadas, sorted((x["name"],x["email"]) for x in suyas))
            if hechas:
                b.ok(f"{quien}: ninguna exportación contiene datos de fichas ajenas ({hechas} archivos revisados)", not fugas, fugas[:6])

            # 4. Totales y contadores: solo suman lo suyo.
            r = cli.get("/tablero")
            if r.status == 200:
                texto = principal(r.text)
                vistos = {f: int(n) for f, n in re.findall(r"(Lead|Oportunidad|Cliente|Archivado) · (\d+)", texto)}
                b.igual(f"{quien}: los contadores del tablero por fase cuentan solo sus fichas", vistos, {f: len([x for x in suyas if x["stage"] == f]) for f in ("Lead", "Oportunidad", "Cliente", "Archivado")})
            r = cli.get("/informe")
            if r.status == 200 and "Aceptado" in principal(r.text):
                texto = principal(r.text)
                eur = lambda cent: f"{cent // 100:,}".replace(",", ".") + f",{cent % 100:02d} €"
                # Solo cuentan los presupuestos y seguimientos de fichas a su alcance.
                suma = lambda estado: sum(q["total"] for x in suyas for q in x["quotes"] if q["status"] == estado)
                hoy = time.strftime("%Y-%m-%d", time.localtime())
                borradores = len([q for x in suyas for q in x["quotes"] if q["status"] == "Borrador"])
                if "Aceptado —" in texto:
                    # Perfil sin «Consultar importes»: las cifras van ocultas (se comprueba en el bloque de campos).
                    b.ok(f"{quien}: el informe cuenta solo sus borradores (sin cifras: su perfil no consulta importes)", f"En espera — Borradores {borradores}" in texto, texto[:260])
                else:
                    esperado = f"Aceptado {eur(suma('Aceptado'))} En espera {eur(suma('Enviado'))} Borradores {borradores}"
                    b.ok(f"{quien}: los totales del informe suman solo sus presupuestos", esperado in texto, f"esperado «{esperado}» en: {texto[:260]}")
                if cli.get("/agenda").status == 200:
                    pend = len([t for x in suyas for t in x["tasks"] if not t["done"] and not t["cancelled"] and t["date"] <= hoy])
                    b.ok(f"{quien}: «Por atender hoy o antes» cuenta solo sus seguimientos", f"Por atender hoy o antes {pend}" in texto, f"esperado {pend} en: {texto[:260]}")
            r = cli.get("/agenda")
            if r.status == 200:
                tareas = {t["text"] for x in suyas for t in x["tasks"] if not t["done"] and not t["cancelled"]}
                faltan = [t for t in tareas if t not in html.unescape(r.text)]
                b.ok(f"{quien}: la agenda enseña los seguimientos pendientes de sus fichas", not faltan, faltan)

            # 5. Acceso directo por identificador a lo ajeno.
            malos = []
            for x in ajenas:
                i = x["id"]
                rutas = [f"/f/{i}", f"/p/{i}/0", f"/pdf/{i}/0", f"/contrato/{i}/0", f"/correo/{i}/0", f"/borrador/{i}/0", f"/facturas/P-{i:04d}-001", f"?open={i}", f"/f/{i}?edit=1"]
                for ruta in rutas:
                    r = cli.get(ruta)
                    delata = [t for t in marcas(x) if t in html.unescape(r.text) and t not in propias]
                    if (r.status == 200 and ruta.startswith("/")) or delata:
                        malos.append((ruta, r.status, delata[:2]))
            if ajenas:
                b.ok(f"{quien}: no abre por dirección directa fichas, presupuestos, PDF, contratos ni facturas ajenos ({len(ajenas)} fichas probadas)", not malos, malos[:6])
            for x in suyas[:3]:
                r = cli.get(f"/f/{x['id']}")
                b.ok(f"{quien}: abre la ficha {x['id']}, que está a su alcance", r.status == 200 and x["name"] in html.unescape(r.text), r.status)

            # 6. Escrituras sobre lo ajeno: se rechazan igual que una ficha que no existe.
            if ajenas and escribe:
                antes = c.estado()["contacts"]
                x = ajenas[0]
                i = x["id"]
                intentos = [
                    dict(op="nota", id=i, text="Intrusión"), dict(op="tarea", id=i, text="Intrusión", date=dia(1)), dict(op="fase", id=i, stage="Archivado"),
                    dict(op="asignar", id=i, name=login(clave)), dict(op="compartir", id=i, name=login(clave)), dict(op="editar", id=i, name="Intruso", email="intruso@pruebas.example"),
                    dict(op="perfil", id=i, notes="Intrusión", tax="B00000000"), dict(op="presupuesto", id=i, index=0, text="Intrusión", qty=1, price="1", rate=21),
                    dict(op="estado", id=i, index=0, status="Aceptado"), dict(op="hecho", id=i, index=0), dict(op="oportunidad", id=i, text="Intrusión"),
                ]
                resp = [cli.post("/guardar", d) for d in intentos]
                inexistente = cli.post("/guardar", dict(op="nota", id=99999, text="No existe"))
                b.ok(f"{quien}: no puede anotar, programar, mover, asignarse, compartir, editar ni presupuestar una ficha ajena", all(r.status in (400, 403, 404) for r in resp) and c.estado()["contacts"] == antes, [r.status for r in resp])
                mensaje = lambda r: re.search(r"(Ficha inexistente|No tienes permiso[^<.]*|Acceso denegado|Revisa[^<.]*)", r.text)
                iguales = all((mensaje(r) or [""])[0] == (mensaje(inexistente) or ["?"])[0] for r in resp[:3])
                b.ok(f"{quien}: el rechazo de una ficha ajena es idéntico al de una ficha que no existe (no confirma su existencia)", iguales and inexistente.status == resp[0].status, [(r.status, (mensaje(r) or [""])[0]) for r in resp[:3]] + [(inexistente.status, (mensaje(inexistente) or [""])[0])])
            return suyas_ids

        # ── A. Roles predefinidos ──
        b.igual("Un comercial (solo los suyos) alcanza únicamente sus tres fichas", comprobar("carlos", 1, "Comercial · solo los suyos"), [1, 3, 5])
        b.igual("La otra comercial alcanza únicamente las suyas", comprobar("laura", 1, "Comercial · solo los suyos"), [2, 4, 6])
        b.igual("El comercial en prácticas alcanza únicamente las suyas", comprobar("oscar", 1, "Comercial sin importes · solo los suyos"), [7, 10])
        b.igual("La directora comercial (toda la empresa) alcanza todas las fichas", comprobar("carla", 5, "Directora comercial · toda la empresa"), list(range(1, 11)))
        b.igual("Solo lectura (toda la empresa) alcanza todas las fichas", comprobar("nora", 5, "Solo lectura · toda la empresa"), list(range(1, 11)))

        # Control del propio examen: aplicado a lo que ve la propietaria, sí encuentra las fichas ajenas a un comercial.
        ajenas = [x for x in c.estado()["contacts"] if x["assigned"] != login("carlos")]
        cuerpo = html.unescape(ana.get("/contactos").text) + ana.get("/datos/exportar/archivo?tipo=clientes&formato=csv").raw.decode("utf-8-sig", "replace")
        b.ok("Control: el mismo examen, sobre las páginas de la propietaria, sí detecta todas las fichas ajenas a un comercial", len(ajenas) == 7 and all(len([t for t in marcas(x) if t in cuerpo]) >= 3 for x in ajenas))

        # Un lead nuevo de un comercial queda a su nombre y los demás comerciales no lo ven.
        r = c.como("laura").post("/guardar", dict(op="alta", name="Nuria Campo", company="Bodegas Campo", email="nuria@bodegascampo.example", phone="600 111 999"))
        nuevo = next((x for x in c.estado()["contacts"] if x["name"] == "Nuria Campo"), None)
        b.ok("El lead que crea una comercial queda asignado a ella", r.status == 303 and bool(nuevo) and nuevo["assigned"] == login("laura"), nuevo and nuevo["assigned"])
        paginas = [html.unescape(c.como("carlos").get(q).text) for q in ("?q=Nuria", "?q=Bodegas", "?q=nuria%40bodegascampo.example", "?q=600+111+999", "/contactos", "/tablero")]
        b.ok("y su compañero no lo ve ni buscándolo por nombre, empresa, correo o teléfono", all("Nuria Campo" not in p and "Bodegas Campo" not in p and f"/crm/f/{nuevo['id']}" not in p for p in paginas) and all("Sin coincidencias" in p for p in paginas[:4]))
        carlos = c.como("carlos")

        # ── B. Reasignar y compartir ──
        r = ana.post("/guardar", dict(op="asignar", id=2, name=login("carlos")))
        b.ok("Al reasignar una ficha, el nuevo responsable la ve y la anterior deja de verla", r.status == 303 and carlos.get("/f/2").status == 200 and c.como("laura").get("/f/2").status in (403, 404))
        ana.post("/guardar", dict(op="asignar", id=2, name=login("laura")))
        b.ok("Al devolverla, vuelve a verla solo su responsable", carlos.get("/f/2").status in (403, 404) and c.como("laura").get("/f/2").status == 200)
        r = c.como("laura").post("/guardar", dict(op="asignar", id=2, name=login("carlos")))
        b.ok("Una comercial no puede reasignar sus fichas (su rol no tiene «Asignar»)", r.status == 400 and c.ficha(2)["assigned"] == login("laura"), r.status)
        # Compartir con alguien cuyo perfil no vería la ficha no se acepta: la pantalla lo
        # avisa y el servidor lo rechaza explicando el motivo (antes prometía lo contrario).
        ficha = ana.get("/f/2").text
        b.ok("La pantalla de compartir muestra desactivado a un comercial con alcance «solo los suyos» y no promete que verá la ficha",
             "<option disabled>Carlos Mora · su perfil solo ve sus propios registros</option>" in ficha and "aunque su perfil solo alcance" not in ficha, resumen(ana.get("/f/2")))
        b.ok("y no ofrece a quien ya ve todas las fichas de la empresa", not re.search(r"<option[^>]*>Carla Ruiz", ficha[ficha.find("Compartir con otras personas"):ficha.find("Compartir con otras personas") + 4000]))
        r = ana.post("/guardar", dict(op="compartir", id=2, name=login("carlos")))
        b.ok("Compartir una ficha con un comercial de serie (alcance «solo los suyos») se rechaza con una explicación", r.status == 400 and "solo alcanza a sus propios registros" in r.text and not c.ficha(2).get("shared"), (r.status, resumen(r)))
        b.ok("y ese comercial sigue sin ver la ficha", carlos.get("/f/2").status in (403, 404))
        r = ana.post("/guardar", dict(op="compartir", id=2, name=login("carla")))
        b.ok("Compartir con quien ya ve toda la empresa se rechaza por innecesario", r.status == 400 and "ya ve todas las fichas" in r.text, (r.status, resumen(r)))
        # Con el alcance «Suyos y compartidos» sí se le puede compartir, y ve esa ficha y solo esa.
        personales(c, "ana", "carlos", [(f"p.{m}.ver", "2") for m in ("leads", "contactos", "oportunidades", "seguimientos", "presupuestos", "contratos", "proyectos")])
        r = ana.post("/guardar", dict(op="compartir", id=2, name=login("carlos")))
        b.ok("Con el alcance «Suyos y compartidos», la propietaria comparte la ficha con esa persona", r.status == 303 and c.ficha(2).get("shared") == [login("carlos")], (r.status, c.ficha(2).get("shared")))
        b.ok("Con el alcance «Suyos y compartidos», la persona ve la ficha compartida", carlos.get("/f/2").status == 200 and "Jordi Puig" in carlos.get("/contactos").text)
        b.ok("y sigue sin ver las demás fichas de esa compañera", carlos.get("/f/4").status in (403, 404) and "Andrés Molina" not in carlos.get("/contactos").text)
        r = carlos.post("/guardar", dict(op="nota", id=2, text="Nota en ficha compartida"))
        b.ok("Ver una ficha compartida no permite modificarla si la edición es solo sobre los suyos", r.status == 400, r.status)
        r = ana.post("/guardar", dict(op="compartir", id=2, name=login("carlos"), status="quitar"))
        b.ok("Al dejar de compartirla deja de verla", r.status == 303 and carlos.get("/f/2").status in (403, 404))
        personales(c, "ana", "carlos")

        # ── C. Alcance «Su equipo» ──
        r = ana.post(EQ + "/roles", dict(op="rol_duplicar", id="comercial", nombre="Comercial de equipo"))
        rid = rol_por_nombre(c, "Comercial de equipo")["id"]
        con_alcance = ("leads", "contactos", "oportunidades", "seguimientos", "presupuestos", "contratos", "proyectos")
        r = guardar_rol(c, "ana", rid, "Comercial de equipo", alcance={f"{x}.{m}": 3 for m in con_alcance for x in "vwi"})
        cel = celdas_rol(c, rid)
        b.ok("La propietaria crea un rol comercial con alcance «Su equipo»", r.status == 303 and all(cel.get((m, "ver")) == 3 for m in con_alcance), cel)
        for clave in ("carlos", "laura"):
            ana.post(US, dict(op="rol", id=c.ids[clave], rol=rid))
        b.igual("El responsable de Ventas Norte alcanza sus fichas, las de su equipo y las de quien depende de él", comprobar("carlos", 3, "Comercial de equipo · Ventas Norte"), [1, 3, 5, 7, 8, 10])
        b.igual("La responsable de Ventas Sur alcanza las de su equipo y no las del otro", comprobar("laura", 3, "Comercial de equipo · Ventas Sur"), [2, 4, 6, 8, nuevo["id"]])
        r = carlos.post("/guardar", dict(op="nota", id=7, text="Nota del responsable de equipo"))
        b.ok("Con alcance de equipo puede trabajar en la ficha de un compañero de su equipo", r.status == 303 and any("Nota del responsable de equipo" in h for h in c.ficha(7)["history"]), r.status)
        # Sacar a una persona del equipo le quita el alcance en el acto.
        norte = c.grupos["Ventas Norte"]
        grupo = next(g for g in c.estado()["org"]["groups"] if g["id"] == norte)
        r = ana.post(EQ + "/grupos", [("op", "grupo_guardar"), ("id", norte), ("nombre", "Ventas Norte"), ("descripcion", grupo["description"]), ("responsable", c.ids["carlos"]), ("miembros", "1"), ("color", grupo["color"]), ("miembro", c.ids["carlos"]), ("miembro", c.ids["oscar"])])
        b.ok("Al sacar a la directora del equipo, el responsable del equipo deja de ver las fichas de ella", r.status == 303 and carlos.get("/f/8").status in (403, 404) and carlos.get("/f/10").status == 200, (r.status, carlos.get("/f/8").status, carlos.get("/f/10").status))
        for clave in ("carlos", "laura"):
            ana.post(US, dict(op="rol", id=c.ids[clave], rol="comercial"))
        ana.post(EQ + "/grupos", [("op", "grupo_guardar"), ("id", norte), ("nombre", "Ventas Norte"), ("descripcion", grupo["description"]), ("responsable", c.ids["carlos"]), ("miembros", "1"), ("color", grupo["color"])] + [("miembro", x) for x in grupo["members"]])

        # ── D. Alcance «Su departamento» ──
        r = ana.post(EQ + "/roles", dict(op="rol_duplicar", id="director-comercial", nombre="Dirección de departamento"))
        did = rol_por_nombre(c, "Dirección de departamento")["id"]
        escopados = [m for m in Catalogo().con_alcance if Catalogo().con_alcance[m]]
        r = guardar_rol(c, "ana", did, "Dirección de departamento", alcance={f"{x}.{m}": 4 for m in escopados for x in "vwi"})
        cel = celdas_rol(c, did)
        b.ok("La propietaria crea un rol de dirección con alcance «Su departamento»", r.status == 303 and cel.get(("contactos", "ver")) == 4 and cel.get(("leads", "ver")) == 4, {k_: v for k_, v in cel.items() if k_[1] == "ver"})
        ana.post(US, dict(op="rol", id=c.ids["carla"], rol=did))
        todas = sorted(x["id"] for x in c.estado()["contacts"])
        b.igual("La directora con alcance de departamento alcanza todas las fichas del departamento comercial y no la de otro departamento", comprobar("carla", 4, "Dirección de departamento · Comercial"), [i for i in todas if i != 9])
        r = c.como("carla").post("/guardar", dict(op="asignar", id=1, name=login("laura")))
        b.ok("Con alcance de departamento puede reasignar una ficha dentro de su departamento", r.status == 303 and c.ficha(1)["assigned"] == login("laura"), r.status)
        c.como("carla").post("/guardar", dict(op="asignar", id=1, name=login("carlos")))
        ana.post(US, dict(op="rol", id=c.ids["carla"], rol="director-comercial"))

        # ── E. Proyectos ──
        ines = c.como("ines")
        pagina = html.unescape(ines.get("/proyectos").text)
        b.ok("Una trabajadora (proyectos: solo los suyos) ve su proyecto y no los de otras personas ni los de clientes", "Plantilla de propuestas" in pagina and not any(t in pagina for t in ("Campaña de captación de enero", "Migración del alojamiento", "Clínica Dental Sonrisa", "Marta Ferrer")), [t for t in ("Campaña de captación de enero", "Migración del alojamiento", "Clínica Dental Sonrisa") if t in pagina])
        proyectos = c.estado()["dashboard"]["projects"]
        ajeno = next(k for k, p in proyectos.items() if p["title"] == "Migración del alojamiento")
        suyo = next(k for k, p in proyectos.items() if p["title"] == "Plantilla de propuestas")
        r = ines.get(f"/proyectos?open={ajeno}")
        b.ok("No abre por dirección directa el proyecto de otra persona", r.status in (403, 404) or "Migración del alojamiento" not in html.unescape(r.text), r.status)
        r = ines.post("/proyectos", dict(key=ajeno, rev=0, task="Tarea intrusa"))
        b.ok("No puede añadir tareas al proyecto de otra persona", r.status in (403, 404, 409) and not c.estado()["dashboard"]["projects"][ajeno]["tasks"], r.status)
        r = ines.post("/proyectos", dict(key="P-0001-001", rev=0, task="Tarea intrusa"))
        b.ok("No puede añadir tareas al proyecto de un cliente que no ve", r.status in (403, 404, 409) and "Tarea intrusa" not in json.dumps(c.estado()["dashboard"]["projects"], ensure_ascii=False), r.status)
        rev = int((re.search(r"name=rev value=(\d+)", ines.get("/proyectos?open=" + suyo).text) or [0, 0])[1])
        r = ines.post("/proyectos", dict(key=suyo, rev=rev, task="Preparar plantilla"))
        b.ok("Sí puede añadir tareas a su propio proyecto", r.status == 303 and "Preparar plantilla" in json.dumps(c.estado()["dashboard"]["projects"][suyo]["tasks"], ensure_ascii=False), r.status)
        pagina = html.unescape(c.como("laura").get("/proyectos").text)
        b.ok("Una comercial no ve el proyecto del cliente de otro comercial ni los proyectos internos de otras personas", not any(t in pagina for t in ("Clínica Dental Sonrisa", "Campaña de captación de enero", "Migración del alojamiento", "Plantilla de propuestas")), [t for t in ("Clínica Dental Sonrisa", "Campaña de captación de enero") if t in pagina])
        pagina = html.unescape(c.como("hugo").get("/proyectos").text)
        b.ok("El responsable de proyectos (toda la empresa) ve todos los proyectos", all(t in pagina for t in ("Campaña de captación de enero", "Migración del alojamiento", "Plantilla de propuestas", "Clínica Dental Sonrisa")))

        # Correo duplicado: no debe servir para averiguar qué clientes tienen los demás.
        r1 = carlos.post("/guardar", dict(op="alta", name="Sonda", email="jordi@cliente2.example"))
        r2 = carlos.post("/guardar", dict(op="alta", name="Sonda", email="no.existe@pruebas-sonda.example"))
        sonda = [x for x in c.estado()["contacts"] if x["name"] == "Sonda"]
        b.ok("H2 · El alta de ambos correos deja la solicitud en revisión sin revelar fichas ajenas",
             r1.status == r2.status == 303 and len(sonda)==2 and all(not x["email"] and x.get("pending_email") for x in sonda),
             (r1.status,r2.status,len(sonda)))
        for x in sonda:
            ana.post("/guardar", dict(op="fase", id=x["id"], stage="Archivado"))
