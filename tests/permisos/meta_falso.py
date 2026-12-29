"""Meta, de mentira: lo que contesta la conexión oficial de WhatsApp, en este mismo equipo.

El proceso que habla con ella es el de verdad (`pulsepyme whatsapp-worker`). Aquí se apunta lo que recibe, se
contesta lo que se le diga y se mandan al CRM los avisos firmados, como hace Meta."""
import hashlib, hmac, http.server, json, os, pathlib, socketserver, subprocess, threading, time
from urllib.parse import parse_qs, urlparse

TELEFONO, CUENTA = "100200300400500", "200300400500600"
CLAVE = "EAAGm0PX4ZCpsBAclaveDePrueba1234567890"
SECRETO = "0123456789abcdef0123456789abcdef"
NUMERO, NOMBRE = "+34 911 22 33 44", "Bar Sol"


def plantilla(name, body, category="UTILITY", status="APPROVED", language="es", mas=(), **k):
    return dict(k, name=name, language=language, status=status, category=category, components=[*mas, dict(type="BODY", text=body)])


class Meta:
    def __init__(self, nombre=NOMBRE):
        yo = self
        self.mandados, self.leidos, self.subidos, self.pedido = [], [], {}, []
        self.archivos = {}
        self.fallos = []  # lo que se contesta a los próximos envíos: (código, cuerpo) o "corta"
        self.clave, self.estado, self.apuntada, self.pin = CLAVE, "CONNECTED", False, None
        self.deja_apuntar = True
        self.plantillas = [
            plantilla("cita_confirmada", "Hola {{1}}, tu cita es el {{2}}."),
            plantilla("oferta_mes", "Este mes, café gratis.", category="MARKETING"),
            plantilla("en_revision", "Todavía no", status="PENDING"),
            plantilla("con_foto", "Mira la carta", mas=[dict(type="HEADER", format="IMAGE")]),
        ]
        self._n = 0

        class H(http.server.BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *a):
                pass

            def da(self, codigo, cuerpo, tipo="application/json"):
                datos = cuerpo if isinstance(cuerpo, bytes) else json.dumps(cuerpo).encode()
                self.send_response(codigo)
                self.send_header("content-type", tipo)
                self.send_header("content-length", str(len(datos)))
                self.end_headers()
                self.wfile.write(datos)

            def mal(self, codigo, fallo, mensaje="No"):
                self.da(codigo, dict(error=dict(code=fallo, message=mensaje)))

            def entra(self):
                n = int(self.headers.get("content-length") or 0)
                self.cuerpo = self.rfile.read(n)
                u = urlparse(self.path)
                self.ruta, self.q = u.path.removeprefix("/v27.0/").split("/"), {k: v[0] for k, v in parse_qs(u.query).items()}
                yo.pedido.append((self.command, u.path))
                if self.headers.get("authorization") != "Bearer " + yo.clave:
                    self.mal(401, 190, "Error validating access token")
                    return False
                return True

            def do_GET(self):
                if not self.entra():
                    return
                r = self.ruta
                if r == [TELEFONO]:
                    return self.da(200, dict(id=TELEFONO, display_phone_number=NUMERO, verified_name=nombre, quality_rating="GREEN", status=yo.estado))
                if r == [CUENTA, "phone_numbers"]:
                    return self.da(200, dict(data=[dict(id="1"), dict(id=TELEFONO)]))
                if r == [CUENTA, "message_templates"]:
                    # De dos en dos, para que haya que pedir la página siguiente.
                    i = int(self.q.get("after", 0))
                    sigue = i + 2 < len(yo.plantillas)
                    paging = dict(cursors=dict(after=str(i + 2)), **({"next": "https://…"} if sigue else {}))
                    return self.da(200, dict(data=yo.plantillas[i : i + 2], paging=paging))
                if len(r) == 1 and r[0] in yo.archivos and self.q.get("phone_number_id") == TELEFONO:
                    mime, datos = yo.archivos[r[0]]
                    return self.da(200, dict(id=r[0], url=f"{yo.url}/archivo/{r[0]}", mime_type=mime, file_size=len(datos)))
                if r[0] == "archivo" and r[1] in yo.archivos:
                    mime, datos = yo.archivos[r[1]]
                    return self.da(200, datos, mime)
                self.mal(400, 100, "Unsupported get request")

            def do_DELETE(self):
                if self.entra():
                    yo.apuntada = False
                    self.da(200, dict(success=True))

            def do_POST(self):
                if not self.entra():
                    return
                r = self.ruta
                if r == [CUENTA, "subscribed_apps"]:
                    if not yo.deja_apuntar:
                        return self.mal(403, 200)
                    yo.apuntada = True
                    return self.da(200, dict(success=True))
                if r == [TELEFONO, "register"]:
                    pin = json.loads(self.cuerpo)["pin"]
                    if yo.pin not in (None, pin):
                        return self.mal(400, 133005)
                    yo.pin, yo.estado = pin, "CONNECTED"
                    return self.da(200, dict(success=True))
                if r == [TELEFONO, "media"]:
                    yo._n += 1
                    ident = f"subido{yo._n}"
                    yo.subidos[ident] = self.cuerpo
                    return self.da(200, dict(id=ident))
                if r != [TELEFONO, "messages"]:
                    return self.mal(400, 100)
                m = json.loads(self.cuerpo)
                if m.get("status") == "read":
                    yo.leidos.append(m["message_id"])
                    return self.da(200, dict(success=True))
                fallo = yo.fallos.pop(0) if yo.fallos else None
                if fallo == "corta":
                    yo.mandados.append(m)
                    self.close_connection = True
                    return self.connection.shutdown(2)
                if fallo:
                    return self.da(fallo[0], dict(error=fallo[1]))
                yo._n += 1
                yo.mandados.append(m)
                a = m["to"].lstrip("+")
                self.da(200, dict(messaging_product="whatsapp", contacts=[dict(input=m["to"], wa_id=a)], messages=[dict(id=f"wamid.SALE{yo._n}")]))

        class S(http.server.ThreadingHTTPServer):
            daemon_threads = True

            def handle_error(self, *a):
                pass

        self.http = S(("127.0.0.1", 0), H)
        self.url = f"http://127.0.0.1:{self.http.server_address[1]}/v27.0"
        threading.Thread(target=self.http.serve_forever, daemon=True).start()

    def ultimo(self):
        return f"wamid.SALE{self._n}"

    def operario(self, binario, carpeta):
        """Lo que hace el arranque: un proceso por petición, con la conexión en la entrada."""
        env = dict(PATH=os.environ.get("PATH", ""), CRM_META_PRUEBA=self.url)

        class A(socketserver.BaseRequestHandler):
            def handle(self):
                r = subprocess.run([str(binario), "whatsapp-worker"], stdin=self.request, stdout=subprocess.PIPE, timeout=90, env=env)
                self.request.sendall(r.stdout)

        class S(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
            daemon_threads = True

            def handle_error(self, *a):
                """El CRM se paró mientras esperaba."""

        ruta = os.path.join(str(carpeta), "whatsapp.sock")
        pathlib.Path(ruta).unlink(missing_ok=True)
        s = S(ruta, A)
        threading.Thread(target=s.serve_forever, daemon=True).start()

    # ── lo que manda ella ──
    def aviso(self, telefono=TELEFONO, **valor):
        return dict(object="whatsapp_business_account", entry=[dict(id=CUENTA, changes=[dict(field="messages", value=dict(messaging_product="whatsapp", metadata=dict(display_phone_number="34911223344", phone_number_id=telefono), **valor))])])

    def mensaje(self, de, nombre="", ident=None, hace=0, reloj=0, **m):
        """Un mensaje recibido. Sin más, de texto; `hace`: segundos que lleva escrito."""
        self._n += 1
        ident = ident or f"wamid.ENTRA{self._n}"
        if not m:
            m = dict(type="text", text=dict(body="Hola"))
        elif "texto" in m:
            m = dict(m, type="text", text=dict(body=m.pop("texto")))
        persona = dict(wa_id=de, user_id="ES." + de, profile=dict(name=nombre))
        return dict(contacts=[persona], messages=[dict({"from": de, "from_user_id": "ES." + de, "id": ident, "timestamp": str(int(time.time() + reloj - hace))}, **m)])


def firma(cuerpo, secreto=SECRETO):
    return "sha256=" + hmac.new(secreto.encode(), cuerpo, hashlib.sha256).hexdigest()
