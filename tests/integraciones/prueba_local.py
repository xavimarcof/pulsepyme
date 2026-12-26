#!/usr/bin/env python3
"""Conectar la IA paso a paso con un servidor propio, de extremo a extremo: el CRM, el operario de verdad
(`pulsepyme provider-worker`) y un servidor compatible con OpenAI de mentira, en este mismo equipo.

    BIN=/ruta/al/binario python3 -B tests/integraciones/prueba_local.py

Comprueba lo que se le dice a la persona en cada fallo y que el operario solo llega a la dirección escrita.
"""
import html, http.server, json, os, pathlib, re, socketserver, subprocess, sys, threading, urllib.parse

AQUI = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(AQUI.parent / "importacion"))
from crm import Crm, OWNER, REP  # noqa: E402

PASOS = "/ajustes/ia/conectar"


class Servidor:
    """Un Ollama de mentira. `modo` dice cómo contesta."""

    def __init__(self):
        self.modo, self.pedidos, self.modelos = "bien", [], ["texto-embed", "modelo:7b"]
        yo = self

        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *_):
                pass

            def dice(self, estado, cuerpo, **cabeceras):
                b = json.dumps(cuerpo).encode()
                self.send_response(estado)
                for k, v in cabeceras.items():
                    self.send_header(k, v)
                self.send_header("content-length", str(len(b)))
                self.end_headers()
                self.wfile.write(b)

            def do_GET(self):
                yo.pedidos.append(("GET", self.path, self.headers.get("authorization"), None))
                if yo.modo == "desvia":
                    return self.dice(302, {}, location=f"http://127.0.0.1:{yo.otro}/v1/models")
                if yo.modo == "clave" and self.headers.get("authorization") != "Bearer clave-ficticia-local":
                    return self.dice(401, {"error": {"message": "no"}})
                self.dice(200, {"object": "list", "data": [{"id": m} for m in yo.modelos]})

            def do_POST(self):
                r = json.loads(self.rfile.read(int(self.headers["content-length"])))
                yo.pedidos.append(("POST", self.path, self.headers.get("authorization"), r))
                if yo.modo == "saldo":
                    return self.dice(402, {"error": {"message": "insufficient balance"}})
                if yo.modo == "sin_modelo":
                    return self.dice(404, {"error": {"message": "model not found"}})
                self.dice(200, {"choices": [{"message": {"content": "<think>saludar</think>hola"}}]})

        self.http = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
        self.puerto = self.http.server_address[1]
        threading.Thread(target=self.http.serve_forever, daemon=True).start()


