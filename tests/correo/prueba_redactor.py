#!/usr/bin/env python3
"""El redactor no pierde lo escrito, falle lo que falle, y dice qué hay que corregir y dónde.

    BIN=/ruta/al/binario python3 -B tests/correo/prueba_redactor.py [bloque…]

Los bloques sin nombre de navegador hablan con el CRM como lo haría un navegador sin JavaScript: mandan
el formulario entero y leen la página que vuelve. `navegador` abre Chromium (`redactor.cjs`) y comprueba
lo que ve la persona, con JavaScript y sin él. Todo es ficticio: nada sale de la máquina.
"""
import base64, html, json, os, pathlib, re, socket, subprocess, sys, threading, time, traceback, uuid

AQUI = pathlib.Path(__file__).resolve().parent
sys.path[:0] = [str(AQUI), str(AQUI.parent / "integraciones")]
from banco import Inte, OWNER, login  # noqa: E402
from prueba_envio import Bloque, J, PDF, a_la_hora, adjuntos, empresa, entrega, espera, fallo, hasta, limpio, manda, pide, salida, salidos, guarda, uno  # noqa: E402
from prueba_rebotes import ANA, CARLOS as CARLOS_, HOLA, PROPIO, almacen, aviso, base, devueltos, envia, ficha  # noqa: E402

EXT = "externo-zx.example"
TEXTO = "<p>Hola, <b>Pepe</b>:</p><p>Te paso el presupuesto &amp; las fechas.</p><p>-- <br>Ana · Firma ZX</p>"


# ─────────────────────────────────────────────────────────────── un navegador sin JavaScript
def campos(t):
    """El redactor de una página: sus campos, lo que dice de cada uno y dónde empieza el cursor."""
    i = t.find("<form class=compose")
    assert i >= 0, "no hay redactor: " + limpio(t)[:400]
    f = t[i:t.find("</form>", i)]
    d = {}
    for m in re.finditer(r"<input\b([^>]*)>", f):
        n = re.search(r"\bname=(\w+)", m[1])
        v = re.search(r"\bvalue=(?:'([^']*)'|([^\s>]*))", m[1])
        if n and "type=checkbox" not in m[1] and "type=file" not in m[1]:
            d.setdefault(n[1], html.unescape(next((x for x in v.groups() if x is not None), "")) if v else "")
    d["html"] = html.unescape(re.search(r"<textarea name=html[^>]*>(.*?)</textarea>", f, re.S)[1])
    m = re.search(r"<select name=c\b.*?</select>", f, re.S)[0]
    d["c"] = (re.search(r"<option value='?([^'\s>]+)'? selected", m) or re.search(r"<option value='?([^'\s>]+)'?", m))[1]
    d["_marcados"] = [int(x) for x in re.findall(r"name=fw value=(\d+) checked", f)]
    d["_ofrecidos"] = [int(x) for x in re.findall(r"name=fw value=(\d+)", f)]
    d["_adjuntos"] = adjuntos(f)
    d["_arriba"] = limpio(re.search(r"<div data-fallo>(.*?)</div></div></div>|<div data-fallo></div>", f, re.S)[0])
    d["_notas"] = {k: limpio(v) for k, v in re.findall(r"data-notas=(\w+)>(.*?)</div>", f, re.S) if v}
    d["_foco"] = [(n, html.unescape(b)) for n, b in re.findall(r"name=(\w+)[^>]*? autofocus data-mal='([^']*)'", f)]
    d["_cambiar"] = [html.unescape(x) for x in re.findall(r"name=cambiar value='([^']*)'", f)]
    d["_ficha"] = re.findall(r"name=ficha value=(\d+)", f)
    d["_programar"] = "<details class=cplan open>" in f
    return d


def navega(c, metodo, ruta, d=None, who="ana", archivos=()):
    """Pide y sigue la redirección, como un navegador. Devuelve (primer estado, página final, dirección final)."""
    if archivos:
        lim = uuid.uuid4().hex
        crudo = b"".join(f'--{lim}\r\nContent-Disposition: form-data; name="{k}"\r\n\r\n{v}\r\n'.encode() for k, v in d)
        crudo += b"".join(f'--{lim}\r\nContent-Disposition: form-data; name="archivo"; filename="{n}"\r\nContent-Type: application/octet-stream\r\n\r\n'.encode() + x + b"\r\n" for n, x in archivos)
        r = pide(c, "POST", ruta, who=who, ctype=f"multipart/form-data; boundary={lim}", crudo=crudo + f"--{lim}--\r\n".encode())
    else:
        r = pide(c, metodo, ruta, d, who=who)
    st, donde = r.status, ruta
    if st == 303:
        donde = r.headers["location"].removeprefix("/crm")
        r = pide(c, "GET", donde, who=who)
    return st, r.text, donde


def pulsa(crm, d, op="enviar", who="ana", archivos=(), **cambios):
    """Rellena el formulario abierto, pulsa un botón y devuelve lo mismo que `navega`."""
    # Quien escribe sin JavaScript escribe texto; lo que lleva formato viene de quien sí lo tiene.
    formato = {"texto": ""} if "html" in cambios else {}
    d = {k: v for k, v in d.items() if not k.startswith("_")} | {"_fw": d.get("_marcados", [])} | formato | cambios
    lista = [(k, v) for k, v in d.items() if not k.startswith("_")] + [("fw", x) for x in d["_fw"]]
    ruta = "/buzon/enviar" if op in ("enviar", "programar") else "/buzon/borrador"
    if op == "cambiar":
        return navega(crm, "POST", ruta, lista, who, archivos)
    return navega(crm, "POST", ruta, lista + [("op", op)], who, archivos)


def abre(c, consulta="", who="ana"):
    r = pide(c, "GET", "/buzon/redactar?" + consulta, who=who)
    assert r.status == 200, (r.status, consulta)
    return campos(r.text)


def igual_que(d, **e):
    """¿Ha vuelto todo lo escrito?"""
    return all(d.get(k) == v for k, v in e.items())


# ═════════════════════════════════════════════════════════════ 1 · direcciones
def direcciones(b):
    c = base()
    try:
        H = c.ids[HOLA]
        n = lambda: len(c.enviados())
        bien, asunto = f"luis@{EXT}", "ZXC propuesta"
        for mal, motivo in (("pepe@", "Falta el dominio después de la @: «pepe@»."), ("pepe", "Falta la @: «pepe»."), ("@empresa.es", "Falta el nombre antes de la @"), ("pepe@empresa", "Falta el final del dominio (.com, .es…)"),
                            ("pepe@@empresa.es", "Hay más de una @"), ("pepe garcía@empresa.es", "Sobra un espacio"), ("peña@empresa.es", "«ñ» no puede ir en una dirección")):
            d = abre(c, f"c={H}")
            salen = n()
            st, t, donde = pulsa(c, d, para=f"Luis <{bien}>, {mal}", cc=f"ana@{EXT}", cco=f"eva@{EXT}", asunto=asunto, html=TEXTO)
            v = campos(t)
            b.c(f"«{mal}»: vuelve con todo lo escrito", igual_que(v, para=f"Luis <{bien}>, {mal}", cc=f"ana@{EXT}", cco=f"eva@{EXT}", asunto=asunto) and "<b>Pepe</b>" in v["html"] and "Firma ZX" in v["html"], v)
            b.c(f"«{mal}»: se dice arriba y junto al campo, y el cursor va ahí", "No se ha enviado todavía." in v["_arriba"] and motivo in v["_arriba"] and motivo in v["_notas"].get("para", "") and v["_foco"] == [("para", mal)], (v["_arriba"], v["_notas"], v["_foco"]))
            b.c(f"«{mal}»: queda guardado y no sale nada", int(v["b"]) > 0 and "guardado como borrador" in v["_arriba"] and n() == salen, (v["b"], donde))
        # Se puede cerrar la página: el borrador conserva hasta lo que está mal.
        w = abre(c, f"b={v['b']}")
        b.c("al reabrir el borrador sigue lo escrito, también lo que está mal", igual_que(w, para=v["para"], cc=v["cc"], asunto=asunto) and "«ñ» no puede" in w["_notas"]["para"] and not w["_arriba"], w)
        b.c("y la bandeja de salida lo enseña igual", "peña@empresa.es" in salida(c, int(v["b"])), salida(c, int(v["b"])))
        st, t, _ = pulsa(c, w, para=bien, cc="", cco="")
        b.c("corregido, sale", st == 303 and hasta(c, int(v["b"]), "Enviado", 20) and len(salidos(c, asunto)) == 1, salida(c, int(v["b"])))
        # En copia: el desplegable viene abierto.
        d = abre(c, f"c={H}")
        t = pulsa(c, d, para=bien, cc="mal@", asunto="ZXC copia", html=TEXTO)[1]
        v = campos(t)
        b.c("en CC: el error va en su campo, con el desplegable abierto", "Falta el dominio" in v["_notas"].get("cc", "") and "para" not in v["_notas"] and v["_foco"] == [("cc", "mal@")] and "<details class=cmore open>" in t, (v["_notas"], v["_foco"]))
        # Varias cosas a la vez.
        v = campos(pulsa(c, abre(c, f"c={H}"), para="", asunto="", html="")[1])
        b.c("sin destinatario, asunto ni texto: se dicen las tres cosas", all(x in v["_arriba"] for x in ("Añade al menos un destinatario.", "Escribe un asunto.", "El mensaje está vacío.")) and set(v["_notas"]) == {"para", "asunto", "html"} and v["_foco"] == [("para", "")], (v["_arriba"], v["_notas"], v["_foco"]))
        # Una coma por un punto.
        v = campos(pulsa(c, abre(c, f"c={H}"), para="pepe@empresa,com", asunto="ZXC coma", html=TEXTO)[1])
        b.c("«empresa,com»: se entiende y se propone la buena", "Hay una coma en lugar de un punto" in v["_notas"]["para"] and v["_cambiar"] == ["para|pepe@empresa,com|pepe@empresa.com"], (v["_notas"], v["_cambiar"]))
        # Programar.
        d = abre(c, f"c={H}")
        for cuando in ("2020-01-01T10:00", ""):
            v = campos(pulsa(c, d, "programar", para=bien, asunto="ZXC hora", html=TEXTO, cuando=cuando)[1])
            b.c(f"programar con «{cuando}»: vuelve con todo y la hora, abierta y explicada", igual_que(v, para=bien, asunto="ZXC hora", cuando=cuando) and v["_programar"] and "Elige un día y una hora futuros" in v["_notas"].get("cuando", "") and v["_foco"] == [("cuando", "")], v)
        manana = a_la_hora(60 * 24)
        v = campos(pulsa(c, v, "programar", para="mal@", cuando=manana)[1])
        b.c("programar con una dirección mala: la hora elegida no se pierde", v["cuando"] == manana and "Falta el dominio" in v["_notas"]["para"], v)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 2 · erratas conocidas
