#!/usr/bin/env python3
"""Enviar un presupuesto al cliente en un solo paso: el correo sale con el PDF definitivo y el presupuesto queda
marcado como «Enviado» con su seguimiento, o no pasa ninguna de las dos cosas.

    BIN=/ruta/al/binario python3 -B tests/correo/prueba_presupuesto.py [bloque…]

Cada bloque levanta el CRM con los simuladores de `prueba_rebotes.py`. `navegador` abre Chromium
(`presupuesto.cjs`) en móvil y en escritorio. Todo es ficticio: nada sale de la máquina.
"""
import base64, concurrent.futures, datetime, hashlib, html, json, os, pathlib, re, shutil, subprocess, sys, time, traceback, zlib

AQUI = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(AQUI), str(AQUI.parent / "integraciones")]
from banco import Inte, D, OWNER, login  # noqa: E402
from marco import pedir  # noqa: E402
from prueba_envio import Bloque, a_la_hora, empresa, espera, fallo, hasta, limpio, pide, reinicia, salida, salida_op, salidos, sube  # noqa: E402
from prueba_rebotes import ANA, CARLOS, HOLA, VENTAS, almacen, aviso, base, devueltos, envia, ficha, nadie_espera  # noqa: E402
from prueba_redactor import campos, navega, pulsa  # noqa: E402

DOS = (("Página web corporativa", 1, "1200"), ("Mantenimiento mensual", 12, "60"))


# ─────────────────────────────────────────────────────────────── lo que hay guardado
def presupuesto(c, nombre, correo, de="carlos", lineas=DOS, valido=None):
    """Una ficha nueva con un presupuesto en borrador. Devuelve su número."""
    i = ficha(c, nombre, correo, de)
    anade(c, i, lineas, valido)
    return i


def anade(c, i, lineas=DOS, valido=None, index=0):
    ok = lambda **d: (r := c.post("/guardar", d)).status == 303 or sys.exit(f"siembra: {limpio(r.text)[:300]}")
    for n, (text, qty, price) in enumerate(lineas):
        ok(op="linea" if n else "presupuesto", id=i, index=index, text=text, qty=qty, price=price, rate=21)
    if valido is not None:
        ok(op="condiciones", id=i, index=index, expires=valido, review_days=7, text="")


def la_ficha(c, i):
    return next(x for x in almacen(c)["cab"]["contacts"] if x["id"] == i)


def estado(c, i, index=0):
    return la_ficha(c, i)["quotes"][index]["status"]


def revisiones(c, i):
    """Los seguimientos «Revisar respuesta a…» de la ficha: [(texto, pendiente)]."""
    return [(t["text"], not t.get("done") and not t.get("cancelled")) for t in la_ficha(c, i)["tasks"] if t["text"].startswith("Revisar respuesta a ")]


def foto(c, i):
    """Todo lo que un envío rechazado tiene que dejar igual: la ficha entera, la salida y lo que ha salido."""
    a = almacen(c)
    f = next(x for x in a["cab"]["contacts"] if x["id"] == i)
    return json.dumps(f, sort_keys=True), sorted((o["id"], o["state"]) for o in a["outs"] if o["state"] != "borrador"), len(c.enviados())


# ─────────────────────────────────────────────────────────────── lo que se ve
def pagina(c, i, who="ana", index=0):
    return pide(c, "GET", f"/buzon/redactar?ct={i}&presupuesto={index}", who=who)


def abre(c, i, who="ana", index=0):
    """La pantalla de enviar un presupuesto, como la abre el botón."""
    r = pagina(c, i, who, index)
    assert r.status == 200, (r.status, limpio(r.text)[:300])
    return campos(r.text)


def trozo(t, marca, fin):
    i = t.find(marca)
    return t[i:t.find(fin, i)] if i >= 0 else ""


def botones(c, i, who="ana", index=0):
    """El botón de enviar, en la página del presupuesto y en la ficha: [(texto, enlace), (texto, enlace)]."""
    uno = lambda t: next(((limpio(m[2]), html.unescape(m[1])) for m in re.finditer(r"<a class='btn[^']*' href='([^']*presupuesto=[^']*)'>(.*?)</a>", t, re.S)), None)
    return [uno(pide(c, "GET", x, who=who).text) for x in (f"/p/{i}/{index}", f"/f/{i}")]


def cuenta(c, i, who="ana"):
    """Cómo le ha ido al correo, en la página del presupuesto y en la ficha, con sus enlaces."""
    p = trozo(pide(c, "GET", f"/p/{i}/0", who=who).text, "role=status>", "</div></div>")
    f = trozo(pide(c, "GET", f"/f/{i}", who=who).text, "<p class=qmail>", "</p>")
    return limpio(p), limpio(f), [html.unescape(x) for x in re.findall(r"href='([^']*)'", p)], [html.unescape(x) for x in re.findall(r"href='([^']*)'", f)]


def lee_pdf(b):
    """Lo que se lee en un PDF del CRM: cada letra va por su número, con una tabla por tipo de letra."""
    objs = {}
    for m in re.finditer(rb"(?s)(?:^|\n)(\d+) 0 obj\s*(.*?)\s*endobj", b):
        s = re.search(rb"(?s)stream\r?\n(.*?)\r?\n?endstream", m[2])
        cab = m[2][:s.start()] if s else m[2]
        d = s[1] if s else b""
        objs[int(m[1])] = (cab, zlib.decompressobj().decompress(d) if b"FlateDecode" in cab else d)
    letras = {}
    for cab, _ in objs.values():
        for nombre, n in re.findall(rb"/(F\d+) (\d+) 0 R", cab):
            tabla = objs[int(re.search(rb"/ToUnicode (\d+) 0 R", objs[int(n)][0])[1])][1]
            letras[nombre] = {x: chr(int(y, 16)) for x, y in re.findall(rb"<([0-9a-fA-F]{4})> <([0-9a-fA-F]{4})>", tabla)}
    out, tipo = [], {}
    for cab, d in objs.values():
        if b" Tf" in d:
            for m in re.finditer(rb"/(F\d+) [\d.]+ Tf|\[(.*?)\]\s*TJ|<([0-9a-fA-F]*)>\s*Tj", d, re.S):
                if m[1]:
                    tipo = letras[m[1]]
                else:
                    out.append("".join(tipo.get(x.lower(), tipo.get(x, "?")) for h in ([m[3]] if m[3] else re.findall(rb"<([0-9a-fA-F]+)>", m[2])) for x in re.findall(rb"....", h)))
    return "\n".join(out)


def pdf_de(c, o, who="ana"):
    """El adjunto que lleva un correo de la salida: (nombre, tipo, texto, huella)."""
    r = pide(c, "GET", f"/buzon/salida/{o}/a/0", who=who)
    return r.status, lee_pdf(r.raw) if r.status == 200 else "", hashlib.sha256(r.raw).hexdigest()


def numero(donde):
    """El correo del que habla una dirección, ya en la salida o de vuelta en el redactor."""
    return int(re.search(r"[?&](?:hecho|b)=(\d+)", donde)[1])


