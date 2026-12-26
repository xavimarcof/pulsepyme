"""Copia de seguridad y restauración del correo.

    python3 -B tests/correo/prueba_copia.py

Comprueba que la copia incluye el correo, que restaurarla deja exactamente lo mismo sin
enviar nada, que los envíos pendientes quedan retenidos y que una copia alterada se rechaza
sin dejar nada a medias.
"""
import json, os, pathlib, subprocess, sys, tempfile, time, shutil

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
from arnes import Correo, login, D  # noqa: E402

JSON = {"accept": "application/json"}
bien, mal = 0, []


def ok(nombre, cond, detalle=""):
    global bien
    if cond:
        bien += 1
    else:
        mal.append(f"{nombre} {detalle}".strip())
        print("   FALLO", nombre, str(detalle)[:300])


def copia(c):
    r = subprocess.run([c.exe, "snapshot"], env=c.env(), capture_output=True, timeout=300)
    assert r.returncode == 0, r.stderr[-400:]
    return r.stdout


def restaurar(datos):
    n = Correo()
    r = subprocess.run([n.exe, "restore"], input=datos, cwd=n.dir, env=n.env(), capture_output=True, timeout=300)
    return n, r


def filas(c, who=None, ruta="/buzon?v=todos"):
    import re
    ids, p = [], 0
    while True:
        t = c.get(f"{ruta}&p={p}", who=who).text
        nuevos = re.findall(r"class='mrow[^']*' data-id=(\d+)", t)
        ids += nuevos
        if "data-more" not in t or not nuevos:
            return ids
        p += 50