def erratas(b):
    c = base()
    try:
        H = c.ids[HOLA]
        for mal, buena in (("rosa@gmial.com", "rosa@gmail.com"), ("rosa@hotmail.con", "rosa@hotmail.com")):
            asunto = f"ZXC {mal}"
            v = campos(pulsa(c, abre(c, f"c={H}"), para=f"Rosa <{mal}>", asunto=asunto, html=TEXTO)[1])
            b.c(f"{mal}: no sale a la primera; se pregunta y se propone la buena", not salidos(c, asunto) and f"¿No será {buena}?" in v["_notas"]["para"] and v["_cambiar"] == [f"para|{mal}|{buena}"] and "Si está bien así, vuelve a pulsar «Enviar»" in v["_arriba"], v)
            b.c(f"{mal}: nadie la ha cambiado", v["para"] == f"Rosa <{mal}>", v["para"])
            _, t, _ = pulsa(c, v, "cambiar", cambiar=v["_cambiar"][0])
            w = campos(t)
            b.c(f"{mal}: el botón la cambia y no toca nada más", igual_que(w, para=f"Rosa <{buena}>", asunto=asunto) and "Firma ZX" in w["html"] and "para" not in w["_notas"] and not salidos(c, asunto), w)
            pulsa(c, w)
            b.c(f"{mal}: y sale a la buena", hasta(c, int(w["b"]), "Enviado", 20) and [x["a"] for x in salidos(c, asunto)[0]["to"]] == [buena])
        # Quien insiste, manda.
        v = campos(pulsa(c, abre(c, f"c={H}"), para="eva@gmial.com", asunto="ZXC insiste", html=TEXTO)[1])
        st, _, donde = pulsa(c, v)
        b.c("si está bien así, a la segunda sale tal como está", st == 303 and "hecho=" in donde and hasta(c, int(v["b"]), "Enviado", 20) and [x["a"] for x in salidos(c, "ZXC insiste")[0]["to"]] == ["eva@gmial.com"], donde)
        # Con JavaScript, lo mismo en la respuesta.
        st, j = manda(c, c=H, para="eva@gmail.con", asunto="ZXC json")
        b.c("sin recargar: qué campo, qué dirección y la buena", st == 422 and j["foco"] == "para" and j["mal"] == "eva@gmail.con" and j["visto"] == "eva@gmail.con" and "eva@gmail.com" in j["notas"]["para"] and j["id"] > 0, j)
        st, j = guarda(c, c=H, para="eva@", asunto="ZXC auto", html=TEXTO)
        b.c("el guardado automático guarda aunque la dirección esté a medias", st == 200 and j["ok"] and "Falta el dominio" in j["notas"]["para"] and abre(c, f"b={j['id']}")["para"] == "eva@", j)
        for sana in ("rosa@gmail.com", "rosa@hotmail.es", "rosa@mail.com", "rosa@empresa.co"):
            st, j = guarda(c, c=H, para=sana, asunto="ZXC sana")
            b.c(f"{sana}: no se dice nada", j["ok"] and not j["notas"]["para"], j)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 3 · adjuntos
