"""La IA que revisa el correo, en las pruebas que la necesitan para otra cosa.

Un buzón de la empresa en el simulador, al que llega lo que se diga, y un operario de los proveedores que contesta
lo que se diga. El camino es el de verdad: el correo entra, el programa se lo enseña a la IA y su propuesta queda en
la ficha. Todo es ficticio y nada sale de la máquina.

    ia = Revision(c)                    # c: una instancia ya en marcha (`crm.Crm` o cualquiera de las que salen de él)
    ia.llega("marta@cliente1.example", "Llamadme al 600999888", resumen="Pide una web", seguimiento="Llamar")

Las pruebas que no son de Python lo usan como programa: por la entrada va un JSON con lo de `Sesion` y `correos`, la
lista de lo que llega ({de, texto, asunto, …lo que dice la IA}).
"""
import http.client, json, os, pathlib, re, socket, subprocess, sys, threading, time, types, urllib.parse

AQUI = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(AQUI), str(AQUI.parent)]
import acceso  # noqa: E402
from proveedor import rpc  # noqa: E402

# Cómo empieza lo que se le pide a la IA cuando revisa un correo.
PETICION = "Clasifica correo para la empresa."
CLAVE = "clave-ficticia-de-la-revision-0001"


def almacen(c):
    """El correo tal como va en la copia de seguridad: mensajes, envíos y ajustes; y la primera línea."""
    r = subprocess.run([c.exe, "snapshot"], env=c.env(), capture_output=True, timeout=120)
    assert r.returncode == 0, r.stderr[-300:]
    lineas = r.stdout.rstrip(b"\n").split(b"\n")
    cab = json.loads(lineas[0])
    n = cab["mail"]
    cola = [json.loads(x) for x in lineas[len(lineas) - sum(n.values()):]]
    a, m, o = n["accounts"], n["msgs"], n["outs"]
    return {"cuentas": {x["address"]: x for x in cola[:a]}, "msgs": [x["m"] for x in cola[a:a + m]], "outs": cola[a + m:a + m + o], "metas": dict(cola[a + m + o:]), "cab": cab, "crudo": r.stdout}


class Sesion:
    """Una instancia que ha levantado otro programa, con una persona dentro: lo justo para usarla como las de `crm.Crm`."""

    def __init__(self, dir, exe, origen, quien, cookie, entorno=None):
        self.dir, self.exe, self.origen, self.quien, self.cookie, self.entorno = dir, exe, origen, quien, cookie, entorno or {}

    def env(self):
        return {**os.environ, "CRM_RUN": self.dir, "CREDENTIALS_DIRECTORY": self.dir, **self.entorno}

    def pide(self, metodo, ruta, datos=None):
        con = http.client.HTTPConnection("localhost", timeout=60)
        con.sock = socket.socket(socket.AF_UNIX)
        con.sock.settimeout(60)
        con.sock.connect(self.dir + "/web.sock")
        cab = {"Tailscale-User-Login": self.quien, "Origin": self.origen, "Cookie": self.cookie}
        if datos is not None:
            cab["Content-Type"] = "application/x-www-form-urlencoded"
            cab["Cookie"] = acceso.aparte(self.cookie)
        con.request(metodo, "/crm" + ruta, None if datos is None else urllib.parse.urlencode(datos), cab)
        r = con.getresponse()
        return types.SimpleNamespace(status=r.status, headers=dict(r.getheaders()), text=r.read().decode())

    def get(self, ruta, who=None):
        return self.pide("GET", ruta)

    def post(self, ruta, datos, who=None):
        return self.pide("POST", ruta, datos)

    def close(self):
        pass


def respuesta(categoria="cliente", resumen="Pide información", intencion="interesado", **propuesta):
    """Lo que contesta la IA de un correo, tal como se le ha pedido."""
    x = {"categoria": categoria, "resumen": resumen, "intencion": intencion}
    return json.dumps(x | ({"propuesta": propuesta} if propuesta else {}))


