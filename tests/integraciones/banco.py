"""Banco de pruebas de «Integraciones»: el del correo más el operario de buzones de verdad contra servidores
IMAP/SMTP/POP3 simulados (`buzones/servidores.py`) y un operario de IA simulado.

Nada sale de la máquina: los servidores escuchan en 127.0.0.1 con una CA de pruebas y todas las
direcciones y contraseñas son inventadas.
"""
import json, os, pathlib, re, subprocess, sys, time, urllib.parse

AQUI = pathlib.Path(__file__).resolve().parent
RAIZ = AQUI.parents[1]
sys.path.insert(0, str(AQUI.parent / "correo"))
from arnes import Correo as _Correo, JSON, D, OWNER, login  # noqa: E402,F401  (tests/correo/arnes.py)
from proveedor import rpc  # noqa: E402

CLAVE = "clave-ficticia-1234"


class Inte(_Correo):
    def __init__(self, env=None, buzones=(), **kw):
        super().__init__(env=env, **kw)
        self.buz = os.path.join(self.dir, "buzones")
        os.makedirs(self.buz, exist_ok=True)
        # El CRM habla con el simulador de correo, y este pasa al operario lo que no es suyo.
        self.sim_args += ["--detras", os.path.join(self.buz, "buzones.sock")]
        self.buz_args, self.procs = list(buzones), []

    def start_sim(self):
        super().start_sim()
        self.start_buzones()
        self._lanza([sys.executable, "-B", str(AQUI / "ia_simulada.py"), self.dir], "ia.log", os.path.join(self.dir, "provider.sock"))

    def _lanza(self, cmd, log, espera):
        f = open(os.path.join(self.dir, log), "ab")
        p = subprocess.Popen(cmd, stdout=f, stderr=f, env=dict(os.environ, CRM_ORIGIN=self.extra["CRM_ORIGIN"], PYTHONDONTWRITEBYTECODE="1"))
        self.procs.append(p)
        for _ in range(300):
            if os.path.exists(espera):
                return p
            if p.poll() is not None:
                break
            time.sleep(0.05)
        raise RuntimeError(f"no arranca: {' '.join(cmd[2:4])}\n" + open(os.path.join(self.dir, log)).read()[-2000:])

    def start_buzones(self):
        self.proc_buz = self._lanza([sys.executable, "-B", str(RAIZ / "buzones/servidores.py"), "--dir", self.buz, "--origen", self.extra["CRM_ORIGIN"]] + self.buz_args, "buzones.log", os.path.join(self.buz, "buzones.sock"))

    def stop_buzones(self):
        self.proc_buz.terminate()
        self.proc_buz.wait(10)
        self.procs.remove(self.proc_buz)
        for n in ("buzones.sock", "buzones-control.sock"):
            pathlib.Path(self.buz, n).unlink(missing_ok=True)
        # Para el CRM, el operario deja de estar ahí.
        pathlib.Path(self.imap, "buzones.sock").unlink(missing_ok=True)

    def stop_sim(self):
        for p in self.procs:
            p.terminate()
        for p in self.procs:
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                p.kill()
        self.procs = []
        super().stop_sim()

    def ctlb(self, op, **campos):
        return rpc(os.path.join(self.buz, "buzones-control.sock"), {"op": op, **campos})

    def enviados_smtp(self):
        p = pathlib.Path(self.buz, "buzones-enviados.jsonl")
        return [json.loads(l) for l in p.read_text().splitlines()] if p.exists() else []

    def ia(self):
        p = pathlib.Path(self.dir, "ia.jsonl")
        return [json.loads(l) for l in p.read_text().splitlines()] if p.exists() else []

    def login(self, who):
        """Cada código temporal vale una vez: si ya se gastaron los de esta ventana, espera a la siguiente."""
        for _ in range(4):
            try:
                return super().login(who)
            except RuntimeError:
                time.sleep(40)
        return super().login(who)

    # ── asistente ──
    URL = "/ajustes/correo/conectar"

    def alta(self, email, p="hostinger", clave=CLAVE, who=None, via="", **campos):
        """Pasos 2 y 3. `via` elige entre el botón (`google`) y la contraseña (`app`). Devuelve (respuesta, id del alta o «»)."""
        r = self.post(self.URL, {"op": "direccion", "p": p, "email": email, "via": via}, who=who)
        assert r.status == 200, r.status
        form = dict(re.findall(r"<input[^>]*name=(\w+)[^>]*value='([^']*)'", r.text))
        datos = {"op": "datos", "p": form.get("p", p), "email": email, "cuenta": 0, "a": "", "clave": clave, "proto": "imap", "usuario": form.get("usuario", email)}
        for k in ("in_host", "in_port", "out_host", "out_port"):
            datos[k] = form.get(k, "")
        for k in ("in_tls", "out_tls"):
            m = re.search(rf"<select name={k}>(.*?)</select>", r.text)
            datos[k] = re.search(r"value='(\w+)' selected", m[1])[1] if m else "tls"
        datos.update(campos)
        r = self.post(self.URL, datos, who=who)
        a = re.search(r"[?&]a=([\w-]+)", r.headers.get("location", "")) if r.status == 303 else None
        return r, a[1] if a else ""

    def paso(self, op, a, who=None, **campos):
        lista = [("op", op), ("a", a)]
        for k, v in campos.items():
            lista += [(k, x) for x in v] if isinstance(v, (list, tuple)) else [(k, v)]
        return self.post(self.URL, lista, who=who)

    def checks(self, a, who=None):
        t = self.get(f"{self.URL}?paso=4&a={a}", who=who).text
        return re.findall(r"<li class='(\w+)'>.*?<b>(.*?)</b>(?:<small>(.*?)</small>)?</span><small>(.*?)</small></li>", t, re.S), t

    def conectar(self, email, p="hostinger", who=None, elegir=None, **campos):
        """El asistente entero. Devuelve el id de la cuenta."""
        r, a = self.alta(email, p, who=who, **campos)
        assert a, f"alta rechazada: {r.status} {avisos(r.text)}"
        assert self.paso("probar", a, who=who).status == 303
        e = dict({"nombre": "", "tipo": "compartido", "todos": 1, "cada": 0, "ventana": 30, "firma": "", "alias": ""}, **(elegir or {}))
        r = self.paso("elegir", a, who=who, **e)
        assert r.status == 303 and "paso=6" in r.headers["location"], f"{r.status} {avisos(r.text)}"
        r = self.paso("conectar", a, who=who)
        assert r.status == 303 and "/ajustes/correo?aviso" in r.headers["location"], (r.status, r.headers.get("location"))
        return int(r.headers["location"].split("#cuenta-")[1])


