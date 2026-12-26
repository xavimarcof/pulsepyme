#!/usr/bin/env python3
"""Prueba de carga de «Equipo y permisos»: 50 usuarios, 30 simultáneos y picos de 40.

Siembra una empresa ficticia (1 propietaria y 49 comerciales con su cartera) y lanza la
misma carga sobre dos copias idénticas de esos datos: una con todos de comerciales y otra
con una plantilla variada (todos los roles, equipos y departamentos), que es el caso real.

Cada instancia corre en un ámbito de systemd con el mismo tope de memoria que el
servicio real (256 MB, sin intercambio). No se envía nada fuera del servidor.

    BIN=/ruta/al/binario python3 tests/permisos/rendimiento.py [segundos]
"""
import json, os, pathlib, random, shutil, statistics, sys, tempfile, threading, time

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1] / "importacion"))
from crm import Crm  # noqa: E402

RAIZ = pathlib.Path(__file__).resolve().parents[2]
EXE = os.environ.get("BIN", str(RAIZ / "target/release/mostrador"))
TOPE = os.environ.get("TOPE", "256M")
D = "carga.example"
OWNER = f"direccion@{D}"
REPS = [f"comercial{i:02d}@{D}" for i in range(1, 50)]
ORIGIN = "https://carga.example"
ENTORNO = {"CRM_ORIGIN": ORIGIN}
POR_COMERCIAL = int(os.environ.get("FICHAS", "40"))  # 49 × 40 = 1.960 fichas
PIENSA = float(os.environ.get("PIENSA", "1.0"))  # pausa media entre dos acciones de una persona


class Banco(Crm):
    def __init__(self, exe, dir):
        super().__init__(exe=exe, dir=dir, env=dict(ENTORNO), memoria=TOPE)

    def req(self, method, path, body=None, ctype=None, who=None, origin=None, cookie=None, headers=None):
        return super().req(method, path, body, ctype, who or OWNER, ORIGIN if origin is None else origin, cookie, headers)


def sembrar(dir):
    """Datos de partida."""
    c = Banco(EXE, dir).start()
    try:
        c.enroll(OWNER)
        assert c.post("/ajustes/empresa", dict(name="Carga Demo", legal="Carga Demo S.L.", tax="12345678Z", address="Calle Uno 1, Madrid", site="", sender=f"hola@{D}")).status == 303
        for i in range(1, 9):
            c.post("/guardar", dict(op="producto", text=f"Servicio {i}", price=str(100 * i), rate=21))
        fichas, n = {}, 0
        for rep in REPS:
            c.comercial(rep)
            fichas[rep] = []
            for k in range(POR_COMERCIAL):
                n += 1
                r = c.post("/guardar", dict(op="alta", name=f"Cliente {n:04d}", company=f"Empresa {n:04d} S.L.", email=f"cliente{n:04d}@clientes.example", phone=f"600{n:06d}"), who=rep)
                assert r.status == 303, (r.status, r.text[-200:])
                fichas[rep].append(n)
                if k % 4 == 0:
                    c.post("/guardar", dict(op="nota", id=n, text="Primera llamada hecha. Pide propuesta."), who=rep)
                if k % 5 == 0:
                    c.post("/guardar", dict(op="tarea", id=n, text="Llamar para seguimiento", date=time.strftime("%Y-%m-%d", time.localtime(time.time() + 86400 * (k % 9)))), who=rep)
                if k % 8 == 0:
                    c.post("/guardar", dict(op="presupuesto", id=n, index=0, text="Servicio 3", qty=1, price="300", rate=21), who=rep)
        semillas = dict(c.seeds)
    finally:
        c.stop()
    json.dump({"fichas": fichas, "semillas": semillas}, open(os.path.join(dir, "carga.json"), "w"))
    return fichas, semillas


def entrar(c, semillas):
    """Sesión nueva para cada persona en una instancia recién arrancada."""
    from crm import acceso, otp
    for who, seed in semillas.items():
        for off in (0, 1, -1):
            r = acceso.entrar(c.puerta(who), who, lambda: otp(seed, off))
            if acceso.sesion(r):
                c.sessions[who] = acceso.sesion(r)
                break
        else:
            raise RuntimeError(f"no entra {who}: {r.status}")
    c.seeds.update(semillas)


def cpu(c):
    for l in c.grupo("cpu.stat").splitlines():
        if l.startswith("usage_usec "):
            return int(l.split()[1]) / 1e6
    return float("nan")


def mb(c, que="memory.peak"):
    v = c.grupo(que)
    return int(v) / 1048576 if v.isdigit() else float("nan")