class Ia:
    """El operario de los proveedores (`provider.sock`), con uno conectado. `contesta(texto)` devuelve lo que dice, o
    nada para colgar sin contestar. Anota lo que se le enseña."""

    def __init__(self, c, contesta):
        self.ruta, self.contesta, self.pedido = os.path.join(c.dir, "provider.sock"), contesta, []
        pathlib.Path(self.ruta).unlink(missing_ok=True)
        self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.s.bind(self.ruta)
        self.s.listen(16)
        threading.Thread(target=self.atiende, daemon=True).start()

    def atiende(self):
        while True:
            try:
                con, _ = self.s.accept()
            except OSError:
                return
            with con:
                con.settimeout(10)
                crudo = b""
                while trozo := con.recv(65536):
                    crudo += trozo
                pide = json.loads(crudo)
                if isinstance(pide, dict):  # Al guardar la clave se piden los modelos.
                    r = {"models": ["gpt-6-luna"], "usage": None}
                else:
                    self.pedido.append(pide[1])
                    texto = self.contesta(pide[1])
                    r = texto if texto is None or isinstance(texto, dict) else {"text": texto}
                if r is not None:
                    try:
                        con.sendall(json.dumps(r).encode())
                    except OSError:
                        pass

    def conecta(self, c, who=None, limite=100):
        for ruta, d in (("/ajustes/ia", dict(op="clave", p="openai", clave=CLAVE)), ("/ajustes/control", dict(limit=limite, budget="10", rate="0,01"))):
            r = c.post(ruta, d, who=who)
            assert r.status == 303, (ruta, r.status, r.text[-300:])

    def cierra(self):
        self.s.close()
        pathlib.Path(self.ruta).unlink(missing_ok=True)


class Revision:
    """Un buzón compartido con la revisión activada. Con `ia`, usa un operario que ya hay: tiene que devolver
    `Revision.dice(texto)` a lo que empiece por `PETICION`."""

    def __init__(self, c, buzon="hola@demo.example", who=None, ia=None):
        self.c, self.buzon, self.who, self.toca = c, buzon, who, respuesta()
        conf = pathlib.Path(c.dir, "buzon-revision.json")
        conf.write_text(json.dumps({"cuentas": [{"address": buzon, "provider": "imap", "name": "Atención"}]}))
        self.control = os.path.join(c.dir, "sim-control.sock")
        self.sim = subprocess.Popen([sys.executable, "-B", str(AQUI / "simulador.py"), "--run", c.dir, "--google", c.dir + "/google", "--buzones", c.dir + "/imap", "--config", str(conf)],
                                    stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        # Con la instancia se cierra también el simulador.
        cierra = c.close
        c.close = lambda: (self.cierra(), cierra())
        self.espera(lambda: os.path.exists(self.control), "el simulador de correo no arranca")
        self.ia = ia
        if ia is None:
            self.ia = Ia(c, self.dice)
            self.ia.conecta(c, who)
        t = c.get("/ajustes/correo", who=who).text
        self.id = int(re.search(rf"<h3>{re.escape(buzon)}</h3>.*?/crm/ajustes/correo/cuenta/(\d+)", t, re.S)[1])
        for d in (dict(op="empresa", undo=0, max_send=15, max_att=20, cache=512, firma="", ai=1), dict(op="cuenta", id=self.id, nombre="Atención", todos=1, cada=0, ventana=30, ai=1, revisar=1)):
            r = c.post("/ajustes/correo", d, who=who)
            assert r.status == 303, (d, r.status, r.text[-300:])

    def espera(self, listo, fallo, s=30):
        fin = time.time() + s
        while time.time() < fin:
            if x := listo():
                return x
            time.sleep(0.1)
        raise AssertionError(fallo)

    def dice(self, texto):
        return self.toca if texto.startswith(PETICION) else json.dumps({"tipo": "consulta", "respuesta": "Hecho."})

    def llega(self, correo, texto, asunto="Consulta", propuesta=None, **dice):
        """Llega un correo y la IA dice de él lo que se le pasa a `respuesta`. Vuelve cuando ya está anotado."""
        self.toca = respuesta(**dice, **(propuesta or {}))
        antes = self.revisados()
        # La instancia puede ir con el reloj adelantado, y lo anterior a la activación no se revisa.
        ahora = int(time.time()) + getattr(self.c, "real", 0) + 1
        r = rpc(self.control, {"op": "deliver", "account": self.buzon, "message": {"from": {"n": "", "a": correo}, "subject": asunto, "text": texto, "date": ahora}})
        assert r.get("ok"), r
        self.c.post("/buzon/sincronizar", {"c": self.id}, who=self.who)
        self.espera(lambda: self.revisados() > antes, f"la revisión no ha anotado el correo de {correo}")

    def revisados(self):
        return sum(1 for m in almacen(self.c)["msgs"] if m.get("review"))

    def cierra(self):
        if self.sim.poll() is None:
            self.sim.terminate()
            self.sim.wait(10)


if __name__ == "__main__":
    d = json.load(sys.stdin)
    llegan = d.pop("correos")
    c = Sesion(**d)
    revision = Revision(c, "hola@example.com")
    try:
        for x in llegan:
            revision.llega(x.pop("de"), x.pop("texto"), **x)
    finally:
        revision.ia.cierra()
        c.close()
