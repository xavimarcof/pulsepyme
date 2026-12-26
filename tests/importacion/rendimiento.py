#!/usr/bin/env python3
"""Mide tiempos y memoria de la importación con archivos de 10 a 20.000 filas (el máximo por archivo).

La instancia de prueba corre en un ámbito de systemd con el mismo tope de memoria
que el servicio real (256 MB, sin intercambio). Datos ficticios; nada sale del servidor.

    python3 tests/importacion/rendimiento.py <directorio con clientes-N.csv/.xlsx> [N…]
"""
import os, sys, threading, time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from crm import *

TOPE = os.environ.get("TOPE", "256M")


def mb(c, que="memory.peak"):
    v = c.grupo(que)
    return int(v) / 1048576 if v.isdigit() else float("nan")


def cronometro(f):
    t = time.time()
    r = f()
    return r, time.time() - t


class Latencia:
    """Mide cuánto tarda en responder el CRM a otro usuario mientras ocurre algo."""

    def __init__(self, c, path="/contactos", who=REP):
        self.c, self.path, self.who, self.peor, self.fin = c, path, who, 0.0, False
        self.hilo = threading.Thread(target=self.run, daemon=True)

    def run(self):
        while not self.fin:
            t = time.time()
            try:
                self.c.get(self.path, who=self.who)
            except Exception:
                pass
            self.peor = max(self.peor, time.time() - t)
            time.sleep(0.02)

    def __enter__(self):
        self.hilo.start()
        return self

    def __exit__(self, *a):
        self.fin = True
        self.hilo.join()


def medir(dir, n, ext):
    archivo = os.path.join(dir, f"clientes-{n}.{ext}")
    with Crm(memoria=TOPE) as c:
        c.seed()
        base = mb(c, "memory.current")
        a = Asistente(c)
        with Latencia(c) as l1:
            r, t_subida = cronometro(lambda: a.subir("clientes", archivo))
        if not a.id:
            return f"{n:>6} {ext:4}  rechazado: {text(r.text)[:160]!r}"
        a.archivo()
        d = c.get(a.base + "/columnas").text
        f = form(d, "/columnas")
        with Latencia(c) as l2:
            _, t_analisis = cronometro(lambda: c.follow(c.post(f["action"], setv(f["data"], op="seguir", visto="1")).location))
        _, t_pagina = cronometro(lambda: a.pagina("revisar", "?p=3"))
        pico_analisis = mb(c)
        fc = form(a.pagina("confirmar").text, "/confirmar")
        with Latencia(c) as l3:
            r, t_confirmar = cronometro(lambda: c.follow(c.post(fc["action"], setv(fc["data"], confirmo="1")).location))
        ok = "/datos/lote/" in r.path
        pico_importar = mb(c)
        _, t_lista = cronometro(lambda: c.get("/contactos"))
        _, t_inicio = cronometro(lambda: c.get("/"))
        _, t_lote = cronometro(lambda: c.get("/datos/lote/1"))
        x, t_xlsx = cronometro(lambda: c.get("/datos/exportar/archivo?tipo=clientes&formato=xlsx"))
        v, t_csv = cronometro(lambda: c.get("/datos/exportar/archivo?tipo=clientes&formato=csv"))
        pico_exportar = mb(c)
        _, t_informe = cronometro(lambda: c.get("/datos/lote/1/informe.xlsx"))
        # Reimportar lo mismo: todo duplicado (el caso más costoso de comparación).
        b = Asistente(c)
        _, t_reimportar = cronometro(lambda: b.hasta_revisar("clientes", archivo))
        b.cancelar()
        with Latencia(c) as l4:
            _, t_deshacer = cronometro(lambda: c.post("/datos/lote/1/deshacer", {"confirmo": "1"}))
        _, t_copia = cronometro(lambda: subprocess.check_output([c.exe, "snapshot"], env=c.env()))
        oom = [l for l in c.grupo("memory.events").splitlines() if l.startswith("oom_kill ")]
        return (
            f"{n:>6} {ext:4} {os.path.getsize(archivo) / 1048576:5.1f} MB | subir {t_subida:5.2f} s · comprobar {t_analisis:5.2f} s · importar {t_confirmar:5.2f} s {'✓' if ok else '✗'} · deshacer {t_deshacer:5.2f} s"
            f" | pico {pico_analisis:5.1f} / {pico_importar:5.1f} / {pico_exportar:5.1f} / {mb(c):5.1f} MB (reposo {base:4.1f}) · {oom[0] if oom else 'oom ?'}"
            f" | espera de otro usuario: subir {l1.peor:4.2f} · comprobar {l2.peor:4.2f} · importar {l3.peor:4.2f} · deshacer {l4.peor:4.2f} s"
            f" | página revisión {t_pagina:4.2f} · contactos {t_lista:4.2f} · inicio {t_inicio:4.2f} · lote {t_lote:4.2f} · XLSX {t_xlsx:4.2f} ({len(x.raw) / 1048576:.1f} MB) · CSV {t_csv:4.2f} · informe {t_informe:4.2f} · reimportar {t_reimportar:5.2f} · copia {t_copia:4.2f} s"
        )


if __name__ == "__main__":
    dir = sys.argv[1]
    tallas = [int(a) for a in sys.argv[2:]] or [10, 100, 1000, 10000, 20000]
    for n in tallas:
        for ext in ("csv", "xlsx"):
            print(medir(dir, n, ext), flush=True)
