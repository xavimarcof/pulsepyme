"""Una cuota al terminar el primer lote de la primera descarga: la pausa se respeta, también al reiniciar, y
quien ha pedido continuar en segundo plano no tiene que volver. Sin internet ni datos reales."""
from arnes import Correo,JSON,D,OWNER
import time,json
with Correo(sim=["--quota-first"]) as c:
    c.preparar(sincroniza=False)
    email=f"ana.garcia@{D}"
    account=c.ids[email]
    for i in range(17):
        assert c.ctl("deliver",account=email,message={"subject":f"test {i}","from":{"n":"Test","a":"test@example.org"},"text":"test"})["ok"]
    def sync():
        return json.loads(c.post("/buzon/sincronizar",{"c":account},headers=JSON).text)
    def calls():
        return c.ctl("stats")["accounts"][email].get("sync",0)
    r=sync()
    print(r, calls(),flush=True)
    assert not r["ok"] and calls()==1
    assert "El progreso está guardado" in c.get("/ajustes/correo").text
    assert c.post("/ajustes/correo",{"op":"continuar","id":account}).status==303
    c.stop()
    c.start()
    c.login(OWNER)
    assert not sync()["ok"] and calls()==1
    print("Pausa conservada tras reinicio",flush=True)
    time.sleep(57)
    assert calls()==1
    time.sleep(18)
    assert calls()==2
    assert "El progreso está guardado" not in c.get("/ajustes/correo").text
    assert all(not v.get("sync") for k,v in c.ctl("stats")["accounts"].items() if k!=email)
    print("Reanudación automática verificada",flush=True)
