"""Bloque 31 · Los avisos a otros programas: n8n, Make, Zapier o cualquiera con un webhook.

El proceso que los entrega es el de verdad; el programa que los recibe es un servidor de este equipo que
apunta lo que le llega y contesta lo que se le diga. El CRM mira cada 20 segundos: se adelanta su reloj."""
import hashlib, hmac, http.server, socketserver, threading

from marco import *

AJUSTE = "/ajustes/avisar"
TODO = ("contacto.nuevo", "cliente.nuevo", "presupuesto.aceptado", "factura.registrada", "factura.cobrada")


class Programa:
    """El otro programa: lo que ha recibido y lo que contesta."""

    def __init__(self):
        yo, self.recibido, self.contesta = self, [], 200

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def do_POST(self):
                cuerpo = self.rfile.read(int(self.headers["content-length"]))
                yo.recibido.append((self.path, {k.lower(): v for k, v in self.headers.items()}, cuerpo))
                self.send_response(yo.contesta)
                if yo.contesta == 302:
                    self.send_header("location", "/otro-sitio")
                self.send_header("content-length", "0")
                self.end_headers()

        self.http = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
        self.url = f"http://127.0.0.1:{self.http.server_address[1]}/webhook/abc?clave=1"
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def saca(self):
        """Los avisos que han llegado desde la última vez."""
        lista, self.recibido[:] = [json.loads(x[2]) for x in self.recibido], []
        return lista