def adjuntos_grandes(b):
    c = base()
    try:
        H = c.ids[HOLA]
        empresa(c, undo=0, max_send=1)
        mucho = PDF + b"%" * (1300 * 1024)
        todo = dict(para=f"luis@{EXT}", asunto="ZXC adjuntos", html=TEXTO)
        # Sin JavaScript los archivos van con el formulario.
        st, t, donde = pulsa(c, abre(c, f"c={H}"), archivos=[("plano.pdf", mucho), ("bueno.pdf", PDF)], **todo)
        v = campos(t)
        b.c("uno no cabe: vuelve con todo, el que cabe ya está puesto y el otro se nombra", igual_que(v, para=todo["para"], asunto=todo["asunto"]) and "Firma ZX" in v["html"] and v["_adjuntos"] == ["bueno.pdf"] and "«plano.pdf» (1,3 MB) no cabe" in limpio(t) and not salidos(c, todo["asunto"]), (st, donde, v["_adjuntos"]))
        st, t, _ = pulsa(c, v)
        b.c("sin él, sale con el otro", hasta(c, int(v["b"]), "Enviado", 20) and [a["name"] for a in salidos(c, todo["asunto"])[0]["atts"]] == ["bueno.pdf"])
        # Muy por encima de lo que se admite: la petición se lee entera y se contesta.
        v = campos(pulsa(c, abre(c, f"c={H}"), archivos=[("video.pdf", PDF + b"x" * (40 << 20))], **dict(todo, asunto="ZXC enorme"))[1])
        b.c("40 MB: tampoco se pierde nada", igual_que(v, para=todo["para"], asunto="ZXC enorme") and "Firma ZX" in v["html"] and v["_adjuntos"] == [], v)
        # Con una dirección mala a la vez.
        t = pulsa(c, abre(c, f"c={H}"), archivos=[("bueno.pdf", PDF), ("malo.pdf", b"MZ\x90\x00" + b"\0" * 200)], **dict(todo, para="pepe@", asunto="ZXC dos"))[1]
        v = campos(t)
        b.c("dirección mala y archivo no admitido: lo bueno se conserva y se dicen las dos cosas", v["para"] == "pepe@" and v["_adjuntos"] == ["bueno.pdf"] and "Falta el dominio" in v["_notas"]["para"] and "No se puede adjuntar «malo.pdf»" in limpio(t), (v["_adjuntos"], v["_notas"]))
        # Los del mensaje que se reenvía.
        entrega(c, HOLA, "ZXC con planos", ("Marta", "marta@cliente1.example"), atts=[dict(name=n, mime="application/pdf", data=base64.b64encode(x).decode()) for n, x in (("grande.pdf", mucho), ("chico.pdf", PDF))])
        c.sincronizar(H)
        d = abre(c, f"rv={uno(c, H, 'ZXC con planos')['id']}")
        b.igual("al reenviar se ofrecen los dos", d["_marcados"], [0, 1])
        t = pulsa(c, d, para=f"luis@{EXT}", html=d["html"] + "<p>Lo mío</p>")[1]
        v = campos(t)
        b.c("el reenvío con un adjunto que no cabe no vuelve en blanco", v["asunto"] == "RV: ZXC con planos" and "Lo mío" in v["html"] and v["_adjuntos"] == ["chico.pdf"] and "«grande.pdf»" in limpio(t) and not salidos(c, "RV: ZXC con planos"), v)
        # Los botones que no son «Enviar» no envían.
        n = len(c.enviados())
        lista = [(k, x) for k, x in v.items() if not k.startswith("_")]
        for extra in ([("quitar_adjunto", "0")], [("op", "documento"), ("documento", "p:1:0")], [("op", "")]):
            pide(c, "POST", "/buzon/enviar", lista + extra)
        time.sleep(3)
        b.igual("quitar un adjunto, pegar un documento o un botón desconocido no envían nada", len(c.enviados()), n)
        b.igual("quitar el adjunto lo quita, y el documento pegado (que ahora sí cabe) se pone", abre(c, f"b={v['b']}")["_adjuntos"], ["Presupuesto-P-0001-001.pdf"])
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 4 · sesión, permisos y lo que cambia mientras se escribe
def puerta(b):
    c = base()
    try:
        H = c.ids[HOLA]
        todo = dict(para=f"luis@{EXT}", cc=f"eva@{EXT}", asunto="ZXC «sesión»", html=TEXTO)
        d = abre(c, f"c={H}")
        buena, c.sessions[OWNER] = c.sessions[OWNER], "__Secure-PulsePyme=caducada"
        st, t, _ = pulsa(c, d, **todo)
        b.c("sesión caducada: se dice y lo escrito está en la página", st == 401 and "Tu sesión ha caducado" in t and "Te paso el presupuesto & las fechas." in html.unescape(t) and todo["asunto"] in html.unescape(t) and "/crm/acceso" in t, (st, limpio(t)[:400]))
        guardado = [(k, html.unescape(v)) for k, v in re.findall(r"<textarea name='([^']+)' hidden>\n(.*?)</textarea>", t, re.S)]
        destino = re.search(r"<form method=post action='/crm([^']+)'>", t)[1]
        st, j = pide(c, "POST", "/buzon/enviar", dict(todo, b=0, op="enviar"), js=True).status, J(pide(c, "POST", "/buzon/enviar", dict(todo, b=0, op="enviar"), js=True))
        b.c("sin recargar, lo mismo", st == 401 and j["sesion"] and "caducado" in j["error"] and "/crm/acceso" in j["fallo"], (st, j))
        st = pide(c, "POST", "/buzon/enviar", crudo=b"\xff\xfe=%zz&html=<script>alert(1)</script>", ctype="application/x-www-form-urlencoded")
        b.c("y nada de lo que llega se pinta sin escapar", st.status == 401 and "<script>alert(1)" not in st.text, st.status)
        c.sessions[OWNER] = buena
        st, t, donde = navega(c, "POST", destino, guardado)
        i = int(re.search(r"hecho=(\d+)", donde)[1]) if "hecho=" in donde else 0
        b.c("al entrar otra vez, el mismo botón lo envía tal cual, una vez", i and hasta(c, i, "Enviado", 20) and len(salidos(c, todo["asunto"])) == 1 and "Firma ZX" in salidos(c, todo["asunto"])[0]["html"], donde)
        # Sin permiso, escrito antes de perderlo.
        d = abre(c, f"c={H}", "carlos")
        ident = c.datos["usuarios"]["carlos"]["id"]
        quita = lambda *x: c.post(f"/ajustes/equipo/usuarios/{ident}", [("convertido", "1"), *x]).status
        b.c("se le quita el permiso de enviar", quita(("p.correo.enviar", "0"), ("p.correo_respuestas.enviar", "0"), ("p.correo_reenvios.enviar", "0")) in (200, 303))
        n = len(c.enviados())
        st, t, _ = pulsa(c, d, who="carlos", para="marta@cliente1.example", asunto="ZXC permiso", html=TEXTO)
        b.c("sin permiso: no sale, y lo escrito se puede copiar", st == 403 and "Tu perfil ya no permite" in t and "Te paso el presupuesto & las fechas." in html.unescape(t) and len(c.enviados()) == n, (st, limpio(t)[:300]))
        quita()
        # A quien no puede escribir a esa dirección.
        st, t, _ = pulsa(c, abre(c, f"c={H}", "carlos"), who="carlos", para=f"nadie@{EXT}", asunto="ZXC ajena", html=TEXTO)
        v = campos(t)
        b.c("a quien no es contacto suyo: vuelve con todo y se explica en el campo", igual_que(v, para=f"nadie@{EXT}", asunto="ZXC ajena") and "solo puedes escribir a contactos que ves" in v["_notas"]["para"] and "Firma ZX" in v["html"], v)
        # El formulario que ya no vale, con el borrador perdido o ya enviado.
        v = campos(pulsa(c, dict(abre(c, f"c={H}"), n="corta"), **todo)[1])
        b.c("formulario caducado: vuelve con todo y uno nuevo", igual_que(v, para=todo["para"], cc=todo["cc"], asunto=todo["asunto"]) and "Firma ZX" in v["html"] and v["b"] == "0" and len(v["n"]) == 32 and "caducado" in v["_arriba"], v)
        st, j = guarda(c, c=H, **todo)
        pide(c, "POST", f"/buzon/salida/{j['id']}", dict(op="descartar"))
        v = campos(pulsa(c, dict(v, b=j["id"]), "guardar", asunto="ZXC sigue")[1])
        b.c("borrador descartado en otra pestaña: lo escrito sigue como uno nuevo", v["b"] == "0" and v["asunto"] == "ZXC sigue" and "ya no existe" in v["_arriba"], v)
        st, j = guarda(c, b=j["id"], c=H, **todo)
        b.c("sin recargar: se le da otra ficha para guardarlo", st == 404 and len(j["n"]) == 32 and j["id"] == 0, j)
        # Ajenos y de fuera.
        v = campos(pulsa(c, abre(c, f"c={H}"), c="99999", para=todo["para"], asunto="ZXC cuenta", html=TEXTO)[1])
        b.c("cuenta que ya no puede usar: vuelve con todo", igual_que(v, para=todo["para"], asunto="ZXC cuenta") and "Elige una cuenta" in v["_arriba"], v)
        v = campos(pulsa(c, abre(c, f"c={H}"), para=todo["para"], asunto="ZXC largo", html="<p>" + "a" * 700_000 + "</p>")[1])
        b.c("mensaje larguísimo: vuelve entero", len(v["html"]) > 700_000 and v["asunto"] == "ZXC largo" and "demasiado largo" in v["_arriba"], len(v["html"]))
        v = campos(pulsa(c, abre(c, f"c={H}"), para=todo["para"], asunto="ZXC desmedido", html="b" * (4 << 20), archivos=[("a.pdf", PDF)])[1])
        b.c("uno de 4 MB: vuelve lo que cabe, no en blanco", len(v["html"]) > 2_900_000 and v["asunto"] == "ZXC desmedido" and "demasiado largo" in v["_arriba"], (len(v["html"]), v["asunto"], v["_arriba"]))
        # Doble clic sin JavaScript: la segunda respuesta, que es la que se ve, no es un redactor en blanco.
        from concurrent.futures import ThreadPoolExecutor
        d = abre(c, f"c={H}")
        with ThreadPoolExecutor(4) as ex:
            rs = list(ex.map(lambda _: pulsa(c, d, para=f"luis@{EXT}", asunto="ZXC doble", html=TEXTO), range(4)))
        time.sleep(4)
        b.c("cuatro clics seguidos: un correo, y todas las respuestas dicen que está en marcha", len(salidos(c, "ZXC doble")) == 1 and all("hecho=" in x[2] for x in rs), [x[2] for x in rs])
    finally:
        c.close()


def otra_persona(b):
    """En el mismo navegador entra otra persona con un correo a medias en pantalla: lo de una no acaba en la cuenta de otra."""
    c = base()
    try:
        H = c.ids[HOLA]
        todo = dict(para="marta@cliente1.example", asunto="ZXO de Ana", html=TEXTO)
        d = abre(c, f"c={H}")
        de = lambda w: [o["subject"] for o in almacen(c)["outs"] if o["author"] == login(w)]
        n = len(c.enviados())
        st, t, _ = pulsa(c, d, who="carlos", **todo)
        b.c("al enviar: ni sale ni se guarda en la cuenta de quien ha entrado", st == 409 and "ZXO de Ana" not in de("carlos") and len(c.enviados()) == n, (st, de("carlos")))
        b.c("lo escrito sigue en la pantalla, y se dice qué hacer", "Este correo lo escribió otra persona" in t and "Te paso el presupuesto & las fechas." in html.unescape(t) and "Entra con la cuenta de quien lo escribió" in t and todo["para"] in t, limpio(t)[:500])
        guardado = [(k, html.unescape(v)) for k, v in re.findall(r"<textarea name='([^']+)' hidden>\n(.*?)</textarea>", t, re.S)]
        st, t, _ = pulsa(c, d, "guardar", who="carlos", **todo)
        b.c("al guardar, lo mismo", st == 409 and "ZXO de Ana" not in de("carlos") and "Guardar lo escrito" in t, st)
        cuerpo_ = {k: v for k, v in d.items() if not k.startswith("_")} | todo
        r = pide(c, "POST", "/buzon/borrador", cuerpo_, who="carlos", js=True)
        b.c("sin recargar: se dice, y el redactor sabe que no debe repetirlo", r.status == 409 and J(r).get("persona") is True and "otra persona" in J(r)["fallo"] and "ZXO de Ana" not in de("carlos"), (r.status, r.text[:300]))
        st, _, donde = navega(c, "POST", "/buzon/enviar", guardado)
        b.c("cuando vuelve quien lo escribió, sale desde esa misma página", "hecho=" in donde and hasta(c, int(re.search(r"hecho=(\d+)", donde)[1]), "Enviado", 20) and len(salidos(c, "ZXO de Ana")) == 1, donde)
        # El recorrido entero: caduca la sesión de Ana y entra Carlos en la otra pestaña.
        d = abre(c, f"c={H}")
        buena, c.sessions[OWNER] = c.sessions[OWNER], "__Secure-PulsePyme=caducada"
        t = pulsa(c, d, **dict(todo, asunto="ZXO caducada"))[1]
        c.sessions[OWNER] = buena
        guardado = [(k, html.unescape(v)) for k, v in re.findall(r"<textarea name='([^']+)' hidden>\n(.*?)</textarea>", t, re.S)]
        st, t, _ = navega(c, "POST", "/buzon/enviar", guardado, who="carlos")
        b.c("si quien entra es otra persona, el botón de esa página no lo manda en su nombre", st == 409 and not salidos(c, "ZXO caducada") and "ZXO caducada" not in de("carlos") and "Te paso el presupuesto & las fechas." in html.unescape(t), st)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 5 · desde la ficha
