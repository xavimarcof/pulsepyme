#!/usr/bin/env python3
"""Correos devueltos: el aviso del servidor llega al enviado del que habla y solo a ese.

    BIN=/ruta/al/binario python3 -B tests/correo/prueba_rebotes.py [bloque…]

Cada bloque levanta el CRM con el simulador de los dos operarios y, detrás, con el de buzones de verdad
contra servidores IMAP, SMTP y POP3 simulados. Los avisos son los de las pruebas unitarias
(`src/mail/bounce/avisos`), con la dirección y el Message-ID de cada envío. Nada sale de la máquina.
"""
import base64, html, json, pathlib, re, subprocess, sys, time, traceback

AQUI = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(AQUI), str(AQUI.parent / "integraciones")]
from banco import Inte, D, OWNER, login  # noqa: E402
from prueba_envio import Bloque, busca, cuerpo, empresa, entrega, espera, limpio, manda, pide, reinicia, uno, guarda  # noqa: E402
from revision import almacen  # noqa: E402

HOLA, VENTAS, ANA, CARLOS = f"hola@{D}", f"ventas@{D}", f"ana.garcia@{D}", f"carlos.mora@{D}"
PROPIO = dict(in_host="imap.proveedor.example", in_port=993, in_tls="tls", out_host="smtp.proveedor.example", out_port=465, out_tls="tls")
AVISOS = AQUI.parents[1] / "src/mail/bounce/avisos"
# Dirección que falla y Message-ID que lleva cada aviso de muestra.
DE_MUESTRA = {"google": ("(?i)rosa.marin@optica-mirada.example", "CAF0001abcdef=presupuesto-de-la-web@mail.gmail.com"), "postfix": ("luis@gestoria-pardo.example", "0123456789abcdef01234567.42@pulsepyme.crm"),
              "postfix_retraso": ("luis@gestoria-pardo.example", "retraso.7@pulsepyme.crm"), "entregado": ("luis@gestoria-pardo.example", "retraso.7@pulsepyme.crm"),
              "exim": ("noexiste@cliente.example", "exim.9@pulsepyme.crm"), "exchange": ("marta@cliente-grande.example", "DB9PR00MB0001A1B2C3@DB9PR00MB0001.eurprd00.prod.outlook.example")}


def aviso(tipo, para, mid):
    """Un aviso de muestra que habla del correo `mid` a `para`."""
    a, m = DE_MUESTRA[tipo]
    t = re.sub(a, para, (AVISOS / f"{tipo}.eml").read_text()).replace(m, mid)
    # Cada aviso es otro mensaje.
    t = re.sub(r"(?im)^message-id: <", f"Message-ID: <{time.time_ns()}.", t, count=1) if tipo in ("google", "postfix", "exim", "exchange") else f"Message-ID: <{time.time_ns()}@mx.example>\n" + t
    return base64.b64encode(t.replace("\n", "\r\n").encode()).decode()


def devueltos(c, asunto):
    """Lo anotado en los enviados con ese asunto: {dirección: (estado, motivo, código)}."""
    out = {}
    for m in almacen(c)["msgs"]:
        if m["subject"] == asunto and m["flags"] & 128:
            out.update({r["a"]: (r["fate"], r["why"], r.get("code", "")) for r in m.get("returns", [])})
    return out


def ficha(c, nombre, correo, de="carlos"):
    r = c.post("/guardar", dict(op="alta", name=nombre, email=correo))
    i = int(re.search(r"/f/(\d+)", r.headers["location"])[1])
    c.post("/guardar", dict(op="asignar", id=i, name=login(de)))
    return i


def historia(c, i, que="llegado"):
    """Lo apuntado en la ficha de lo que ha rebotado o, con `salido`, de lo que ni siquiera salió."""
    return [h for h in next(x for x in almacen(c)["cab"]["contacts"] if x["id"] == i)["history"] if f"No ha {que} un correo a " in h]


def envia(c, cuenta, para, asunto, who="ana", **k):
    """Escribe y espera a que salga. Devuelve el envío de la bandeja de salida."""
    st, j = manda(c, who, c=cuenta, para=para, asunto=asunto, **k)
    assert st == 200 and j.get("ok"), (st, j)
    listo = lambda: next((o for o in almacen(c)["outs"] if o["subject"] == asunto and o["state"] not in ("programado", "enviando", "borrador")), None)
    return espera(listo, 25, 0.5)


def pendientes(c):
    return [k for k in almacen(c)["metas"] if k.startswith("aviso:")]


def nadie_espera(c):
    """Todos los avisos se han mirado ya."""
    return espera(lambda: not pendientes(c), 30, 0.5)


def avisa(c, para, who="ana"):
    """Lo que dice el redactor de esa dirección al guardar un borrador."""
    st, j = guarda(c, who, para=para, asunto="Borrador", c=(c.ids or c.cuentas())[HOLA])
    assert st == 200, (st, j)
    return [x["texto"] for x in j.get("avisos", [])]


def base(sim=("--sent-delay", "0.2", "--gmail-mid", "--imap-mid")):
    c = Inte(sim=list(sim)).start()
    c.preparar(sincroniza=False)
    empresa(c, undo=0)
    # Después de la primera lectura solo entra lo nuevo.
    for a in (HOLA, ANA):
        c.sincronizar(c.ids[a])
    nadie_espera(c)
    return c


