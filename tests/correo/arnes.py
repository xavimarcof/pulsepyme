"""Banco de pruebas del correo: una instancia aislada del CRM unida al simulador de proveedores.

Todo es ficticio y local: el simulador solo escucha en sockets Unix dentro del directorio
temporal de la instancia, y los «envíos» se anotan en un archivo. No hay red.

    from arnes import Correo
    with Correo() as c:
        c.preparar()                      # empresa ficticia, cuentas configuradas y sincronizadas
        c.como("laura").get("/buzon")
"""
import json, os, pathlib, re, subprocess, sys, time

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI))
sys.path.insert(0, str(AQUI.parent / "permisos"))
from demo import Instancia, montar, login, OWNER, D  # noqa: E402
from proveedor import rpc  # noqa: E402

JSON = {"accept": "application/json"}
TODO = 5  # alcance «toda la empresa» (perms::ALL)


class Correo(Instancia):
    def __init__(self, env=None, sim=(), **kw):
        super().__init__(env=env, **kw)
        # Donde el CRM busca a los operarios: aquí los atiende el simulador.
        self.google, self.imap = os.path.join(self.dir, "google"), os.path.join(self.dir, "imap")
        for d in (self.google, self.imap):
            os.makedirs(d, exist_ok=True)
        self.extra |= {"CRM_GOOGLE_DIR": self.google, "CRM_BUZONES_DIR": self.imap}
        self.sim_args, self.sim = ["--app-google", "lectura", *sim], None
        self.control = os.path.join(self.dir, "sim-control.sock")
        self.datos = {}

    # ── simulador ──
    def start_sim(self):
        cmd = [sys.executable, "-B", str(AQUI / "simulador.py"), "--run", self.dir, "--google", self.google, "--buzones", self.imap, "--state", os.path.join(self.dir, "sim.json")] + self.sim_args
        self.sim_log = open(os.path.join(self.dir, "simulador.log"), "ab")
        self.sim = subprocess.Popen(cmd, env=dict(os.environ, CRM_ORIGIN=self.extra["CRM_ORIGIN"]), stdout=self.sim_log, stderr=self.sim_log)
        for _ in range(200):
            if os.path.exists(self.control):
                return
            time.sleep(0.05)
        raise RuntimeError("el simulador de correo no arranca")

    def stop_sim(self):
        if self.sim:
            self.sim.terminate()
            try:
                self.sim.wait(10)
            except subprocess.TimeoutExpired:
                self.sim.kill()
            self.sim = None

    def ctl(self, op, **campos):
        return rpc(self.control, {"op": op, **campos})

    def enviados(self):
        p = pathlib.Path(self.dir, "enviados.jsonl")
        return [json.loads(l) for l in p.read_text().splitlines()] if p.exists() else []

    def start(self):
        if not self.sim:
            self.start_sim()
        return super().start()

    def close(self):
        self.stop()
        self.stop_sim()
        super().close()

    # ── correo ──
    def cuentas(self):
        """{dirección: id} leyendo los ajustes de correo (que además descubren cuentas nuevas)."""
        t = self.get("/ajustes/correo").text
        return {a: int(i) for a, i in re.findall(r"<h3>([^<\s]+@[^<\s]+)</h3>.*?/crm/ajustes/correo/cuenta/(\d+)", t, re.S)}

    def configurar(self, id, **campos):
        form = [("op", "cuenta"), ("id", id), ("nombre", campos.pop("nombre", "")), ("cada", campos.pop("cada", 0)), ("ventana", campos.pop("ventana", 30))]
        for k, v in campos.items():
            form += [(k, x) for x in v] if isinstance(v, (list, tuple)) else [(k, v)]
        r = self.post("/ajustes/correo", form)
        assert r.status == 303, f"configurar cuenta: {r.status} {r.text[:200]}"
        return r

    def sincronizar(self, id=0, who=None, tope=400):
        """Sincroniza hasta terminar la lectura. Devuelve los mensajes nuevos."""
        nuevos = 0
        for _ in range(tope):
            r = self.post("/buzon/sincronizar", {"c": id}, who=who, headers=JSON)
            assert r.status == 200, f"sincronizar: {r.status} {r.text[:200]}"
            d = json.loads(r.text)
            nuevos += d["nuevos"]
            if not d["ok"]:
                raise AssertionError("sincronizar: " + d["error"])
            if d["nuevos"] == 0:
                return nuevos
        return nuevos

    def preparar(self, sincroniza=True, ventana=90):
        """Empresa ficticia + cinco cuentas con su acceso: dos compartidas por IMAP,
        una compartida de Google para Administración y dos personales de Google."""
        self.datos = montar(self)
        g = self.datos["grupos"]
        ids = self.cuentas()
        assert len(ids) == 5, f"cuentas descubiertas: {ids}"
        self.configurar(ids[f"hola@{D}"], nombre="Atención general", todos=1, ventana=ventana, ai=1)
        self.configurar(ids[f"ventas@{D}"], nombre="Ventas", grupo=[g["Comercial"]], persona=[OWNER], ventana=ventana)
        self.configurar(ids[f"administracion@{D}"], nombre="Administración", grupo=[g["Administración"]], persona=[OWNER], ventana=ventana)
        self.configurar(ids[f"ana.garcia@{D}"], nombre="Ana García", tipo="personal", titular=OWNER, personal_ok=1, ventana=ventana)
        self.configurar(ids[f"carlos.mora@{D}"], nombre="Carlos Mora", tipo="personal", titular=login("carlos"), ventana=ventana)
        # El rol Comercial no trae el buzón personal: se concede a quien se le asigna uno.
        r = self.post(f"/ajustes/equipo/usuarios/{self.datos['usuarios']['carlos']['id']}", [("convertido", "1"), ("p.buzon_personal.ver", str(TODO))])
        assert r.status in (200, 303), r.status
        assert self.como("carlos").get("/buzon").status == 200, "Carlos no entra en su buzón personal"
        self.ids = ids
        if sincroniza:
            # Las compartidas las sincroniza quien administra; cada personal, su titular.
            for a in (f"hola@{D}", f"ventas@{D}", f"administracion@{D}", f"ana.garcia@{D}"):
                self.sincronizar(ids[a])
            self.sincronizar(ids[f"carlos.mora@{D}"], who=login("carlos"))
        return self


if __name__ == "__main__":
    # python3 tests/correo/arnes.py /ruta/datos [--servir]
    #   Siembra la empresa ficticia con su correo y escribe demo.json. Con --servir deja la
    #   instancia y el simulador en marcha hasta que exista /ruta/datos/parar.
    destino = pathlib.Path(sys.argv[1])
    destino.mkdir(parents=True, exist_ok=True)
    c = Correo(dir=str(destino)).start()
    try:
        c.preparar()
        info = dict(c.datos, cuentas=c.ids)
        (destino / "demo.json").write_text(json.dumps(info, ensure_ascii=False, indent=1))
        print("Empresa ficticia con correo lista en", destino, flush=True)
        while "--servir" in sys.argv and not (destino / "parar").exists():
            time.sleep(0.3)
    finally:
        c.stop()
        c.stop_sim()
