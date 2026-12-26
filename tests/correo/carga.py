#!/usr/bin/env python3
"""Prueba de carga del correo con datos ficticios.

    BIN=/ruta/al/binario python3 -B tests/correo/carga.py [100 1000 10000 100000] [--salida DIR]

Para cada tamaño levanta una instancia aislada del CRM dentro de un ámbito de systemd con el
mismo tope que el servicio real (`MemoryMax=256M`, sin intercambio), la une al simulador de
proveedores, hace crecer el buzón compartido «hola@» con mensajes sintéticos hasta ese tamaño
y lo sincroniza entero (ventana «todo»). Después mide:

  · sincronización: duración total y ritmo (mensajes por segundo);
  · memoria: pico del ámbito (`memory.peak`) y de la instancia (`VmHWM`), y si el núcleo ha
    tenido que matar el proceso (`oom_kill`);
  · disco: tamaño de la base de correo;
  · en serie: bandeja, segunda página, «Todos», abrir mensaje, búsqueda por asunto/remitente,
    búsqueda en el cuerpo, búsqueda de una referencia concreta y contadores (`/buzon/estado`)
    — p50, p95, p99 y máximo. Con la ventana «todo el buzón» la primera lectura solo trae
    cabeceras y extracto: el cuerpo se pide al proveedor (aquí, el simulador) al abrir cada
    mensaje, así que «abrir mensaje» incluye esa descarga y la búsqueda en el cuerpo solo
    alcanza a lo ya descargado;
  · en concurrencia: 50 personas con sesión abierta (las de la plantilla y 46 altas ficticias),
    con una mezcla de bandeja, lectura, búsqueda y contadores, de dos maneras: con ritmo
    humano (30 personas durante 45 s y 40 durante 30 s, cada una con una acción cada 2 a 6 s)
    y a saturación (30 conexiones durante 20 s y 40 durante 10 s pidiendo sin pausa).

Los tiempos incluyen el cliente de pruebas (Python, una conexión nueva por petición por un
socket Unix): son una cota superior de lo que tarda el servidor. No se descarta ninguna
muestra y no se repite una medición para mejorarla. Nada sale a la red.
"""
import concurrent.futures, json, os, pathlib, random, re, statistics, sys, tempfile, threading, time

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
from arnes import Correo, JSON, D, OWNER, login  # noqa: E402

HOLA = f"hola@{D}"
PERSONAS = ["ana", "bruno", "carla", "javi"]          # ven «hola@»: abierto a quien tiene bandeja
PALABRAS_ASUNTO = ["presupuesto", "dominio", "galeria", "catalogo", "reunion"]
PALABRAS_CUERPO = ["propuesta", "semana", "revisado", "sintetico"]


def pct(xs, p):
    xs = sorted(xs)
    return xs[min(len(xs) - 1, int(round(p / 100 * (len(xs) - 1))))] if xs else 0.0


def resumen(xs):
    return {"n": len(xs), "p50": round(pct(xs, 50), 1), "p95": round(pct(xs, 95), 1), "p99": round(pct(xs, 99), 1), "max": round(max(xs), 1) if xs else 0.0,
            "media": round(statistics.fmean(xs), 1) if xs else 0.0}


def memoria(c):
    """(pico del ámbito en MiB, pico de la instancia en MiB, procesos matados por memoria)."""
    pico = hwm = 0.0
    muertes = 0
    for raiz in (f"/sys/fs/cgroup/system.slice/{c.unidad}.scope", f"/sys/fs/cgroup/user.slice/{c.unidad}.scope"):
        try:
            pico = int(pathlib.Path(raiz, "memory.peak").read_text()) / 1048576
            for l in pathlib.Path(raiz, "memory.events").read_text().splitlines():
                if l.startswith("oom_kill "):
                    muertes = int(l.split()[1])
            break
        except OSError:
            continue
    try:
        for l in pathlib.Path(f"/proc/{c.proc.pid}/status").read_text().splitlines():
            if l.startswith("VmHWM:"):
                hwm = int(l.split()[1]) / 1024
    except OSError:
        pass
    return round(pico, 1), round(hwm, 1), muertes


def cronometra(f):
    t = time.perf_counter()
    r = f()
    return (time.perf_counter() - t) * 1000, r