def operario(carpeta, exe):
    """Lo que hace el lanzador: un proceso por petición, con la conexión en la entrada."""

    class A(socketserver.BaseRequestHandler):
        def handle(self):
            r = subprocess.run([exe, "provider-worker"], stdin=self.request, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=60)
            if r.returncode:
                print("operario:", r.stderr.decode()[:300], file=sys.stderr)
            self.request.sendall(r.stdout)

    class S(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
        daemon_threads = True

    s = S(os.path.join(carpeta, "provider.sock"), A)
    threading.Thread(target=s.serve_forever, daemon=True).start()
    return s


def texto(r):
    t = re.sub(r"<(style|script).*?</\1>", "", r.text, flags=re.S)
    return re.sub(r"\s+", " ", html.unescape(re.sub(r"<[^>]*>", " ", t)))


def main():
    c = Crm()
    ia, otro = Servidor(), Servidor()
    ia.otro = otro.puerto
    op = operario(c.dir, c.exe)
    aqui = f"http://localhost:{ia.puerto}/v1"
    c.start()
    try:
        c.enroll(OWNER)
        c.post("/ajustes/empresa", dict(name="Talleres Demo", legal="Talleres Demo S.L.", tax="12345678Z", address="Calle de la Prueba 1", site="", sender=""))
        c.comercial(REP)

        def conecta(p="ollama-local", volver=PASOS, **campos):
            """Envía el formulario y abre la página a la que lleva. Devuelve (dirección, lo que se lee)."""
            r = c.post(PASOS, dict(p=p, volver="/crm" + volver, **campos))
            assert r.status == 303, (r.status, r.text[:300])
            return r.location, texto(c.get(r.location.split("#")[0]))

        # ── elegir ──
        t = texto(c.get(PASOS))
        for trozo in ("¿Quién pone la IA?", "Gratis para empezar", "De pago por uso", "En tu ordenador", "Groq", "Ollama en tu equipo", "Qwen"):
            assert trozo in t, trozo
        for p in re.findall(r"conectar\?ia=([\w-]+)#", c.get(PASOS).text):
            r = c.get(f"{PASOS}?ia={p}")
            assert r.status == 200 and "<ol class=aisteps>" in r.text and "](" not in texto(r), p
        assert "La IA está lista" not in t

        # ── nadie escucha, y direcciones que no valen ──
        vacio = Servidor()
        vacio.http.shutdown(), vacio.http.server_close()
        _, t = conecta(url=f"http://localhost:{vacio.puerto}/v1")
        assert "No contesta nadie en" in t and str(vacio.puerto) in t, t
        for mala in ("http://8.8.8.8:11434/v1", "http://169.254.169.254/latest", "ftp://localhost/v1", "http://localhost:1/v1?x=1"):
            loc, t = conecta(url=mala)
            assert "ia_falta=direccion" in loc and "Esa dirección no vale" in t, (mala, loc)

        # ── sin modelos, con clave y sin ella ──
        ia.modelos = []
        loc, t = conecta(url=aqui)
        assert "ia_falta=vacio" in loc and "no tiene ningún modelo" in t
        ia.modelos = ["texto-embed", "modelo:7b"]
        ia.modo = "clave"
        loc, t = conecta(url=aqui)
        assert "ia_falta=acceso" in loc and "pide una clave" in t, t
        loc, t = conecta(url=aqui, clave="clave-ficticia-local")
        assert "ia_falta" not in loc and "La IA está lista" in t and "modelo:7b" in t, (loc, t)
        assert "clave-ficticia-local" not in c.get(loc.split("#")[0]).text
        assert ia.pedidos[-1][2] == "Bearer clave-ficticia-local"

        # ── una redirección no se sigue ──
        ia.modo = "desvia"
        loc, t = conecta(url=aqui)
        assert "ia_falta=" in loc and not otro.pedidos, (loc, otro.pedidos)

        # ── la pregunta de prueba falla aunque la lista de modelos vaya bien ──
        for modo, falta in (("saldo", "saldo"), ("sin_modelo", "modelo")):
            ia.modo = modo
            loc, t = conecta(url=aqui)
            assert f"ia_falta={falta}" in loc, (modo, loc, t)
        assert "<select name=modelo" in c.get(loc.split("#")[0]).text

        # ── bien: si no se escribe otra clave, vale la guardada ──
        ia.modo, ia.pedidos = "bien", []
        loc, t = conecta(url=aqui, modelo="modelo:7b")
        assert "ia_falta" not in loc and {p[2] for p in ia.pedidos} == {"Bearer clave-ficticia-local"}, (loc, ia.pedidos)

        # ── otro servidor, sin clave: la del anterior no se le manda ──
        ia = Servidor()
        aqui = f"http://localhost:{ia.puerto}/v1"
        loc, t = conecta(url=f"localhost:{ia.puerto}", modelo="modelo:7b")
        assert "ia_falta" not in loc and "La IA está lista" in t, (loc, t)
        assert [p[:3] for p in ia.pedidos] == [("GET", "/v1/models", None), ("POST", "/v1/chat/completions", None)], ia.pedidos
        assert ia.pedidos[1][3]["model"] == "modelo:7b"
        r = c.post("/chat", dict(id=0, q="Hola"))
        assert ia.pedidos[-1][1] == "/v1/chat/completions" and "Hola" in json.dumps(ia.pedidos[-1][3]), r.status
        t = texto(c.get("/ajustes/ia"))
        assert "Ollama en tu equipo" in t and aqui in t and "Conectado" in t

        # ── adónde vuelve ──
        loc, _ = conecta(url=aqui, volver="/ajustes?paso=ia")
        assert loc == "/ajustes?paso=ia&ia=ollama-local#conectar-ia", loc
        r = c.post(PASOS, dict(p="ollama-local", url=aqui, volver="//otro.example/crm"))
        assert r.headers["location"].startswith("/crm?ia="), r.headers["location"]

        # ── quién puede ──
        assert c.get(PASOS, who=REP).status == 403 and c.post(PASOS, dict(p="groq"), who=REP).status == 403
        assert c.post(PASOS, dict(p="otra")).status == 400
        assert not otro.pedidos
    finally:
        c.close()
        op.shutdown()
        op.server_close()
    print("conectar con un servidor propio: bien")


if __name__ == "__main__":
    main()