def avisos(t):
    return [re.sub(r"<[^>]*>", "", m) for m in re.findall(r"class='?mnote[^>]*>(.*?)</p>", t, re.S)]


def sembrar(c):
    """Escaparate para la vista previa y las capturas: cuentas en todos los estados y dos proveedores de IA."""
    d = c.datos
    g = d["grupos"]
    H = "empresa-hostinger.example"
    ids = {}
    c.ctlb("scale", email=f"contacto@{H}", total=260)
    ids["contacto"] = c.conectar(f"contacto@{H}", elegir={"nombre": "Contacto web", "ventana": 30, "cada": 15, "empezar": 1, "color_propio": 1, "color": "#0e7490", "firma": "Equipo de Talleres Demo\n900 000 000", "alias": f"web@{H}"})
    c.ctlb("scale", email=f"historico@{H}", total=6000)
    ids["historico"] = c.conectar(f"historico@{H}", elegir={"nombre": "Archivo histórico", "ventana": 0, "todo_ok": 1, "lote": 20, "espera": 20, "empezar": 1, "todos": 0, "grupo": [g["Administración"]], "persona": [OWNER]})
    ids["pedidos"] = c.conectar("pedidos@empresa-propia.example", "otro", in_host="imap.proveedor.example", in_port=993, in_tls="tls", out_host="smtp.proveedor.example", out_port=587, out_tls="starttls",
                                elegir={"nombre": "Pedidos", "todos": 0, "grupo": [g["Comercial"]], "ventana": 30})
    ids["caja"] = c.conectar("caja@empresa-propia.example", "otro", proto="pop3", in_host="pop.proveedor.example", in_port=995, in_tls="tls", out_host="smtp.proveedor.example", out_port=465, out_tls="tls",
                             elegir={"nombre": "Caja", "ventana": 30, "todos": 0, "grupo": [g["Administración"]], "persona": [OWNER]})
    ids["roto"] = c.conectar("avisos@empresa-propia.example", "otro", in_host="imap.proveedor.example", in_port=993, in_tls="tls", out_host="smtp.proveedor.example", out_port=465, out_tls="tls", elegir={"nombre": "Avisos", "ventana": 30})
    ids["boletines"] = c.conectar("boletines@empresa-propia.example", "otro", in_host="imap.proveedor.example", in_port=993, in_tls="tls", solo_recibir=1, elegir={"nombre": "Boletines", "ventana": 30, "todos": 0, "grupo": [g["Comercial"]]})
    for k in ("contacto", "pedidos", "caja", "roto", "boletines"):
        c.sincronizar(ids[k], tope=30)
    c.ctlb("password", email="avisos@empresa-propia.example", clave="la-han-cambiado-1")
    c.post("/buzon/sincronizar", {"c": ids["roto"]}, headers=JSON)
    for p, k in (("openai", "clave-ficticia-buena-001"), ("deepseek", "clave-ficticia-buena-002"), ("mistral", "clave-ficticia-mala-003")):
        c.post("/ajustes/ia", {"op": "clave", "p": p, "clave": k})
    return ids


if __name__ == "__main__":
    # python3 tests/integraciones/banco.py /ruta/datos --servir   (hasta que exista /ruta/datos/parar)
    destino = pathlib.Path(sys.argv[1])
    destino.mkdir(parents=True, exist_ok=True)
    c = Inte(dir=str(destino)).start()
    try:
        c.preparar()
        nuevas = sembrar(c)
        (destino / "demo.json").write_text(json.dumps(dict(c.datos, cuentas=c.ids, nuevas=nuevas, sesiones=c.sessions), ensure_ascii=False, indent=1))
        print("lista en", destino, flush=True)
        while not (destino / "parar").exists():
            time.sleep(0.3)
    finally:
        c.close()