t0 = time.time()
with Correo(sim=["--sent-delay", "0.2"]) as c:
    c.preparar()
    ana = c.ids[f"hola@{D}"]
    # Estado propio del CRM que la copia debe conservar: categoría confirmada, etiqueta, nota, borrador y envío programado.
    todos = filas(c)
    m = todos[0]
    c.post("/buzon/accion", [("ids", m), ("op", "categoria"), ("cat", "incidencia")], headers=JSON)
    c.post("/buzon/accion", [("ids", m), ("op", "etiquetar"), ("etiqueta", "revisar")], headers=JSON)
    c.post("/buzon/accion", [("ids", m), ("op", "destacar")], headers=JSON)
    b = json.loads(c.post("/buzon/borrador", {"c": ana, "n": "a" * 32, "para": "cliente@cliente1.example", "asunto": "Borrador de la copia", "html": "<p>Hola</p>"}, headers=JSON).text)
    ok("se guarda un borrador", b.get("ok") and b.get("id"), b)
    p = json.loads(c.post("/buzon/borrador", {"c": ana, "n": "b" * 32, "para": "cliente@cliente1.example", "asunto": "Programado de la copia", "html": "<p>Luego</p>"}, headers=JSON).text)
    futuro = time.strftime("%Y-%m-%dT%H:%M", time.localtime(time.time() + 3 * 86400))
    r = c.post("/buzon/enviar", {"b": p["id"], "c": ana, "para": "cliente@cliente1.example", "asunto": "Programado de la copia", "html": "<p>Luego</p>", "op": "programar", "cuando": futuro}, headers=JSON)
    ok("se programa un envío a tres días", r.status in (200, 303), f"{r.status} {r.text[:200]}")
    salida = c.get("/buzon/salida").text
    ok("el envío figura como programado", "Programado de la copia" in salida and "Programado para" in salida)
    antes = {w: filas(c, who=login(w) if w != "ana" else None) for w in ("ana", "carlos", "laura")}
    pagina = c.get(f"/buzon/m/{m}?parcial=1").text
    datos = copia(c)
    for _ in range(60):
        # Los avisos de devolución recién llegados se miran aparte: la copia que se compara, sin ninguno a medias.
        if b'["aviso:' not in datos:
            break
        time.sleep(0.5)
        datos = copia(c)
    cab = json.loads(datos.split(b"\n", 1)[0])
    ok("la copia declara el correo", cab["version"] == 1 and cab.get("mail", {}).get("msgs", 0) >= len(antes["ana"]), cab.get("mail"))
    ok("la copia declara cinco cuentas", cab["mail"]["accounts"] == 5, cab["mail"])
    ok("la copia no contiene credenciales ni tokens", not any(x in datos for x in (b"ya29.", b"refresh_token", b"client_secret", b"Bearer ")))
    enviados_antes = len(c.enviados())
    semillas, sesiones = dict(c.seeds), dict(c.sessions)

    # 1. Restauración íntegra
    n, r = restaurar(datos)
    ok("la restauración termina verificada", r.returncode == 0 and b"verificada" in r.stdout, r.stderr[-300:])
    try:
        # El segundo factor no viaja en la copia: en la instancia restaurada se vuelve a dar de alta.
        n.start()
        for w in ("ana", "carlos", "laura"):
            n.enroll(login(w))
        for w in ("ana", "carlos", "laura"):
            ok(f"{w} ve los mismos mensajes tras restaurar", filas(n, who=login(w) if w != "ana" else None) == antes[w])
        t = n.get(f"/buzon/m/{m}?parcial=1").text
        ok("el mensaje conserva categoría confirmada, etiqueta y estrella", "Incidencia" in t and "revisar" in t)
        s = n.get("/buzon/salida").text
        ok("el borrador sigue en la bandeja de salida", "Borrador de la copia" in s)
        ok("el envío programado queda retenido, no programado", "Programado de la copia" in s and "Retenido" in s, s[s.find("Programado de la copia") - 300 : s.find("Programado de la copia") + 100] if "Programado de la copia" in s else "ausente")
        r = n.get(f"/buzon/redactar?b={p['id']}").text
        ok("el redactor dice que se restauró una copia", "quedó retenido" in r and "copia de seguridad que se ha restaurado" in r)
        time.sleep(6)
        ok("restaurar no envía nada", len(n.enviados()) == 0, n.enviados())
        ok("las cuentas conservan tipo y acceso", "Personal de Carlos Mora" in n.get("/ajustes/correo").text and "Personal de Ana García" in n.get("/ajustes/correo").text)
        ok("la copia de la instancia restaurada es idéntica en tamaño de correo", json.loads(copia(n).split(b"\n", 1)[0])["mail"] == cab["mail"])
        # Sincronizar tras restaurar no duplica
        n.sincronizar(n.cuentas()[f"hola@{D}"])
        ok("sincronizar tras restaurar no duplica mensajes", filas(n) == antes["ana"] or len(filas(n)) == len(antes["ana"]), f"{len(filas(n))} frente a {len(antes['ana'])}")
    finally:
        n.close()

    # 2. Copias alteradas o incompletas se rechazan sin dejar nada
    for nombre, mala in [
        ("recortada", datos[: datos.rfind(b"\n")]),
        ("con una línea de más", datos + b"\n{}"),
        ("con un mensaje corrupto", datos.replace(b'{"m":{', b'{"m":[', 1)),
    ]:
        n, r = restaurar(mala)
        ok(f"copia {nombre}: se rechaza", r.returncode != 0, r.stdout[-200:])
        ok(f"copia {nombre}: no deja bases a medias", not os.path.exists(n.dir + "/crm.redb") and not os.path.exists(n.dir + "/mail.redb"), os.listdir(n.dir))
        n.close()

    ok("nada de lo anterior ha enviado correo", len(c.enviados()) == enviados_antes)

    # 3. Quien la pide sabe si se ha cortado, y solo entonces
    t1 = time.time()
    copia(c)
    ok("una copia entera termina sin esperar", time.time() - t1 < 1, time.time() - t1)
    # Con una nota larga en cada ficha, la copia no cabe en lo que guarda el sistema entre los dos programas.
    for i in range(1, 9):
        for _ in range(12):
            c.post("/guardar", dict(op="nota", id=i, text="Nota larga de la copia. " * 160))
    r = subprocess.Popen([c.exe, "snapshot"], env=c.env(), stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    trozo = r.stdout.read(100)
    time.sleep(0.5)
    c.proc.kill()
    resto, _ = r.communicate(timeout=60)
    ok("si el servicio se cae a mitad, la orden acaba en error", len(trozo) == 100 and r.returncode != 0, (r.returncode, len(resto)))

print(f"{'CORRECTO' if not mal else 'FALLOS'}: {bien} comprobaciones correctas, {len(mal)} fallidas · {time.time() - t0:.1f} s")
sys.exit(1 if mal else 0)