# ═════════════════════════════════════════════════════════════ 1 · por dónde entra
def caminos(b):
    """El mismo recorrido por un buzón compartido, Gmail, IMAP y POP3, cada uno con el aviso de un servidor distinto."""
    c = base()
    try:
        ids = {"compartido": c.ids[HOLA], "gmail": c.ids[ANA], "imap": c.conectar("avisos@empresa-propia.example", "otro", elegir={"nombre": "IMAP"}, **PROPIO),
               "pop3": c.conectar("caja@empresa-propia.example", "otro", proto="pop3", **dict(PROPIO, in_host="pop.proveedor.example", in_port=995), elegir={"nombre": "POP3"})}
        for k in ("imap", "pop3"):
            c.sincronizar(ids[k], tope=30)
        for via, tipo, dire in (("compartido", "postfix", HOLA), ("gmail", "google", ANA), ("imap", "exchange", "avisos@empresa-propia.example"), ("pop3", "exim", "caja@empresa-propia.example")):
            mal, asunto = f"mal.{via}@cliente-{via}.example", f"ZXR {via}"
            i = ficha(c, f"Cliente {via}", mal, "carlos")
            o = envia(c, ids[via], f"{mal}, bien@cliente-{via}.example", asunto)
            b.igual(f"{via}: sale", (o or {}).get("state"), "enviado")
            if via in ("compartido", "gmail"):
                time.sleep(0.4)
                mid = c.enviados()[-1]["mid"]
                b.c(f"{via}: el proveedor le pone otro Message-ID", mid != o["mid"], mid)
                assert c.ctl("deliver", account=dire, message={"raw": aviso(tipo, mal, mid)})["ok"]
            else:
                mid = o["mid"]
                assert c.ctlb("deliver", email=dire, raw=aviso(tipo, mal, mid))["ok"]
            c.sincronizar(ids[via], tope=30)
            esperado = {"postfix": ("rebotado", "lleno", "5.2.2"), "google": ("rebotado", "direccion", "5.1.1"), "exchange": ("rebotado", "direccion", "5.1.10"), "exim": ("rebotado", "direccion", "550")}[tipo]
            r = espera(lambda: devueltos(c, asunto), 20, 0.5)
            b.igual(f"{via}: el enviado dice a quién no le ha llegado y por qué, y del otro no dice nada", r, {mal: esperado})
            copias = [m for m in almacen(c)["msgs"] if m["subject"] == asunto and m["flags"] & 128]
            b.igual(f"{via}: hay una sola copia del enviado", len(copias), 1)
            t = limpio(cuerpo(c, copias[0]["id"])[1])
            b.c(f"{via}: se lee al abrirlo", f"No ha llegado a {mal}" in t and "Detalle técnico" in t, t[:400])
            salida = limpio(pide(c, "GET", "/buzon/salida").text)
            b.c(f"{via}: y en la bandeja de salida", f"No ha llegado a {mal}" in salida, salida[:400])
            av = [m for m in almacen(c)["msgs"] if m.get("about") == copias[0]["id"]]
            b.c(f"{via}: el aviso lleva a su enviado", len(av) == 1 and "Este aviso habla de un correo que no ha llegado" in limpio(cuerpo(c, av[0]["id"])[1]), av)
            h = historia(c, i)
            if via == "gmail":
                b.igual("gmail: es un buzón personal y no se escribió desde la ficha: ella no lo cuenta", h, [])
            else:
                b.c(f"{via}: su ficha lo cuenta una vez, sin lo que dijo el servidor", len(h) == 1 and mal in h[0] and "550" not in h[0], h)
            existe = esperado[1] == "direccion"
            b.igual(f"{via}: el redactor {'avisa' if existe else 'no dice nada: la dirección existe'}", [mal in x for x in avisa(c, f"{mal}, bien@cliente-{via}.example")], [True] if existe else [])
        b.c("no queda ningún aviso por mirar", nadie_espera(c), pendientes(c))
        # Un aviso con el correo entero dentro, adjuntos incluidos: basta con su informe.
        para = "mal@cliente-grande.example"
        o = envia(c, ids["imap"], para, "ZXR grande")
        raw = base64.b64decode(aviso("exchange", para, o["mid"])).replace(b"\r\nHola.\r\n", b"\r\n" + b"relleno del adjunto\r\n" * 200_000)
        c.ctlb("deliver", email="avisos@empresa-propia.example", raw=base64.b64encode(raw).decode())
        c.sincronizar(ids["imap"], tope=30)
        b.igual("un aviso de 4 MB también se entiende", espera(lambda: devueltos(c, "ZXR grande"), 30, 0.5), {para: ("rebotado", "direccion", "5.1.10")})
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 2 · avisos que no cuadran
def falsos(b):
    c = base()
    try:
        H, A = c.ids[HOLA], c.ids[ANA]
        bien = "bien@cliente-real.example"
        i = ficha(c, "Cliente real", bien)
        envia(c, H, bien, "ZXR verdadero")
        time.sleep(0.4)
        mid = c.enviados()[-1]["mid"]
        c.sincronizar(H)
        casos = {
            "cita un correo que no existe": (HOLA, aviso("postfix", bien, "inventado@pulsepyme.crm")),
            "habla de alguien a quien no se escribió": (HOLA, aviso("postfix", "otra@cliente-real.example", mid)),
            "cita un enviado de otra cuenta": (ANA, aviso("google", bien, mid)),
            "no trae destinatarios": (HOLA, base64.b64encode(f"From: MAILER-DAEMON@x.example\r\nSubject: Vacío\r\nIn-Reply-To: <{mid}>\r\n\r\nNo ha llegado a {bien}\r\n".encode()).decode()),
            "trae miles, con HTML y órdenes": (HOLA, base64.b64encode(("From: postmaster@x.example\r\nSubject: Miles\r\nContent-Type: multipart/report; boundary=b\r\n\r\n--b\r\nContent-Type: message/delivery-status\r\n\r\n"
                + "".join(f"Final-Recipient: rfc822; u{n}@x.example\r\nAction: failed\r\nStatus: 5.1.1\r\nDiagnostic-Code: smtp; <img src=x onerror=alert(1)>\r\n\r\n" for n in range(3000)) + f"--b\r\nContent-Type: message/rfc822\r\n\r\nMessage-ID: <{mid}>\r\n\r\nx\r\n--b--\r\n").encode()).decode()),
            "no se entiende": (HOLA, base64.b64encode(b"From: MAILER-DAEMON\r\nContent-Type: multipart/report; boundary=b\r\n\r\n" + b"--b\r\nContent-Type: multipart/mixed; boundary=b\r\n\r\n" * 3000).decode()),
        }
        for nombre, (cuenta, raw) in casos.items():
            assert c.ctl("deliver", account=cuenta, message={"raw": raw})["ok"], nombre
        # Este cuadra en todo, pero está donde no se cree a nadie.
        for carpeta in ("spam", "trash"):
            assert c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", bien, mid), "folder": carpeta})["ok"], carpeta
        c.sincronizar(H)
        c.sincronizar(A)
        t0 = time.time()
        while time.time() - t0 < 25 and any(json.loads(v)["tries"] == 0 or json.loads(v).get("fell") for k, v in almacen(c)["metas"].items() if k.startswith("aviso:")):
            pide(c, "GET", "/buzon")
            time.sleep(0.5)
        a = almacen(c)
        b.igual("el enviado sigue como estaba", devueltos(c, "ZXR verdadero"), {})
        b.c("ningún mensaje queda como aviso de devolución", not [m for m in a["msgs"] if m.get("about")], [m["subject"] for m in a["msgs"] if m.get("about")])
        b.igual("la ficha no cuenta nada", historia(c, i), [])
        b.igual("ni queda anotada ninguna dirección", [k for k in a["metas"] if k.startswith("rebote:")], [])
        b.igual("el redactor no avisa de nada", avisa(c, bien), [])
        esperan = [json.loads(v) for k, v in a["metas"].items() if k.startswith("leido:")]
        b.c("solo esperan los que citan un correo desconocido: puede llegar después", len(esperan) == 2 == len(pendientes(c)) and all(w["ids"] for w in esperan), esperan)
        # Y son correos como los demás.
        vacio = uno(c, H, "Vacío")
        b.c("siguen en la bandeja como un correo más", vacio and "No ha llegado a" in limpio(cuerpo(c, vacio["id"])[1]) and "Este aviso habla" not in cuerpo(c, vacio["id"])[1], vacio)
        # Con el de verdad detrás, se anota y lo que dice el servidor se pinta escapado.
        raw = base64.b64decode(aviso("postfix", bien, mid)).replace(b"Mailbox is full", b"Mailbox is full <img src=x onerror=alert(1)>")
        c.ctl("deliver", account=HOLA, message={"raw": base64.b64encode(raw).decode()})
        c.sincronizar(H)
        b.c("el verdadero sí se anota", espera(lambda: devueltos(c, "ZXR verdadero"), 20, 0.5))
        m = next(m for m in almacen(c)["msgs"] if m["subject"] == "ZXR verdadero")
        t = cuerpo(c, m["id"])[1]
        b.c("lo que escribe el servidor sale escapado", "&lt;img src=x onerror" in t and "<img src=x onerror" not in t)
    finally:
        c.close()


