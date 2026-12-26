#!/usr/bin/env python3
"""Carga de «Integraciones»: muchas cuentas IMAP sincronizando a la vez, bajo los topes reales.

    BIN=… python3 -B tests/integraciones/carga_cuentas.py [1 5 20 50] [--total 100000] [--salida DIR]

El CRM corre en un ámbito de systemd con MemoryMax=256M, sin intercambio. Para cada número de cuentas
reparte `--total` mensajes ficticios (con 1 y 5 cuentas, 10.000, para no repetir la misma medida),
las conecta con el asistente y mide:
  · la primera descarga de todas en segundo plano: duración, CPU del CRM y del operario, memoria;
  · la bandeja MIENTRAS sincronizan: una persona, y 40 personas con ritmo humano (una acción cada 2-6 s);
  · después: las mismas 40 personas sin descarga, y una pasada incremental de todas las cuentas.
No se descarta ninguna muestra. Los tiempos incluyen el cliente de pruebas (Python).
"""
import concurrent.futures, json, os, pathlib, random, re, statistics, sys, tempfile, threading, time
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from banco import Inte, JSON, OWNER  # noqa: E402
from carga import memoria  # noqa: E402  (tests/correo/carga.py, por el orden de sys.path)


def pct(xs, p):
    xs = sorted(xs)
    return round(xs[min(len(xs) - 1, int(len(xs) * p))], 1) if xs else 0


def cpu(pid):
    a = pathlib.Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(a[11]) + int(a[12])) / os.sysconf("SC_CLK_TCK")


def rss(pid, k="VmHWM"):
    return round(next(int(l.split()[1]) for l in open(f"/proc/{pid}/status") if l.startswith(k)) / 1024, 1)


def resumen(xs):
    return {"n": len(xs), "p50": pct(xs, .5), "p95": pct(xs, .95), "max": round(max(xs), 1) if xs else 0}


def personas(c, sesiones, n, seg, ids):
    fin, t, err, candado = time.perf_counter() + seg, {}, [0], threading.Lock()

    def uno(k):
        r = random.Random(k)
        time.sleep(r.uniform(0, 6))
        while time.perf_counter() < fin:
            que = r.choice(["bandeja"] * 5 + ["abrir"] * 3 + ["buscar", "contadores"])
            ruta = {"bandeja": "/buzon", "abrir": f"/buzon/m/{r.choice(ids)}?parcial=1", "buscar": "/buzon?q=presupuesto", "contadores": "/buzon/estado"}[que]
            quien, galleta = sesiones[r.randrange(len(sesiones))]
            a = time.perf_counter()
            st = c.req("GET", ruta, who=quien, cookie=galleta).status
            with candado:
                t.setdefault(que, []).append((time.perf_counter() - a) * 1000)
                err[0] += st != 200
            time.sleep(r.uniform(2, 6))
    with concurrent.futures.ThreadPoolExecutor(n) as ex:
        list(ex.map(uno, range(n)))
    todas = [x for v in t.values() for x in v]
    return {"personas": n, "segundos": seg, "errores": err[0], "todas_ms": resumen(todas), "por_tipo": {k: resumen(v) for k, v in t.items()}}


def medir(n, total, salida):
    with Inte(memoria="256M") as c:
        c.preparar()
        op = c.ctlb("ping")["operario"]
        op = op["pid"] if isinstance(op, dict) else op
        por = total // n
        ids = []
        for i in range(n):
            e = f"carga{i:02d}@empresa-hostinger.example"
            c.ctlb("scale", email=e, total=por)
        # Se dan de alta en pausa y se sueltan todas a la vez, para que compitan de verdad.
        for i in range(n):
            ids.append(c.conectar(f"carga{i:02d}@empresa-hostinger.example", elegir={"ventana": 0, "todo_ok": 1, "lote": 100, "empezar": 0, "nombre": f"Carga {i:02d}"}))
        sesiones = [(OWNER, c.sessions[OWNER])]
        msgs = [int(x) for x in re.findall(r"data-id=(\d+)", c.get("/buzon").text)]
        a0, b0, t0 = cpu(c.proc.pid), cpu(op), time.time()
        for i in ids:
            c.post("/ajustes/correo", {"op": "continuar", "id": i})
        solo, durante = [], None
        hecho = threading.Event()

        def muestras():
            while not hecho.is_set():
                a = time.perf_counter()
                c.req("GET", "/buzon", who=OWNER, cookie=c.sessions[OWNER])
                solo.append((time.perf_counter() - a) * 1000)
                time.sleep(1)
        h = threading.Thread(target=muestras)
        h.start()
        time.sleep(3)
        durante = personas(c, sesiones, 40, 40, msgs)
        fin = 0
        while time.time() - t0 < 5400:
            p = json.loads(c.get("/ajustes/correo/progreso").text)
            if all("Última" in p[str(i)]["text"] for i in ids):
                fin = time.time() - t0
                break
            time.sleep(1)
        hecho.set()
        h.join()
        a1, b1 = cpu(c.proc.pid), cpu(op)
        cuantos = 0
        t = c.get("/ajustes/correo").text
        for i in ids:
            m = re.search(rf"id='cuenta-{i}'.*?<dt>Mensajes<dd>([\d.]+)", t, re.S)
            cuantos += int(m[1].replace(".", ""))
        despues = personas(c, sesiones, 40, 30, msgs)
        for i in range(n):
            c.ctlb("deliver", email=f"carga{i:02d}@empresa-hostinger.example", subject=f"ZX nuevo {i}", text="x")
        a = time.time()
        nuevos = 0
        for i in ids:
            nuevos += json.loads(c.post("/buzon/sincronizar", {"c": i}, headers=JSON).text)["nuevos"]
        inc = time.time() - a
        pico, hwm, muertes = memoria(c)
        f = {"cuentas": n, "mensajes_por_cuenta": por, "mensajes": cuantos, "esperados": por * n, "primera_descarga_s": round(fin, 1), "mensajes_por_s": round(cuantos / fin, 1) if fin else 0,
             "cpu_crm_s": round(a1 - a0, 1), "cpu_operario_s": round(b1 - b0, 1), "memoria_crm_pico_proceso_MiB": hwm, "memoria_crm_pico_con_cache_MiB": pico, "muertes_por_memoria": muertes,
             "memoria_operario_pico_MiB": rss(op), "bandeja_mientras_sincroniza_ms": resumen(solo), "cuarenta_personas_mientras_sincroniza": durante, "cuarenta_personas_despues": despues,
             "incremental_todas_s": round(inc, 1), "incremental_nuevos": nuevos, "base_de_correo_MiB": round(os.path.getsize(os.path.join(c.dir, "mail.redb")) / 1048576, 1)}
    salida.mkdir(parents=True, exist_ok=True)
    (salida / f"cuentas-{n}.json").write_text(json.dumps(f, ensure_ascii=False, indent=1))
    print(json.dumps(f, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    a = sys.argv[1:]
    def opcion(k, d):
        if k in a:
            i = a.index(k)
            v = a[i + 1]
            del a[i:i + 2]
            return v
        return d
    total, salida = int(opcion("--total", 100000)), pathlib.Path(opcion("--salida", os.path.join(tempfile.gettempdir(), "carga-cuentas")))
    for n in [int(x) for x in a] or [1, 5, 20, 50]:
        medir(n, total if n >= 20 else min(total, 10000), salida)