# ═════════════════════════════════════════════════════════════ 1 · el camino bueno
def camino(b):
    c = base()
    try:
        fin = (datetime.date.today() + datetime.timedelta(days=20)).isoformat()
        i = presupuesto(c, "Marta Ferrer", "marta@cliente-uno.example", valido=fin)
        n = f"P-{i:04}-001"
        antes = foto(c, i)
        for quien in ("ana", "carlos"):
            b.igual(f"{quien}: el botón está en el presupuesto y en la ficha", botones(c, i, quien), [("Enviar al cliente", f"/crm/buzon/redactar?ct={i}&presupuesto=0")] * 2)
        t = pide(c, "GET", f"/p/{i}/0", who="carlos").text
        b.c("en el presupuesto es el botón principal, y «Descargar PDF» deja de serlo", re.search(r"<a class='btn primary' href='[^']*presupuesto=0'", t) and "<a class='btn' href='/crm/pdf/" in t)
        b.c("la forma de siempre queda en segundo plano, cerrada", "<details><summary>Enviarlo con otro programa de correo</summary>" in t and f">Marcar {n} como enviado</button>" in t and f"/crm/correo/{i}/0" in t)
        t = pide(c, "GET", f"/f/{i}", who="carlos").text
        b.c("también en la ficha", "<details><summary>Marcarlo sin enviar correo</summary>" in t and f"Marcar {n} como…" in t)

        r = pagina(c, i, "carlos")
        d, t = campos(r.text), limpio(r.text)
        texto = limpio(d["html"])
        b.igual("sale de su buzón, y se puede elegir otro", int(d["c"]), c.ids[CARLOS])
        b.c("destinatario y asunto, ya escritos", d["para"] == "Marta Ferrer <marta@cliente-uno.example>" and d["asunto"] == f"Presupuesto {n}", d)
        b.c("el texto lleva el nombre, el número, el total y la validez", "Hola, Marta Ferrer:" in texto and n in texto and "2.323,20 €" in texto and "IVA incluido" in texto and "Es válido hasta el " in texto and str(int(fin[8:])) in texto, texto)
        b.c("y se despide con quien escribe", texto.endswith("Un saludo, Carlos Mora Talleres Demo"), texto)
        b.c("el PDF ya va puesto, con enlace para verlo antes", f"<a href='/crm/pdf/{i}/0?ver=1' target=_blank" in r.text and f"Presupuesto-{n}.pdf" in t and "Ver el PDF" in t)
        b.c("un solo botón lo hace todo, y no se programa", "Enviar presupuesto" in t and "Programar" not in t, t[-900:])
        b.c("se dice qué va a pasar", f"Al enviarlo, {n} queda marcado como «Enviado»" in t and "7 días" in t)
        v = pide(c, "GET", f"/pdf/{i}/0?ver=1", who="carlos")
        visto = lee_pdf(v.raw)
        b.c("el PDF que se ve antes es el definitivo, en el navegador", v.status == 200 and v.headers["content-disposition"].startswith("inline") and n in visto and "2.323,20" in visto and "Borrador" not in visto, visto)
        b.c("el que se descarga sigue diciendo que es un borrador", "Borrador" in lee_pdf(pide(c, "GET", f"/pdf/{i}/0", who="carlos").raw))
        b.c("mirar no cambia nada", foto(c, i) == antes)

        # Se retoca y se envía.
        st, t, donde = pulsa(c, d, who="carlos", asunto=f"Tu presupuesto {n}", html=d["html"].replace("Adjuntamos", "Como hablamos, adjuntamos"))
        o = numero(donde)
        b.c("se envía", st == 303 and hasta(c, o, "Enviado", 20, "carlos"), (st, donde, salida(c, o, "carlos")))
        b.c("y se dice", f"{n} queda marcado como «Enviado»" in limpio(t), limpio(t)[:500])
        f = la_ficha(c, i)
        b.igual("el presupuesto queda como «Enviado»", f["quotes"][0]["status"], "Enviado")
        b.igual("con su seguimiento, uno", revisiones(c, i), [(f"Revisar respuesta a {n}", True)])
        dia = (datetime.date.today() + datetime.timedelta(days=7)).isoformat()
        b.igual("a los días que tocan, como al marcarlo a mano", [t["date"] for t in f["tasks"]], [dia])
        s = salidos(c)
        b.igual("sale un correo", len(s), 1)
        s = s[0]
        b.c("de su cuenta, a su cliente y con lo retocado", s["account"] == CARLOS and [x["a"] for x in s["to"]] == ["marta@cliente-uno.example"] and s["subject"] == f"Tu presupuesto {n}" and "Como hablamos, adjuntamos" in s["text"], s)
        b.igual("con un adjunto: el PDF, con su número", [(a["name"], a["mime"]) for a in s["atts"]], [(f"Presupuesto-{n}.pdf", "application/pdf")])
        st, pdf, sha = pdf_de(c, o, "carlos")
        b.c("que es el mismo que guarda la salida", st == 200 and s["atts"][0]["sha256"] == sha, (st, sha))
        b.c("y no pone «Borrador» en ninguna parte", all(x in pdf for x in (n, "2.323,20", "Marta Ferrer", "Página web corporativa", "Mantenimiento mensual")) and "borrador" not in pdf.lower(), pdf)
        b.c("no se guarda nada nuevo en el presupuesto", set(f["quotes"][0]) == set(json.loads(antes[0])["quotes"][0]), f["quotes"][0])
        b.c("en su historial constan las dos cosas", any(f"{n} · Enviado" in h for h in f["history"]) and any("Correo enviado" in h or "Correo a" in h for h in f["history"]), f["history"][-3:])
        p, enficha, enlaces, _ = cuenta(c, i, "carlos")
        b.c("en el presupuesto se ve que ha salido", "Correo enviado" in p and "marta@cliente-uno.example" in p and enlaces == [f"/crm/buzon/salida#s{o}"] and not enficha, (p, enficha, enlaces))
        b.igual("ahora el botón es para volver a enviarlo", [x[0] for x in botones(c, i, "carlos")], ["Volver a enviar"] * 2)
        b.igual("de un buzón personal ajeno, a nadie se le cuenta nada", cuenta(c, i)[:2], ("", ""))
        # Con firma en la cuenta: no se despide dos veces.
        empresa(c, undo=0, firma="Un saludo,\nTalleres Demo · 900 000 000")
        j = presupuesto(c, "Sin prisas", "sin.prisas@cliente-uno.example", lineas=(("Consultoría", 1, "100"),))
        x = limpio(abre(c, j)["html"])
        b.c("si la cuenta tiene firma, se usa la suya; sin fecha, no se habla de validez", x.count("Un saludo") == 1 and x.endswith("900 000 000") and "válido" not in x and "121,00 €" in x, x)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 2 · una sola vez
