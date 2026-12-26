"""Bloque 5 · Campos sensibles: importes, información fiscal y notas internas.

Se siembran datos reconocibles (NIF, domicilio, notas, importes poco corrientes) en
varias fichas y, para cada persona, se calcula con su rol qué categorías puede
consultar. Después se recorren fichas, listados, presupuestos, informe, búsquedas y
exportaciones: lo permitido tiene que aparecer en la ficha y lo oculto no puede
aparecer en ningún sitio.
"""
from marco import *
from bloque_roles import celdas_de

FICHAS = (1, 8, 10)
PAGINAS = ["", "/contactos", "/agenda", "/revisar", "/tablero", "/documentos", "/contratos", "/informe", "/proyectos", "/catalogo", "/datos", "/cobros", "/historico", "/cuenta", "/chat"]
EXPORTACIONES = ["clientes", "oportunidades", "presupuestos", "tareas", "proyectos", "facturas", "recibos", "historico"]


def formas(euros):
    """Un importe tal como puede salir en pantalla o en un archivo."""
    cent = round(euros * 100)
    eur, cts = cent // 100, cent % 100
    return {f"{eur},{cts:02d}", f"{eur}.{cts:02d}", str(cent), f"{eur // 1000}.{eur % 1000:03d},{cts:02d}"}


def nif(i):
    """Un DNI ficticio con su letra de control correcta."""
    n = 77000100 + i * 111
    return f"{n}{'TRWAGMYFPDXBNJZSQVHLCKE'[n % 23]}"


def secretos(i):
    base, oportunidad = 4000 + i * 111.07, 7000 + i * 113.03
    return {
        "fiscal": {nif(i), f"Calle Reservada {i}00", f"4{i:02d}99", f"Villasecreta{i}"},
        "notas": {f"NOTA-PRIVADA-{i}", f"NOTA-HISTORIAL-{i}"},
        "presupuesto": formas(base) | formas(round(base * 1.21, 2)),
        "oportunidad": formas(oportunidad),
        "_base": base, "_oportunidad": oportunidad,
    }


def paginas_de(cli, fichas, extra=()):
    """Todo lo que la persona consigue abrir: {ruta: texto}."""
    rutas = list(PAGINAS) + list(extra)
    for i in fichas:
        rutas += [f"/f/{i}", f"/p/{i}/0", f"/p/{i}/1", f"/p/{i}/2", f"/facturas/P-{i:04d}-001"]
        s = secretos(i)
        rutas += ["?q=" + urllib.parse.quote(t) for t in sorted(s["fiscal"] | s["notas"])]
    out = {}
    for ruta in rutas:
        r = cli.get(ruta)
        if r.status == 200:
            out[ruta] = html.unescape(r.text)
    for tipo in EXPORTACIONES:
        for formato in ("csv", "xlsx"):
            r = cli.get(f"/datos/exportar/archivo?tipo={tipo}&formato={formato}")
            if r.status != 200:
                continue
            if formato == "csv":
                out[f"exportación {tipo}.csv"] = r.raw.decode("utf-8-sig", "replace")
            else:
                libro = Libro(r.raw)
                out[f"exportación {tipo}.xlsx"] = "\n".join(" ".join(f) for hoja in libro.sheets for f in libro.filas(hoja))
    return out