def operario(c):
    """Lo que hace el arranque: un proceso por aviso, con la conexión en la entrada."""

    class A(socketserver.BaseRequestHandler):
        def handle(self):
            r = subprocess.run([str(BIN), "hook-worker"], stdin=self.request, stdout=subprocess.PIPE, timeout=60)
            self.request.sendall(r.stdout)

    class S(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
        daemon_threads = True

    ruta = c.dir + "/hooks.sock"
    pathlib.Path(ruta).unlink(missing_ok=True)
    s = S(ruta, A)
    threading.Thread(target=s.serve_forever, daemon=True).start()


def ejecutar(b):
    with Empresa() as c:
        ana, carlos = c.como("ana"), c.como("carlos")
        n8n, otro = Programa(), Programa()
        operario(c)
        pon = lambda op, id=0, kinds=TODO, **d: ana.post(AJUSTE, dict(dict(d, op=op, id=id), **{k: "1" for k in kinds}))
        alta = lambda nombre, **d: ana.post("/guardar", dict(dict(op="alta", name=nombre, email=nombre.split()[0].lower() + "@nuevo.example"), **d))

        def pasa(*programas, espera=0):
            """Pasan los 20 segundos (y lo que se diga) y se da tiempo a que salga lo que tenga que salir."""
            c.adelantar(sesiones=25, fechas=espera)
            quieto = 0
            antes = -1
            while quieto < 5:
                c.como("ana").get("/ajustes/avisar")
                time.sleep(0.2)
                ahora = len(n8n.recibido) + len(otro.recibido)
                quieto = quieto + 1 if ahora == antes else 0
                antes = ahora
            return n8n.saca() if not programas else [p.saca() for p in programas]

        eventos = lambda lista: [x["evento"] for x in lista]
        guardado = lambda: c.estado()["dashboard"].get("targets", [])

        # ── ponerlo ──
        b.igual("Solo lo pone quien configura las integraciones", (carlos.get(AJUSTE).status, carlos.post(AJUSTE, dict(op="crear")).status), (403, 403))
        for mala in ("", "hooks.example.com/x", "http://8.8.8.8/x", "http://169.254.169.254/latest", "file:///etc/passwd", "https://ana:x@hooks.example.com/x"):
            r = pon("crear", name="Malo", url=mala)
            b.ok(f"«{mala}» no vale como dirección", r.status == 400 and not guardado(), (r.status, resumen(r)))
        b.ok("Hay que decir de qué", pon("crear", kinds=(), name="n8n", url=n8n.url).status == 400 and not guardado())
        b.estado("Se pone", pon("crear", name="n8n <b>", url=n8n.url), 303)
        clave = guardado()[0]["secret"]
        t = ana.get(AJUSTE).text
        b.ok("y sale con su nombre y su clave", "n8n &lt;b&gt;" in t and "n8n <b>" not in t and clave in t and len(clave) > 40)
        b.igual("De lo que ya había en el CRM no se avisa", pasa(), [])

        # ── lo que pasa ──
        b.estado("Se manda una prueba", pon("probar", id=1), 303)
        ruta, cab, cuerpo = n8n.recibido[0]
        x = n8n.saca()[0]
        b.ok("que llega entera a su dirección", ruta == "/webhook/abc?clave=1" and x["evento"] == "prueba" and x["datos"]["contacto"]["correo"] == "prueba@example.com", (ruta, x))
        b.igual("firmada, con su nombre y su número", (cab["x-pulsepyme-firma"], cab["x-pulsepyme-evento"], cab["x-pulsepyme-entrega"], cab["content-type"]), ("sha256=" + hmac.new(clave.encode(), cuerpo, hashlib.sha256).hexdigest(), "prueba", x["id"], "application/json; charset=utf-8"))
        b.contiene("y la pantalla dice que se ha recibido", ana.get(AJUSTE), "Recibido ·")

        b.contiene("y de qué era lo último", ana.get(AJUSTE), "Lo último: prueba.")
        alta("Rosa Gil", company="Bar «Rosa»", phone="600 111 222")
        rosa = next(f for f in c.estado()["contacts"] if f["name"] == "Rosa Gil")
        b.contiene("Lo que acaba de pasar ya sale en camino", ana.get(AJUSTE), "Hay 1 aviso en camino")
        r = pasa()
        b.ok("y al llegar se dice qué ha llegado", "Lo último: contacto nuevo." in ana.get(AJUSTE).text and "en camino" not in ana.get(AJUSTE).text)
        d = r[0]["datos"]["contacto"] if r else {}
        b.igual("Un contacto nuevo se avisa una vez", eventos(r), ["contacto.nuevo"])
        b.igual("con sus datos y el enlace a su ficha", [d.get(k) for k in ("id", "nombre", "empresa", "correo", "fase", "enlace")], [rosa["id"], "Rosa Gil", "Bar «Rosa»", "rosa@nuevo.example", rosa["stage"], f"{c.origen}/crm/f/{rosa['id']}"])
        b.igual("y no se repite", pasa(), [])

        quien = dict(id=rosa["id"])
        ana.post("/guardar", dict(quien, op="presupuesto", index=0, text="Carta nueva", qty=1, price="100", rate=21))
        ana.post("/guardar", dict(quien, op="estado", index=0, status="Enviado"))
        b.igual("De un presupuesto enviado no se avisa", pasa(), [])
        ana.post("/guardar", dict(quien, op="estado", index=0, status="Aceptado"))
        numero = c.ficha(rosa["id"])["quotes"][0]["number"]
        r = pasa()
        suyo = [x["datos"].get("presupuesto") for x in r if x["evento"] == "presupuesto.aceptado"]
        b.igual("Uno aceptado, con su importe en euros", [(p["numero"], p["total"]) for p in suyo], [(numero, 121.0)])
        cobro = dict(key=numero, value="F-AVISO 1")
        b.estado("(se registra una factura)", ana.post("/mando", dict(cobro, op="invoice", date=dia(0))), 303)
        b.estado("(y se cobra)", ana.post("/mando", dict(cobro, op="payment", payment="Cobrada")), 303)
        r = pasa()
        b.igual("Una factura registrada y cobrada", sorted((x["evento"], x["datos"]["factura"]["referencia"], x["datos"]["factura"]["total"], x["datos"]["contacto"]["nombre"]) for x in r if "factura" in x["datos"]), [("factura.cobrada", "F-AVISO 1", 121.0, "Rosa Gil"), ("factura.registrada", "F-AVISO 1", 121.0, "Rosa Gil")])

        # ── cuando no va ──
        pon("crear", name="Otro", url=otro.url, kinds=("contacto.nuevo",))
        n8n.contesta = 503
        alta("Uno Primero"), alta("Dos Segundo")
        r, s = pasa(n8n, otro)
        b.igual("Si uno falla se le prueba una vez y el otro recibe lo suyo", (len(r), sorted(x["datos"]["contacto"]["nombre"] for x in s)), (1, ["Dos Segundo", "Uno Primero"]))
        t = ana.get(AJUSTE).text
        toca = lambda t: (re.search(r"Próximo intento, a las (\d\d:\d\d)", t) or [None, None])[1]
        b.ok("La pantalla dice qué pasa, cuántos esperan y cuándo se vuelve a intentar", "Ha fallado al recibirlo (error 503)" in t and "Hay 2 avisos esperando" in t and toca(t), resumen(ana.get(AJUSTE)))
        pon("probar", id=1)
        b.igual("Una prueba que falla no retrasa el siguiente intento", (eventos(n8n.saca()), toca(ana.get(AJUSTE).text)), (["prueba"], toca(t)))
        tarjeta = visible(ana.get("/ajustes/integraciones").text).split("n8n, Make, Zapier y otros")[1][:60]
        b.ok("y en Integraciones se ve que hay algo que mirar", "Requiere atención" in tarjeta, tarjeta)
        b.igual("Antes de un minuto no se insiste", pasa(), [])
        primero, cuando = r[0]["id"], r[0]["fecha"]
        n8n.contesta = 200
        c.reiniciar()
        operario(c)
        r = pasa(espera=70)
        b.ok("y después, aunque se haya reiniciado, llegan los dos en orden y con el mismo número", len(r) == 2 and (r[0]["id"], r[0]["fecha"]) == (primero, cuando) and [x["datos"]["contacto"]["nombre"] for x in r] == ["Uno Primero", "Dos Segundo"], r)
        n8n.contesta = 302
        alta("Tres Tercero")
        r = pasa(n8n)[0]
        b.igual("Una redirección no se sigue", len(r), 1)
        n8n.contesta = 400
        pasa(espera=70)
        n8n.contesta = 200
        b.igual("Lo que no acepta se descarta, para no parar lo demás", pasa(espera=70), [])
        otro.saca()

        # ── lo que no sale ──
        n8n.contesta = 503
        alta("Borrada Pronto")
        pasa(n8n, otro)
        fuera = next(f for f in c.estado()["contacts"] if f["name"] == "Borrada Pronto")
        b.estado("(se borra a alguien con su aviso esperando)", ana.post(f"/f/{fuera['id']}/borrar", dict(confirmar="BORRAR")), 303)
        n8n.contesta = 200
        b.igual("De quien se borra antes de que salga ya no se cuenta nada", pasa(espera=70), [])
        for i in range(60):
            alta(f"Lote{i} Importado")
        b.igual("De una importación no se avisa uno a uno", pasa(n8n, otro), [[], []])

        # ── cambiarlo y quitarlo ──
        pon("guardar", id=1, name="n8n", url=n8n.url, kinds=("factura.cobrada",))
        alta("Cuatro Cuarto")
        r, s = pasa(n8n, otro)
        b.igual("Solo se avisa de lo marcado", (eventos(r), eventos(s)), ([], ["contacto.nuevo"]))
        b.igual("Guardar no cambia la clave", guardado()[0]["secret"], clave)
        pon("quitar", id=2)
        alta("Cinco Quinto")
        b.igual("Al quitarlo deja de recibir", (pasa(n8n, otro), [x["name"] for x in guardado()]), ([[], []], ["n8n"]))
        for i in range(6):
            pon("crear", name=f"N{i}", url=n8n.url)
        b.igual("Como mucho, a cinco", len(guardado()), 5)
        b.ok("Y queda en el registro, sin la dirección ni la clave", sum(a["action"] == "avisar" for a in c.registro()) == 8 and not any(x in json.dumps(c.registro()) for x in (clave, "/webhook/")), [a for a in c.registro() if a["action"] == "avisar"])