def una_vez(b):
    c = base()
    try:
        def comprueba(que, i):
            n = f"P-{i:04}-001"
            espera(lambda: salidos(c, f"Presupuesto {n}"), 15)
            time.sleep(6)
            b.igual(f"{que}: sale un correo", len(salidos(c, f"Presupuesto {n}")), 1)
            b.igual(f"{que}: se marca una vez, con un seguimiento", (estado(c, i), revisiones(c, i)), ("Enviado", [(f"Revisar respuesta a {n}", True)]))
            b.igual(f"{que}: y consta una vez", sum(f"{n} · Enviado" in h for h in la_ficha(c, i)["history"]), 1)

        i = presupuesto(c, "Doble Clic", "doble@cliente-dos.example")
        d = abre(c, i)
        with concurrent.futures.ThreadPoolExecutor(5) as ex:
            rs = list(ex.map(lambda _: pulsa(c, d), range(5)))
        b.c("cinco clics a la vez: ninguno da error", all(st == 303 and "/buzon/salida" in donde for st, _, donde in rs), [(st, donde) for st, _, donde in rs])
        comprueba("cinco clics a la vez", i)
        rs = [pulsa(c, d) for _ in range(3)]
        b.c("recargar después de enviarlo solo enseña cómo está", all(st == 303 and "/buzon/salida" in donde for st, _, donde in rs), [(st, donde) for st, _, donde in rs])
        comprueba("recargar", i)

        # Guardado antes como borrador del correo.
        i = presupuesto(c, "Con Borrador", "borrador@cliente-dos.example")
        st, t, donde = pulsa(c, abre(c, i), "guardar")
        d = campos(t)
        b.c("guardar el correo sin enviarlo no marca nada", int(d["b"]) > 0 and estado(c, i) == "Borrador" and not revisiones(c, i) and d["presupuesto"] == "0", (st, donde))
        d = campos(pide(c, "GET", f"/buzon/redactar?b={d['b']}").text)
        with concurrent.futures.ThreadPoolExecutor(5) as ex:
            rs = list(ex.map(lambda _: pulsa(c, d), range(5)))
        b.c("cinco clics sobre el guardado: ninguno da error", all(st == 303 for st, _, _ in rs), [st for st, _, _ in rs])
        comprueba("cinco clics sobre el guardado", i)

        # Dos pestañas, y dos personas.
        i = presupuesto(c, "Dos Pestañas", "pestanas@cliente-dos.example")
        n = f"P-{i:04}-001"
        una, otra, carlos = abre(c, i), abre(c, i), abre(c, i, "carlos")
        pulsa(c, una)
        for quien, d in (("ana", otra), ("carlos", carlos)):
            st, t, donde = pulsa(c, d, who=quien)
            v = campos(t)
            b.c(f"{quien}, desde otra pestaña: se avisa de que ya ha salido y no se manda", "/buzon/redactar?b=" in donde and f"{n} se ha marcado como «Enviado», o ha salido en otro correo" in v["_arriba"] and "«Enviar presupuesto»" in v["_arriba"], (st, donde, v["_arriba"]))
        comprueba("dos pestañas y dos personas", i)
        # El presupuesto cambia mientras se escribe.
        i = presupuesto(c, "Cambia Mucho", "cambia@cliente-dos.example")
        n, d = f"P-{i:04}-001", abre(c, i)
        c.post("/guardar", dict(op="linea", id=i, index=0, text="Otro concepto", qty=1, price="100", rate=21))
        st, t, donde = pulsa(c, d)
        v = campos(t)
        b.c("si el presupuesto ha cambiado, se dice con su total nuevo antes de mandar un texto con el viejo", f"{n} ha cambiado mientras escribías: ahora son 2.444,20 €" in v["_arriba"] and estado(c, i) == "Borrador" and not salidos(c, f"Presupuesto {n}"), v["_arriba"])
        st, t, donde = pulsa(c, v, html=v["html"].replace("2.323,20", "2.444,20"))
        o = numero(donde)
        b.c("a la segunda sale, con el PDF de ahora", st == 303 and hasta(c, o, "Enviado", 20) and "2.444,20" in pdf_de(c, o)[1], (st, donde, salida(c, o)))
        comprueba("tras cambiar", i)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 3 · lo que no vale
def rechazos(b):
    c = base()
    try:
        H, V, A = c.ids[HOLA], c.ids[VENTAS], c.ids[ANA]
        marca = "<p>Esto lo he escrito yo.</p>"

        def no_sale(que, i, dice, campo=None, enlace=None, op="enviar", archivos=(), **cambios):
            antes, n = foto(c, i), f"P-{i:04}-001"
            st, t, donde = pulsa(c, abre(c, i), op, archivos=archivos, **dict(dict(html=marca), **cambios))
            v = campos(t)
            b.c(f"{que}: se dice por qué", dice in v["_arriba"] and "No se ha enviado todavía." in v["_arriba"], (st, donde, v["_arriba"]))
            if campo:
                b.c(f"{que}: y junto a su campo", dice in v["_notas"].get(campo, ""), v["_notas"])
            if enlace:
                b.c(f"{que}: con el enlace para arreglarlo", f"href='{enlace}'" in t, enlace)
            b.c(f"{que}: vuelve a la misma pantalla con lo escrito", "Esto lo he escrito yo" in v["html"] and v["presupuesto"] == "0" and v["asunto"] == cambios.get("asunto", f"Presupuesto {n}") and f"/crm/pdf/{i}/0?ver=1" in t, v)
            b.igual(f"{que}: nada se marca ni sale", foto(c, i), antes)
            return v

        i = presupuesto(c, "Sin Correo", "")
        v = no_sale("sin destinatario", i, "Añade al menos un destinatario.", "para")
        st, t, donde = pulsa(c, v, para="alguien@cliente-tres.example")
        b.c("y en cuanto se pone, sale", st == 303 and hasta(c, numero(donde), "Enviado", 20) and estado(c, i) == "Enviado", (st, donde))

        i = presupuesto(c, "Mala Dirección", "bien@cliente-tres.example")
        no_sale("dirección mal escrita", i, "Falta el dominio después de la @: «pepe@».", "para", para="pepe@")
        no_sale("sin asunto", i, "Escribe un asunto.", "asunto", asunto="")
        no_sale("programado", i, "Un presupuesto se envía al momento: no se puede programar", op="programar", cuando=a_la_hora(60))
        empresa(c, undo=0, max_send=1)
        no_sale("un adjunto que no cabe", i, "1 MB", archivos=[("planos.bin", os.urandom(1_200_000))])
        # Lo que cabe solo, pero no con el PDF.
        no_sale("adjuntos que no caben con el PDF", i, "1 MB", archivos=[("planos.bin", os.urandom(900_000))])
        empresa(c, undo=0)

        # Una cuenta que ha perdido la conexión.
        i = presupuesto(c, "Cuenta Caída", "caida@cliente-tres.example")
        d = abre(c, i)
        assert c.ctl("revoke", account=ANA)["ok"]
        pide(c, "POST", "/buzon/sincronizar", {"c": A}, js=True)
        antes = foto(c, i)
        st, t, donde = pulsa(c, d, c=A, html=marca)
        v = campos(t)
        b.c("cuenta sin conexión: se dice y se enlaza cómo volver a conectarla", "sin conexión" in v["_arriba"] and "Volver a conectar" in t and "Esto lo he escrito yo" in v["html"], v["_arriba"])
        b.igual("cuenta sin conexión: nada se marca ni sale", foto(c, i), antes)
        st, t, donde = pulsa(c, v, c=H)
        b.c("con otra cuenta, sale", st == 303 and hasta(c, numero(donde), "Enviado", 20) and estado(c, i) == "Enviado" and salidos(c)[-1]["account"] == HOLA, (st, donde))

        # Una dirección que ya rebotó: se avisa antes, y manda quien escribe.
        mal = "mal@cliente-rebote.example"
        i = presupuesto(c, "Ya Rebotó", mal)
        envia(c, H, mal, "ZXP primero")
        time.sleep(0.4)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", mal, c.enviados()[-1]["mid"])})
        c.sincronizar(H)
        assert espera(lambda: devueltos(c, "ZXP primero"), 25, 0.5)
        antes = foto(c, i)
        d = abre(c, i)
        b.c("dirección que rebotó: ya se avisa al abrir", mal in " ".join(d["_notas"].values()), d["_notas"])
        d["visto"] = " ".join(x for x in d["visto"].split() if x.startswith("presupuesto:"))
        st, t, _ = pulsa(c, d, c=H, html=marca)
        v = campos(t)
        b.c("dirección que rebotó: se pregunta antes de mandarlo", mal in v["_arriba"] and "«Enviar presupuesto»" in v["_arriba"] and "Esto lo he escrito yo" in v["html"], v["_arriba"])
        b.igual("dirección que rebotó: nada se marca ni sale", foto(c, i), antes)
        st, t, donde = pulsa(c, v, para="bien@cliente-rebote.example")
        b.c("con la buena, sale", st == 303 and hasta(c, numero(donde), "Enviado", 20) and estado(c, i) == "Enviado", (st, donde))

        # Aceptado o rechazado: ya no está en juego.
        for cual in ("Aceptado", "Rechazado"):
            i = presupuesto(c, f"Ya {cual}", f"{cual.lower()}@cliente-tres.example")
            c.post("/guardar", dict(op="estado", id=i, index=0, status="Enviado"))
            d = abre(c, i)
            c.post("/guardar", dict(op="estado", id=i, index=0, status=cual))
            antes, n = foto(c, i), f"P-{i:04}-001"
            r = pagina(c, i)
            b.c(f"{cual.lower()}: no hay botón, y la pantalla dice por qué", botones(c, i) == [None, None] and r.status == 200 and f"{n} ya está {cual.lower()} y no se envía otra vez" in limpio(r.text), (r.status, limpio(r.text)[:400]))
            v = campos(pulsa(c, d, html=marca)[1])
            b.c(f"{cual.lower()} mientras se escribía: no sale, y no se pierde lo escrito", f"ya está {cual.lower()}" in v["_arriba"] and "Esto lo he escrito yo" in v["html"], v["_arriba"])
            b.igual(f"{cual.lower()}: nada cambia ni sale", foto(c, i), antes)
        b.igual("un presupuesto que no existe", pagina(c, i, index=7).status, 404)
        b.igual("una ficha que no existe", pagina(c, 9999).status, 404)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 4 · datos que el CRM no deja escribir, pero pueden estar
