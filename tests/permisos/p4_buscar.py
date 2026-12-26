"""Buscar con decenas de miles de fichas: que salga lo que toca y que no se note la espera.

    BIN=target/release/pulsepyme [FICHAS=30000] python3 -B tests/permisos/p4_buscar.py
"""
import os, pathlib, re, statistics, subprocess, time, urllib.parse

from marco import *

N = int(os.environ.get("FICHAS", 30000))
# Buscar puede costar, como mucho, esto más que abrir la misma pantalla sin buscar: así no depende de lo
# ocupada que esté la máquina.
VECES, MARGEN = 2, 0.05
NOMBRES = ["Marta Muñoz", "Jordi Puig", "Lucía Fernández", "Andrés Güell", "Carmen Peña", "Pablo Ibáñez", "Núria Força", "Xosé Núñez"]
EMPRESAS = ["Talleres García", "Clínica Sant Martí", "Cerrajería Íñiguez", "Construcciones Peña y Cía.", "Gestoría Müller"]
BUSCA = {
    "sin tildes ni ñ": "munoz", "varias palabras": "garcia talleres marta", "un trozo del correo": "persona29@", "una letra": "a", "nada": "zzzzzz",
    "teléfono junto": f"6{N // 2:08}", "teléfono con prefijo y espacios": "+34 6" + re.sub(r"(..)", r" \1", f"{N // 2:08}"), "NIF con guion": f"B-{N // 2:08}",
}


def llenar(c):
    """Sustituye las fichas de la empresa ficticia por N, a través de una copia de seguridad."""
    cabecera, sep, resto = c.copia().partition(b"\n")
    datos = json.loads(cabecera)
    molde = dict(datos["contacts"][0], quotes=[], history=["Ficha de prueba"], shared=[], deals=[])
    tarea = next(t for x in datos["contacts"] for t in x["tasks"])
    gente = [login("carlos"), login("laura")]
    datos["contacts"] = [
        dict(molde, id=i, name=f"{NOMBRES[i % 8]} {i}", company=f"{EMPRESAS[i % 5]} {i}", email=f"persona{i}@clientes.example", phone=f"6{i:08}"[:3] + " " + f"6{i:08}"[3:], profile=dict(tax=f"B{i:08}"), stage="Cliente", assigned=gente[i % 2], tasks=[dict(tarea, text=f"Llamar a {NOMBRES[i % 8]}", date=dia(i % 9), done=False)])
        for i in range(N, 0, -1)
    ]
    c.stop()
    for f in ("crm.redb", "mail.redb"):
        pathlib.Path(c.dir, f).unlink(missing_ok=True)
    r = subprocess.run([c.exe, "restore"], cwd=c.dir, env=c.env(), input=json.dumps(datos, ensure_ascii=False).encode() + sep + resto, capture_output=True)
    assert r.returncode == 0, r.stderr[-400:]


def medir(c, quien, ruta, veces=7):
    t = []
    for _ in range(veces):
        a = time.perf_counter()
        r = c.como(quien).get(ruta)
        t.append(time.perf_counter() - a)
        assert r.status == 200, (ruta, r.status)
    return statistics.median(t), r


def pasada():
    with Empresa() as c:
        llenar(c)
        c.sessions.clear()
        c.start()
        assert c.entrar("ana") and c.entrar("carlos")
        c.como("ana").get("/contactos")
        lenta, mal = 0, []
        for pantalla in ("/contactos", "/agenda"):
            for quien in ("ana", "carlos"):
                base, _ = medir(c, quien, pantalla)
                filas = [f"sin buscar {base * 1000:.0f}"]
                for que, texto in BUSCA.items():
                    t, r = medir(c, quien, f"{pantalla}?q={urllib.parse.quote(texto)}")
                    lenta = max(lenta, t)
                    if t > base * VECES + MARGEN:
                        mal.append((pantalla, quien, que, round(base * 1000), round(t * 1000)))
                    filas.append(f"{que} {t * 1000:.0f}")
                    if pantalla == "/contactos" and quien == "ana":
                        salen = re.findall(r"persona(\d+)@clientes\.example", r.text)
                        if que.startswith(("teléfono", "NIF")):
                            assert set(salen) == {str(N // 2)}, (que, salen[:5])
                        else:
                            assert bool(salen) == (que != "nada"), (que, salen[:5])
                print(f"  {pantalla} {quien}, en ms: " + " · ".join(filas), flush=True)
        memoria = int(re.search(r"VmRSS:\s+(\d+)", pathlib.Path(f"/proc/{c.proc.pid}/status").read_text())[1]) // 1024
        print(f"  memoria del programa: {memoria} MB", flush=True)
        return lenta, mal


print(f"{N} fichas")
lenta, mal = pasada()
assert not mal, mal
print(f"OK {len(BUSCA)} búsquedas en dos pantallas y con dos personas; la más lenta, {lenta * 1000:.0f} ms")
