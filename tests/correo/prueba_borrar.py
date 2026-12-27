"""El correo de un contacto borrado.

    python3 -B tests/correo/prueba_borrar.py

Al borrar a un contacto se va todo su correo, de los buzones compartidos y de los personales, con lo que
estuviera por salir; el de los demás no se toca. Y no vuelve: ni al sincronizar, ni al leer otra vez la
cuenta entera, ni después de restaurar una copia. Lo que escriba después sí entra.
"""
import json, pathlib, subprocess, sys, time

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
from arnes import Correo, login, D  # noqa: E402

JSON = {"accept": "application/json"}
RELEER = "reiniciar"
SUYO = "marta@cliente1.example"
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


def correos(datos):
    """Los mensajes que hay en una copia."""
    return [x["m"] for x in map(json.loads, filter(None, datos.split(b"\n"))) if isinstance(x, dict) and isinstance(x.get("m"), dict)]


def cruzado(m):
    """¿Es suyo, o para ella y nadie más?"""
    para = [a for k in ("to", "cc", "bcc") for a in m.get(k) or []]
    dire = lambda a: str(a.get("a", "")).lower()
    return dire(m.get("from") or {}) == SUYO or [dire(a) for a in para] == [SUYO]


def releer(c):
    """Olvida por dónde iba cada cuenta y la lee otra vez entera."""
    for direccion, i in c.ids.items():
        quien = login("carlos") if direccion.startswith("carlos") else None
        r = c.post("/ajustes/correo", {"op": RELEER, "id": i}, who=quien)
        if r.status != 303:
            r = c.post("/ajustes/correo", {"op": RELEER, "id": i})
        assert r.status == 303, (direccion, r.status, r.text[-200:])
        c.sincronizar(i, who=quien)


t0 = time.time()
with Correo(sim=["--sent-delay", "0.2"]) as c:
    c.preparar()
    hola = c.ids[f"hola@{D}"]
    p = json.loads(c.post("/buzon/borrador", {"c": hola, "n": "c" * 32, "para": SUYO, "asunto": "Se queda sin salir", "html": "<p>Hola</p>"}, headers=JSON).text)
    ok("hay un borrador para ella", p.get("ok"), p)
    antes = correos(copia(c))
    suyos = {m["id"] for m in antes if cruzado(m)}
    cuentas = {m["account"] for m in antes if m["id"] in suyos}
    ok("tiene correo, y en más de un buzón", len(suyos) > 3 and len(cuentas) > 1, (len(suyos), cuentas))
    pagina = c.get("/f/1/borrar").text
    ok("la pregunta dice cuántos correos y que en su buzón siguen", " correos</li>" in pagina and "pero no de tu buzón" in pagina, pagina[-900:])
    enviados = len(c.enviados())
    r = c.post("/f/1/borrar", dict(confirmar="BORRAR"))
    ok("se borra", r.status == 303, (r.status, r.text[-300:]))

    datos = copia(c)
    ahora = correos(datos)
    ids = {m["id"] for m in ahora}
    ok("no queda ninguno suyo", not [m for m in ahora if cruzado(m)], [m["subject"] for m in ahora if cruzado(m)][:5])
    quitados = [m for m in antes if m["id"] not in ids]
    ajenos = [m for m in quitados if not cruzado(m) and m.get("contact") != 1 and not m.get("about")]
    ok("ni se ha ido el de nadie más", not ajenos, [(m["from"], m["subject"]) for m in ajenos][:5])
    ok("el borrador también se ha ido", b"Se queda sin salir" not in datos)
    ok("al buscarla no sale en ningún buzón", all(f"mailto:{SUYO}" not in t and "data-id=" not in t for t in (c.get(f"/buzon?v=todos&q={SUYO}&parcial=1", who=w).text for w in (None, login("carlos")))) or not [m for m in ahora if SUYO in json.dumps(m.get("from"))])
    ok("nada ha salido ni se ha pedido borrar al proveedor", len(c.enviados()) == enviados and b'"op":"delete"' not in datos)

    for id in c.ids.values():
        c.sincronizar(id, who=login("carlos") if id == c.ids[f"carlos.mora@{D}"] else None)
    ok("al sincronizar no vuelve", not [m for m in correos(copia(c)) if cruzado(m)])
    releer(c)
    ahora = correos(copia(c))
    vuelven = [m for m in ahora if cruzado(m)]
    ok("ni al leer la cuenta otra vez entera", not vuelven, [m["subject"] for m in vuelven][:5])
    ok("y el resto sigue sin repetirse", len(ahora) == len(ids), (len(ahora), len(ids)))

    # Lo que escriba después es correo nuevo, de alguien que ya no es contacto.
    c.ctl("deliver", account=f"hola@{D}", message={"from": f"Marta Ferrer <{SUYO}>", "subject": "Hola otra vez", "date": int(time.time()) + 5})
    c.sincronizar(hola)
    nuevos = [m for m in correos(copia(c)) if cruzado(m)]
    ok("si vuelve a escribir, entra solo eso", [m["subject"] for m in nuevos] == ["Hola otra vez"], [m["subject"] for m in nuevos])

    datos = copia(c)
    for _ in range(60):
        if b'["aviso:' not in datos:
            break
        time.sleep(0.5)
        datos = copia(c)
    n, r = restaurar(datos)
    ok("la copia se restaura", r.returncode == 0, r.stderr[-300:])
    try:
        n.start()
        n.enroll(login("ana"))
        n.enroll(login("carlos"))
        n.ids = n.cuentas()
        releer(n)
        vuelven = [m["subject"] for m in correos(copia(n)) if cruzado(m)]
        ok("y en la restaurada tampoco vuelve", [x for x in vuelven if x != "Hola otra vez"] == [], vuelven[:5])
    finally:
        n.close()

print(f"{'CORRECTO' if not mal else 'FALLOS'}: {bien} comprobaciones correctas, {len(mal)} fallidas · {time.time() - t0:.1f} s")
sys.exit(1 if mal else 0)
