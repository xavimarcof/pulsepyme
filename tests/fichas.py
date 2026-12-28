#!/usr/bin/env python3
"""Cómo responde con muchas fichas: una empresa inventada con varios años de trabajo.

    BIN=/ruta/al/binario python3 -B tests/fichas.py [100 1000 10000 …]

Por cada tamaño llena una instalación nueva: de cada diez fichas, cuatro tienen presupuesto, tres factura y una
proyecto, y casi todas historial y seguimientos. Se llena restaurando una copia, así que de paso mide las copias.
Después abre cada pantalla varias veces, comprueba que por páginas se llega a todo y hace las escrituras
corrientes, de una en una.

Corre con el tope de memoria de `TOPE` (256M, o vacío para no ponerlo). El programa atiende a todos con un solo
hilo: lo que tarda una pantalla es también lo que espera quien pida otra a la vez. Los tiempos incluyen el
cliente de pruebas. Acaba en error si una pantalla pesa más de 500 KB, que en un móvil ya se nota, o si falta algo
en las páginas; y con `LIMITE=300`, también si alguna tarda más de esos milisegundos.
"""
import copy, html, json, os, pathlib, random, re, shutil, statistics, subprocess, sys, tempfile, time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent / "importacion"))
from crm import Crm, OWNER, REP, text  # noqa: E402

# El tope lo pone systemd, y solo si se le pide como administrador.
TOPE = os.environ.get("TOPE", "256M" if os.geteuid() == 0 else "")
LIMITE = float(os.environ.get("LIMITE", "0"))
PESO = 500  # KB por pantalla
VECES = 7
NOMBRES = "Ana Marta Jordi Lucía Andrés Carmen Pablo Nuria Iván Elena Raúl Sofía Hugo Clara Óscar Irene".split()
APELLIDOS = "Ferrer Puig Navarro Molina Ortiz Serrano Vidal Soler Campos Prieto Rueda Lozano Cano Gil Mora".split()
RAMOS = "Clínica Talleres Restaurante Floristería Gimnasio Librería Panadería Asesoría Academia Hotel".split()


def dia(n):
    return time.strftime("%Y-%m-%d", time.localtime(time.time() + n * 86400))


def llenar(datos, n):
    """Convierte la copia de la empresa de ejemplo en la de una con `n` fichas."""
    azar = random.Random(7)
    base = {c["id"]: c for c in datos["contacts"]}
    mando = datos["dashboard"]
    factura, proyecto = mando["invoices"]["P-0002-001"], mando["projects"]["P-0001-001"]
    molde, suelto = base[2], base[6]
    fichas, facturas, proyectos = [], {}, {}
    for id in range(n, 0, -1):
        con = id % 10 < 4
        c = copy.deepcopy(molde if con else suelto)
        quien, empresa = f"{azar.choice(NOMBRES)} {azar.choice(APELLIDOS)}", f"{azar.choice(RAMOS)} {azar.choice(APELLIDOS)} {id}"
        c |= dict(id=id, name=quien, company=empresa, email=f"cliente{id}@empresa{id}.example", phone=f"6{id:08d}", assigned=REP if id % 3 == 0 else "")
        c["stage"] = "Cliente" if con else azar.choice(["Lead", "Lead", "Oportunidad", "Archivado"])
        antes = azar.randrange(1500)
        cuando = time.strftime("%d/%m/%Y %H:%M", time.gmtime(time.time() - antes * 86400))
        c["history"] = [f"{cuando} UTC · {OWNER} · Contacto creado"] + [f"{cuando} UTC · {OWNER} · Nota · Llamada número {k}: pide que se le vuelva a llamar con más detalle." for k in range(azar.randrange(12))]
        tarea = copy.deepcopy(molde["tasks"][0])
        c["tasks"] = []
        for k in range(azar.randrange(4)):
            c["tasks"].append(tarea | dict(uid=f"seg-{id:024x}{k:08x}", text=f"Llamar a {quien}", date=dia(azar.randrange(-900, 60)), done=azar.random() < 0.93, quote=None))
        if con:
            modelo, c["quotes"] = molde["quotes"][0], []
            for k in range(1, 1 + azar.randrange(1, 4)):
                hecho = k == 1 and id % 10 < 3
                numero = f"P-{id:04d}-{k:03d}"
                c["quotes"].append(modelo | dict(number=numero, date=dia(-antes), status="Aceptado" if hecho else azar.choice(["Borrador", "Enviado", "Rechazado", "Aceptado"]), client=[quien, c["email"]]))
                if hecho:
                    f = copy.deepcopy(factura)
                    f |= dict(reference=f"F-{id:06d}", date=dia(-antes), due=dia(30 - antes), payment="Pendiente" if id % 20 < 2 else "Cobrada")
                    if f["payment"] == "Cobrada":
                        f["receipts"] = [dict(amount=f["total"], at=mando["invoices"]["P-0001-001"]["receipts"][0]["at"], by=OWNER, note="Transferencia")]
                    facturas[numero] = f
                if hecho and id % 10 == 0:
                    proyectos[numero] = copy.deepcopy(proyecto) | dict(phase=azar.randrange(3), archived=azar.random() < 0.8)
        fichas.append(c)
    datos["contacts"] = fichas
    mando["invoices"], mando["projects"] = facturas, proyectos
    return len(facturas), len(proyectos)