def de_antes(b):
    """Validez pasada y sin conceptos: se preparan en una copia de seguridad."""
    c = base()
    try:
        H = c.ids[HOLA]
        ayer = (datetime.date.today() - datetime.timedelta(days=1)).isoformat()
        caduca, enviado, vacio = (presupuesto(c, x, f"cliente{k}@cliente-cuatro.example") for k, x in enumerate(("Caducado", "Caducado Enviado", "Vacío")))
        c.post("/guardar", dict(op="estado", id=enviado, index=0, status="Enviado"))
        a = almacen(c)
        for x in a["cab"]["contacts"]:
            if x["id"] in (caduca, enviado):
                x["quotes"][0].update(date="2026-01-02", expires=ayer)
            if x["id"] == vacio:
                x["quotes"][0].update(item=" ", extra=[])
        lineas = a["crudo"].rstrip(b"\n").split(b"\n")
        lineas[0] = json.dumps(a["cab"]).encode()
        n = Inte(sim=["--sent-delay", "0.2"])
        try:
            r = subprocess.run([n.exe, "restore"], input=b"\n".join(lineas) + b"\n", cwd=n.dir, env=n.env(), capture_output=True, timeout=300)
            assert r.returncode == 0, r.stderr[-300:]
            n.start()
            n.enroll(OWNER)
            n.ids = c.ids
            empresa(n, undo=0)
            marca = "<p>Esto lo he escrito yo.</p>"
            casos = (("validez pasada", caduca, f"La validez de P-{caduca:04}-001 pasó el", "Pon otra fecha en «Condiciones y validez»", "Cambiar la validez"),
                     ("validez pasada, ya enviado", enviado, f"La validez de P-{enviado:04}-001 pasó el", "haz un presupuesto nuevo", None),
                     ("sin conceptos", vacio, f"P-{vacio:04}-001 no tiene ningún concepto", "", "Añadir los conceptos"))
            for que, i, dice, sigue, enlace in casos:
                antes = foto(n, i)
                st, t, _ = pulsa(n, abre(n, i), html=marca, c=H)
                v = campos(t)
                b.c(f"{que}: se dice por qué y qué hacer", dice in v["_arriba"] and sigue in v["_arriba"], v["_arriba"])
                b.c(f"{que}: vuelve con lo escrito" + (" y el enlace para arreglarlo" if enlace else ""), "Esto lo he escrito yo" in v["html"] and (f"<a href='/crm/p/{i}/0' target=_blank>{enlace}</a>" in t if enlace else "target=_blank>Cambiar" not in t), v["_arriba"])
                b.igual(f"{que}: nada se marca ni sale", foto(n, i), antes)
            # Se arregla y sale.
            n.post("/guardar", dict(op="condiciones", id=caduca, index=0, expires=(datetime.date.today() + datetime.timedelta(days=3)).isoformat(), review_days=7, text=""))
            st, t, donde = pulsa(n, abre(n, caduca), c=H)
            b.c("con otra fecha, sale", st == 303 and hasta(n, numero(donde), "Enviado", 20) and estado(n, caduca) == "Enviado", (st, donde, limpio(t)[:300]))
        finally:
            n.close()
    finally:
        c.close()


def sin_adjuntos(b):
    """Una cuenta que solo envía texto no puede llevar el PDF."""
    c = base(sim=("--sent-delay", "0.2", "--no-attach", HOLA, "--no-attach", CARLOS))
    try:
        i = presupuesto(c, "Solo Texto", "texto@cliente-cuatro.example")
        d = abre(c, i, "carlos")
        b.c("no se propone una cuenta que no lo puede llevar, aunque sea la suya", int(d["c"]) == c.ids[VENTAS], d["c"])
        antes = foto(c, i)
        t = pulsa(c, d, who="carlos", c=c.ids[HOLA], html="<p>Esto lo he escrito yo.</p>")[1]
        v = campos(t)
        b.c("si se elige, se dice y no se pierde lo escrito", "Esta cuenta no admite adjuntos, y el presupuesto va en PDF: elige otra" in v["_arriba"] and "Esto lo he escrito yo" in v["html"], v["_arriba"])
        b.igual("nada se marca ni sale", foto(c, i), antes)
        # Y si no hay otra, no hay botón: se explica.
        c.configurar(c.ids[VENTAS], nombre="Reservado", persona=[OWNER], ventana=30)
        r = pagina(c, i, "carlos")
        b.c("si ninguna de las suyas lo admite, se explica en vez de abrir el redactor", botones(c, i, "carlos") == [None, None] and "Ninguna de tus cuentas de correo admite adjuntos, y el presupuesto va en PDF." in limpio(r.text) and "<form class=compose" not in r.text, limpio(r.text)[:500])
        t = limpio(pide(c, "GET", f"/f/{i}", who="carlos").text)
        b.c("y la ficha conserva la forma de siempre", "Ninguna de tus cuentas de correo admite adjuntos" in t and f"Marcar P-{i:04}-001 como…" in t, t[:600])
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 5 · otra vez
def reenvio(b):
    c = base()
    try:
        i = presupuesto(c, "Lucía Otra", "lucia@cliente-cinco.example")
        n = f"P-{i:04}-001"
        r = c.post("/guardar", dict(op="estado", id=i, index=0, status="Enviado"))
        b.igual("marcado a mano desde otra página, se vuelve a la ficha", r.headers["location"], f"/crm/f/{i}")
        antes = la_ficha(c, i)
        t = limpio(pagina(c, i).text)
        b.c("la pantalla es la misma y dice que no cambia nada", "Volver a enviarlo no cambia su estado ni crea otro seguimiento" in t and "Enviar presupuesto" in t, t[:600])
        for vez in (1, 2):
            st, t, donde = pulsa(c, abre(c, i))
            o = numero(donde)
            b.c(f"reenvío {vez}: sale con el PDF", st == 303 and hasta(c, o, "Enviado", 20) and n in pdf_de(c, o)[1] and "borrador" not in pdf_de(c, o)[1].lower(), (st, donde, salida(c, o)))
            b.c(f"reenvío {vez}: no se dice que se haya marcado", "queda marcado" not in limpio(t))
        f = la_ficha(c, i)
        b.c("ni el presupuesto ni los seguimientos cambian", f["quotes"] == antes["quotes"] and f["tasks"] == antes["tasks"], f["tasks"])
        b.igual("han salido los dos", len(salidos(c, f"Presupuesto {n}")), 2)
        # Deshacer un reenvío no lo devuelve a borrador.
        empresa(c, undo=20)
        st, t, donde = pulsa(c, abre(c, i))
        o = numero(donde)
        salida_op(c, o, "deshacer")
        b.c("deshacer un reenvío no toca el presupuesto", "Borrador" in salida(c, o) and la_ficha(c, i)["quotes"] == antes["quotes"] and la_ficha(c, i)["tasks"] == antes["tasks"], salida(c, o))
        b.igual("ni sale", len(salidos(c, f"Presupuesto {n}")), 2)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 6 · parar el envío