def hostiles(b):
    """Un solo correo de un desconocido no tumba el programa, ni al llegar ni en cada arranque."""
    c = base()
    try:
        H = c.ids[HOLA]
        vivo = lambda: c.proc.poll() is None and c.get("/buzon").status == 200
        # Un lector ve texto; otro, miles de partes unas dentro de otras.
        letras = "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
        borde = lambda i: letras[i // 2704 % 52] + letras[i // 52 % 52] + letras[i % 52]
        hondo = lambda n: ("From: mailer-daemon@x.example\nSubject: ZXR hondo\nContent-Type : text/plain\n" + "".join(f"Content-Type:multipart/;boundary={borde(i)}\n\n--{borde(i)}\n" for i in range(n))).encode()
        veneno = hondo(2800)
        c.ctl("deliver", account=HOLA, message={"raw": base64.b64encode(veneno).decode()})
        c.sincronizar(H)
        espera(lambda: c.proc.poll() is not None or not pendientes(c), 20, 0.5)
        if not b.c("con un aviso de miles de partes, el programa sigue en pie", c.proc.poll() is None):
            return
        b.c("se da por visto, sin decir nada de nadie", not pendientes(c) and not [k for k in almacen(c)["metas"] if k.startswith("rebote:")], pendientes(c))
        c.stop()
        c.start()
        c.login(OWNER)
        time.sleep(5)
        b.c("y arranca otra vez con él en la bandeja", vivo())
        # Si aun así cayera mirando uno, a la segunda se deja: se restaura con uno que ya lo ha tirado dos veces.
        a = almacen(c)
        lineas = a["crudo"].rstrip(b"\n").split(b"\n")
        a["cab"]["mail"]["metas"] += 1
        clave = f"aviso:{uno(c, H, 'ZXR hondo')['id']}"
        n = Inte()
        try:
            r = subprocess.run([n.exe, "restore"], input=b"\n".join([json.dumps(a["cab"]).encode(), *lineas[1:], json.dumps([clave, json.dumps(dict(tries=2, next=0, fell=2))]).encode()]) + b"\n", cwd=n.dir, env=n.env(), capture_output=True, timeout=300)
            assert r.returncode == 0, r.stderr[-300:]
            n.start()
            n.enroll(OWNER)
            b.c("con el que ha caído dos veces, no hay tercera", espera(lambda: clave not in almacen(n)["metas"], 12, 0.5), almacen(n)["metas"].get(clave))
        finally:
            n.close()
        # El mismo, por «Importar un correo recibido».
        i = ficha(c, "Importa", "importa@cliente.example")
        sube = lambda raw: c.req("POST", f"/importar/{i}", b'--L\r\nContent-Disposition: form-data; name="email"; filename="x.eml"\r\n\r\n' + raw + b"\r\n--L--\r\n", "multipart/form-data; boundary=L").status
        try:
            st = sube(hondo(38_000))
        except (OSError, EOFError) as e:
            st = repr(e)
        b.c("importado a una ficha, tampoco", st == 422 and vivo(), st)
        normal = "From: =?utf-8?q?Bego=C3=B1a?= <bego@cliente.example>\r\nSubject: Presupuesto =?iso-8859-1?q?a=F1o?=\r\nContent-Type: multipart/alternative; boundary=\"x y\"\r\n\r\n--x y\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Transfer-Encoding: base64\r\n\r\n" + base64.b64encode("Mañana te digo".encode()).decode() + "\r\n--x y\r\nContent-Type: text/html\r\n\r\n<b>no</b>\r\n--x y--\r\n"
        b.igual("uno corriente se sigue importando", sube(normal.encode()), 303)
        h = next(x for x in almacen(c)["cab"]["contacts"] if x["id"] == i)["history"][-1]
        b.c("con su remitente, su asunto y su texto", "De Begoña <bego@cliente.example> · Presupuesto año\nMañana te digo" in h, h)
    finally:
        c.close()


def avalancha(b):
    """Cientos de avisos falsos no echan de la lista a uno verdadero, ni llenan la base."""
    c = base()
    try:
        H, bien = c.ids[HOLA], "rosa@cliente-real.example"
        envia(c, H, bien, "ZXR de verdad")
        time.sleep(0.4)
        mid = c.enviados()[-1]["mid"]
        c.sincronizar(H)
        pesado = ("From: postmaster@x.example\r\nSubject: Pesado\r\nContent-Type: multipart/report; boundary=b\r\n\r\n--b\r\nContent-Type: message/delivery-status\r\n\r\n"
                  + "".join(f"Original-Recipient: rfc822; {'u' * 60}{n}@{'x' * 60}.{'y' * 60}.{'z' * 50}.example\r\nAction: failed\r\nStatus: 5.1.1\r\nDiagnostic-Code: smtp; {'ñ' * 900}\r\n\r\n" for n in range(120))
                  + "--b\r\nContent-Type: message/rfc822\r\n\r\nMessage-ID: <nadie@lo.conoce>\r\n\r\nx\r\n--b--\r\n").encode()
        c.ctl("deliver", account=HOLA, message={"raw": base64.b64encode(pesado).decode()})
        c.sincronizar(H)
        esperan = lambda: {k: v for k, v in almacen(c)["metas"].items() if k.startswith(("aviso:", "leido:"))}
        v = espera(lambda: [json.loads(v) for k, v in esperan().items() if k.startswith("aviso:") and json.loads(v)["tries"] and not json.loads(v).get("fell")], 20, 0.5)
        b.c("de un aviso que no se sabe de qué habla se guarda poco, diga lo que diga", v and max(map(len, esperan().values())) <= 8192, sorted(map(len, esperan().values())))
        falso = lambda: aviso("postfix", bien, "inventado@pulsepyme.crm")
        lote = [falso() for _ in range(310)] + [aviso("exchange", bien, mid)] + [falso() for _ in range(30)]
        for raw in lote:
            assert c.ctl("deliver", account=HOLA, message={"raw": raw})["ok"]
        c.sincronizar(H)
        r = espera(lambda: devueltos(c, "ZXR de verdad"), 40, 1)
        b.igual("el verdadero se atiende, y el primero, aunque lleguen cientos delante y detrás", r, {bien: ("rebotado", "direccion", "5.1.10")})
        t0 = time.time()
        b.c("y mientras se miran los demás, nadie espera por ellos", c.get("/buzon").status == 200 and time.time() - t0 < 3 and len(pendientes(c)) > 300, (time.time() - t0, len(pendientes(c))))
    finally:
        c.close()


def reenvia(b):
    """La dirección existe y reenvía a otra que falla; o contesta, aunque un servidor dijera que no le llegó."""
    c = base()
    try:
        H = c.ids[HOLA]

        def rebota(asunto, para, cambia=lambda raw: raw, espera_=True):
            mid = c.enviados()[-1]["mid"]
            raw = cambia(base64.b64decode(aviso("exchange", para, mid)))
            c.ctl("deliver", account=HOLA, message={"raw": base64.b64encode(raw).decode()})
            c.sincronizar(H)
            if espera_:
                assert espera(lambda: devueltos(c, asunto), 25, 0.5), asunto
            return mid
        contesta = lambda de, irt="", **k: (c.ctl("deliver", account=HOLA, message=dict({"from": {"n": "", "a": de}, "subject": "Re", "irt": irt, "text": "Sí me llegó"}, **k)), c.sincronizar(H))
        inicio = lambda: limpio(pide(c, "GET", "").text)

        # ── reenvía a otra que falla ──
        una = "ana@cliente-reenvia.example"
        i = ficha(c, "Reenvía", una)
        o = envia(c, H, una, "ZXR reenvía")
        time.sleep(0.4)
        mid = rebota("ZXR reenvía", una, lambda x: x.replace(b"Final-Recipient: rfc822;" + una.encode(), b"Final-Recipient: rfc822;vieja@otro-sitio.example"))
        b.igual("consta que falla la otra", devueltos(c, "ZXR reenvía"), {una: ("rebotado", "reenvio", "5.1.10")})
        m = next(m for m in almacen(c)["msgs"] if m["subject"] == "ZXR reenvía" and m["flags"] & 128)
        t = limpio(cuerpo(c, m["id"])[1])
        b.c("y así se lee, sin decir que no existe", f"No ha llegado a {una}: lo reenvía a otra dirección que falla." in t and "esa dirección no existe" not in t, t[:500])
        b.c("no queda anotada como inexistente", not [k for k in almacen(c)["metas"] if k.startswith("rebote:")] and avisa(c, una) == [])
        b.c("en Inicio, hasta que se sepa más", f"No ha llegado a {una}: lo reenvía" in inicio(), inicio()[:500])
        contesta(una, "otro-correo@pulsepyme.crm")
        b.igual("si escribe por otra cosa, eso no dice nada de este", devueltos(c, "ZXR reenvía")[una][0], "rebotado")
        contesta(una, mid)
        b.igual("si contesta a ese correo, le había llegado", devueltos(c, "ZXR reenvía")[una][0], "entregado")
        b.c("y desaparece de Inicio, de su ficha y de la salida", "No ha llegado a " + una not in inicio() + limpio(pide(c, "GET", f"/f/{i}").text) + limpio(pide(c, "GET", "/buzon/salida").text))

        # ── no existe, pero contesta ──
        dos = "luis@cliente-reenvia.example"
        envia(c, H, dos, "ZXR contesta")
        time.sleep(0.4)
        mid = rebota("ZXR contesta", dos)
        b.igual("de una que no existe, se avisa al escribirle", len(avisa(c, dos)), 1)
        # Con el reloj atrasado: su fecha es anterior a la del aviso.
        contesta(dos, mid, hace=600)
        b.igual("si contesta, existe: ni rebotado ni avisado", (devueltos(c, "ZXR contesta")[dos][0], avisa(c, dos)), ("entregado", []))
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", dos, mid)})
        c.sincronizar(H)
        nadie_espera(c)
        b.igual("y otro aviso de lo mismo ya no lo cambia", devueltos(c, "ZXR contesta")[dos][0], "entregado")

        # ── contesta antes de que llegue el aviso ──
        tres = "eva@cliente-reenvia.example"
        envia(c, H, tres, "ZXR antes")
        time.sleep(0.4)
        mid = c.enviados()[-1]["mid"]
        c.sincronizar(H)
        contesta(tres, mid)
        rebota("ZXR antes", tres, espera_=False)
        nadie_espera(c)
        b.igual("a quien ya había contestado no se le da por perdido", (devueltos(c, "ZXR antes"), "No ha llegado a " + tres in inicio()), ({}, False))
    finally:
        c.close()


def adjunta(b):
    """Un cliente que manda el aviso que le ha salido sigue siendo un cliente: con su ficha y a la vista."""
    c = base()
    try:
        H, suyo = c.ids[HOLA], "rosa@cliente9.example"
        otro = "nadie@cliente9.example"
        envia(c, H, otro, "ZXR a quien no está")
        time.sleep(0.4)
        mid = c.enviados()[-1]["mid"]
        def manda_aviso(asunto, texto, de_quien, mid):
            """Rosa escribe y adjunta el informe que le ha salido."""
            raw = f"From: Rosa <{suyo}>\r\nSubject: {asunto}\r\nContent-Type: multipart/mixed; boundary=m\r\n\r\n--m\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n{texto}\r\n--m\r\nContent-Type: message/delivery-status; name=details.txt\r\n\r\nX-Original-Message-ID: <{mid}>\r\n\r\nFinal-Recipient: rfc822;{de_quien}\r\nAction: failed\r\nStatus: 5.1.1\r\n\r\n--m--\r\n"
            c.ctl("deliver", account=HOLA, message={"raw": base64.b64encode(raw.encode()).decode()})
        manda_aviso("ZXR me sale esto", "Os escribo y me devuelve lo que adjunto. ¿Me llamáis?", otro, mid)
        c.sincronizar(H)
        nadie_espera(c)
        v = uno(c, H, "ZXR me sale esto")
        f = next(x["id"] for x in almacen(c)["cab"]["contacts"] if x["email"] == suyo)
        b.igual("es un correo suyo, y no un aviso", next(((m.get("contact"), m.get("about", 0)) for m in almacen(c)["msgs"] if m["subject"] == "ZXR me sale esto"), None), (f, 0))
        t = cuerpo(c, v["id"])[1]
        b.c("en la bandeja se lee lo que ha escrito, sin plegar", v and "¿Me llamáis?" in t and "Ver el aviso original" not in t, limpio(t)[-500:])
        b.igual("y el correo del que habla queda como devuelto", devueltos(c, "ZXR a quien no está"), {otro: ("rebotado", "direccion", "5.1.1")})
        # Le reenvía el suyo a otra que falla, y manda lo que le sale: escribe desde ahí, así que le llega.
        envia(c, H, suyo, "ZXR a Rosa")
        time.sleep(0.4)
        manda_aviso("ZXR y esto", "Mira", suyo, c.enviados()[-1]["mid"])
        c.sincronizar(H)
        nadie_espera(c)
        b.igual("de quien lo manda no se cree que no le llegue", (devueltos(c, "ZXR a Rosa"), avisa(c, suyo)), ({}, []))
    finally:
        c.close()


def invitaciones(b):
    """Quien invita al equipo se entera de que la invitación ha rebotado, aunque no lea el buzón del que salió.

    El servidor respeta el Message-ID, que es lo normal. Con uno que ponga el suyo no habría con qué reconocer el
    aviso: la invitación no deja copia en Enviados, porque lleva el enlace con el que se entra."""
    c = base(sim=("--sent-delay", "0.2", "--gmail-mid"))
    try:
        H, quien = c.ids[HOLA], "bruno"
        c.configurar(H, nombre="Atención general", todos=0, persona=[OWNER], ventana=90)
        empresa = dict(name="Talleres Demo", legal="Talleres Demo S.L.", tax="12345678Z", address="Calle de la Prueba 1, 28001 Madrid", site="")
        b.igual("se elige como correo de la empresa", pide(c, "POST", "/ajustes/empresa", dict(empresa, sender=HOLA)).status, 303)
        b.igual("quien invita no lee ese buzón", pide(c, "GET", f"/buzon/lista?c={H}", who=quien).text.count("mrow"), 0)
        para, us = "sonia@correo-mal.example", "/ajustes/equipo/usuarios"
        r = pide(c, "POST", us, dict(op="crear", nombre="Sonia", apellidos="Nueva", login=f"sonia.nueva@{D}", correo=para, rol="solo-lectura", modo="invitar", enviar="si"), who=quien)
        ident = int(re.search(r"/usuarios/(\d+)", r.headers.get("location", ""))[1])
        b.c("la invitación sale", "Invitación enviada por correo" in limpio(pide(c, "GET", f"{us}/{ident}", who=quien).text))
        carta = c.enviados()[-1]
        clave = re.search(r"/crm/unirse/([\w-]{16,})", carta["text"] or carta["html"])
        b.igual("sale una, a esa persona y desde el correo de la empresa", ([x["a"] for x in carta["to"]], carta["account"]), ([para], HOLA))
        guardado = almacen(c)["crudo"].decode()
        b.c("el enlace con el que se entra no se queda en el correo del CRM", clave and clave[1] not in guardado, clave and clave[1][:6])
        b.c("ni la invitación se ve en la bandeja de salida", para not in pide(c, "GET", "/buzon/salida").text and para not in pide(c, "GET", "/buzon/salida", who=quien).text)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", para, carta["mid"])})
        c.sincronizar(H)
        inicio = lambda w=quien: limpio(pide(c, "GET", "", who=w).text)
        frase = f"La invitación no ha llegado a {para}: esa dirección no existe"
        b.c("a quien la mandó se le dice en Inicio", espera(lambda: frase in inicio(), 25, 0.5), inicio()[:900])
        t = pide(c, "GET", "", who=quien).text
        b.c("con el nombre de la persona y el enlace a su ficha, y nada más de ese buzón", "Sonia Nueva" in t and f"/crm/ajustes/equipo/usuarios/{ident}'" in t and carta["subject"] not in t and "/crm/buzon?v=enviados" not in t, limpio(t)[:900])
        b.igual("a los demás, no", [w for w in ("ana", "carlos", "laura") if frase in inicio(w)], [])
        t = limpio(pide(c, "GET", f"{us}/{ident}", who=quien).text)
        b.c("en la ficha de la persona dice qué hacer", frase in t and "pásale tú el enlace" in t, t[:600])
        # Corregido su correo, no hay nada que recordar.
        pide(c, "POST", us, dict(op="editar", id=ident, nombre="Sonia", apellidos="Nueva", correo="sonia@correo-bien.example"), who=quien)
        b.c("corregido su correo, deja de recordarse", frase not in inicio(), inicio()[:500])
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 3 · retrasos y su final
def retrasos(b):
    c = base()
    try:
        G = c.ids[ANA]
        for n, fin in enumerate(("rebote", "entrega", "respuesta")):
            para, asunto = f"tarda{n}@cliente-lento.example", f"ZXR tarda {fin}"
            envia(c, G, para, asunto)
            mid = c.enviados()[-1]["mid"]
            hoy = lambda raw, d=5: base64.b64encode(base64.b64decode(raw).replace(b"Sun, 27 Dec 2026 10:12:12 +0100 (CET)", time.strftime("%a, %d %b %Y %H:%M:%S +0000", time.gmtime(time.time() + d * 86400)).encode())).decode()
            c.ctl("deliver", account=ANA, message={"raw": hoy(aviso("postfix_retraso", para, mid)), "hace": 60})
            c.sincronizar(G)
            r = espera(lambda: devueltos(c, asunto), 20, 0.5)
            b.igual(f"{fin}: primero tarda", r, {para: ("retrasado", "otro", "4.4.1")})
            m = next(m for m in almacen(c)["msgs"] if m["subject"] == asunto)
            b.c(f"{fin}: se dice que el servidor sigue intentándolo", f"Tarda en llegar a {para}" in limpio(cuerpo(c, m["id"])[1]))
            b.igual(f"{fin}: y la dirección no se da por mala", avisa(c, para), [])
            if fin == "respuesta":
                c.ctl("deliver", account=ANA, message={"from": {"n": "", "a": para}, "subject": "Re: " + asunto, "irt": mid, "text": "Me ha llegado"})
            else:
                c.ctl("deliver", account=ANA, message={"raw": aviso("google" if fin == "rebote" else "entregado", para, mid)})
            c.sincronizar(G)
            final = {"rebote": "rebotado"}.get(fin, "entregado")
            r = espera(lambda: devueltos(c, asunto)[para][0] == final, 20, 0.5)
            b.c(f"{fin}: después, {final}", r, devueltos(c, asunto))
            t = limpio(cuerpo(c, m["id"])[1])
            b.igual(f"{fin}: y así se lee", ("Tarda en llegar" in t, "No ha llegado" in t), (False, fin == "rebote"))
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 4 · el rechazo al enviar
def rechazo(b):
    """El servidor de salida dice que no al dar el destinatario: el correo no sale para nadie y se sabe por quién."""
    c = base()
    try:
        yo = "avisos@empresa-propia.example"
        A = c.conectar(yo, "otro", elegir={"nombre": "IMAP"}, **PROPIO)
        mal, asunto = "mal@cliente-uno.example", "ZXR rechazado"
        i = ficha(c, "Cliente uno", mal, "laura")
        n = len(c.enviados_smtp())
        c.ctlb("fail", fallo="smtp", fase="rcpt", codigo=550, email=yo, destino=mal, texto=f"5.1.1 <{mal}>: Recipient address rejected: User unknown")
        o = envia(c, A, f"{mal}, bien@cliente-uno.example", asunto)
        b.igual("no sale para nadie", (o["state"], len(c.enviados_smtp())), ("fallido", n))
        esperado = f"El correo no ha salido para nadie. {mal}: la dirección no existe. Corrígelo y vuelve a enviarlo."
        o = espera(lambda: next((x for x in almacen(c)["outs"] if x["subject"] == asunto and x.get("returns")), None), 10) or o
        b.igual("se explica con palabras", o["error"], esperado)
        b.igual("y queda por destinatario, con el texto técnico aparte", [(r["a"], r["fate"], r["why"], r["code"], "User unknown" in r["detail"]) for r in o.get("returns", [])], [(mal, "rebotado", "direccion", "5.1.1", True)])
        b.c("la bandeja de salida y el redactor lo dicen", esperado in limpio(pide(c, "GET", "/buzon/salida").text) and esperado in limpio(pide(c, "GET", f"/buzon/redactar?b={o['id']}").text))
        b.igual("la ficha lo cuenta una vez, y dice que no salió", (len(historia(c, i, "salido")), len(historia(c, i))), (1, 0))
        b.igual("el redactor avisa al volver a escribirla", len(avisa(c, mal)), 1)
        # Corregida la dirección, sale y se olvida el rechazo.
        c.ctlb("fail", fallo="")
        manda(c, b=o["id"], c=A, para="bueno@cliente-uno.example", asunto=asunto)
        o = espera(lambda: next((x for x in almacen(c)["outs"] if x["id"] == o["id"] and x["state"] == "enviado"), None), 25, 0.5)
        b.c("corregida, sale", o and not o.get("returns") and not o["error"], o)
        # Lo que es culpa de la cuenta no se le achaca a nadie.
        c.ctlb("fail", fallo="smtp", fase="rcpt", codigo=451, email=yo, texto="4.7.1 Greylisted")
        o = envia(c, A, "despacio@cliente-uno.example", "ZXR luego")
        b.c("un «prueba más tarde» no es un rebote", o["state"] == "fallido" and not o.get("returns") and avisa(c, "despacio@cliente-uno.example") == [], o)
        c.ctlb("fail", fallo="")
        # Escribiendo desde la ficha.
        c.ctlb("fail", fallo="smtp", fase="rcpt", codigo=550, email=yo, texto="5.1.1 User unknown")
        dos = ficha(c, "Cliente dos", "mal@cliente-dos.example", "laura")
        o = envia(c, A, "mal@cliente-dos.example", "ZXR ficha", ct=dos)
        b.igual("no sale", o["state"], "fallido")
        b.igual("y queda en su historial, una vez", (len(espera(lambda: historia(c, dos, "salido"), 10) or []), len(historia(c, dos))), (1, 0))
        b.c("en la ficha se dice por qué", "Un correo a mal@cliente-dos.example no salió: esa dirección no existe" in limpio(c.get(f"/f/{dos}").text))
        c.ctlb("fail", fallo="")
        # Un envío por POP3 no deja copia en el buzón: se reconoce por su Message-ID.
        P = c.conectar("caja@empresa-propia.example", "otro", proto="pop3", **dict(PROPIO, in_host="pop.proveedor.example", in_port=995), elegir={"nombre": "POP3"})
        c.sincronizar(P, tope=30)
        tres = ficha(c, "Cliente tres", "mal@cliente-tres.example", "laura")
        envia(c, P, "mal@cliente-tres.example", "ZXR ficha pop", ct=tres)
        mid = dict(c.enviados_smtp()[-1]["headers"])["Message-ID"].strip("<>")
        c.ctlb("deliver", email="caja@empresa-propia.example", raw=aviso("exchange", "mal@cliente-tres.example", mid))
        c.sincronizar(P, tope=30)
        b.igual("un envío sin copia también se reconoce", len(espera(lambda: historia(c, tres), 20, 0.5) or []), 1)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 5 · quién se entera
def permisos(b):
    c = base()
    try:
        H, P = c.ids[HOLA], c.ids[ANA]
        # Buzón personal de Ana; las fichas son de Carlos y de Laura.
        suya, comun = "mal@cliente-personal.example", "mal@cliente-comun.example"
        fp, fc = ficha(c, "Cliente personal", suya, "carlos"), ficha(c, "Cliente común", comun, "carlos")
        envia(c, P, suya, "ZXR personal")
        c.ctl("deliver", account=ANA, message={"raw": aviso("google", suya, c.enviados()[-1]["mid"])})
        envia(c, H, comun, "ZXR común")
        time.sleep(0.4)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", comun, c.enviados()[-1]["mid"])})
        c.sincronizar(P)
        c.sincronizar(H)
        b.c("los dos se anotan", espera(lambda: devueltos(c, "ZXR personal") and devueltos(c, "ZXR común"), 25, 0.5))
        b.igual("a su titular se le avisa de las dos", [len(avisa(c, x)) for x in (suya, comun)], [1, 1])
        b.igual("a Carlos, de la suya de la empresa y no de la del buzón personal de Ana", [len(avisa(c, x, "carlos")) for x in (suya, comun)], [0, 1])
        b.igual("a Laura, que no ve ninguna de esas fichas, de ninguna", [len(avisa(c, x, "laura")) for x in (suya, comun)], [0, 0])
        b.igual("la ficha no cuenta lo del buzón personal", (len(historia(c, fp)), len(historia(c, fc))), (0, 1))
        m = {x["subject"]: x["id"] for x in almacen(c)["msgs"] if x["flags"] & 128 and x["subject"].startswith("ZXR")}
        b.c("nadie abre por aquí un enviado ajeno", all(cuerpo(c, m["ZXR personal"], w)[0] in (403, 404) for w in ("carlos", "laura", "bruno")))
        # Escrito desde su ficha, ya constaba en ella: también consta que no ha llegado.
        otra = "mal@cliente-tercero.example"
        ft = ficha(c, "Cliente tercero", otra, "carlos")
        envia(c, P, otra, "ZXR con ficha", ct=ft)
        c.ctl("deliver", account=ANA, message={"raw": aviso("google", otra, c.enviados()[-1]["mid"])})
        c.sincronizar(P)
        b.igual("salvo que se escribiera desde ella", len(espera(lambda: historia(c, ft), 20, 0.5) or []), 1)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 6 · cuándo se olvida, copia y vuelta atrás
def olvido(b):
    c = base()
    try:
        G = c.ids[HOLA]
        malas = [f"mal{n}@cliente-olvido.example" for n in range(3)]
        f = [ficha(c, f"Olvido {n}", a) for n, a in enumerate(malas)]
        envia(c, G, ", ".join(malas), "ZXR olvido")
        time.sleep(0.4)
        for a in malas:
            c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", a, c.enviados()[-1]["mid"]), "hace": 30})
        c.sincronizar(G)
        b.c("las tres se anotan", espera(lambda: len(devueltos(c, "ZXR olvido")) == 3, 25, 0.5))
        b.igual("y se avisa de las tres", len(avisa(c, ", ".join(malas))), 3)
        c.post("/guardar", dict(op="editar", id=f[0], name="Olvido 0", email="buena@cliente-olvido.example"))
        b.igual("corregida la ficha, ya no se avisa de la dirección anterior", avisa(c, malas[0]), [])
        c.ctl("deliver", account=HOLA, message={"from": {"n": "", "a": malas[1]}, "subject": "Sigo aquí", "folder": "spam"})
        c.sincronizar(G)
        b.igual("un correo de esa dirección en spam no demuestra nada", len(avisa(c, malas[1])), 1)
        c.ctl("deliver", account=HOLA, message={"from": {"n": "", "a": malas[1]}, "subject": "Sigo aquí de verdad"})
        c.sincronizar(G)
        b.igual("si escribe, existe: se olvida", avisa(c, malas[1]), [])
        b.igual("la tercera sigue", len(avisa(c, malas[2])), 1)
        a = almacen(c)
        # La copia lo lleva todo.
        n = Inte()
        r = subprocess.run([n.exe, "restore"], input=a["crudo"], cwd=n.dir, env=n.env(), capture_output=True, timeout=300)
        b.c("la copia se restaura", r.returncode == 0, r.stderr[-300:])
        try:
            n.start()
            n.enroll(OWNER)
            n.ids = n.cuentas()
            b.igual("con lo devuelto", devueltos(n, "ZXR olvido"), devueltos(c, "ZXR olvido"))
            b.igual("y con la dirección que no existe", len(avisa(n, malas[2])), 1)
        finally:
            n.close()
        # Un reinicio no pierde un aviso a medio mirar.
        c.ctl("fail", account=HOLA, mode="network", count=1, ops=["raw"])
        envia(c, G, "mal9@cliente-olvido.example", "ZXR a medias")
        time.sleep(0.4)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", "mal9@cliente-olvido.example", c.enviados()[-1]["mid"])})
        c.sincronizar(G)
        w = espera(lambda: next((json.loads(v) for k, v in almacen(c)["metas"].items() if k.startswith("aviso:") and json.loads(v)["tries"] == 1 and not json.loads(v).get("fell")), None), 20, 0.5)
        b.c("si el proveedor falla, el aviso espera", w and not [k for k in almacen(c)["metas"] if k.startswith("leido:")], w)
        c.stop()
        c.start()
        c.login(OWNER)
        b.c("y sigue esperando tras un reinicio", len(pendientes(c)) == 1)
        b.c("hasta que se puede leer", espera(lambda: devueltos(c, "ZXR a medias"), 90, 1))
        b.c("y no queda nada a medias", not [k for k in almacen(c)["metas"] if k.startswith(("aviso:", "leido:"))])
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 7 · que se sepa solo
def frecuencias(c):
    """{dirección: (minutos, automática)}, tal como está guardado."""
    return {d: (a["sync"]["every"], a["sync"]["auto"]) for d, a in almacen(c)["cuentas"].items()}


def retoca(c, cambia):
    """Para el CRM, cambia cada cuenta en su copia y vuelve a arrancar con ella: así no hay que esperar a que le toque."""
    crudo = almacen(c)["crudo"].rstrip(b"\n").split(b"\n")
    n = json.loads(crudo[0])["mail"]
    primera = len(crudo) - sum(n.values())
    for k in range(primera, primera + n["accounts"]):
        a = json.loads(crudo[k])
        cambia(a)
        crudo[k] = json.dumps(a, ensure_ascii=False).encode()
    c.stop()
    for f in ("crm.redb", "mail.redb"):
        pathlib.Path(c.dir, f).unlink()
    r = subprocess.run([c.exe, "restore"], input=b"\n".join(crudo) + b"\n", cwd=c.dir, env=c.env(), capture_output=True, timeout=120)
    assert r.returncode == 0, r.stderr[-300:]
    c.start()
    c.login(OWNER)


def automatica(b):
    """Un buzón en automático se entera solo de lo que rebota, y su frecuencia la manda la pantalla."""
    c = base()
    try:
        H = c.ids[HOLA]
        b.igual("de partida, todas a mano", {v for v in frecuencias(c).values()}, {(0, False)})
        # Sale un correo y su aviso de rebote llega al buzón, sin que nadie sincronice.
        mal = "nadie@cliente-auto.example"
        envia(c, H, mal, "ZXR nadie pulsa")
        time.sleep(0.5)
        assert c.ctl("deliver", account=HOLA, message={"raw": aviso("postfix", mal, c.enviados()[-1]["mid"])})["ok"]
        nota = "Este buzón se sincroniza a mano: si el correo rebota, no lo sabrás hasta que sincronices"
        b.c("en un buzón a mano, junto al enviado se avisa de que un rebote no se verá solo", nota in limpio(c.get("/buzon/salida").text))
        c.configurar(H, nombre="Atención general", todos=1, ventana=90, cada=15)
        b.igual("puesta en automático, solo cambia ella", {k: v for k, v in frecuencias(c).items() if v != (0, False)}, {HOLA: (15, True)})
        r = espera(lambda: devueltos(c, "ZXR nadie pulsa"), 90, 1)
        b.igual("el rebote se conoce solo, sin que nadie pulse", r, {mal: ("rebotado", "lleno", "5.2.2")})
        b.c("y quien lo escribió lo ve al entrar en Inicio", mal in limpio(c.get("").text), limpio(c.get("").text)[:1200])
        b.c("en ese buzón ya no se avisa de que va a mano", nota not in limpio(c.get("/buzon/salida").text))
        cuando = lambda: almacen(c)["cuentas"][HOLA]["sync"]["next"]
        b.c("la cuenta anuncia la próxima", espera(lambda: cuando() > time.time() + 600, 10, 0.5), cuando() - time.time())
        reinicia(c)
        b.igual("un reinicio no cambia lo elegido", frecuencias(c)[HOLA], (15, True))
        # Cuando le vuelve a tocar.
        entrega(c, HOLA, "ZXR entra solo", de=("Persona", "persona@cliente-auto.example"))
        time.sleep(3)
        b.c("no se adelanta", not busca(c, H, "ZXR entra solo"))
        retoca(c, lambda a: a["sync"].update(next=0) if a["address"] == HOLA else None)
        b.igual("a su hora entra lo nuevo, una vez", len(espera(lambda: busca(c, H, "ZXR entra solo"), 60, 1) or []), 1)
        b.igual("y lo que ya estaba no se repite", len([m for m in almacen(c)["msgs"] if m["subject"] == "ZXR nadie pulsa"]), 1)
        c.configurar(H, nombre="Atención general", todos=1, ventana=90, cada=0)
        b.igual("alguien la vuelve a poner a mano", frecuencias(c)[HOLA], (0, False))

        # Conectar un buzón: viene marcada la automática, y se puede cambiar.
        _, a = c.alta("nuevo@empresa-propia.example", "otro", **PROPIO)
        c.paso("probar", a)
        t = c.get(f"/ajustes/correo/conectar?paso=5&a={a}").text
        b.c("al conectar un buzón viene marcado «Cada 15 minutos»", "<option value=15 selected>Cada 15 minutos</option>" in t and "<option value=0>Solo manual</option>" in t, re.findall(r"<select name=cada.*?</select>", t, re.S))
        b.c("con lo que supone la manual", "Hasta entonces no verás las respuestas ni sabrás si un correo tuyo ha rebotado" in limpio(t))
        t = c.get(f"/ajustes/correo/cuenta/{H}").text
        b.c("en una cuenta que ya estaba en manual sigue marcada la manual", "<option value=0 selected>Solo manual</option>" in t, re.findall(r"<select name=cada.*?</select>", t, re.S))
    finally:
        c.close()


def a_mano(b):
    """Un buzón que se sincroniza a mano: junto al enviado se dice que un rebote no se verá solo, y se mira desde ahí."""
    c = base()
    try:
        H, mal = c.ids[HOLA], "nadie@cliente-mano.example"
        nota = "Este buzón se sincroniza a mano: si el correo rebota, no lo sabrás hasta que sincronices."
        o = envia(c, H, mal, "ZXR a mano uno")
        envia(c, H, "otro@cliente-mano.example", "ZXR a mano dos")
        t = pide(c, "GET", "/buzon/salida").text
        b.igual("se dice una vez por buzón, no en cada correo", limpio(t).count(nota), 1)
        f = re.search(r"<div class='mnote mhand'>.*?</form></div>", t, re.S)
        b.c("con el botón, a quien puede sincronizar", f and "Sincronizar ahora" in f[0] and f"name=c value={H}>" in f[0], limpio(t)[:900])
        m = next(x["id"] for x in almacen(c)["msgs"] if x["subject"] == "ZXR a mano uno" and x["flags"] & 128)
        b.c("también al abrir el enviado", nota in limpio(pide(c, "GET", f"/buzon/m/{m}?parcial=1").text))
        ficha(c, "Tercero", "tercero@cliente-mano.example")
        envia(c, H, "tercero@cliente-mano.example", "ZXR de Carlos", "carlos")
        t = pide(c, "GET", "/buzon/salida", who="carlos").text
        # Carlos escribe desde ese buzón, pero no lo abre.
        b.igual("quien no puede sincronizar lo sabe igual, sin un botón que no le sirva", (nota in limpio(t), "Sincronizar ahora" in t), (True, False))
        # Llega el aviso. El botón lo trae y se vuelve al mismo sitio, con el resultado delante.
        time.sleep(0.4)
        mid = next(e["mid"] for e in c.enviados() if e["subject"] == "ZXR a mano uno")
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", mal, mid)})
        volver = html.unescape(re.search(r"name=volver value='([^']+)'", f[0])[1])
        r = c.post("/buzon/sincronizar", {"c": H, "volver": volver})
        b.c("el botón vuelve a la bandeja de salida", r.status == 303 and r.headers["location"].startswith("/crm/buzon/salida"), (r.status, r.headers.get("location")))
        s = limpio(re.search(rf"<li class='orow[^>]* id=s{o['id']}\b.*?</li>", pide(c, "GET", "/buzon/salida").text, re.S)[0])
        b.c("y en esa misma página ya está el rebote", "Rebotado" in s and f"No ha llegado a {mal}" in s, s)
        # Un fallo al sincronizar se dice allí mismo.
        c.ctl("fail", account=HOLA, mode="auth", ops=["sync"])
        r = c.post("/buzon/sincronizar", {"c": H, "volver": volver})
        b.c("si no se puede sincronizar, también se dice allí", "aviso=" in r.headers["location"], r.headers["location"])
    finally:
        c.close()


def caidas(b):
    """Una cuenta que deja de funcionar no se calla: se dice en Inicio y en la bandeja, solo a quien la arregla o la usa."""
    c = base()
    try:
        COMUN, DE_CARLOS = "comun@empresa-propia.example", "solo.carlos@empresa-propia.example"
        C = login("carlos")
        ids = {COMUN: c.conectar(COMUN, "otro", elegir={"nombre": "Común"}, **PROPIO),
               DE_CARLOS: c.conectar(DE_CARLOS, "otro", elegir={"nombre": "Solo Carlos", "todos": 0, "persona": [C]}, **PROPIO)}
        inicio = lambda w="ana": pide(c, "GET", "", who=w).text
        frase = lambda a: f"{a} no recibe ni envía correo desde el "
        b.c("mientras funcionan, nada", "no recibe ni envía correo" not in inicio())
        for a, i in ids.items():
            c.sincronizar(i, tope=30)
            c.ctlb("password", email=a, clave="otra")
            c.post("/buzon/sincronizar", {"c": i})
        b.igual("al cambiar la contraseña, hay que volver a conectarlas", {almacen(c)["cuentas"][a]["state"] for a in ids}, {"reconectar"})
        t = inicio()
        b.c("en Inicio, a quien las arregla: cuál, desde cuándo y el enlace", all(frase(a) in limpio(t) and f"<a class='reviewlink bad' href='/crm/ajustes/correo/conectar?cuenta={i}'" in t for a, i in ids.items()) and "Volver a conectar" in t, re.findall(r"<[ap] class='reviewlink bad.*?</[ap]>", t))
        b.igual("y el enlace abre", c.get(f"/ajustes/correo/conectar?cuenta={ids[COMUN]}").status, 200)
        t = pide(c, "GET", "/buzon").text
        banda = lambda t: limpio((re.search(r"<div class=mcut.*?</div>", t, re.S) or [""])[0])
        b.c("en la bandeja, una banda con lo mismo", all(frase(a) in banda(t) for a in ids) and "Volver a conectar" in banda(t), banda(t))
        b.igual("mirando otro buzón, no", banda(pide(c, "GET", f"/buzon?c={c.ids[HOLA]}").text), "")
        t = inicio("carlos")
        b.c("quien solo la usa lo sabe, y a quién avisar", frase(DE_CARLOS) in limpio(t) and "Avisa a quien administra el CRM" in t and "Volver a conectar" not in t, limpio(t)[:900])
        t = inicio("laura")
        b.c("quien ni la arregla ni la usa no ve ni su dirección", DE_CARLOS not in t and DE_CARLOS not in pide(c, "GET", "/buzon", who="laura").text, limpio(t)[:900])
        vista = lambda ruta, w: c.req("GET", ruta, cookie=c.sessions[OWNER] + f"; pul_vista=u{c.datos['usuarios'][w]['id']}").text
        b.c("con «Ver como», nada de lo que es de la persona mirada", "Vista previa · ves el CRM" in vista("", "carlos") and not any(DE_CARLOS in vista(x, "carlos") for x in ("", "/buzon")), limpio(vista("", "carlos"))[:900])
        # Al escribir.
        t = pide(c, "GET", f"/buzon/redactar?c={ids[COMUN]}").text
        b.c("en «De» se ve cuál está sin conexión, y debajo qué hacer", re.search(rf"<option[^>]*>[^<]*{COMUN}[^<]* · sin conexión</option>", t) is not None and f"{COMUN} está sin conexión y no puede enviar" in limpio(t) and f"/crm/ajustes/correo/conectar?cuenta={ids[COMUN]}" in t, re.findall(r"<option[^>]*>[^<]*sin conexión", t))
        st, j = manda(c, c=ids[COMUN], para="luis@externo-zx.example", asunto="ZXR sin conexión", html="<p>Lo que me ha costado</p>")
        b.c("si aun así se envía, no sale, se dice y queda como borrador", st == 503 and "está sin conexión y no puede enviar" in j["error"] and any(o["subject"] == "ZXR sin conexión" and o["state"] == "borrador" for o in almacen(c)["outs"]), (st, j))
        # Vuelta a conectar, se calla.
        r, a = c.alta(COMUN, "otro", clave="otra", cuenta=ids[COMUN], **PROPIO)
        assert a and c.paso("probar", a).status == 303
        c.paso("conectar", a)
        t = limpio(inicio())
        b.c("vuelta a conectar, deja de decirse; la otra sigue", almacen(c)["cuentas"][COMUN]["state"] != "reconectar" and frase(COMUN) not in t and frase(DE_CARLOS) in t, (almacen(c)["cuentas"][COMUN]["state"], t[:700]))
    finally:
        c.close()


BLOQUES = [caminos, automatica, adjunta, falsos, hostiles, avalancha, reenvia, retrasos, rechazo, permisos, invitaciones, olvido, a_mano, caidas]


def main():
    bien = mal = 0
    t0 = time.time()
    for f in BLOQUES:
        if sys.argv[1:] and f.__name__ not in sys.argv[1:]:
            continue
        b, t = Bloque(f.__name__), time.time()
        try:
            f(b)
        except Exception:
            b.fallos.append(("el bloque se ha interrumpido", traceback.format_exc()[-1200:]))
        bien, mal = bien + b.bien, mal + len(b.fallos)
        print(f"{'FALLO' if b.fallos else 'ok   '} {b.nombre} · {b.bien} comprobaciones · {time.time() - t:.0f} s", flush=True)
        for nombre, detalle in b.fallos:
            print(f"      ✗ {nombre}\n          {detalle}", flush=True)
    print(f"{'CORRECTO' if not mal else 'FALLOS'}: {bien} comprobaciones correctas, {mal} fallidas · {time.time() - t0:.0f} s")
    return 1 if mal else 0


if __name__ == "__main__":
    sys.exit(main())