def mide(n, salida):
    fila = {"mensajes_pedidos": n}
    with Correo(memoria="256M") as c:
        c.preparar(sincroniza=True, ventana=90)
        H = c.ids[HOLA]
        base = c.ctl("stats")["accounts"][HOLA]["messages"]
        crece = max(0, n - base)
        if crece:
            c.ctl("scale", account=HOLA, n=crece)
        # La ventana solo se puede cambiar con la lectura reiniciada, y «todo el buzón» pide
        # confirmación expresa (`todo_ok`).
        r = c.post("/ajustes/correo", [("op", "reiniciar"), ("id", H)])
        assert r.status == 303, r.status
        c.configurar(H, nombre="Atención general", todos=1, ventana=0, todo_ok=1, ai=1)
        # ── sincronización completa ──
        t0, nuevos, llamadas = time.perf_counter(), 0, 0
        while True:
            r = c.post("/buzon/sincronizar", {"c": H}, headers=JSON)
            d = json.loads(r.text)
            llamadas += 1
            assert r.status == 200 and d["ok"], (r.status, r.text[:200])
            nuevos += d["nuevos"]
            if not d["quedan"]:
                break
            if llamadas > 5000:
                raise RuntimeError("la sincronización no termina")
        dur = time.perf_counter() - t0
        total = c.ctl("stats")["accounts"][HOLA]["messages"]
        est = json.loads(c.get(f"/buzon/estado?c={H}").text)
        en_crm = sum(est["t"].get(k, 0) for k in ("todos", "spam", "papelera"))
        fila.update(mensajes_en_proveedor=total, mensajes_en_crm=en_crm, nuevos_en_la_lectura=nuevos, sincronizacion_s=round(dur, 1),
                    mensajes_por_s=round(nuevos / dur, 1) if dur else 0, llamadas_de_sincronizacion=llamadas)
        fila["base_de_correo_MiB"] = round(os.path.getsize(os.path.join(c.dir, "mail.redb")) / 1048576, 1) if os.path.exists(os.path.join(c.dir, "mail.redb")) else None
        fila["memoria_tras_sincronizar_MiB"] = memoria(c)[:2]
        print(f"  {n}: sincronizados {en_crm} de {total} en {dur:.0f} s; memoria {fila['memoria_tras_sincronizar_MiB']}", flush=True)

        # ── 50 personas con acceso, cada una con su sesión ──
        # A las cuatro de la plantilla que ven «hola@» se suman 46 altas ficticias con perfiles
        # que traen la bandeja compartida (administración y dirección comercial).
        sesiones = [(login(k), c.sessions[login(k)]) for k in PERSONAS]
        for k in range(46):
            quien = f"carga{k + 1:02d}@{D}"
            r = c.post("/ajustes/equipo/usuarios", dict(op="crear", login=quien, nombre="Carga", apellidos=f"Número {k + 1}", cargo="Persona de carga",
                                                       rol="administrador" if k % 2 else "director-comercial", modo="activar", inicio="2026-01-01", responsable=1))
            assert r.status == 303, (quien, r.status, r.text[:200])
            c.enroll(quien)
            assert c.get("/buzon/estado", who=quien).status == 200, quien
            sesiones.append((quien, c.sessions[quien]))
        fila["personas_con_sesion"] = len(sesiones)
        ids = [int(x) for x in re.findall(r"data-id=(\d+)", c.get(f"/buzon?c={H}").text)]
        ids += [int(x) for x in re.findall(r"data-id=(\d+)", c.get(f"/buzon?c={H}&p=50").text)]
        assert ids, "la bandeja no trae filas"
        rnd = random.Random(7)

        def pide(ruta, sesion=None):
            quien, galleta = sesion or sesiones[0]
            ms, r = cronometra(lambda: c.req("GET", ruta, who=quien, cookie=galleta))
            return ms, r.status

        rutas = {
            "bandeja": lambda: f"/buzon?c={H}",
            "bandeja_pagina_2": lambda: f"/buzon?c={H}&p=50",
            "todos_los_correos": lambda: "/buzon?v=todos",
            "abrir_mensaje": lambda: f"/buzon/m/{rnd.choice(ids)}?parcial=1",
            "buscar_asunto_o_remitente": lambda: f"/buzon?q={rnd.choice(PALABRAS_ASUNTO)}",
            "buscar_en_el_cuerpo": lambda: f"/buzon?q={rnd.choice(PALABRAS_CUERPO)}",
            "buscar_dos_palabras": lambda: f"/buzon?q={rnd.choice(PALABRAS_ASUNTO)}+{rnd.choice(PALABRAS_CUERPO)}",
            "buscar_una_referencia": lambda: f"/buzon?q={1000 + rnd.randrange(max(1, n))}",
            "contadores": lambda: "/buzon/estado",
        }
        serie = {}
        for nombre, ruta in rutas.items():
            pide(ruta())                                     # una petición previa: caché de disco caliente
            ts, mal = [], 0
            for _ in range(40):
                ms, st = pide(ruta())
                ts.append(ms)
                mal += st != 200
            serie[nombre] = dict(resumen(ts), errores=mal)
        fila["en_serie_ms"] = serie

        def tanda(hilos, segundos, pausa=None):
            """Sin `pausa`, cada conexión pide sin descanso (saturación). Con `pausa=(a, b)`, cada
            persona espera entre `a` y `b` segundos entre una acción y la siguiente."""
            fin, tiempos, errores, candado = time.perf_counter() + segundos, {}, [0], threading.Lock()
            mezcla = ["bandeja"] * 5 + ["abrir_mensaje"] * 3 + ["buscar_asunto_o_remitente", "buscar_en_el_cuerpo", "contadores"]

            def uno(k):
                r_ = random.Random(k)
                if pausa:
                    time.sleep(r_.uniform(0, pausa[1]))      # no empiezan todas a la vez
                while time.perf_counter() < fin:
                    nombre = r_.choice(mezcla)
                    ms, st = pide(rutas[nombre](), sesiones[r_.randrange(len(sesiones))])
                    with candado:
                        tiempos.setdefault(nombre, []).append(ms)
                        errores[0] += st != 200
                    if pausa:
                        time.sleep(r_.uniform(*pausa))
            t = time.perf_counter()
            with concurrent.futures.ThreadPoolExecutor(hilos) as ex:
                list(ex.map(uno, range(hilos)))
            dur_ = time.perf_counter() - t
            todas = [x for v in tiempos.values() for x in v]
            return {"conexiones": hilos, "segundos": round(dur_, 1), "peticiones": len(todas), "por_segundo": round(len(todas) / dur_, 1), "errores": errores[0],
                    "todas_ms": resumen(todas), "por_tipo_ms": {k: resumen(v) for k, v in sorted(tiempos.items())}}

        # Uso con ritmo humano: una acción cada 2 a 6 segundos por persona (4 s de media).
        fila["ritmo_30"] = tanda(30, 45, (2, 6))
        fila["ritmo_40"] = tanda(40, 30, (2, 6))
        fila["concurrencia_30"] = tanda(30, 20)
        fila["pico_40"] = tanda(40, 10)
        pico, hwm, muertes = memoria(c)
        fila.update(memoria_pico_ambito_MiB=pico, memoria_pico_proceso_MiB=hwm, muertes_por_memoria=muertes, proceso_vivo=c.proc.poll() is None)
        r = c.get("/buzon/estado")
        fila["responde_al_final"] = r.status == 200
    print(f"  {n}: bandeja p95 {serie['bandeja']['p95']} ms · abrir p95 {serie['abrir_mensaje']['p95']} ms · buscar cuerpo p95 {serie['buscar_en_el_cuerpo']['p95']} ms · "
          f"30 personas con pausas p95 {fila['ritmo_30']['todas_ms']['p95']} ms · 30 conexiones sin pausa p95 {fila['concurrencia_30']['todas_ms']['p95']} ms · pico memoria {pico} MiB", flush=True)
    salida.mkdir(parents=True, exist_ok=True)
    (salida / f"carga-{n}.json").write_text(json.dumps(fila, ensure_ascii=False, indent=1))
    return fila


def main():
    args = sys.argv[1:]
    salida = pathlib.Path(tempfile.gettempdir(), "carga-correo")
    if "--salida" in args:
        i = args.index("--salida")
        salida = pathlib.Path(args[i + 1])
        del args[i:i + 2]
    tamanos = [int(x) for x in args] or [100, 1000, 10000, 100000]
    salida.mkdir(parents=True, exist_ok=True)
    print(f"Carga del correo · binario {os.environ.get('BIN', 'target/release/mostrador')} · tope 256 MiB", flush=True)
    filas = []
    for n in tamanos:
        try:
            filas.append(mide(n, salida))
        except Exception as e:                                # un tamaño que falla se anota tal cual
            print(f"  {n}: FALLO {type(e).__name__}: {e}", flush=True)
            filas.append({"mensajes_pedidos": n, "fallo": f"{type(e).__name__}: {e}"})
            (salida / f"carga-{n}.json").write_text(json.dumps(filas[-1], ensure_ascii=False, indent=1))
    (salida / "carga.json").write_text(json.dumps(filas, ensure_ascii=False, indent=1))
    return 0 if all("fallo" not in f for f in filas) else 1


if __name__ == "__main__":
    sys.exit(main())