def deshacer(b):
    c = base()
    try:
        empresa(c, undo=20)
        i = presupuesto(c, "Me Arrepiento", "arrepiento@cliente-seis.example")
        n = f"P-{i:04}-001"
        antes = la_ficha(c, i)
        st, t, donde = pulsa(c, abre(c, i))
        o = numero(donde)
        b.c("a la espera de salir, ya está marcado y con su seguimiento", "Saliendo" in salida(c, o) and estado(c, i) == "Enviado" and revisiones(c, i) == [(f"Revisar respuesta a {n}", True)], salida(c, o))
        p = cuenta(c, i)
        b.c("y en el presupuesto se ve que está saliendo", "Saliendo" in p[0] and p[2] == [f"/crm/buzon/salida#s{o}"], p)
        st, t, donde = navega(c, "POST", f"/buzon/salida/{o}", {"op": "deshacer"})
        b.c("deshacer lleva al correo y dice qué ha pasado", f"/buzon/redactar?b={o}" in donde and f"El correo no ha salido y {n} vuelve a ser un borrador" in limpio(t), (donde, limpio(t)[:500]))
        f = la_ficha(c, i)
        b.c("el presupuesto vuelve a ser el borrador que era", f["quotes"] == antes["quotes"], f["quotes"])
        b.igual("su seguimiento se cancela", revisiones(c, i), [(f"Revisar respuesta a {n}", False)])
        b.c("y consta en el historial", any(f"{n} · Vuelve a borrador" in h for h in f["history"]), f["history"][-3:])
        b.igual("en el presupuesto y la ficha no queda ningún aviso", cuenta(c, i)[:2], ("", ""))
        time.sleep(22)
        b.igual("no ha salido nada", len(c.enviados()), 0)
        # Se cambia el presupuesto y se envía desde el mismo correo.
        c.post("/guardar", dict(op="linea", id=i, index=0, text="Formación", qty=1, price="100", rate=21))
        t = pide(c, "GET", f"/buzon/redactar?b={o}").text
        d = campos(t)
        b.c("si después se cambia el presupuesto, el correo lo avisa al abrirlo", f"{n} ha cambiado mientras escribías" in limpio(t), limpio(t)[:500])
        empresa(c, undo=0)
        st, t, donde = pulsa(c, d, html=d["html"].replace("2.323,20", "2.444,20"))
        b.c("y se envía con el PDF nuevo, sin rastro del anterior", st == 303 and hasta(c, o, "Enviado", 20) and "2.444,20" in pdf_de(c, o)[1] and [len(x["atts"]) for x in salidos(c)] == [1], (st, donde, salida(c, o)))
        b.igual("con un solo seguimiento por hacer", (estado(c, i), revisiones(c, i)), ("Enviado", [(f"Revisar respuesta a {n}", False), (f"Revisar respuesta a {n}", True)]))
        # Quien comparte el buzón no puede parar el de otra persona.
        empresa(c, undo=20)
        i = presupuesto(c, "De Carlos", "de.carlos@cliente-seis.example")
        st, t, donde = pulsa(c, abre(c, i, "carlos"), who="carlos", c=c.ids[HOLA])
        o = numero(donde)
        st, j = salida_op(c, o, "deshacer", "laura")
        b.c("laura no puede deshacer el de carlos", st in (403, 404) and estado(c, i) == "Enviado", (st, j))
        # Se acepta antes de que salga: ya no hay vuelta atrás, y se dice.
        c.post("/guardar", dict(op="estado", id=i, index=0, status="Aceptado"))
        st, j = salida_op(c, o, "deshacer", "carlos")
        b.c("si entretanto se ha aceptado, el correo se para pero el presupuesto se queda como está", estado(c, i) == "Aceptado" and "Borrador" in salida(c, o, "carlos") and "sigue marcado como «Enviado»" in json.dumps(j, ensure_ascii=False), (j, salida(c, o, "carlos")))
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 7 · no sale, o vuelve
def no_llega(b):
    c = base()
    try:
        H = c.ids[HOLA]
        # El proveedor lo rechaza.
        i = presupuesto(c, "Rechazado Por Servidor", "rechazo@cliente-siete.example")
        n = f"P-{i:04}-001"
        fallo(c, HOLA, "send_no", ["send"])
        st, t, donde = pulsa(c, abre(c, i, "carlos"), who="carlos", c=H)
        o = numero(donde)
        b.c("el proveedor lo rechaza", hasta(c, o, "No enviado", 20, "carlos"), salida(c, o, "carlos"))
        p, f, ep, ef = cuenta(c, i, "carlos")
        b.c("se ve en el presupuesto y en la ficha, con el enlace para arreglarlo", all("No enviado" in x and "rechazo@cliente-siete.example no ha salido" in x and "Corregir y enviar" in x for x in (p, f)) and ep == ef == [f"/crm/buzon/redactar?b={o}"], (p, f, ep, ef))
        b.c("también en Inicio, como cualquier otro", "rechazo@cliente-siete.example" in limpio(pide(c, "GET", "", who="carlos").text))
        p, f, ep, ef = cuenta(c, i, "ana")
        b.c("quien comparte el buzón sabe que no ha salido y de quién era, sin enlace a un correo ajeno", all(f"El correo de Carlos Mora con {n} no ha salido" in x for x in (p, f)) and not ep and not ef, (p, f, ep))
        d = campos(pide(c, "GET", f"/buzon/redactar?b={o}", who="carlos").text)
        st, t, donde = pulsa(c, d, who="carlos")
        b.c("corregido, sale el mismo correo", st == 303 and hasta(c, o, "Enviado", 20, "carlos") and len(salidos(c, f"Presupuesto {n}")) == 1 and [len(x["atts"]) for x in salidos(c)] == [1], (st, donde, salida(c, o, "carlos")))
        b.igual("sin marcarlo dos veces", (estado(c, i), revisiones(c, i)), ("Enviado", [(f"Revisar respuesta a {n}", True)]))
        b.c("y el aviso se quita", "Correo enviado" in cuenta(c, i, "carlos")[0] and not cuenta(c, i, "carlos")[1] and cuenta(c, i, "ana")[:2] == ("", ""), cuenta(c, i, "carlos"))

        # Se descarta el que no salió: el presupuesto sigue marcado, y se dice.
        i = presupuesto(c, "Se Descarta", "descarta@cliente-siete.example")
        fallo(c, HOLA, "send_no", ["send"])
        o = numero(pulsa(c, abre(c, i), c=H)[2])
        hasta(c, o, "No enviado", 20)
        st, t, donde = navega(c, "POST", f"/buzon/salida/{o}", {"op": "descartar"})
        b.c("al descartar el que no salió, se avisa de que el presupuesto sigue como «Enviado»", f"P-{i:04}-001 sigue marcado como «Enviado», aunque este correo no ha salido" in limpio(t) and estado(c, i) == "Enviado", limpio(t)[:500])

        # No se sabe.
        i = presupuesto(c, "Sin Certeza", "certeza@cliente-siete.example")
        fallo(c, HOLA, "send_unknown", ["send"])
        o = numero(pulsa(c, abre(c, i), c=H)[2])
        hasta(c, o, "Pendiente de comprobación", 20)
        p, f, ep, ef = cuenta(c, i)
        b.c("si no se sabe si salió, se pide comprobarlo antes de repetirlo", all("No sabemos si el correo" in x and "Comprobarlo antes de repetirlo" in x for x in (p, f)) and ep == ef == [f"/crm/buzon/salida#s{o}"], (p, f, ep))
        b.c("y volver a enviarlo pregunta antes", "certeza" in (v := campos(pulsa(c, dict(abre(c, i), visto=""))[1]))["_arriba"] or "en otro correo" in v["_arriba"], v["_arriba"])

        # Rebota.
        mal = "rebota@cliente-siete.example"
        i = presupuesto(c, "Rebota Seguro", mal)
        n = f"P-{i:04}-001"
        o = numero(pulsa(c, abre(c, i), c=H)[2])
        hasta(c, o, "Enviado", 20)
        time.sleep(0.4)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", mal, c.enviados()[-1]["mid"])})
        c.sincronizar(H)
        assert espera(lambda: devueltos(c, f"Presupuesto {n}"), 25, 0.5)
        nadie_espera(c)
        p, f, ep, ef = cuenta(c, i)
        b.c("un rebote se ve en el presupuesto y en la ficha, con su motivo", all("Rebotado" in x and f"No ha llegado a {mal}" in x and "esa dirección no existe" in x for x in (p, f)), (p, f))
        b.c("con el enlace para corregirlo y enviarlo otra vez", ep == ef and len(ep) == 1 and ep[0].startswith("/crm/buzon/redactar?corregir="), (ep, ef))
        en_inicio = f"No ha llegado a {mal}" in limpio(pide(c, "GET", "").text)
        x = cuenta(c, i, "carla")
        b.c("quien comparte el buzón lo ve sin la dirección", all(f"El correo de Ana García con {n} no ha llegado a su destino" in y and mal not in y for y in x[:2]) and not x[2], x)
        # Corregirlo por ese enlace lleva el mismo PDF; hacerlo con «Volver a enviar» también lo arregla.
        c.post("/guardar", dict(op="editar", id=i, name="Rebota Seguro", email="ya.bien@cliente-siete.example"))
        d = abre(c, i)
        b.c("con la ficha corregida, «Volver a enviar» propone la dirección buena", "ya.bien@cliente-siete.example" in d["para"], d["para"])
        st, t, donde = pulsa(c, d, c=H)
        o2 = numero(donde)
        b.c("sale", st == 303 and hasta(c, o2, "Enviado", 20), (st, donde))
        b.c("y el rebote queda por arreglado", "Correo enviado" in cuenta(c, i)[0] and not cuenta(c, i)[1], cuenta(c, i))
        b.c("también en Inicio", en_inicio and f"No ha llegado a {mal}" not in limpio(pide(c, "GET", "").text), en_inicio)
        b.igual("sin tocar el estado ni crear otro seguimiento", (estado(c, i), len(revisiones(c, i))), ("Enviado", 1))
    finally:
        c.close()