def ejecutar(b):
    k = Catalogo()
    with Empresa() as c:
        ana = c.como("ana")
        for i in FICHAS:
            s = secretos(i)
            r = ana.post("/guardar", dict(op="perfil", id=i, tax=nif(i), address=f"Calle Reservada {i}00", zip=f"4{i:02d}99", city=f"Villasecreta{i}", region="Provincia", country="España",
                                           site="https://cliente.example", person=f"Contacto visible {i}", phone2="", source="Feria", tags="vip", notes=f"NOTA-PRIVADA-{i}: negocia siempre con descuento"))
            ana.post("/guardar", dict(op="nota", id=i, text=f"NOTA-HISTORIAL-{i}: llamó para quejarse"))
            n = len(c.ficha(i)["quotes"])
            ana.post("/guardar", dict(op="presupuesto", id=i, index=0, text=f"Proyecto especial {i}", qty=1, price=("%.2f" % s["_base"]).replace(".", ","), rate=21))
            ana.post("/guardar", dict(op="estado", id=i, index=n, status="Enviado"))
            ana.post("/guardar", dict(op="oportunidad", id=i, text=f"Ampliación {i}", price=("%.2f" % s["_oportunidad"]).replace(".", ","), rate=50, date=dia(30)))
        f1 = c.ficha(1)
        b.ok("La propietaria guarda datos fiscales, notas, un presupuesto y una oportunidad en varias fichas", f1.get("profile", {}).get("tax") == nif(1) and f1["profile"]["notes"].startswith("NOTA-PRIVADA-1") and len(f1["quotes"]) == 2 and len(f1.get("deals", [])) == 1, f1.get("profile"))

        def examinar(clave, nombre, celdas, ocultos, perfil, fichas_suyas, extra=()):
            cli = c.como(clave)
            quien = f"{nombre} ({perfil})"
            puede = lambda m, a: celdas.get((m, a), 0) > 0
            ve = {
                "fiscal": "fiscal" not in ocultos,
                "notas": "notas" not in ocultos,
                "presupuesto": puede("presupuestos", "ver") and puede("presupuestos", "importes"),
                "oportunidad": puede("oportunidades", "ver") and puede("oportunidades", "importes"),
            }
            etiquetas = {"fiscal": "la información fiscal (NIF y domicilio)", "notas": "las notas internas y la actividad", "presupuesto": "los importes de los presupuestos", "oportunidad": "los importes de las oportunidades"}
            paginas = paginas_de(cli, FICHAS, extra)
            abre_fichas = [i for i in fichas_suyas if f"/f/{i}" in paginas]
            if puede("contactos", "ver"):
                b.igual(f"{quien}: abre las fichas a su alcance", abre_fichas, list(fichas_suyas))
            else:
                b.ok(f"{quien}: no abre ninguna ficha (su rol no ve contactos)", not any(p.startswith("/f/") for p in paginas), [p for p in paginas if p.startswith("/f/")])
            for cat, visible_ in ve.items():
                if visible_ and abre_fichas:
                    # Lo que su perfil sí consulta aparece en la ficha (o en el presupuesto).
                    faltan = []
                    for i in abre_fichas:
                        s = secretos(i)[cat]
                        donde = paginas[f"/f/{i}"] + paginas.get(f"/p/{i}/1", "") + paginas.get(f"/p/{i}/2", "")
                        if cat in ("fiscal", "notas"):
                            faltan += [t for t in s if t not in donde]
                        elif not any(t in donde for t in s):
                            faltan.append(sorted(s))
                    b.ok(f"{quien}: ve {etiquetas[cat]} de las fichas a su alcance", not faltan, faltan)
                elif not visible_:
                    fugas = [(ruta, t) for ruta, cuerpo in paginas.items() for i in FICHAS for t in secretos(i)[cat] if t in cuerpo and not (ruta.startswith("?q=") and t in urllib.parse.unquote(ruta[3:]))]
                    b.ok(f"{quien}: NO aparecen {etiquetas[cat]} en ninguna pantalla, búsqueda ni exportación ({len(paginas)} revisadas)", not fugas, fugas[:5])
            # Buscar por un dato oculto no debe servir para confirmarlo.
            for cat in ("fiscal", "notas"):
                if not ve[cat] and "/contactos" in paginas:
                    aciertos = [t for i in FICHAS for t in secretos(i)[cat] if (p := paginas.get("?q=" + urllib.parse.quote(t))) is not None and "Sin coincidencias" not in p and re.search(r"/crm/f/\d+", p)]
                    b.ok(f"{quien}: buscar por {etiquetas[cat]} no devuelve fichas", not aciertos, aciertos)
            return ve, paginas

        # ── cada perfil, con lo que su rol oculta ──
        alcance = {"carlos": (1,), "laura": (), "oscar": (10,)}
        for f in EQUIPO:
            clave, rol = f[0], f[4]
            celdas = celdas_de(k, rol)
            ocultos = k.ocultos["comercial"] if rol.startswith("@") else k.ocultos[rol]
            perfil = "Comercial sin importes" if rol.startswith("@") else k.nombres[rol]
            examinar(clave, f"{f[1]} {f[2]}", celdas, ocultos, perfil, alcance.get(clave, FICHAS))

        # ── documentos con importes ──
        for clave, nombre in (("javi", "Atención al cliente (ve presupuestos sin importes)"), ("oscar", "Comercial sin importes")):
            cli, i = c.como(clave), (8 if clave == "javi" else 10)
            r = cli.get(f"/p/{i}/1")
            b.ok(f"{nombre}: abre el presupuesto y en lugar de cada cifra ve una raya", r.status == 200 and "—" in principal(r.text) and not re.search(r"\d,\d\d €", principal(r.text)), principal(r.text)[:300])
            b.estado(f"{nombre}: no descarga el PDF del presupuesto", cli.get(f"/pdf/{i}/1"), 403)
            b.estado(f"{nombre}: no prepara el correo con el presupuesto adjunto", cli.get(f"/correo/{i}/1"), 403)
        r = c.como("carlos").get("/pdf/1/1")
        b.ok("Un comercial con importes descarga el PDF de su presupuesto", r.status == 200 and r.raw.startswith(b"%PDF"), r.status)
        r = c.como("oscar").get("/tablero")
        b.ok("Comercial sin importes: el tablero no enseña el importe «en espera» de sus oportunidades", r.status == 200 and "en espera" not in principal(r.text) and "Tomás Rey" in principal(r.text), principal(r.text)[:300])
        r = c.como("carlos").get("/tablero")
        b.ok("Comercial con importes: el tablero sí enseña el importe «en espera»", "en espera" in principal(r.text))
        r = c.como("oscar").get("/informe")
        b.ok("Comercial sin importes: el informe sustituye los totales por una raya", r.status == 200 and "Aceptado — En espera —" in principal(r.text), principal(r.text)[:200])
        r = c.como("marta").get("/informe")
        b.ok("Marketing (informes sin importes ni presupuestos): el informe no enseña ninguna cifra en euros", r.status == 200 and not re.search(r"[1-9]\d*,\d\d €", principal(r.text)), principal(r.text)[:300])
        r = c.como("gema").get("/cobros")
        b.ok("Contabilidad (con importes de facturación) ve los importes de las facturas", r.status == 200 and "2.904,00 €" in principal(r.text), principal(r.text)[:300])
        r = c.como("carla").get("/cobros")
        b.ok("La directora comercial (facturación en consulta con importes) ve los importes de las facturas", r.status == 200 and "2.904,00 €" in principal(r.text))
        r = c.como("ines").get("/proyectos")
        b.ok("Una trabajadora no ve presupuesto, coste ni tarifa de los proyectos", r.status == 200 and not re.search(r"\d,\d\d €", principal(r.text)), principal(r.text)[:300])

        # ── editar sin ver: lo oculto no se pisa ──
        javi = c.como("javi")
        r = javi.post("/guardar", dict(op="perfil", id=8, tax="B00000000", address="Dirección cambiada a ciegas", zip="00000", city="Otra", region="Otra", country="Otro", site="https://cliente.example", person="Contacto cambiado por Javi", phone2="", source="Feria", tags="vip", notes="NOTA-PRIVADA-8: negocia siempre con descuento"))
        p = c.ficha(8)["profile"]
        b.ok("Quien no ve la información fiscal puede editar el resto de la ficha", r.status == 303 and p["person"] == "Contacto cambiado por Javi", r.status)
        b.ok("y sus cambios no pisan ni vacían el NIF ni el domicilio que no ve", p["tax"] == nif(8) and p["address"] == "Calle Reservada 800" and p["zip"] == "40899" and p["city"] == "Villasecreta8", p)

        # ── ajustes por persona ──
        personales(c, "ana", "carlos", [("c.fiscal", "ocultar"), ("c.notas", "ocultar"), ("p.oportunidades.importes", "0")])
        celdas = k.normalizar({**k.plantillas["comercial"], ("oportunidades", "importes"): 0})
        ve, paginas = examinar("carlos", "Carlos Mora", celdas, {"fiscal", "notas"}, "Comercial con fiscal, notas e importes de oportunidades ocultos a título personal", (1,))
        b.ok("Con los datos ocultos a título personal, sus exportaciones siguen saliendo, pero sin esas columnas", "exportación clientes.csv" in paginas and "exportación oportunidades.csv" in paginas, sorted(p for p in paginas if p.startswith("exportación")))
        cab, _ = leer_csv(paginas.get("exportación clientes.csv", "x"))
        b.ok("La exportación de clientes no trae las columnas de NIF, dirección ni observaciones", not any(re.search(r"NIF|Direcci|Postal|Ciudad|Provincia|Pa[ií]s|Observ", x, re.I) for x in cab), cab)
        r = c.como("carlos").post("/guardar", dict(op="perfil", id=1, tax="", address="", zip="", city="", region="", country="", site="https://cliente.example", person="Contacto visible 1", phone2="", source="Feria", tags="vip", notes=""))
        p = c.ficha(1)["profile"]
        b.ok("Al guardar la ficha sin ver esos datos, ni el NIF ni las observaciones se borran", r.status == 303 and p["tax"] == nif(1) and p["notes"].startswith("NOTA-PRIVADA-1"), p)
        personales(c, "ana", "carlos")
        personales(c, "ana", "gema", [("c.notas", "mostrar")])
        ve, paginas = examinar("gema", "Gema Pons", k.rol("contabilidad"), set(), "Contabilidad con las notas visibles a título personal", FICHAS)
        personales(c, "ana", "gema", [("p.facturacion.importes", "0"), ("p.cobros.importes", "0")])
        gema = c.como("gema")
        r = gema.get("/cobros")
        b.ok("Contabilidad sin importes (denegados a título personal) abre Facturación y cobros sin ninguna cifra", r.status == 200 and not re.search(r"\d,\d\d €", principal(r.text)), principal(r.text)[:400])
        b.ok("y no puede exportar facturas ni descargar el CSV fiscal", gema.get("/facturas.csv").status == 403 and gema.get("/datos/exportar/archivo?tipo=facturas&formato=csv").status == 403)
        r = gema.get("/informe")
        b.ok("y el informe no enseña importes de facturación", r.status == 200 and not any(x in r.text for x in ("2904,00", "2.904,00", "1161,60", "1.161,60")), principal(r.text)[:300])
        personales(c, "ana", "gema")

        # ── el rol manda: ocultar un campo en el rol afecta a todos los que lo tienen ──
        r = guardar_rol(c, "ana", "comercial", "Comercial", poner=["c.fiscal"])
        b.estado("La propietaria oculta la información fiscal en el rol Comercial", r, 303)
        for clave, i in (("carlos", 1), ("laura", 2)):
            cuerpo = html.unescape(c.como(clave).get(f"/f/{i}").text)
            b.ok(f"Desde ese momento {clave.capitalize()} deja de ver NIF y domicilio en sus fichas", "NIF/CIF" not in cuerpo and "Calle Reservada" not in cuerpo and "Datos de contacto" in cuerpo)
        ana.post(EQ + "/roles", dict(op="rol_fabrica", id="comercial"))
        b.ok("Al restablecer el rol de fábrica vuelve a verlos", nif(1) in c.como("carlos").get("/f/1").text)