def fichas(b):
    """Desde la ficha se escribe en el redactor. Si su dirección no vale, se escribe la buena y se puede guardar en ella."""
    c = base()
    try:
        yo = "avisos@empresa-propia.example"
        A = c.conectar(yo, "otro", elegir={"nombre": "IMAP"}, **PROPIO)
        correo = lambda i: next(x for x in almacen(c)["cab"]["contacts"] if x["id"] == i)["email"]
        pon = lambda i, nombre, email: c.post("/guardar", dict(op="editar", id=i, name=nombre, email=email))
        rechaza = lambda si=True: c.ctlb("fail", **(dict(fallo="smtp", fase="rcpt", codigo=550, email=yo, texto="5.1.1 User unknown") if si else dict(fallo="")))
        sale = lambda: [e["to"] for e in c.enviados_smtp()]
        de_yo = lambda i, who="ana": dict(abre(c, f"ct={i}", who), c=str(A))
        hecho = lambda donde: int((re.search(r"hecho=(\d+)", donde) or [0, 0])[1])
        llega = lambda n: espera(lambda: len(sale()) == n, 15)

        mal, buena = "mal@cliente-ficha.example", "buena@cliente-ficha.example"
        i = ficha(c, "Dora Ruiz", mal, "laura")
        t = c.get(f"/f/{i}").text
        b.c("la ficha lleva al redactor y a su correo", f"href='/crm/buzon/redactar?ct={i}'" in t and f"href='/crm/buzon?ct={i}'" in t and "<textarea name=body" not in t)
        d = de_yo(i)
        b.c("se abre con su dirección, sin nada que corregir ni que guardar", mal in d["para"] and d["ct"] == str(i) and not d["_notas"] and not d["_ficha"], d)
        # El servidor de destino dice que no existe.
        rechaza()
        o = hecho(pulsa(c, d, asunto="ZXC ficha", html=TEXTO)[2])
        b.c("rechazada: no ha salido", o and hasta(c, o, "No enviado", 25), salida(c, o))
        rechaza(False)
        t = c.get(f"/f/{i}").text
        b.c("la ficha lo enseña en rojo, dice qué hacer y lleva a corregirlo", f"No enviado Un correo a {mal} no salió: esa dirección no existe." in limpio(t) and "Rebotado" not in t and f"/crm/buzon/redactar?b={o}" in t, limpio(t)[:900])
        d = abre(c, f"b={o}")
        b.c("al corregirlo, el cursor va a la dirección y se ofrece guardarla en su ficha, sin marcarlo", d["_foco"] == [("para", mal)] and d["_ficha"] == [str(i)] and "Firma ZX" in d["html"], (d["_foco"], d["_ficha"]))
        n = len(sale())
        pulsa(c, d, para=buena)
        b.c("sin marcarlo sale a la correcta y la ficha no cambia", llega(n + 1) and sale()[n:] == [[buena]] and correo(i) == mal, (sale()[n:], correo(i)))
        # Otro día, a la misma ficha.
        d = de_yo(i)
        b.c("al escribirle otra vez se dice que no existe y se vuelve a ofrecer", "esa dirección no existe" in d["_notas"].get("para", "") and d["_ficha"] == [str(i)], d["_notas"])
        n = len(sale())
        st, t, _ = pulsa(c, d, para=f"Dora <{buena}>, luis@{EXT}", asunto="ZXC a dos", html=TEXTO, ficha=i)
        b.c("con dos destinatarios no se adivina cuál es la suya", llega(n + 1) and sale()[n:] == [[buena, f"luis@{EXT}"]] and correo(i) == mal and "con varios destinatarios no se sabe cuál es su dirección" in limpio(t), (sale()[n:], limpio(t)[:400]))
        n = len(sale())
        st, t, _ = pulsa(c, de_yo(i), para=f"Dora <{buena}>", asunto="ZXC guardando", html=TEXTO, ficha=i)
        b.c("con la casilla sale a la correcta y la ficha ya la tiene", llega(n + 1) and sale()[n:] == [[buena]] and correo(i) == buena and f"La ficha de Dora Ruiz ya tiene {buena}" in limpio(t), (sale()[n:], correo(i), limpio(t)[:400]))
        t = c.get(f"/f/{i}").text
        b.c("y la ficha deja de quejarse", "no existe" not in limpio(t).split("Actividad")[0] and not de_yo(i)["_ficha"], limpio(t)[:900])

        # Erratas y direcciones a medias.
        pon(i, "Dora Ruiz", "dora@gmial.com")
        d = de_yo(i)
        b.c("ficha con una errata conocida: se avisa y se propone la buena", "dora@gmail.com" in d["_notas"].get("para", "") and d["_cambiar"] == ["para|dora@gmial.com|dora@gmail.com"] and d["_ficha"] == [str(i)], (d["_notas"], d["_cambiar"]))
        n = len(sale())
        v = campos(pulsa(c, d, "cambiar", cambiar=d["_cambiar"][0], asunto="ZXC errata", html=TEXTO, ficha=i)[1])
        b.c("el botón la cambia en el correo, no envía nada y lo escrito sigue", "dora@gmail.com" in v["para"] and v["asunto"] == "ZXC errata" and "Firma ZX" in v["html"] and correo(i) == "dora@gmial.com" and len(sale()) == n, v)
        pulsa(c, v, ficha=i)
        b.c("y al enviarlo queda guardada", llega(n + 1) and sale()[n:] == [["dora@gmail.com"]] and correo(i) == "dora@gmail.com", (sale()[n:], correo(i)))
        pon(i, "Dora Ruiz", "dora@")
        d = de_yo(i)
        b.c("a medias: se enseña, se dice qué le falta y se puede guardar la buena", "dora@" in d["para"] and "Falta el dominio después de la @" in d["_notas"].get("para", "") and d["_ficha"] == [str(i)], (d["para"], d["_notas"]))
        pon(i, "Dora Ruiz", "")
        d = de_yo(i)
        b.c("sin dirección: también", d["para"] == "" and d["_ficha"] == [str(i)], (d["para"], d["_ficha"]))
        n = len(sale())
        pulsa(c, d, para=buena, asunto="ZXC primera", html=TEXTO, ficha=i)
        b.c("y la ficha estrena la suya", llega(n + 1) and correo(i) == buena, correo(i))

        # Quien no puede.
        i2 = ficha(c, "Ajena", "ajena@cliente-ficha.example", "carlos")
        rs = [pide(c, "GET", f"/buzon/redactar?ct={x}", who="laura") for x in (i2, 99_999)]
        b.c("quien no ve la ficha no le escribe, y no se le dice si existe", [r.status for r in rs] == [404, 404] and limpio(rs[0].text) == limpio(rs[1].text) and "ajena@" not in rs[0].text, [r.status for r in rs])
        n = len(sale())
        pulsa(c, de_yo(i), asunto="ZXC otra ficha", html=TEXTO, para=f"otra@{EXT}", ficha=i2)
        b.c("una casilla que no se ha ofrecido no toca ninguna ficha", llega(n + 1) and (correo(i), correo(i2)) == (buena, "ajena@cliente-ficha.example"), (correo(i), correo(i2)))
        i3 = ficha(c, "Sin permiso", "nada@gmial.com", "carlos")
        H = c.ids[HOLA]
        r = c.post(f"/ajustes/equipo/usuarios/{c.datos['usuarios']['carlos']['id']}", {"convertido": "1", "p.contactos.editar": "0", "p.leads.editar": "0"})
        d = abre(c, f"ct={i3}&c={H}", "carlos")
        b.c("a quien no puede cambiar la ficha se le avisa de la errata, pero no se le ofrece guardarla", r.status == 303 and "nada@gmail.com" in d["_notas"].get("para", "") and not d["_ficha"], (r.status, d["_notas"], d["_ficha"]))
        n = len(c.enviados())
        pulsa(c, d, who="carlos", para="nada@gmail.com", asunto="ZXC colada", html=TEXTO, ficha=i3)
        b.c("ni la cambia forzándolo", correo(i3) == "nada@gmial.com" and len(c.enviados()) == n, (correo(i3), len(c.enviados()) - n))
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 6 · corregir y reenviar
def reenvio(b):
    c = base()
    try:
        H = c.ids[HOLA]
        mal, bien, otro = "pepe@cliente-re.example", f"luis@{EXT}", f"eva@{EXT}"
        i = ficha(c, "Pepe Re", mal, "carlos")
        st, j = guarda(c, c=H, para=f"Pepe <{mal}>, {bien}", cc=otro, asunto="ZXC reenvío", html=TEXTO, ct=i)
        B = j["id"]
        st, t, _ = navega(c, "POST", "/buzon/enviar", [(k, v) for k, v in abre(c, f"b={B}").items() if not k.startswith("_")] + [("op", "enviar")], archivos=[("oferta.pdf", PDF)])
        b.c("sale a los tres, con su adjunto", hasta(c, B, "Enviado", 20) and len(salidos(c, "ZXC reenvío")) == 1)
        time.sleep(0.4)
        mid = c.enviados()[-1]["mid"]
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", mal, mid)})
        c.sincronizar(H)
        b.c("rebota", espera(lambda: devueltos(c, "ZXC reenvío"), 25, 0.5))
        m = next(x for x in almacen(c)["msgs"] if x["subject"] == "ZXC reenvío" and x["flags"] & 128)

        # ── que se entienda ──
        s = salida(c, B)
        b.c("bandeja de salida: «Rebotado», a quién no, a quién sí y el botón", s.startswith("ZXC reenvío Rebotado Para:") and f"No ha llegado a {mal}: esa dirección no existe." in s and f"A {bien} y {otro} sí se les ha enviado" in s and "Corregir y reenviar" in s, s)
        fila = next(x for x in re.findall(r"<li class='mrow.*?</li>", pide(c, "GET", "/buzon/lista?v=enviados").text, re.S) if "ZXC reenvío" in x)
        b.c("lista de enviados: etiqueta roja", "<i class='mtag bad'>Rebotado</i>" in fila, fila[-600:])
        av = next(x for x in almacen(c)["msgs"] if x.get("about") == m["id"])
        b.igual("el aviso está en la conversación del enviado", av["thread"], m["thread"])
        fila = next(x for x in re.findall(r"<li class='mrow.*?</li>", pide(c, "GET", "/buzon/lista?v=entrada").text, re.S) if f"data-id={av['id']} " in x)
        b.c("en la bandeja no es un correo en inglés", "Correo rebotado" in fila and "ZXC reenvío" in fila and f"No ha llegado a {mal}: esa dirección no existe" in limpio(fila) and "Undeliverable" not in fila and "mailer-daemon" not in fila.lower(), limpio(fila))
        t = pide(c, "GET", f"/buzon/m/{av['id']}?parcial=1", hilos=True).text
        plegado = t.split("<details class=mraw>")
        b.c("al abrirlo se lee resumido, con el original plegado y el botón encima", len(plegado) == 2 and "Correo rebotado Aviso del servidor de correo" in limpio(plegado[0]) and f"No ha llegado a {mal}: esa dirección no existe." in limpio(plegado[0]) and f"/crm/buzon/redactar?corregir={m['id']}'" in plegado[0] and "Ver el aviso original del servidor" in plegado[1], limpio(plegado[0])[-700:])
        b.c("en la conversación, el enviado lleva la etiqueta", "<i class='mtag bad'>Rebotado</i>" in t.split(f"id=m{av['id']} ")[0])
        t = pide(c, "GET", f"/f/{i}").text
        b.c("en la ficha: etiqueta, frase y botón", "<span class='badge danger'>Rebotado</span>" in t and f"No ha llegado a {mal}: esa dirección no existe." in limpio(t) and f"redactar?corregir={m['id']}'" in t, limpio(t)[-900:])
        b.c("y está arriba, antes que los presupuestos", 0 < t.find("<span class='badge danger'>Rebotado</span>") < t.find("<div class=grid>"))

        # ── corregir ──
        r = pide(c, "GET", f"/buzon/redactar?corregir={m['id']}")
        d = campos(r.text)
        b.c("«Corregir y reenviar»: mismo asunto, texto y adjunto, solo para quien ha fallado", d["para"] == f"Pepe <{mal}>" and not d["cc"] and not d["cco"] and d["asunto"] == "ZXC reenvío" and "Firma ZX" in d["html"] and d["html"].count("Firma ZX") == 1 and d["_marcados"] == [0] and "oferta.pdf" in r.text, d)
        b.c("con el cursor en la dirección y el motivo debajo", d["_foco"] == [("para", mal)] and f"A {mal} no le ha llegado: esa dirección no existe." in d["_notas"]["para"], (d["_foco"], d["_notas"]))
        b.igual("se ofrece guardar la buena en su ficha, sin marcar", (d["_ficha"], "name=ficha value=%d checked" % i in r.text), ([str(i)], False))
        v = campos(pulsa(c, d, para="pepe@", ficha=i)[1])
        b.c("si se vuelve a escribir mal, nada se pierde: ni el adjunto ni la casilla", v["para"] == "pepe@" and v["_adjuntos"] == ["oferta.pdf"] and v["_ficha"] == [str(i)] and "Falta el dominio" in v["_notas"]["para"], v)
        st, t, donde = pulsa(c, v, para="pepe.ruiz@cliente-re.example", ficha=i)
        b.c("al enviarlo dice que la ficha ya tiene la buena", "La ficha de Pepe Re ya tiene pepe.ruiz@cliente-re.example" in limpio(t), limpio(t)[:500])
        b.c("sale solo a quien no le había llegado, con su adjunto", hasta(c, int(v["b"]), "Enviado", 20) and (lambda e: [x["a"] for x in e["to"]] == ["pepe.ruiz@cliente-re.example"] and not e.get("cc") and [a["name"] for a in e["atts"]] == ["oferta.pdf"])(salidos(c, "ZXC reenvío")[-1]) and len(salidos(c, "ZXC reenvío")) == 2)
        b.c("la ficha tiene la dirección nueva y su historial lo cuenta", next(x for x in almacen(c)["cab"]["contacts"] if x["id"] == i)["email"] == "pepe.ruiz@cliente-re.example")
        s = salida(c, B)
        b.c("el primero ya no pide nada: consta que se ha vuelto a enviar", "Rebotado, reenviado" in s and "Ya se ha vuelto a enviar" in s and "Corregir y reenviar" not in s, s)
        b.c("la ficha ya no dice nada en rojo", "badge danger'>Rebotado" not in pide(c, "GET", f"/f/{i}").text)
        b.c("al volver a escribir a la buena, ningún aviso", not guarda(c, c=H, para="pepe.ruiz@cliente-re.example", asunto="x")[1]["notas"]["para"])

        # ── quién puede ──
        st = {w: pide(c, "GET", f"/buzon/redactar?corregir={m['id']}", who=w).status for w in ("ana", "fede", "laura")}
        b.c("quien no ve ese enviado no lo abre por aquí", st["laura"] in (403, 404) and st["ana"] == 200, st)
        st, j = guarda(c, "laura", c=H, corrige=m["id"], fw=0, para="marta@cliente1.example", asunto="ZXC colado")
        b.c("ni se lleva sus adjuntos", st in (403, 404), (st, j))
    finally:
        c.close()