def enlace_de_rebote(b):
    """El enlace del aviso abre el redactor de siempre, y desde ahí también sale el PDF."""
    c = base()
    try:
        H, mal = c.ids[HOLA], "enlace@cliente-ocho.example"
        i = presupuesto(c, "Por El Enlace", mal)
        n = f"P-{i:04}-001"
        o = numero(pulsa(c, abre(c, i), c=H)[2])
        hasta(c, o, "Enviado", 20)
        time.sleep(0.4)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", mal, c.enviados()[-1]["mid"])})
        c.sincronizar(H)
        assert espera(lambda: devueltos(c, f"Presupuesto {n}"), 25, 0.5)
        ruta = cuenta(c, i)[2][0].removeprefix("/crm")
        d = campos(pide(c, "GET", ruta).text)
        st, t, donde = pulsa(c, d, para="enlace.bien@cliente-ocho.example")
        o = numero(donde)
        b.c("se corrige y sale", st == 303 and hasta(c, o, "Enviado", 20), (st, donde, limpio(t)[:400]))
        s = salidos(c)[-1]
        b.c("con el mismo PDF", [a["name"] for a in s["atts"]] == [f"Presupuesto-{n}.pdf"] and [x["a"] for x in s["to"]] == ["enlace.bien@cliente-ocho.example"], s["atts"])
        b.c("y el presupuesto cuenta el último", "Correo enviado" in cuenta(c, i)[0] and "enlace.bien@" in cuenta(c, i)[0] and not cuenta(c, i)[1], cuenta(c, i))
        b.igual("sin otro seguimiento", (estado(c, i), len(revisiones(c, i))), ("Enviado", 1))
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 8 · el programa cae a medias
def caida(b):
    """La ficha y el correo se guardan en dos bases. Se deja la del CRM como estaba justo antes de marcar: es lo que
    quedaría si el programa cayera entre las dos."""
    c = base()
    try:
        empresa(c, undo=20)
        i = presupuesto(c, "Se Va La Luz", "luz@cliente-nueve.example")
        n = f"P-{i:04}-001"
        d = abre(c, i)
        crm = c.dir + "/crm.redb"
        c.stop()
        shutil.copy2(crm, c.dir + "/antes")
        c.start()
        c.login(OWNER)
        o = numero(pulsa(c, d)[2])
        b.c("el correo está en la salida y el presupuesto, marcado", "Saliendo" in salida(c, o) and estado(c, i) == "Enviado", salida(c, o))
        c.stop()
        shutil.copy2(c.dir + "/antes", crm)
        c.start()
        time.sleep(31)          # la ventana siguiente de códigos, y de paso vence el margen
        c.login(OWNER)
        b.igual("tras la caída el presupuesto sigue siendo un borrador", (estado(c, i), revisiones(c, i)), ("Borrador", []))
        b.c("el correo no sale: queda «No enviado», con el motivo", hasta(c, o, "No enviado", 20) and f"{n} no quedó marcado como «Enviado», así que el correo no ha salido" in salida(c, o), salida(c, o))
        time.sleep(6)
        b.igual("no ha salido nada", len(c.enviados()), 0)
        p, f, ep, ef = cuenta(c, i)
        b.c("se ve en el presupuesto y en la ficha, con el enlace", all("No enviado" in x and "Corregir y enviar" in x for x in (p, f)) and ep == ef == [f"/crm/buzon/redactar?b={o}"], (p, f))
        b.c("y en Inicio", "luz@cliente-nueve.example" in limpio(c.get("").text))
        empresa(c, undo=0)
        st, t, donde = pulsa(c, campos(pide(c, "GET", f"/buzon/redactar?b={o}").text))
        b.c("al enviarlo de nuevo, las dos cosas", st == 303 and hasta(c, o, "Enviado", 20) and len(c.enviados()) == 1 and (estado(c, i), revisiones(c, i)) == ("Enviado", [(f"Revisar respuesta a {n}", True)]), (st, donde, salida(c, o)))
        # Un reinicio normal, a la espera de salir, no cambia nada.
        empresa(c, undo=20)
        i = presupuesto(c, "Solo Reinicia", "reinicia@cliente-nueve.example")
        o = numero(pulsa(c, abre(c, i))[2])
        reinicia(c)
        b.c("un reinicio normal no lo para", hasta(c, o, "Enviado", 40) and len(c.enviados()) == 2 and estado(c, i) == "Enviado", salida(c, o))
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 9 · quién puede
def permisos(b):
    c = base()
    try:
        H = c.ids[HOLA]
        i = presupuesto(c, "Es De Carlos", "es.de.carlos@cliente-diez.example")
        bueno = abre(c, i, "carlos")
        nadie = {k: v for k, v in bueno.items() if k != "quien"} | {"c": str(H)}

        def no_puede(que, quien, marca=False):
            """Ni botón, ni pantalla, ni envío, ni el PDF definitivo; y nada cambia."""
            antes = foto(c, i)
            b.igual(f"{que}: no hay botón", botones(c, i, quien), [None, None])
            r = pagina(c, i, quien)
            b.c(f"{que}: la pantalla no se abre", r.status in (403, 404) and "<form class=compose" not in r.text, r.status)
            for js in (False, True):
                r = pide(c, "POST", "/buzon/enviar", [(k, v) for k, v in nadie.items() if not k.startswith("_")] + [("op", "enviar"), ("quien", login(quien))], who=quien, js=js)
                b.c(f"{que}: el envío se rechaza en el servidor{' (con guion)' if js else ''}", r.status in (403, 404), (r.status, limpio(r.text)[:300]))
            r = pide(c, "POST", "/buzon/borrador", [(k, v) for k, v in nadie.items() if not k.startswith("_")] + [("op", "guardar"), ("quien", login(quien))], who=quien, js=True)
            b.c(f"{que}: ni se guarda un borrador con él", r.status in (403, 404), (r.status, r.text[:300]))
            st = pide(c, "GET", f"/pdf/{i}/0?ver=1", who=quien).status
            if marca:
                b.igual(f"{que}: puede marcarlo como enviado, y por eso ve el PDF definitivo", st, 200)
            else:
                b.c(f"{que}: el PDF definitivo de un borrador tampoco se ve", st in (403, 404), st)
            b.igual(f"{que}: nada cambia", foto(c, i), antes)

        def deja(*sin):
            """Los permisos de carlos, menos esos."""
            uid = c.datos["usuarios"]["carlos"]["id"]
            r = c.post(f"/ajustes/equipo/usuarios/{uid}", [("convertido", "1"), ("p.buzon_personal.ver", "5")] + [(f"p.{x}", "0") for x in sin])
            assert r.status in (200, 303), r.status

        # A quien lleva la ficha le falta uno cada vez.
        for sin in ("presupuestos.aprobar", "presupuestos.descargar", "presupuestos.importes", "correo.enviar"):
            deja(sin)
            no_puede(f"carlos sin {sin}", "carlos", marca=sin == "correo.enviar")
        deja()
        b.igual("carlos, con todos, vuelve a tenerlo", [x and x[0] for x in botones(c, i, "carlos")], ["Enviar al cliente"] * 2)
        # Otros perfiles y la ficha ajena.
        for quien, que in (("laura", "laura, comercial de otra zona (ficha ajena)"), ("javi", "javi, que envía correo pero no aprueba presupuestos"), ("fede", "fede, que descarga presupuestos pero no envía correo"),
                           ("marta", "marta, que solo mira el correo"), ("nora", "nora, de solo lectura"), ("oscar", "óscar, sin importes")):
            no_puede(que, quien)
        # Desde una cuenta que no es suya.
        antes = foto(c, i)
        r = pide(c, "POST", "/buzon/enviar", [(k, v) for k, v in (bueno | {"c": str(c.ids[ANA])}).items() if not k.startswith("_")] + [("op", "enviar")], who="carlos", js=True)
        b.c("carlos no lo manda desde el buzón personal de ana", r.status in (403, 404, 422), r.status)
        b.igual("y nada cambia", foto(c, i), antes)
        # Quitarle el permiso con el correo ya escrito.
        t = pulsa(c, abre(c, i, "carlos"), "guardar", who="carlos")[1]
        d = campos(t)
        deja("presupuestos.aprobar")
        antes = foto(c, i)
        r = pide(c, "POST", "/buzon/enviar", [(k, v) for k, v in d.items() if not k.startswith("_")] + [("op", "enviar")], who="carlos", js=True)
        b.c("con el correo guardado y el permiso retirado, no sale", r.status in (403, 404) and foto(c, i) == antes, (r.status, r.text[:300]))
        deja()
        # «Ver como»: se mira, no se envía ni se cuenta nada de su correo.
        r = c.post("/vista-previa", dict(ver=f"u{c.datos['usuarios']['carlos']['id']}"))
        g = re.search(r"pul_vista=[^;]+", r.headers.get("set-cookie", ""))
        if b.c("se entra en la vista previa de carlos", g, (r.status, limpio(r.text)[:200])):
            como = {"cookie": c.sessions[OWNER] + "; " + g[0]}
            antes = foto(c, i)
            r = c.req("POST", "/buzon/enviar", "op=enviar&" + "&".join(f"{k}={v}" for k, v in (("ct", i), ("presupuesto", 0), ("c", H))), headers=como)
            b.c("en vista previa no se envía", r.status == 403 and foto(c, i) == antes, r.status)
            t = c.get(f"/p/{i}/0", headers=como)
            b.c("ni se marca a mano, ni se descarga", t.status == 200 and "como enviado</button>" not in t.text and "Descargar" not in limpio(trozo(t.text, "<main", "</main>")), limpio(trozo(t.text, "<main", "</main>"))[:300])
        # Un conector con todos los permisos sigue sin poder mandar correo ni aprobar.
        todo = "metrics contacts projects tasks history payments products quotes finance agents results create project_edit run_agents reschedule cancel_task follow draft".split()
        r = c.req("POST", "/ajustes/mcp", "op=create&label=Todo&" + "&".join(p + "=on" for p in todo), who=OWNER)
        clave = re.search(r"value='(pul_[^']+)'", r.text)[1]
        cab = {"content-type": "application/json", "accept": "application/json", "authorization": "Bearer " + clave}
        _, _, cuerpo = pedir(c.dir + "/mcp.sock", "POST", "/mcp", cab, json.dumps({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
        r = [t["name"] for t in json.loads(cuerpo)["result"]["tools"]]
        b.c("ninguna herramienta de los conectores envía presupuestos", len(r) > 10 and not [x for x in r if re.search(r"envi|correo_|aprob", x)], r)
        # Y con todo en regla, sale.
        st, t, donde = pulsa(c, abre(c, i, "carlos"), who="carlos")
        b.c("carlos, con sus permisos, lo envía", st == 303 and hasta(c, numero(donde), "Enviado", 20, "carlos") and estado(c, i) == "Enviado", (st, donde))
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 10 · sin cuenta, o con otro programa
def sin_cuenta(b):
    c = base()
    try:
        i = presupuesto(c, "Sin Buzón", "sin.buzon@cliente-once.example", "laura")
        n = f"P-{i:04}-001"
        b.igual("con el buzón compartido, laura tiene el botón", [x and x[0] for x in botones(c, i, "laura")], ["Enviar al cliente"] * 2)
        d = abre(c, i, "laura")
        for a in (HOLA, VENTAS):
            c.configurar(c.ids[a], nombre="Reservado", persona=[OWNER], ventana=30)
        b.igual("sin ninguna cuenta, no hay botón", botones(c, i, "laura"), [None, None])
        for que, ruta in (("el presupuesto", f"/p/{i}/0"), ("la ficha", f"/f/{i}")):
            t = limpio(pide(c, "GET", ruta, who="laura").text)
            b.c(f"en {que} se dice qué falta y a quién pedirlo", t.count("No tienes ninguna cuenta de correo desde la que enviar. Pide a quien administra el CRM que conecte la tuya o te deje usar una compartida.") == 1 and "Conectar un buzón" not in t, t[:700])
        t = pide(c, "GET", f"/p/{i}/0", who="laura").text
        b.c("y lo de siempre está a la vista, sin desplegar", "<details open><summary>Enviarlo con otro programa de correo</summary>" in t and f">Marcar {n} como enviado</button>" in t and f"/crm/correo/{i}/0" in t)
        r = pagina(c, i, "laura")
        b.c("quien llega por un enlace guardado lee lo mismo, con la salida de siempre", r.status == 200 and "No tienes ninguna cuenta de correo" in limpio(r.text) and f"href='/crm/p/{i}/0#otro'" in r.text and "<form class=compose" not in r.text, (r.status, limpio(r.text)[:400]))
        antes = foto(c, i)
        r = pide(c, "POST", "/buzon/enviar", [(k, v) for k, v in d.items() if not k.startswith("_")] + [("op", "enviar")], who="laura", js=True)
        b.c("y el envío no pasa", r.status in (403, 404, 422) and foto(c, i) == antes, (r.status, r.text[:300]))
        # A mano, desde el presupuesto.
        r = c.post("/guardar", dict(op="estado", id=i, index=0, status="Enviado"), who=login("laura"), headers={"referer": f"https://prueba.example/crm/p/{i}/0"})
        b.c("marcarlo a mano desde el presupuesto deja en él", r.status == 303 and r.headers["location"] == f"/crm/p/{i}/0", r.headers.get("location"))
        b.igual("con su seguimiento y sin ningún correo", (estado(c, i), revisiones(c, i), len(c.enviados()), almacen(c)["outs"]), ("Enviado", [(f"Revisar respuesta a {n}", True)], 0, []))
        b.c("y el PDF ya no dice «Borrador»", "Borrador" not in lee_pdf(pide(c, "GET", f"/pdf/{i}/0", who="laura").raw))
        r = pide(c, "GET", f"/correo/{i}/0", who="laura")
        b.c("el correo hecho para otro programa se sigue descargando", r.status == 200 and b"application/pdf" in r.raw and n.encode() in r.raw, r.status)
        # Lo que contesta el cliente se marca ahí mismo.
        t = pide(c, "GET", f"/p/{i}/0", who="laura").text
        b.c("enviado, en el propio presupuesto se marca lo que ha contestado", "¿Qué ha contestado?" in t and "<option>Aceptado</option><option>Rechazado</option>" in t)
        # Su seguimiento se cambia desde la agenda, y se sigue en ella con lo que se buscaba.
        t = pide(c, "GET", "/agenda?q=buzon", who="laura").text
        uid = re.search(r"name=reference value='([^']+)'", t)
        b.c("la agenda deja cambiar la fecha y cancelar", bool(uid) and "Reprogramar o cancelar" in t, limpio(trozo(t, "<main", "</main>"))[:500])
        otro = (datetime.date.today() + datetime.timedelta(days=60)).isoformat()
        agenda = {"referer": "https://prueba.example/crm/agenda?q=buzon"}
        r = c.post("/guardar", dict(op="reprogramar", id=i, index=0, reference=uid[1], date=otro, tipo="Seguimiento", aviso="auto"), who=login("laura"), headers=agenda)
        b.c("al cambiarla se vuelve a la agenda", r.status == 303 and r.headers["location"] == "/crm/agenda?q=buzon", (r.status, r.headers.get("location")))
        b.c("con la fecha nueva", f"value='{otro}'" in pide(c, "GET", "/agenda", who="laura").text)
        r = c.post("/guardar", dict(op="hecho", id=i, index=0), who=login("laura"), headers=agenda)
        b.c("y al completarla, también", r.status == 303 and r.headers["location"] == "/crm/agenda?q=buzon" and not re.search(uid[1], pide(c, "GET", "/agenda", who="laura").text), (r.status, r.headers.get("location")))
        r = c.post("/guardar", dict(op="estado", id=i, index=0, status="Aceptado"), who=login("laura"), headers={"referer": f"https://prueba.example/crm/p/{i}/0"})
        b.c("aceptado, se sigue en él y ya no se pregunta", r.headers.get("location") == f"/crm/p/{i}/0" and estado(c, i) == "Aceptado" and "¿Qué ha contestado?" not in pide(c, "GET", f"/p/{i}/0", who="laura").text)
        # A quien puede conectar una, se le ofrece: bruno administra y no tiene buzón propio.
        for a in c.ids.values():
            c.configurar(a, nombre="Reservado", persona=[login("carla")], ventana=30)
        j = presupuesto(c, "Otra Más", "otra.mas@cliente-once.example")
        for ruta in (f"/p/{j}/0", f"/f/{j}", f"/buzon/redactar?ct={j}&presupuesto=0"):
            t = pide(c, "GET", ruta, who="bruno").text
            b.c(f"a quien puede conectar un buzón se le ofrece ({ruta.split('?')[0]})", "No tienes ninguna cuenta de correo" in t and "href='/crm/ajustes/correo/conectar'" in t, limpio(trozo(t, "<main", "</main>"))[:500])
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 11 · lo que ve la persona
def navegador(b):
    c = base()
    try:
        empresa(c, undo=5)
        fin = (datetime.date.today() + datetime.timedelta(days=20)).isoformat()
        i = presupuesto(c, "Marta Ferrer", "marta@cliente-nav.example", valido=fin)
        j = presupuesto(c, "Jordi Puig", "jordi@cliente-nav.example")
        k = presupuesto(c, "Teclado Solo", "teclado@cliente-nav.example")
        pathlib.Path(c.dir, "demo.json").write_text(json.dumps(dict(c.datos, cuentas=c.ids, sesiones=c.sessions, uno=i, dos=j, tres=k, hola=c.ids[HOLA])))
        env = dict(os.environ, DIR=c.dir, NODE_PATH=os.environ.get("NODE_PATH", ""))
        r = subprocess.run(["node", str(AQUI / "presupuesto.cjs")], env=env, capture_output=True, text=True, timeout=420)
        for linea in r.stdout.splitlines():
            print("     ", linea)
        for est, nombre, detalle in re.findall(r"^(BIEN|MAL) ([^|\n]+)\|?(.*)$", r.stdout, re.M):
            b.c(nombre.strip(), est == "BIEN", detalle)
        b.c("la prueba del navegador termina", r.returncode == 0, r.stderr[-900:])
        espera(lambda: len(c.enviados()) >= 3, 20)
        time.sleep(6)
        b.igual("sale un correo por presupuesto", sorted(e["subject"] for e in c.enviados()), sorted(f"Presupuesto P-{x:04}-001" for x in (i, j, k)))
        b.igual("los tres quedan marcados, con un seguimiento", [(estado(c, x), len(revisiones(c, x))) for x in (i, j, k)], [("Enviado", 1)] * 3)
        b.c("ningún PDF pone «Borrador»", all(len(e["atts"]) == 1 for e in c.enviados()) and not any("borrador" in pdf_de(c, o["id"])[1].lower() for o in almacen(c)["outs"]))
    finally:
        c.close()


BLOQUES = [camino, una_vez, rechazos, de_antes, sin_adjuntos, reenvio, deshacer, no_llega, enlace_de_rebote, caida, permisos, sin_cuenta, navegador]


def main():
    bien = mal = 0
    t0 = time.time()
    for f in BLOQUES:
        if sys.argv[1:] and f.__name__ not in sys.argv[1:]:
            continue
        if f is navegador and os.environ.get("SIN_NAVEGADOR"):
            print("SIN HACER navegador · se pasa con ./verificar.sh pantallas")
            continue
        b, t = Bloque(f.__name__), time.time()
        try:
            f(b)
        except Exception:
            b.fallos.append(("el bloque se ha interrumpido", traceback.format_exc()[-1200:]))
        bien, mal = bien + b.bien, mal + len(b.fallos)
        print(f"{'FALLO' if b.fallos else 'ok   '} {b.nombre} · {b.bien} comprobaciones · {time.time() - t:.0f} s", flush=True)
        for nombre, detalle in b.fallos:
            print(f"      ✗ {nombre}\n          {str(detalle)[:1500]}", flush=True)
        for nota in b.notas:
            print(f"      · {nota}", flush=True)
    print(f"{'CORRECTO' if not mal else 'FALLOS'}: {bien} comprobaciones correctas, {mal} fallidas · {time.time() - t0:.0f} s")
    return 1 if mal else 0


if __name__ == "__main__":
    sys.exit(main())