class Persona(threading.Thread):
    """Una persona usando el CRM: sobre todo consulta; una de cada siete acciones escribe."""

    def __init__(self, c, who, fichas, propias, hasta, piensa, rng, variado):
        super().__init__(daemon=True)
        self.c, self.who, self.fichas, self.propias, self.hasta, self.piensa, self.rng = c, who, fichas, propias, hasta, piensa, rng
        self.variado = variado
        self.muestras = []  # (tipo, segundos, estado)

    def paso(self):
        r, mio = self.rng, self.propias
        ficha = r.choice(mio) if mio else r.choice(self.fichas)
        x = r.random()
        if x < 0.14:
            op = r.choice(["nota", "nota", "tarea", "fase"])
            form = {"nota": dict(op="nota", id=ficha, text="Nota durante la prueba de carga."),
                    "tarea": dict(op="tarea", id=ficha, text="Tarea de la prueba", date="2031-01-15"),
                    "fase": dict(op="fase", id=ficha, stage=r.choice(["Lead", "Oportunidad"]))}[op]
            return "escritura", lambda: self.c.post("/guardar", form, who=self.who)
        rutas = [("", 20), ("/contactos", 18), (f"/f/{ficha}", 26), ("/tablero", 8), ("/agenda", 8), ("?q=Cliente+00", 6), ("/documentos", 5), ("/proyectos", 5), ("/informe", 4)]
        if self.variado:
            rutas += [("/cobros", 4), ("/ajustes/equipo", 2), ("/cuenta", 2)]
        total = sum(w for _, w in rutas)
        y = r.random() * total
        for path, w in rutas:
            y -= w
            if y <= 0:
                return "lectura", lambda: self.c.get(path, who=self.who)
        return "lectura", lambda: self.c.get("", who=self.who)

    def run(self):
        while time.time() < self.hasta:
            tipo, f = self.paso()
            t = time.time()
            try:
                estado = f().status
            except Exception:
                estado = 0
            self.muestras.append((tipo, time.time() - t, estado))
            if self.piensa:
                time.sleep(self.rng.uniform(0.4, 1.6) * self.piensa)


def pct(v, p):
    v = sorted(v)
    return v[min(len(v) - 1, int(len(v) * p))] if v else float("nan")


def tanda(c, usuarios, fichas, n, segundos, piensa, variado=False, semilla=7):
    """n personas a la vez durante un rato. Devuelve una línea de resultados."""
    rng = random.Random(semilla + n)
    todas = [f for v in fichas.values() for f in v]
    elegidos = rng.sample(usuarios, n)
    hasta = time.time() + segundos
    gente = [Persona(c, who, todas, fichas.get(who, []), hasta, piensa, random.Random(semilla * 1000 + i), variado) for i, who in enumerate(elegidos)]
    cpu0, t0 = cpu(c), time.time()
    for g in gente:
        g.start()
    for g in gente:
        g.join()
    dt, dcpu = time.time() - t0, cpu(c) - cpu0
    m = [x for g in gente for x in g.muestras]
    lect = [s for t, s, _ in m if t == "lectura"]
    escr = [s for t, s, _ in m if t == "escritura"]
    # 303 tras escribir y 200 al leer son lo normal; 403/404 cuentan como respuesta correcta del
    # control de acceso (p. ej. un perfil sin facturación que pide /cobros). Error = 5xx o sin respuesta.
    errores = sum(1 for _, _, e in m if e == 0 or e >= 500)
    negadas = sum(1 for _, _, e in m if e in (403, 404))
    todo = lect + escr
    ms = lambda v: f"{v * 1000:6.1f}"
    return dict(
        personas=n, piensa=piensa, peticiones=len(m), por_segundo=round(len(m) / dt, 1), errores=errores, negadas=negadas,
        media=statistics.mean(todo) * 1000, p50=pct(todo, 0.5) * 1000, p95=pct(todo, 0.95) * 1000, p99=pct(todo, 0.99) * 1000, peor=max(todo) * 1000,
        escr_media=statistics.mean(escr) * 1000 if escr else float("nan"), escr_p95=pct(escr, 0.95) * 1000, escr_p99=pct(escr, 0.99) * 1000, escr_peor=max(escr) * 1000 if escr else float("nan"),
        cpu=round(100 * dcpu / dt, 1), memoria=round(mb(c, "memory.current"), 1), pico=round(mb(c), 1),
    )


def linea(nombre, r):
    return (f"{nombre:<34} {r['personas']:>2} pers. · {r['por_segundo']:>6} pet/s · {r['peticiones']:>5} pet. · errores {r['errores']} · "
            f"media {r['media']:6.1f} ms · p50 {r['p50']:6.1f} · p95 {r['p95']:6.1f} · p99 {r['p99']:6.1f} · peor {r['peor']:7.1f} | "
            f"escrituras: media {r['escr_media']:6.1f} · p95 {r['escr_p95']:6.1f} · p99 {r['escr_p99']:6.1f} · peor {r['escr_peor']:7.1f} | "
            f"CPU {r['cpu']:5.1f} % · memoria {r['memoria']:5.1f} MB (pico {r['pico']:5.1f})")