def varios(b):
    """Han rebotado tres: cada reenvío arregla lo de quien va en él, y nadie lo recibe dos veces sin que se pregunte."""
    c = base()
    try:
        H, bien = c.ids[HOLA], f"luis@{EXT}"
        malos = [f"{x}@cliente-tres.example" for x in ("pepe", "rosa", "juan")]
        i = ficha(c, "Rosa Tres", malos[1], "ana")
        o = envia(c, H, ", ".join(malos + [bien]), "ZXV tres", html=TEXTO)
        time.sleep(0.4)
        mid = c.enviados()[-1]["mid"]
        for a in malos:
            c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", a, mid)})
        c.sincronizar(H)
        b.c("rebotan los tres", espera(lambda: len(devueltos(c, "ZXV tres")) == 3, 30, 0.5))
        m = next(x["id"] for x in almacen(c)["msgs"] if x["subject"] == "ZXV tres" and x["flags"] & 128)
        inicio = lambda: limpio(pide(c, "GET", "").text)
        quedan = lambda: [r["a"] for x in almacen(c)["msgs"] if x["id"] == m for r in x["returns"] if r["fate"] == "rebotado" and not r.get("again")]
        van = lambda: [x["a"] for x in salidos(c, "ZXV tres")[-1]["to"]]
        rosa = lambda: f"redactar?corregir={m}'" in pide(c, "GET", f"/f/{i}").text
        vieja = abre(c, f"corregir={m}")
        b.igual("al corregir van los tres", vieja["para"], ", ".join(malos))

        # ── solo a uno, corregido ──
        v = campos(pide(c, "GET", f"/buzon/redactar?corregir={m}").text)
        st, _, donde = pulsa(c, v, para="pepe.bien@cliente-tres.example")
        b.c("se quitan dos y se corrige uno: sale", "hecho=" in donde and espera(lambda: van() == ["pepe.bien@cliente-tres.example"], 20, 0.5), donde)
        b.igual("solo se da por arreglado ese", espera(lambda: quedan() == malos[1:] and quedan(), 10, 0.5), malos[1:])
        s = salida(c, o["id"])
        b.c("el aviso y el botón siguen para los demás", "Corregir y reenviar" in s and f"No ha llegado a {malos[1]} ni a {malos[2]}" in inicio() and rosa(), (s, inicio()[:500]))
        b.igual("y al abrirlo otra vez, solo van ellos", abre(c, f"corregir={m}")["para"], ", ".join(malos[1:]))

        # ── con otro en marcha ──
        d = abre(c, f"corregir={m}")
        st, t, donde = pulsa(c, d, "programar", para=malos[1], cuando=a_la_hora(60 * 24))
        w = campos(t)
        b.c("a la que se sabe que no existe se pregunta antes, una vez y con su motivo", "hecho=" not in donde and f"A {malos[1]} no le llegó el último correo porque esa dirección no existe. ¿Seguro que quieres enviarlo ahí?" in w["_arriba"] and "vuelve a pulsar «Programar envío»" in w["_arriba"] and w["para"] == malos[1] and w["visto"].split() == [malos[1]], (donde, w["_arriba"], w["visto"]))
        st, t, donde = pulsa(c, w, "programar")
        P = int(re.search(r"hecho=(\d+)", donde)[1])
        s, r = salida(c, o["id"]), pide(c, "GET", f"/buzon/redactar?corregir={m}")
        b.c("con uno programado, en vez del botón se dice, con su enlace", "Ya hay un reenvío en marcha" in s and "Corregir y reenviar" not in s and f"/crm/buzon/salida#s{P}" in pide(c, "GET", "/buzon/salida").text, s)
        b.c("también en la ficha y al abrirlo por su dirección", "Ya hay un reenvío en marcha" in pide(c, "GET", f"/f/{i}").text and "Ya hay un reenvío en marcha" in r.text and "<form class=compose" not in r.text)
        n = len(salidos(c, "ZXV tres"))
        # La otra pestaña, abierta antes.
        st, t, _ = pulsa(c, vieja)
        w = campos(t)
        b.c("desde otra pestaña no sale a la primera: se pregunta, y lo escrito sigue", "Ya hay un reenvío de este correo en marcha" in w["_arriba"] and "¿Seguro que quieres enviarlo ahí?" in w["_arriba"] and "Si está bien así, vuelve a pulsar «Enviar»" in w["_arriba"] and w["para"] == ", ".join(malos) and len(salidos(c, "ZXV tres")) == n, w["_arriba"])
        pide(c, "POST", f"/buzon/salida/{w['b']}", dict(op="descartar"))
        pide(c, "POST", f"/buzon/salida/{P}", dict(op="cancelar"))
        b.c("cancelado, vuelve el botón", "Corregir y reenviar" in salida(c, o["id"]))

        # ── a los que quedan ──
        st, t, donde = pulsa(c, abre(c, f"corregir={m}"))
        w = campos(t)
        b.c("a dos que no existen se pregunta con una sola frase", "hecho=" not in donde and w["_arriba"].count("¿Seguro que quieres enviarlo ahí?") == 1 and f"A {malos[1]} y {malos[2]} no les llegó el último correo porque esas direcciones no existen" in w["_arriba"], (donde, w["_arriba"]))
        b.c("y con «Enviar» otra vez, salen", "hecho=" in pulsa(c, w)[2])
        b.c("reenviado a los demás, no queda nadie", espera(lambda: quedan() == [], 20, 0.5) and "No ha llegado a" not in inicio() and not rosa(), (quedan(), rosa(), re.findall(r".{60}No ha llegado a.{80}", inicio())))
        d = abre(c, f"corregir={m}")
        b.c("si aun así se abre, no propone a nadie y dice por qué", d["para"] == "" and "ya no tiene a nadie por arreglar" in d["_arriba"], (d["para"], d["_arriba"]))
        n = len(salidos(c, "ZXV tres"))
        st, j = manda(c, c=H, corrige=m, para=malos[1], asunto="ZXV tres")
        b.c("y al enviarlo pide confirmación", st == 422 and "ya no tiene a nadie por arreglar" in j["error"] and j["visto"], (st, j))
        time.sleep(3)
        b.igual("sin ella no sale", len(salidos(c, "ZXV tres")), n)
        st, j = manda(c, b=j["id"], c=H, para=malos[1], asunto="ZXV tres", visto=j["visto"])
        b.c("con ella, sí", st == 200 and espera(lambda: len(salidos(c, "ZXV tres")) == n + 1, 15, 0.5), (st, j))

        # ── lo que no se sabe si salió ──
        envia(c, H, "duda@cliente-tres.example", "ZXV duda")
        time.sleep(0.4)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", "duda@cliente-tres.example", c.enviados()[-1]["mid"])})
        c.sincronizar(H)
        espera(lambda: devueltos(c, "ZXV duda"), 25, 0.5)
        m = next(x["id"] for x in almacen(c)["msgs"] if x["subject"] == "ZXV duda" and x["flags"] & 128)
        fallo(c, HOLA, "send_unknown", ["send"])
        donde = pulsa(c, abre(c, f"corregir={m}"), para="duda.bien@cliente-tres.example")[2]
        D = int(re.search(r"hecho=(\d+)", donde)[1])
        b.c("por comprobar, tampoco se ofrece otro", hasta(c, D, "Pendiente de comprobación", 20) and "Ya hay un reenvío en marcha" in pide(c, "GET", f"/buzon/redactar?corregir={m}").text, salida(c, D))
        pide(c, "POST", f"/buzon/salida/{D}", dict(op="enviado"))
        b.igual("si la persona dice que sí salió, el primero queda arreglado", quedan(), [])

        # ── «Ver como» no enseña lo que es de otra persona ──
        A, suyo = c.ids[CARLOS_], "suyo@cliente-tres.example"
        f = ficha(c, "Suyo", suyo, "carlos")
        c.sincronizar(A, who=login("carlos"))
        envia(c, A, suyo, "ZXV asunto privado", "carlos")
        c.ctl("deliver", account=CARLOS_, message={"raw": aviso("google", suyo, c.enviados()[-1]["mid"])})
        c.sincronizar(A, who=login("carlos"))
        espera(lambda: devueltos(c, "ZXV asunto privado"), 25, 0.5)
        t = pide(c, "GET", f"/f/{f}", who="carlos").text
        b.c("a quien lo escribió desde su buzón personal, la ficha se lo dice", "ZXV asunto privado" in t and f"No ha llegado a {suyo}" in t, limpio(t)[:600])
        r = c.req("GET", f"/f/{f}", cookie=c.sessions[OWNER] + f"; pul_vista=u{c.datos['usuarios']['carlos']['id']}")
        b.c("quien mira con sus ojos ve la ficha, y nada de ese correo", r.status == 200 and "Vista previa · ves el CRM" in r.text and suyo in r.text and not any(x in limpio(r.text) for x in ("ZXV asunto privado", "No ha llegado a", "no llegó")), limpio(r.text)[:900])
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 7 · que se entere quien lo envió
def avisos(b):
    c = base()
    try:
        H = c.ids[HOLA]
        yo = "avisos@empresa-propia.example"
        A = c.conectar(yo, "otro", elegir={"nombre": "IMAP"}, **PROPIO)
        inicio = lambda w="ana": limpio(pide(c, "GET", "", who=w).text)
        globo = lambda w="ana": int((re.search(r"<a href='/crm/buzon'[^>]*>(?:(?!</a>).)*<b class=count[^>]*>(\d+)</b></a>", pide(c, "GET", "/agenda", who=w).text) or [0, 0])[1])
        mal = "pepe@cliente-av.example"
        ficha(c, "Pepe Av", mal, "carlos")
        antes = {w: globo(w) for w in ("ana", "carlos", "laura")}
        # Lo escribe Carlos, desde el buzón compartido.
        envia(c, H, mal, "ZXC de Carlos", "carlos")
        time.sleep(0.4)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", mal, c.enviados()[-1]["mid"])})
        c.sincronizar(H)
        b.c("rebota", espera(lambda: devueltos(c, "ZXC de Carlos"), 25, 0.5))
        frase = f"No ha llegado a {mal}: esa dirección no existe"
        b.c("a quien lo envió se le dice en Inicio", frase in inicio("carlos") and "ZXC de Carlos" in inicio("carlos"), inicio("carlos")[:900])
        b.c("y solo a él", frase not in inicio("ana") and frase not in inicio("laura"))
        b.c("y en el contador de la bandeja, contado una vez", globo("carlos") == antes["carlos"] + 1, (antes, globo("carlos")))
        b.igual("el de Laura no se mueve", globo("laura"), antes["laura"])
        t = pide(c, "GET", "/buzon", who="carlos").text
        b.c("la bandeja le lleva a lo que tiene por arreglar", "/crm/buzon/salida?e=problemas" in t and "Con problemas" in t)
        t = pide(c, "GET", "/buzon/salida?e=problemas", who="carlos").text
        b.c("con su botón", frase in limpio(t) and "Abrir y corregir" in t, limpio(t)[-400:])
        url = html.unescape(re.search(r"<a class='row hot' href='/crm([^']+)'", pide(c, "GET", "", who="carlos").text)[1])
        r = pide(c, "GET", url, who="carlos", hilos=True)
        b.c("el aviso de Inicio abre el correo, con el botón a la vista", r.status == 200 and "Corregir y reenviar" in r.text, url)
        b.c("abierto, deja de contar; en Inicio sigue hasta que se arregle", globo("carlos") <= antes["carlos"] + 1 and frase in inicio("carlos"), globo("carlos"))
        clave = html.unescape(re.search(r"name=clave value='(\w+)'", r.text)[1])
        pide(c, "POST", "/buzon/devueltos", dict(clave=clave, volver="/crm/buzon"), who="laura")
        b.c("nadie lo quita por otro", frase in inicio("carlos"))
        r = pide(c, "POST", "/buzon/devueltos", dict(clave=clave, volver="//malo.example"), who="carlos")
        b.c("«Ya lo sé» lo quita de Inicio y no saca de la bandeja", frase not in inicio("carlos") and r.headers["location"] == "/crm/buzon", r.headers["location"])
        # A una ficha suya, desde un buzón que Laura no puede leer: lo encuentra en su bandeja de salida.
        i, nerea = ficha(c, "Nerea Av", "nerea@cliente-av.example", "laura"), "nerea@cliente-av.example"
        o = envia(c, H, nerea, "ZXC de Laura", "laura", ct=i) or {}
        b.igual("Laura escribe a su ficha", o.get("state"), "enviado")
        time.sleep(0.4)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", nerea, c.enviados()[-1]["mid"])})
        c.sincronizar(H)
        suya = lambda: re.search(rf"<a class='row hot' href='/crm/buzon/salida#s{o.get('id')}'.*?No ha llegado a {nerea}: esa dirección no existe", pide(c, "GET", "", who="laura").text, re.S)
        b.c("también se le dice en Inicio, y el enlace lleva a su envío", espera(suya, 25, 0.5), inicio("laura")[:600])
        # La dirección sola sí puede salir: es la de una ficha nueva.
        b.igual("y a nadie más", [w for w in ("ana", "carlos") if "No ha llegado a " + nerea in inicio(w)], [])
        b.c("en la ficha lo ve arriba", "Rebotado No ha llegado a " + nerea in limpio(pide(c, "GET", f"/f/{i}", who="laura").text).split("Presupuestos 0")[0], limpio(pide(c, "GET", f"/f/{i}", who="laura").text)[:900])
        c.post("/guardar", dict(op="editar", id=i, name="Nerea Av", email="nerea.bien@cliente-av.example"))
        b.c("corregida la ficha sigue ahí: el correo no le ha llegado", suya())
        clave = html.unescape(re.search(r"name=clave value='(\w+)'", pide(c, "GET", "/buzon/salida?e=problemas", who="laura").text)[1])
        pide(c, "POST", "/buzon/devueltos", dict(clave=clave, volver="/crm/buzon/salida"), who="laura")
        b.c("hasta que dice «Ya lo sé»", not suya())
        # Rechazado al enviarlo: no hay aviso en la bandeja, y nadie estaba mirando.
        c.ctlb("fail", fallo="smtp", fase="rcpt", codigo=550, email=yo, destino="nada@cliente-av.example", texto="5.1.1 User unknown")
        n = globo()
        o = envia(c, A, f"nada@cliente-av.example, luis@{EXT}", "ZXC rechazado")
        c.ctlb("fail", fallo="")
        t, arriba = inicio(), lambda: "<a class='reviewlink bad'" in pide(c, "GET", "").text.split("<div class=command>")[0]
        b.c("en el centro de mando va arriba del todo mientras no lo haya abierto", arriba())
        b.c("rechazado al enviar: también se dice en Inicio y en el contador", "No se ha enviado. nada@cliente-av.example: la dirección no existe" in t and "No ha llegado a nada@" not in t and globo() == n + 1, (n, globo()))
        for x in (f"?hecho={o['id']}", "?sola=1"):
            pide(c, "GET", "/buzon/salida" + x)
        b.c("pasar por la salida al enviar otro no lo da por visto", arriba() and globo() == n + 1)
        s = salida(c, o["id"])
        b.c("en la salida: «No enviado», que no ha salido para nadie y el botón", s.startswith("ZXC rechazado No enviado Para:") and "no ha salido para nadie" in s and "Corregir y reenviar" in s, s)
        b.c("abierto, baja a «Requiere atención»", not arriba() and "nada@cliente-av.example" in inicio())
        d = abre(c, f"b={o['id']}")
        b.c("al corregirlo, el cursor va a la que falló", d["_foco"] == [("para", "nada@cliente-av.example")] and "A nada@cliente-av.example no le ha llegado: esa dirección no existe." in d["_notas"]["para"], (d["_foco"], d["_notas"]))
        pulsa(c, d, para=f"luis@{EXT}")
        b.c("corregido, desaparece solo", espera(lambda: "nada@cliente-av.example" not in inicio(), 10) and hasta(c, o["id"], "Enviado", 20) and globo() == n, globo())
        # En el móvil, el mismo aviso genérico de siempre.
        movil = lambda: c.req("POST", "/ajustes/iphone", json.dumps({"op": "save", "topics": [False, True, False], "sub": {"endpoint": "https://web.push.apple.com/ficticio", "keys": {"auth": base64.urlsafe_b64encode(b"a" * 16).rstrip(b"=").decode(), "p256dh": base64.urlsafe_b64encode(b"\4" + b"b" * 64).rstrip(b"=").decode()}}}).encode(), "application/json")
        pide(c, "POST", "/buzon/preferencias", [("op", "avisos"), ("aviso", "devueltos")])
        b.igual("solo quiere saber de lo que no llega; se activa el móvil", movil().status, 200)
        recibido = escucha(c.dir + "/push.sock")
        c.ctlb("fail", fallo="smtp", fase="rcpt", codigo=550, email=yo, destino="movil@cliente-av.example", texto="5.1.1 User unknown")
        entrega(c, HOLA, "ZXC correo corriente")
        c.sincronizar(H)
        envia(c, A, "movil@cliente-av.example", "ZXC al móvil")
        c.ctlb("fail", fallo="")
        b.c("llega un aviso al móvil", espera(lambda: recibido, 110, 1), recibido)
        b.c("sin decir a quién ni qué", recibido and recibido[0][1] == "mail" and not any(x in json.dumps(recibido) for x in ("movil@", "ZXC", "cliente-av")), recibido)
        # La copia de seguridad lo lleva.
        a = almacen(c)
        b.c("lo que está por arreglar va en la copia de seguridad", [k for k in a["metas"] if k.startswith("fallo:" + OWNER)], list(a["metas"]))
        n2 = Inte()
        r = subprocess.run([n2.exe, "restore"], input=a["crudo"], cwd=n2.dir, env=n2.env(), capture_output=True, timeout=300)
        try:
            n2.start()
            n2.enroll(OWNER)
            t = limpio(n2.get("").text)
            b.c("y al restaurarla sigue en Inicio", r.returncode == 0 and "No se ha enviado. movil@cliente-av.example: la dirección no existe" in t, (r.stderr[-200:], t[:600]))
        finally:
            n2.close()
    finally:
        c.close()