def mb(c, que):
    v = c.grupo(que)
    return int(v) / 1048576 if v.isdigit() else float("nan")


def ms(f):
    t = time.perf_counter()
    r = f()
    return (time.perf_counter() - t) * 1000, r


def recorrer(c, ruta, patron, siguiente="Siguientes?"):
    """Lo que sale en una lista yendo siempre a la página siguiente, y en cuántas páginas."""
    visto, paginas = [], 0
    while ruta:
        t = c.get(ruta).text
        visto += re.findall(patron, t)
        paginas += 1
        assert paginas < 500, "la lista no se acaba"
        m = re.search(r"href='/crm([^'#]+)[^']*'>" + siguiente + "</a>", t)
        ruta = html.unescape(m[1]) if m else None
    return visto, paginas


def completas(c, datos):
    """Por páginas se tiene que llegar a todo, una vez a cada cosa, y a la tarjeta que se pide."""
    fallos = []

    def igual(que, visto, esperado):
        if sorted(visto) != sorted(esperado):
            fallos.append(f"{que}: salen {len(visto)}, {len(set(visto))} distintos, de {len(esperado)}")

    quotes = [q for x in datos["contacts"] for q in x["quotes"]]
    facturas, proyectos = datos["dashboard"]["invoices"], datos["dashboard"]["projects"]
    aceptados = [q["number"] for q in quotes if q["status"] == "Aceptado"]
    visto, paginas = recorrer(c, "/documentos", r"<tr><td><a href='/crm/p/\d+/\d+'>([^<]+)</a>")
    igual("Presupuestos", visto, [q["number"] for q in quotes])
    igual("Informe", recorrer(c, "/informe", r"<a class=row href='/crm/p/\d+/\d+'><div><span>[^<]* · (P-[^<]+)</span>")[0], [q["number"] for q in quotes if q["status"] in ("Borrador", "Enviado")])
    # Cobros y el tablero de proyectos tienen varias listas: se recorre cada una por su lado.
    trozo = lambda t, desde, hasta: t.split(desde, 1)[-1].split(hasta, 1)[0] if desde in t else ""

    def grupo(ruta, g, desde, hasta, patron):
        visto, p, antes = [], 1, None
        while True:
            t = trozo(c.get(f"{ruta}{'&' if '?' in ruta else '?'}g={g}&p={p}").text, desde, hasta)
            ahora = re.findall(patron, t)
            visto += ahora
            if not re.search(r"'>Siguiente</a>", t):
                return visto
            p += 1

    igual("Facturas por hacer", grupo("/cobros", 0, "<h2 id=grupo-0>", "<h2 id=grupo-1>", r"<article class=inv id='([^']+)'"), [k for k in aceptados if k not in facturas])
    registradas = grupo("/cobros", 1, "<h2 id=grupo-1>", "<article id=facturas>", r"<article class=inv id='([^']+)'")
    igual("Facturas registradas", registradas, list(facturas))
    pendiente = [facturas[k]["payment"] == "Pendiente" for k in registradas if k in facturas]
    if pendiente != sorted(pendiente, reverse=True):
        fallos.append("Cobros: no salen primero las pendientes")
    igual("Contratos por preparar", grupo("/contratos", 0, "<section id=grupo-0>", "</section>", r"<a class=link href='/crm/p/\d+/\d+'>[^<]* · (P-[^<]+)</a>"), aceptados)
    tarjeta = r"<article class=kcard id='([^']+)'"
    en = lambda vista, fase: grupo(vista, fase, f"<section class=klane id=grupo-{fase} ", "</section>", tarjeta)
    fase = lambda f, archivado: [k for k in aceptados if (proyectos.get(k) or {}).get("phase", 0) == f and (proyectos.get(k) or {}).get("archived", False) == archivado]
    for f in range(3):
        igual(f"Proyectos, columna {f}", en("/proyectos", f), fase(f, False))
        igual(f"Archivo, columna {f}", en("/proyectos?view=archive", f), fase(f, True))
    for ruta, claves in [("/cobros", registradas), ("/proyectos", fase(0, False))]:
        for k in (claves[0], claves[len(claves) // 2], claves[-1]):
            if f" id='{k}'" not in c.get(f"{ruta}?ver={k}").text:
                fallos.append(f"{ruta}: no se llega a {k}")
    print(f"  Presupuestos sale entero en {paginas} páginas" if not fallos else "  FALTAN COSAS EN LAS PÁGINAS", flush=True)
    return fallos


def medir(n, molde):
    dir = tempfile.mkdtemp(prefix="pul-fichas-")
    lento = []
    try:
        lineas = molde["copia"].split("\n")
        datos = json.loads(lineas[0])
        facturas, proyectos = llenar(datos, n)
        copia = "\n".join([json.dumps(datos, ensure_ascii=False)] + lineas[1:])
        for clave in molde["claves"]:
            pathlib.Path(dir, clave).write_bytes(molde["claves"][clave])
        c = Crm(dir=dir, memoria=TOPE or None)
        cuesta, r = ms(lambda: subprocess.run([c.exe, "restore"], input=copia.encode(), cwd=dir, env=c.env(), capture_output=True))
        assert r.returncode == 0, r.stderr.decode()[-400:]
        shutil.copy(molde["acceso"], pathlib.Path(dir, "access.redb"))
        arranca, _ = ms(c.start)
        try:
            c.seeds = dict(molde["semillas"])
            for who in c.seeds:
                c.login(who)
            print(f"\n{n} fichas, {facturas} facturas y {proyectos} proyectos · base {os.path.getsize(dir + '/crm.redb') / 1048576:.0f} MB · restaurar {cuesta / 1000:.1f} s · arrancar {arranca:.0f} ms", flush=True)

            def anota(que, tiempos, extra=""):
                medio, peor = statistics.median(tiempos), max(tiempos)
                print(f"  {que:34} {medio:7.0f} ms   el peor {peor:6.0f}{extra}", flush=True)
                if LIMITE and medio > LIMITE:
                    lento.append(f"{que} con {n} fichas: {medio:.0f} ms")

            medio = next(x for x in range(n // 2, n) if x % 10 == 1)
            clave = f"P-{medio:04d}-001"
            con_proyecto = f"P-{n // 20 * 10:04d}-001"
            for que, ruta in [
                ("Inicio", ""), ("Contactos", "/contactos"), ("Contactos, última página", "/contactos?p=999999"), ("Contactos, buscar", "/contactos?q=ferrer+talleres"),
                ("Una ficha", f"/f/{medio}"), ("Agenda", "/agenda"), ("Tablero", "/tablero"), ("Presupuestos", "/documentos"), ("Contratos", "/contratos"),
                ("Cobros", "/cobros"), ("Una factura", f"/facturas/{clave}"), ("Facturas en CSV", "/facturas.csv"), ("Facturación histórica", "/historico"),
                ("Proyectos", "/proyectos"), ("Proyectos archivados", "/proyectos?view=archive"), ("Cronograma", "/proyectos?view=gantt"), ("Un proyecto", f"/proyectos?open={con_proyecto}"),
                ("Nuevo proyecto", "/proyectos?open=new"), ("Informe", "/informe"),
                ("Por revisar", "/revisar"), ("Programar una actividad", "/agenda/nueva"), ("Escribir un correo", "/buzon/redactar"), ("Catálogo", "/catalogo"), ("Exportar", "/datos"), ("Equipo", "/ajustes/equipo"), ("Ajustes", "/ajustes"),
            ]:
                primero, r = ms(lambda: c.get(ruta))
                if r.status != 200:
                    print(f"  {que:34} no se abre: {r.status}")
                    continue
                peso = len(r.raw) / 1024
                if peso > PESO and not ruta.endswith(".csv"):
                    lento.append(f"{que} con {n} fichas: {peso:.0f} KB")
                anota(que, [ms(lambda: c.get(ruta))[0] for _ in range(VECES)], f"   {peso:6.0f} KB   la primera {primero:.0f}")
            lento.extend(completas(c, datos))
            for que, ruta in [("Inicio, de una comercial", ""), ("Contactos, de una comercial", "/contactos"), ("Presupuestos, de una comercial", "/documentos")]:
                peso = len(c.get(ruta, who=REP).raw) / 1024
                anota(que, [ms(lambda: c.get(ruta, who=REP))[0] for _ in range(VECES)], f"   {peso:6.0f} KB")

            def escribe(que, ruta, datos):
                tiempos = []
                for k in range(VECES):
                    t, r = ms(lambda: c.post(ruta, datos(k)))
                    assert r.status == 303, (que, r.status, text(r.text)[:300])
                    tiempos.append(t)
                anota(que, tiempos)

            escribe("Dar de alta una ficha", "/guardar", lambda k: dict(op="alta", name=f"Nueva {k}", company=f"Nueva {k}", email=f"nueva{k}@nueva.example", phone=""))
            escribe("Apuntar una nota", "/guardar", lambda k: dict(op="nota", id=medio, text=f"Nota {k}"))
            escribe("Programar un seguimiento", "/guardar", lambda k: dict(op="tarea", id=medio, text=f"Llamar {k}", date=dia(k + 1)))
            escribe("Crear un presupuesto", "/guardar", lambda k: dict(op="presupuesto", id=medio, index=0, text="Tienda online", qty=1, price="100", rate=21))
            deudor = next(x for x in range(n // 2, n) if x % 20 == 1)
            pago = f"P-{deudor:04d}-001"
            escribe("Apuntar un cobro", "/cobros", lambda k: dict(key=pago, reference=f"F-{deudor:06d}", rev=k, amount="1", note="A cuenta", op="pay"))
            rev = lambda: int((re.search(r"name=rev value=(\d+)", c.get("/proyectos?open=" + clave).text) or [0, 0])[1])
            escribe("Añadir una tarea a un proyecto", "/proyectos", lambda k: dict(key=clave, rev=rev(), task=f"Tarea {k}"))
            tarda, _ = ms(lambda: subprocess.check_output([c.exe, "snapshot"], env=c.env()))
            muertes = [l for l in c.grupo("memory.events").splitlines() if l.startswith("oom_kill ")]
            memoria = f"memoria {mb(c, 'memory.current'):.0f} MB, la mayor {mb(c, 'memory.peak'):.0f} MB · {muertes[0]}" if muertes else "sin medir la memoria"
            print(f"  Copia de los datos: {tarda / 1000:.1f} s · {memoria}", flush=True)
        finally:
            c.stop()
    finally:
        shutil.rmtree(dir, ignore_errors=True)
    return lento


def main():
    tallas = [int(a) for a in sys.argv[1:]] or [100, 1000, 10000]
    with Crm() as c:
        c.seed()
        molde = dict(copia=subprocess.check_output([c.exe, "snapshot"], env=c.env()).decode(), semillas=dict(c.seeds), acceso=os.path.join(c.dir, "access.redb"))
        molde["claves"] = {k: pathlib.Path(c.dir, k).read_bytes() for k in ("pulsepyme-totp", "pulsepyme-agents")}
        c.stop()
        lento = [x for n in tallas for x in medir(n, molde)]
    for x in lento:
        print("FALLA: " + x)
    sys.exit(1 if lento else 0)


if __name__ == "__main__":
    main()