def unitario(c, who, paths, veces=150):
    """Coste por petición sin concurrencia: la misma página muchas veces seguidas."""
    out = {}
    for p in paths:
        for _ in range(5):
            c.get(p, who=who)
        t = []
        for _ in range(veces):
            a = time.perf_counter()
            c.get(p, who=who)
            t.append(time.perf_counter() - a)
        out[p] = statistics.median(t) * 1000
    return out


def variar(c):
    """Plantilla real: reparte roles, crea departamentos y equipos."""
    eq = "/ajustes/equipo"
    roles = ["administrador", "director-comercial", "director-comercial", "facturacion", "facturacion", "contabilidad", "responsable-proyectos",
             "responsable-proyectos", "trabajador", "trabajador", "trabajador", "atencion-cliente", "atencion-cliente", "marketing", "solo-lectura"]
    # La sesión de la propietaria acaba de pasar el segundo factor: no hace falta otro código.
    for i, rol in enumerate(roles):
        r = c.post(f"{eq}/usuarios", dict(op="rol", id=i + 2, rol=rol))
        assert r.status == 303, (rol, r.status, r.text[-300:])
    # Dos departamentos y cuatro equipos de ventas con los 34 comerciales restantes.
    ids = list(range(2, 51))
    comerciales = ids[len(roles):]
    grupos = [("departamento", "Comercial", 3, [3, 4] + comerciales), ("departamento", "Administración", 2, ids[3:6])]
    for k in range(4):
        grupos.append(("equipo", f"Ventas {k + 1}", 3 if k < 2 else 4, comerciales[k::4]))
    for tipo, nombre, jefe, miembros in grupos:
        form = [("op", "grupo_crear"), ("tipo", tipo), ("nombre", nombre), ("descripcion", ""), ("responsable", jefe), ("miembros", "1"), ("color", "azul")] + [("miembro", m) for m in miembros]
        r = c.post(f"{eq}/grupos", form)
        assert r.status == 303, (nombre, r.status, r.text[-300:])


def medir(nombre, origen, segundos, fichas, semillas, variado=False):
    dir = tempfile.mkdtemp(prefix="mos-carga-")
    shutil.rmtree(dir)
    shutil.copytree(origen, dir, ignore=shutil.ignore_patterns("*.sock", "salida.log", "carga.json"))
    c = Banco(EXE, dir).start()
    filas = []
    try:
        t = time.time()
        entrar(c, semillas)
        t_entrar = time.time() - t
        if variado:
            variar(c)
        usuarios = [OWNER] + REPS
        reposo = mb(c, "memory.current")
        rep = REPS[20]
        uno = unitario(c, rep, ["", "/contactos", f"/f/{fichas[rep][0]}", "/tablero"])
        uno_dir = unitario(c, OWNER, ["", "/contactos"], 40)
        filas.append((f"{nombre} · uso normal", tanda(c, usuarios, fichas, 30, segundos, PIENSA, variado)))
        filas.append((f"{nombre} · pico", tanda(c, usuarios, fichas, 40, max(10, segundos // 2), PIENSA, variado)))
        filas.append((f"{nombre} · saturación", tanda(c, usuarios, fichas, 40, max(10, segundos // 3), 0, variado)))
        oom = [l for l in c.grupo("memory.events").splitlines() if l.startswith("oom_kill ")]
        for n, r in filas:
            print(linea(n, r), flush=True)
        print(f"{nombre} · una persona, sin concurrencia (mediana): comercial " + " · ".join(f"{p or '/'} {v:.1f} ms" for p, v in uno.items())
              + " | dirección " + " · ".join(f"{p or '/'} {v:.1f} ms" for p, v in uno_dir.items())
              + f" | 50 entradas con 2FA {t_entrar:.1f} s · memoria en reposo {reposo:.1f} MB · {oom[0] if oom else 'oom ?'}", flush=True)
        return {"nombre": nombre, "tandas": [dict(r, nombre=n) for n, r in filas], "unitario": uno, "unitario_direccion": uno_dir, "reposo": reposo, "oom": oom[0] if oom else ""}
    finally:
        c.stop()
        shutil.rmtree(dir, ignore_errors=True)


if __name__ == "__main__":
    segundos = int(sys.argv[1]) if len(sys.argv) > 1 else 60
    origen = tempfile.mkdtemp(prefix="mos-carga-origen-")
    try:
        t = time.time()
        fichas, semillas = sembrar(origen)
        print(f"Datos: 50 usuarios, {sum(len(v) for v in fichas.values())} fichas, sembrados en {time.time() - t:.0f} s · tope de memoria {TOPE} · pausa media entre acciones {PIENSA} s", flush=True)
        out = [
            medir("todos comerciales", origen, segundos, fichas, semillas),
            medir("roles y equipos", origen, segundos, fichas, semillas, variado=True),
        ]
        if os.environ.get("SALIDA"):
            json.dump(out, open(os.environ["SALIDA"], "w"), ensure_ascii=False, indent=1)
    finally:
        shutil.rmtree(origen, ignore_errors=True)