def escucha(ruta):
    """Un operario de avisos al móvil de mentira: apunta lo que se le pide y dice que ha salido."""
    lista = []
    pathlib.Path(ruta).unlink(missing_ok=True)
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.bind(ruta)
    s.listen(8)

    def atiende():
        while True:
            x, _ = s.accept()
            datos = b""
            while trozo := x.recv(65536):
                datos += trozo
            lista.append(json.loads(datos))
            x.sendall(b"201")
            x.close()
    threading.Thread(target=atiende, daemon=True).start()
    return lista


# ═════════════════════════════════════════════════════════════ 8 · solo tarda, o lo cuenta quien no debe
def matices(b):
    c = base()
    try:
        G, H = c.ids[ANA], c.ids[HOLA]
        inicio = lambda: limpio(pide(c, "GET", "").text)
        para = "lento@cliente-lento.example"
        i = ficha(c, "Lento", para, "ana")
        envia(c, G, para, "ZXC tarda", ct=i)
        mid = c.enviados()[-1]["mid"]
        cuando = time.strftime("%a, %d %b %Y %H:%M:%S +0000", time.gmtime(time.time() + 3 * 86400)).encode()
        raw = base64.b64decode(aviso("postfix_retraso", para, mid)).replace(b"Sun, 27 Dec 2026 10:12:12 +0100 (CET)", cuando)
        c.ctl("deliver", account=ANA, message={"raw": base64.b64encode(raw).decode(), "hace": 60})
        c.sincronizar(G)
        b.c("tarda", espera(lambda: devueltos(c, "ZXC tarda"), 20, 0.5))
        o = next(x for x in almacen(c)["outs"] if x["subject"] == "ZXC tarda")
        s = salida(c, o["id"])
        b.c("en la salida: «Retrasado», que no hay que hacer nada, y ningún botón de corregir", s.startswith("ZXC tarda Retrasado") and f"Tarda en llegar a {para}. Su servidor lo sigue intentando: no tienes que hacer nada." in s and "Corregir" not in s, s)
        lista = pide(c, "GET", f"/buzon/lista?v=enviados&c={G}").text
        b.c("en la lista, en ámbar", "<i class='mtag warn'>Retrasado</i>" in lista)
        t = pide(c, "GET", f"/f/{i}").text
        b.c("en la ficha, también", "<span class='badge warn'>Retrasado</span>" in t and f"Tarda en llegar a {para}." in limpio(t))
        b.c("en Inicio no se molesta", "Tarda en llegar" not in inicio() and "No ha llegado" not in inicio())
        entrada = limpio(pide(c, "GET", f"/buzon/lista?v=entrada&c={G}").text)
        b.c("y el aviso de la bandeja se entiende", f"Correo retrasado" in entrada and f"Tarda en llegar a {para}" in entrada, entrada[:500])
        # Un aviso falso no pinta nada.
        envia(c, H, "real@cliente-real.example", "ZXC de verdad")
        time.sleep(0.4)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("postfix", "real@cliente-real.example", "inventado@pulsepyme.crm")})
        c.sincronizar(H)
        time.sleep(6)
        b.c("un aviso que no cuadra se queda como un correo más, y no se avisa a nadie", "Correo rebotado" not in pide(c, "GET", f"/buzon/lista?v=entrada&c={H}").text and "real@cliente-real.example" not in inicio() and "Rebotado" not in pide(c, "GET", f"/buzon/lista?v=enviados&c={H}").text)
        # Lo que escribe el servidor y el nombre del destinatario salen escapados.
        st, _ = manda(c, c=H, para='"<b>Eva" <eva@cliente-real.example>', asunto="ZXC <i>raro</i>", html=TEXTO)
        espera(lambda: salidos(c, "ZXC <i>raro</i>"), 15)
        time.sleep(0.4)
        raw = base64.b64decode(aviso("exchange", "eva@cliente-real.example", c.enviados()[-1]["mid"])).replace(b"RecipientNotFound", b"<img src=x onerror=alert(1)>")
        c.ctl("deliver", account=HOLA, message={"raw": base64.b64encode(raw).decode()})
        c.sincronizar(H)
        b.c("rebota también", espera(lambda: devueltos(c, "ZXC <i>raro</i>"), 20, 0.5))
        paginas = [pide(c, "GET", x).text for x in ("", "/buzon/salida", "/buzon/salida?e=problemas", f"/buzon/lista?v=entrada&c={H}", f"/buzon/lista?v=enviados&c={H}")]
        m = next(x for x in almacen(c)["msgs"] if x["subject"] == "ZXC <i>raro</i>" and x["flags"] & 128)
        paginas += [pide(c, "GET", f"/buzon/m/{m['id']}?parcial=1").text, pide(c, "GET", f"/buzon/redactar?corregir={m['id']}").text]
        b.c("nada de lo que viene de fuera se pinta sin escapar", all("<i>raro" not in x and "<img src=x" not in x and "<b>Eva" not in x for x in paginas), [k for k, x in enumerate(paginas) if "<i>raro" in x or "<img src=x" in x or "<b>Eva" in x])
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 9 · descartar
def descarta(b):
    """«Descartar» desde el redactor, sin JavaScript: su formulario va aparte y no arrastra lo escrito."""
    c = base()
    try:
        H = c.ids[HOLA]
        t = pide(c, "GET", f"/buzon/redactar?c={H}").text
        b.c("un correo sin guardar no tiene nada que descartar: se cancela", ">Descartar<" not in t and re.search(r"<a class='btn ghost' href='/crm/buzon' data-salir>Cancelar</a>", t) is not None)
        B = campos(pulsa(c, abre(c, f"c={H}"), "guardar", para=f"luis@{EXT}", asunto="ZXC a la basura", html=TEXTO)[1])["b"]
        t = pide(c, "GET", f"/buzon/redactar?b={B}").text
        aparte = re.search(rf"<form method=post action='/crm(/buzon/salida/{B})' id=cdescarta></form>", t)
        dentro = t[t.find("<form class=compose"):t.find("</form>", t.find("<form class=compose"))]
        b.c("con borrador, el botón es de un formulario aparte y vacío", aparte and re.search(r"<button class=ghost name=op value=descartar form=cdescarta>Descartar</button>", dentro) is not None and "id=cdescarta" not in dentro, re.findall(r"<[^>]*descarta[^>]*>", t))
        r = pide(c, "POST", aparte[1], dict(op="descartar"), who="laura")
        b.c("otra persona no lo descarta", r.status in (403, 404) and salida(c, int(B)), r.status)
        st, t, donde = navega(c, "POST", aparte[1], dict(op="descartar"))
        b.c("al pulsarlo se borra, se dice y se vuelve a la bandeja de salida", st == 303 and donde.startswith("/buzon/salida") and "Descartado" in limpio(t) and "ZXC a la basura" not in t and not any(o["subject"] == "ZXC a la basura" for o in almacen(c)["outs"]), (st, donde))
        r = pide(c, "GET", f"/buzon/redactar?b={B}")
        b.c("y ya no se abre", r.status == 404 or "<form class=compose" not in r.text, r.status)
        b.igual("no ha salido nada", len(salidos(c, "ZXC a la basura")), 0)
    finally:
        c.close()


