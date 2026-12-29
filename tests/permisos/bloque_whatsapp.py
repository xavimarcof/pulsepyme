"""Bloque 33 · WhatsApp de la empresa, por la conexión oficial de Meta.

El proceso que habla con Meta es el de verdad; Meta es un servidor de este equipo. Se comprueba lo que vería
una persona: que cada mensaje entra una vez y en su ficha, que no lo lee quien no lleva a ese contacto, que
nada se manda dos veces y que lo que no ha salido se dice."""
import base64
from urllib.parse import quote

from marco import *
from meta_falso import CLAVE, CUENTA, SECRETO, TELEFONO, Meta, firma, plantilla

SITIO, AJUSTE, HOOK = "/whatsapp", "/ajustes/whatsapp", "/crm/hooks/whatsapp"
DATOS = dict(op="guardar", phone=TELEFONO, waba=CUENTA, token=CLAVE, secret=SECRETO)
DIA = 24 * 3600
FOTO = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==")
FUERA = "34699000111"


def ejecutar(b):
    with Empresa() as c:
        meta = Meta()
        meta.operario(BIN, c.dir)
        ana, carlos, laura = c.como("ana"), c.como("carlos"), c.como("laura")
        fichas = {f["id"]: f for f in c.estado()["contacts"]}
        lleva = lambda quien: [i for i, f in fichas.items() if f.get("assigned") == login(quien) and f["stage"] != "Archivado" and f["phone"]]
        suya, otra = lleva("carlos")[:2]
        ajena = lleva("laura")[0]
        tel = lambda i: "34" + re.sub(r"\D", "", fichas[i]["phone"])
        pon = lambda cli=ana, **d: cli.post(AJUSTE, dict(DATOS, **d))
        pide = lambda cli, hilo, op, **d: cli.post(f"{SITIO}/{hilo}", dict(d, op=op))
        texto = lambda cli, hilo: visible(cli.get(f"{SITIO}/{hilo}").text)
        lista = lambda cli: visible(principal(cli.get(SITIO).text))
        enlace = lambda pag: re.search(r"/crm/whatsapp/(\d+)#", pag)
        hilo = lambda cli, nombre: next((int(m[0]) for m in re.findall(r"href='/crm/whatsapp/(\d+)#ultimo'><div><b>([^<]*)", cli.get(SITIO).text) if m[1] == html.escape(nombre)), None)

        def llega(aviso, sello=None):
            """Lo que manda Meta, sin sesión y desde fuera."""
            cuerpo = json.dumps(aviso).encode()
            h = {"content-type": "application/json", "x-hub-signature-256": firma(cuerpo) if sello is None else sello}
            return Respuesta(*pedir(c.sock, "POST", HOOK, h, cuerpo)).status

        escribe = lambda de, nombre="", **m: llega(meta.aviso(**meta.mensaje(de, nombre, reloj=c.real, **m)))

        def pasa(segundos=20, hasta=lambda: False):
            """Pasan los 15 segundos y se da tiempo a que haga lo que tenga pendiente."""
            c.adelantar(sesiones=segundos)
            for _ in range(40):
                c.como("ana").get("/ayuda")
                if hasta():
                    return True
                time.sleep(0.1)
            return False

        def salta(horas):
            """Pasan esas horas: las sesiones caducan y hay que volver a entrar."""
            c.adelantar(fechas=int(horas * 3600))

        # ── sin conectar ──
        b.igual("Sin conectar no hay nada que mirar desde fuera", (llega(meta.aviso()), Respuesta(*pedir(c.sock, "GET", HOOK + "?hub.mode=subscribe&hub.verify_token=&hub.challenge=1", {})).status), (404, 404))
        b.ok("ni sale en el menú ni en las fichas", "/crm/whatsapp" not in menu(ana.get("/contactos").text) and "id=whatsapp" not in ana.get(f"/f/{suya}").text)
        b.contiene("y la pantalla cuenta los pasos", ana.get(AJUSTE), "Antes, en Meta", "Conectar el número")
        b.igual("Solo lo conecta quien configura las integraciones", (carlos.get(AJUSTE).status, pon(carlos).status), (403, 403))
        for campo, malo, dice in (("phone", "911223344 5", "identificador del número"), ("waba", "", "Falta este dato"), ("waba", "12 34", "identificador de la cuenta"), ("token", "corta", "clave de acceso"), ("secret", "x" * 32, "clave secreta"), ("token", "Z" * 40, "no vale o ha caducado"), ("waba", "99999999", "no se puede abrir esa cuenta"), ("phone", "1234567", "no se encuentra ese número")):
            r = pon(**{campo: malo})
            b.ok(f"Con «{campo}» mal no se conecta, y dice qué pasa", r.status == 400 and dice in r.text, (r.status, visible(principal(r.text))[:300]))
        b.ok("y sigue sin conectar", llega(meta.aviso()) == 404)

        # ── conectar ──
        meta.estado = "PENDING"
        b.estado("Se conecta", pon(), 303)
        r = ana.get(AJUSTE)
        b.contiene("Dice con qué número, y que falta activarlo", r, "Bar Sol", "+34 911 22 33 44", "Falta activar el número")
        b.ok("Las claves no salen en la pantalla", CLAVE not in r.text and SECRETO not in r.text)
        b.igual("ni están en claro en el disco ni en la copia", (en_disco(c, CLAVE, SECRETO), CLAVE.encode() in c.copia(), SECRETO.encode() in c.copia()), ([], False, False))
        b.ok("y la aplicación queda apuntada para recibir", meta.apuntada)
        b.estado("El PIN son seis cifras", pon(op="activar", pin="12"), 400)
        b.estado("Se activa", pon(op="activar", pin="123456"), 303)
        b.ok("y ya no lo pide", "Falta activar" not in ana.get(AJUSTE).text and meta.pin == "123456")
        b.contiene("Las plantillas salen todas, y se dice cuál no se puede usar", ana.get(AJUSTE), "cita confirmada", "oferta mes", "con foto", "No se puede usar desde aquí")
        b.sin("menos la que Meta no ha aprobado", ana.get(AJUSTE), "en revision")

        # ── Meta comprueba la dirección ──
        clave = re.search(r"Verify token»\)<input readonly value='([^']+)", ana.get(AJUSTE).text)[1]
        saluda = lambda t, reto="1158201444": Respuesta(*pedir(c.sock, "GET", f"{HOOK}?hub.mode=subscribe&hub.verify_token={t}&hub.challenge={reto}", {}))
        r = saluda(clave)
        b.igual("La comprobación de Meta se contesta con lo que manda", (r.status, r.text), (200, "1158201444"))
        b.igual("y con otra clave no", (saluda("otra").status, saluda("").status, saluda(clave, "%3Cb%3E").status), (403, 403, 403))
        b.igual("Lo que no va firmado no entra", (llega(meta.aviso(**meta.mensaje(tel(suya))), ""), llega(meta.aviso(**meta.mensaje(tel(suya))), "sha256=" + "0" * 64)), (401, 401))
        b.contiene("y se avisa por si la clave secreta está mal", ana.get(AJUSTE), "sin la firma buena")
        b.igual("Lo de otro número de la misma aplicación se ignora", (llega(meta.aviso("777", **meta.mensaje(tel(suya)))), hilo(ana, fichas[suya]["name"])), (200, None))

        # ── recibir ──
        nombre = fichas[suya]["name"]
        aviso = meta.aviso(**meta.mensaje(tel(suya), "Marta 🌸", reloj=c.real, texto="¿Tenéis <b>mesa</b>?\nSomos 4"))
        b.igual("Un mensaje entra", (llega(aviso), llega(aviso)), (200, 200))
        h = hilo(carlos, nombre)
        b.ok("en la ficha de quien tiene ese teléfono, y lo ve quien la lleva", h is not None, lista(carlos))
        pag = carlos.get(SITIO).text
        b.ok("Sale sin leer, una sola vez aunque Meta lo repita", "1 sin leer" in pag, visible(principal(pag)))
        b.ok("y en el menú", re.search(r"href='?/crm/whatsapp'?[ >](?:(?!</a>).)*\b1\b", carlos.get("/contactos").text, re.S), menu(carlos.get("/contactos").text))
        b.igual("Quien no lleva esa ficha no la ve", (hilo(laura, nombre), laura.get(f"{SITIO}/{h}").status, pide(laura, h, "escribir", text="x").status, pide(laura, h, "borrar").status), (None, 404, 404, 404))
        b.contiene("En la ficha sale lo último", carlos.get(f"/f/{suya}"), "id=whatsapp", "1 sin leer")
        r = carlos.get(f"{SITIO}/{h}")
        b.ok("Se lee entero y sin que lo escrito haga nada", "&lt;b&gt;mesa&lt;/b&gt;" in r.text and "<b>mesa" not in r.text and "Marta 🌸" in r.text)
        b.sin("y deja de estar sin leer", carlos.get(SITIO), "sin leer</span>")
        pide(carlos, h, "sin_leer")
        b.contiene("Se puede dejar sin leer", carlos.get(SITIO), "1 sin leer")

        # ── contestar ──
        b.estado("Se contesta", pide(carlos, h, "escribir", text="  Sí, a las 21\r\nos espero  ", key="k1"), 303)
        b.igual("y a Meta le llega lo escrito", (meta.mandados[-1]["to"], meta.mandados[-1]["text"]["body"]), ("+" + tel(suya), "Sí, a las 21\nos espero"))
        pide(carlos, h, "escribir", text="Sí, a las 21", key="k1")
        b.igual("Pulsar dos veces no lo manda dos", len(meta.mandados), 1)
        b.ok("Quien contesta, ha leído", pasa(0, lambda: len(meta.leidos) == 1), meta.leidos)
        b.contiene("Dice quién lo ha escrito y cómo va", carlos.get(f"{SITIO}/{h}"), "Enviado", "os espero")
        ident = meta.ultimo()
        va = lambda estado, i=None, **k: llega(meta.aviso(statuses=[dict(id=i or ident, status=estado, timestamp="1", recipient_id=tel(suya), **k)]))
        va("read"), va("delivered"), va("sent")
        b.ok("Los estados avanzan y no vuelven atrás", "Leído" in texto(carlos, h) and "Entregado" not in texto(carlos, h))
        b.igual("El de un mensaje que no se conoce no rompe nada", (va("delivered", "wamid.OTRO"), va("raro")), (200, 200))
        llega(meta.aviso(**meta.mensaje(tel(suya), reloj=c.real, type="reaction", reaction=dict(message_id=ident, emoji="👍"))))
        b.contiene("Una reacción va encima de su mensaje", carlos.get(f"{SITIO}/{h}"), "class=react title='Reacción'>👍")
        b.estado("Vacío no se manda", pide(carlos, h, "escribir", text="  "), 400)
        b.estado("ni uno larguísimo", pide(carlos, h, "escribir", text="a" * 4097), 400)
        b.igual("y no ha salido nada más", len(meta.mandados), 1)

        # ── lo que falla ──
        meta.fallos = [(400, dict(code=131026, message="Message undeliverable"))]
        b.estado("(uno que Meta no quiere)", pide(carlos, h, "escribir", text="Segundo", key="k2"), 303)
        r = carlos.get(f"{SITIO}/{h}")
        b.contiene("Si no llega se dice por qué, y se puede repetir", r, "No ha llegado", "ese número no tiene WhatsApp", "Volver a intentarlo")
        seq = re.search(r"name=seq value=(\d+)", r.text)[1]
        b.estado("Se repite", pide(carlos, h, "reintentar", seq=seq), 303)
        b.ok("y sale el mismo, sin otro encima", meta.mandados[-1]["text"]["body"] == "Segundo" and texto(carlos, h).count("Segundo") == 1 and "No ha llegado" not in texto(carlos, h))
        pide(carlos, h, "reintentar", seq=seq)
        b.igual("Uno que ya ha salido no se repite", len(meta.mandados), 2)
        for i, fallo in enumerate(("corta", (500, dict(code=1)))):
            meta.fallos = [fallo]
            pide(carlos, h, "escribir", text=f"Duda{i}", key=f"d{i}")
        t = texto(carlos, h)
        b.ok("Si no se sabe si ha salido, se dice y no se ofrece repetirlo", t.count("No se sabe si ha llegado") == 2 and "Volver a intentarlo" not in t, t[-400:])
        meta.clave = "caducada"
        pide(carlos, h, "escribir", text="Con la clave caducada", key="k3")
        b.ok("Si la clave caduca, lo ve quien escribe", "ha caducado" in texto(carlos, h) and "Avisa a quien administra" in texto(carlos, h))
        b.contiene("y quien administra, en los ajustes", ana.get(AJUSTE), "No funciona bien")
        b.ok("y en Integraciones", "Requiere atención" in visible(ana.get("/ajustes/integraciones").text).split("WhatsApp de la empresa")[1][:80], visible(ana.get("/ajustes/integraciones").text).split("WhatsApp de la empresa")[1][:80])
        meta.clave = CLAVE
        va("failed", meta.ultimo(), errors=[dict(code=999999, title="Cosa <rara>")])
        r = carlos.get(f"{SITIO}/{h}")
        b.ok("Un fallo que avisa Meta después también se dice, aunque no se conozca", "Cosa &lt;rara&gt;" in r.text, visible(r.text)[-500:])

        # ── archivos ──
        meta.archivos.update(foto1=("image/png", FOTO), pdf1=("application/pdf", b"%PDF-1.4\nhola"), malo=("application/pdf", b"MZ" + b"\0" * 200))
        escribe(tel(suya), type="image", image=dict(id="foto1", mime_type="image/png", caption="Así está"))
        escribe(tel(suya), type="document", document=dict(id="pdf1", mime_type="application/pdf", filename="../../plano.pdf"))
        escribe(tel(suya), type="document", document=dict(id="malo", mime_type="application/pdf", filename="factura.pdf"))
        escribe(tel(suya), type="image", image=dict(id="perdida", mime_type="image/png"))
        b.contiene("Mientras se bajan, se dice", carlos.get(f"{SITIO}/{h}"), "Se está descargando")
        b.ok("Los archivos se bajan solos", pasa(hasta=lambda: "Se está descargando" not in carlos.get(f"{SITIO}/{h}").text), texto(carlos, h)[-500:])
        r = carlos.get(f"{SITIO}/{h}")
        fotos, papeles = re.findall(rf"<img src='/crm({SITIO}/{h}/\d+)\?ver=1'", r.text), re.findall(rf"class=paper href='/crm({SITIO}/{h}/\d+)'", r.text)
        b.igual("Una foto y dos documentos, y del que falta se dice", (len(fotos), len(papeles), "WhatsApp ya no lo tiene" in r.text), (1, 2, True))
        f = carlos.get(fotos[0] + "?ver=1")
        b.ok("La foto se ve", f.status == 200 and f.raw == FOTO and f.headers.get("content-type") == "image/png" and "inline" in f.headers.get("content-disposition", ""), (f.status, f.headers))
        d = carlos.get(papeles[0])
        b.ok("El documento se descarga con su nombre", d.status == 200 and "attachment" in d.headers.get("content-disposition", "") and "plano.pdf" in d.headers.get("content-disposition", "") and ".." not in d.headers.get("content-disposition", ""), d.headers)
        b.estado("Un programa que se hace pasar por PDF no se entrega", carlos.get(papeles[1]), 403)
        b.igual("Y quien no ve la conversación no ve sus archivos", (laura.get(fotos[0]).status, laura.get(papeles[0]).status), (404, 404))

        def sube(cli, fichero, datos, **d):
            m = "----x9"
            partes = b"".join(f"--{m}\r\ncontent-disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n".encode() for k, v in d.items())
            cuerpo = partes + f"--{m}\r\ncontent-disposition: form-data; name=\"file\"; filename=\"{fichero}\"\r\ncontent-type: application/octet-stream\r\n\r\n".encode() + datos + f"\r\n--{m}--\r\n".encode()
            return c.req("POST", f"{SITIO}/{h}/archivo", cuerpo, who=cli.who, ctype="multipart/form-data; boundary=" + m)

        antes = len(meta.mandados)
        b.estado("Se manda una foto", sube(carlos, "barra.png", FOTO, key="f1", text="La barra"), 303)
        m = meta.mandados[-1]
        b.ok("que llega entera y con su texto", m["type"] == "image" and m["image"]["caption"] == "La barra" and FOTO in meta.subidos[m["image"]["id"]], m)
        b.estado("y un PDF", sube(carlos, "Carta «ñ».pdf", b"%PDF-1.4\nx", key="f2"), 303)
        b.ok("con su nombre", meta.mandados[-1]["document"]["filename"].startswith("Carta") and meta.mandados[-1]["document"]["filename"].endswith(".pdf"), meta.mandados[-1])
        b.igual("Lo que WhatsApp no admite o es un programa no sale", (sube(carlos, "a.exe", b"MZ" + b"\0" * 99).status, sube(carlos, "a.pdf", b"MZ" + b"\0" * 99).status, sube(carlos, "a.pdf", b"").status, sube(laura, "a.pdf", b"%PDF-1.4").status, len(meta.mandados) - antes), (400, 400, 400, 404, 2))

        # ── pasadas las 24 horas ──
        salta(25)
        t = texto(carlos, h)
        b.ok("Pasadas 24 horas ya no se puede escribir lo que se quiera", "empieza con una plantilla" in t and "<textarea" not in carlos.get(f"{SITIO}/{h}").text)
        antes = len(meta.mandados)
        b.igual("ni forzándolo", (pide(carlos, h, "escribir", text="x", key="t0").status, sube(carlos, "a.png", FOTO, key="t1").status, len(meta.mandados) - antes), (400, 400, 0))
        b.sin("La que lleva una foto no se ofrece", carlos.get(f"{SITIO}/{h}"), "con foto")
        r = carlos.get(f"{SITIO}/{h}?plantilla=cita_confirmada:es")
        b.contiene("Al elegir una salen sus huecos, con el nombre puesto", r, "Hueco 1", "Hueco 2", f"value='{html.escape(nombre.split()[0])}'")
        usa = lambda cli=carlos, marca="cita_confirmada:es", key="p1", *w: pide(cli, h, "plantilla", mark=marca, key=key, holes=len(w), **{f"h{i}": v for i, v in enumerate(w)})
        b.estado("Con un hueco vacío no se manda", usa(carlos, "cita_confirmada:es", "p0", "Marta", " "), 400)
        b.estado("Con todos, sí", usa(carlos, "cita_confirmada:es", "p1", "Marta", "jueves\na las 9"), 303)
        m = meta.mandados[-1]
        b.igual("Meta recibe la plantilla y sus huecos", (m["type"], m["template"]["name"], m["template"]["language"]["code"], [p["text"] for p in m["template"]["components"][0]["parameters"]]), ("template", "cita_confirmada", "es", ["Marta", "jueves a las 9"]))
        b.contiene("y en la conversación queda el texto que ha leído", carlos.get(f"{SITIO}/{h}"), "Hola Marta, tu cita es el jueves a las 9.")
        b.estado("La que no está aprobada no se manda", usa(carlos, "en_revision:es", "p2"), 400)
        escribe(tel(suya), texto="Vale")
        b.contiene("Cuando contesta, se le vuelve a poder escribir", carlos.get(f"{SITIO}/{h}"), "<textarea")

        # ── quien no está en el CRM ──
        escribe(FUERA, "Lucía <i>", texto="¿Hacéis bodas?")
        n = hilo(ana, "Lucía <i>")
        b.ok("Quien no está en el CRM lo ve quien lleva toda la empresa", n is not None and hilo(carlos, "Lucía <i>") is None and carlos.get(f"{SITIO}/{n}").status == 404, lista(ana))
        b.contiene("y se pregunta quién es", ana.get(f"{SITIO}/{n}"), "¿Quién es?", "Crear su ficha")
        b.estado("Se crea su ficha", pide(ana, n, "crear", name="Lucía Boda"), 303)
        nueva = next(x for x in c.estado()["contacts"] if x["name"] == "Lucía Boda")
        b.ok("con su teléfono, y la conversación queda en ella", "699 000 111" in nueva["phone"] and hilo(ana, "Lucía Boda") == n and "¿Hacéis bodas?" in visible(ana.get(f"/f/{nueva['id']}").text), nueva["phone"])
        b.estado("Se puede decir que no es suya", pide(ana, n, "soltar"), 303)
        b.contiene("y buscar de quién es", ana.get(f"{SITIO}/{n}?ficha={quote(fichas[otra]['name'])}"), "Es esta persona")
        b.estado("Nadie la cuelga de una ficha que no lleva", pide(carlos, n, "ficha", card=otra), 404)
        b.estado("Se le pone", pide(ana, n, "ficha", card=otra), 303)
        b.igual("y la ve quien lleva esa ficha", hilo(carlos, fichas[otra]["name"]), n)

        # ── el aviso en el móvil ──
        from bloque_avisos import Moviles

        m, todos = Moviles(c), (True,) * 4
        b.igual("Se activan los avisos de WhatsApp", [m.pide(q, "save", temas=todos, mio=False).status for q in ("ana", "carlos", "laura")], [200] * 3)
        b.igual("Sin nada nuevo no suena ninguno", m.pasa(), {})
        escribe(tel(suya), texto="¿Sigue en pie lo del sábado?")
        b.igual("Un mensaje avisa a quien lleva la ficha y a quien lo ve todo, y a nadie más", m.pasa(), {"ana": ["chat"], "carlos": ["chat"]})
        b.ok("y el aviso no lleva lo escrito ni de quién es", not any(x in d for *_, d in m.recibido for x in ("sábado".encode(), nombre.encode(), tel(suya).encode())))
        b.igual("Una sola vez", m.pasa(), {})

        # ── empezar desde la ficha ──
        r = laura.post(SITIO, dict(id=ajena))
        b.ok("Desde la ficha se empieza una conversación", r.status == 303 and SITIO in r.headers.get("location", ""), (r.status, r.headers.get("location")))
        a = int(re.search(r"/whatsapp/(\d+)", r.headers["location"])[1])
        b.ok("que está vacía y pide una plantilla", "Todavía no habéis hablado" in texto(laura, a) and "Todavía no te ha escrito" in texto(laura, a))
        b.igual("La misma, si se vuelve a pulsar", laura.post(SITIO, dict(id=ajena)).headers["location"], r.headers["location"])
        b.igual("De la de otra persona, no", carlos.post(SITIO, dict(id=ajena)).status, 404)
        b.ok("Vacía no sale en la lista", hilo(laura, fichas[ajena]["name"]) is None)

        # Un rol que lo ve todo y solo escribe a los suyos.
        from bloque_ajenos import rol_corto

        escribe(tel(ajena), texto="Hola, soy de Laura")
        rol_corto(c)
        carlos = c.como("carlos")
        r = carlos.get(f"{SITIO}/{a}")
        b.ok("Quien ve todas y solo escribe a los suyos lee esa", "soy de Laura" in r.text and "<textarea" not in r.text and "No es de esta ficha" not in r.text, r.status)
        antes, foto = len(meta.mandados), c.copia().split(b"\n", 1)[1]
        r = [pide(carlos, a, op, **d).status for op, d in (("escribir", dict(text="x")), ("plantilla", dict(mark="cita_confirmada:es", holes=2, h0="a", h1="b")), ("reintentar", dict(seq=1)), ("ficha", dict(card=suya)), ("soltar", {}), ("borrar", {}))]
        b.igual("y no puede hacer nada en ella, ni forzándolo", (r, c.req("POST", f"{SITIO}/{a}/archivo", b"", who=login("carlos"), ctype="multipart/form-data; boundary=x").status in (400, 403), len(meta.mandados) - antes, c.copia().split(b"\n", 1)[1] == foto), ([403] * 6, True, 0, True))
        b.igual("ni pasarla a una suya, ni colgar la suya de una ajena", (pide(carlos, h, "ficha", card=ajena).status, hilo(carlos, nombre)), (404, h))

        # ── borrar, copiar y desconectar ──
        b.estado("(vuelve a ser comercial)", ana.post(US, dict(op="rol", id=c.ids["carlos"], rol="comercial")), 303)
        b.estado("Un comercial no borra conversaciones", pide(carlos, h, "borrar"), 403)
        copia = c.copia()
        b.contiene("Al borrar a alguien se dice que se va también lo hablado", ana.get(f"/f/{otra}/borrar"), "WhatsApp")
        b.estado("(se borra a alguien)", ana.post(f"/f/{otra}/borrar", dict(confirmar="BORRAR")), 303)
        b.ok("y su conversación desaparece del todo", ana.get(f"{SITIO}/{n}").status == 404 and "¿Hacéis bodas?".encode() not in c.copia())
        b.estado("La propietaria borra una conversación", pide(ana, h, "borrar"), 303)
        b.ok("con sus archivos", ana.get(fotos[0]).status == 404 and ana.get(f"{SITIO}/{h}").status == 404)
        r = [x for x in c.registro() if x["action"] == "whatsapp"]
        b.ok("El registro dice quién ha escrito, y no lo que ha dicho ni las claves", any(x["actor"] == login("carlos") for x in r) and not any(x in json.dumps(r, ensure_ascii=False) for x in ("Segundo", CLAVE, SECRETO)), r[:3])
        from bloque_copias import restaurar

        # En esa copia, además, quien escribe ha pedido no recibir publicidad.
        cab, resto = copia.split(b"\n", 1)
        cab = json.loads(cab)
        cab["dashboard"].setdefault("optouts", {})[fichas[suya]["email"].lower()] = dict(date=1, reason="Baja")
        v, p = restaurar(json.dumps(cab).encode() + b"\n" + resto)
        v.adelantar(fechas=c.real)
        with v:
            b.igual("La copia se restaura", (p.returncode, p.stderr[-200:]), (0, b""))
            meta.operario(BIN, v.dir)
            v.alta_2fa(OWNER)
            s = v.como("ana")
            b.igual("con sus conversaciones y sus archivos", (json.loads(v.copia().split(b"\n", 1)[0])["whatsapp"], s.get(fotos[0]).raw == FOTO), (cab["whatsapp"], True))
            r = s.get(f"{SITIO}/{h}")
            b.ok("Las claves no van en la copia: se lee lo hablado y no se puede escribir hasta volver a conectar", "Segundo" in r.text and "WhatsApp no está conectado" in r.text and "<textarea" not in r.text)
            b.estado("(se conecta)", s.post(AJUSTE, DATOS), 303)
            r = s.get(f"{SITIO}/{h}")
            b.ok("A quien ha pedido la baja no se le ofrece la publicidad", "publicidad no se ofrecen" in r.text and "cita_confirmada" in r.text and "oferta_mes" not in r.text)
            antes = len(meta.mandados)
            b.igual("ni se le manda forzándolo; lo demás, sí", (s.post(f"{SITIO}/{h}", dict(op="plantilla", mark="oferta_mes:es", key="o1", holes=0)).status, s.post(f"{SITIO}/{h}", dict(op="plantilla", mark="cita_confirmada:es", key="o2", holes=2, h0="M", h1="lunes")).status, len(meta.mandados) - antes), (400, 303, 1))
        b.estado("Se desconecta", pon(op="quitar"), 303)
        b.ok("Meta deja de mandar, y si manda no entra", not meta.apuntada and llega(meta.aviso(**meta.mensaje(tel(suya)))) == 404)
        b.ok("y las claves se olvidan", "Antes, en Meta" in ana.get(AJUSTE).text)