# ═════════════════════════════════════════════════════════════ 10 · lo que ve la persona
def navegador(b):
    """Chromium, con y sin JavaScript, sobre la misma empresa ficticia."""
    c = base()
    try:
        H = c.ids[HOLA]
        mal = "pepe@cliente-nav.example"
        i = ficha(c, "Pepe Nav", mal, "carlos")
        envia(c, H, f"Pepe <{mal}>, luis@{EXT}", "Presupuesto de la web", ct=i, html=TEXTO)
        time.sleep(0.4)
        c.ctl("deliver", account=HOLA, message={"raw": aviso("exchange", mal, c.enviados()[-1]["mid"])})
        c.sincronizar(H)
        assert espera(lambda: devueltos(c, "Presupuesto de la web"), 25, 0.5)
        m = next(x["id"] for x in almacen(c)["msgs"] if x["subject"] == "Presupuesto de la web" and x["flags"] & 128)
        pathlib.Path(c.dir, "demo.json").write_text(json.dumps(dict(c.datos, cuentas=c.ids, sesiones=c.sessions, hola=H, enviado=m, ficha=i)))
        env = dict(os.environ, DIR=c.dir, NODE_PATH=os.environ.get("NODE_PATH", ""))
        r = subprocess.run(["node", str(AQUI / "redactor.cjs")], env=env, capture_output=True, text=True, timeout=420)
        for linea in r.stdout.splitlines():
            print("     ", linea)
        for estado, nombre, detalle in re.findall(r"^(BIEN|MAL) ([^|\n]+)\|?(.*)$", r.stdout, re.M):
            b.c(nombre.strip(), estado == "BIEN", detalle)
        b.c("la prueba del navegador termina", r.returncode == 0, r.stderr[-900:])
        espera(lambda: salidos(c, "ZXN sin JS"), 15)
        b.igual("y solo ha salido lo que se ha enviado de verdad", sorted(e["subject"] for e in c.enviados() if e["subject"].startswith("ZXN")), ["ZXN con JS", "ZXN de Ana", "ZXN sin JS", "ZXN sin conexión"])
        b.igual("a Carlos no le ha quedado nada", [o["subject"] for o in almacen(c)["outs"] if o["author"] == login("carlos") and o["subject"].startswith("ZXN")], [])
        b.c("lo reenviado va solo a la dirección corregida", [x["a"] for x in salidos(c, "Presupuesto de la web")[-1]["to"]] == ["pepe.bien@cliente-nav.example"], salidos(c, "Presupuesto de la web")[-1]["to"])
    finally:
        c.close()


BLOQUES = [direcciones, erratas, adjuntos_grandes, puerta, otra_persona, fichas, reenvio, varios, avisos, matices, descarta, navegador]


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
    print(f"{'CORRECTO' if not mal else 'FALLOS'}: {bien} comprobaciones correctas, {mal} fallidas · {time.time() - t0:.0f} s")
    return 1 if mal else 0


if __name__ == "__main__":
    sys.exit(main())
