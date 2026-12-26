"""Constructor de conversaciones y mensajes ficticios para el simulador de correo.

Un `Mundo` reúne mensajes «abstractos» (quién escribe a quién, cuándo y qué) y los proyecta
sobre cada buzón simulado: lo que una cuenta envía cae en sus enviados y lo que recibe, en
su bandeja de entrada, con las mismas cabeceras Message-ID / In-Reply-To / References en
todos los buzones implicados. Las fechas son relativas al instante `ahora`.
"""
import hashlib, html, random, time

D = "demo.example"
EMPRESA = "Estudio Demo"
DIRECCION = "Calle de la Prueba 1, 28001 Madrid"
WEB = "https://www.demo.example"

DIAS = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"]
MESES = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"]
DIAS_L = ["lunes", "martes", "miércoles", "jueves", "viernes", "sábado", "domingo"]
MESES_L = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"]

AVISO_LEGAL = ("AVISO LEGAL: Este mensaje y sus archivos adjuntos van dirigidos exclusivamente a su destinatario y pueden contener "
               "información confidencial sometida a secreto profesional. Si lo ha recibido por error, le rogamos que nos lo comunique "
               "por esta misma vía y lo elimine. De acuerdo con el Reglamento (UE) 2016/679 (RGPD), le informamos de que sus datos "
               "se tratan para gestionar la relación profesional y puede ejercer sus derechos de acceso, rectificación, supresión, "
               "oposición, limitación y portabilidad escribiendo a {correo}.")


def persona(n, a, cargo="", empresa="", tel="", direccion="", web="", legal=False, estilo="gmail", firma=None, sep=False):
    """Remitente con su firma. `estilo`: gmail (cita con >) u outlook («Mensaje original»)."""
    if firma is None:
        l = [n]
        if cargo or empresa:
            l.append(" · ".join(x for x in (cargo, empresa) if x))
        if tel or a:
            l.append(" · ".join(x for x in (("Tel. " + tel) if tel else "", a) if x))
        if direccion or web:
            l.append(" · ".join(x for x in (direccion, web) if x))
        firma = "\n".join(l)
    if legal:
        firma += "\n\n" + AVISO_LEGAL.format(correo=a)
    return {"n": n, "a": a, "firma": firma, "estilo": estilo, "corto": n.split()[0] if n else "", "sep": sep}


def como(buzon, quien, nombre=None):
    """`quien` escribe desde el buzón compartido `buzon` (dirección) con su propia firma."""
    return dict(quien, a=buzon, n=nombre or EMPRESA, firma=quien["firma"].replace(quien["a"], buzon))


def fecha_corta(t):
    """«lun, 14 dic 2026 a las 10:32»"""
    l = time.localtime(t)
    return f"{DIAS[l.tm_wday]}, {l.tm_mday} {MESES[l.tm_mon - 1]} {l.tm_year} a las {l.tm_hour}:{l.tm_min:02d}"


def fecha_larga(t):
    """«lunes, 14 de diciembre de 2026 10:32»"""
    l = time.localtime(t)
    return f"{DIAS_L[l.tm_wday]}, {l.tm_mday} de {MESES_L[l.tm_mon - 1]} de {l.tm_year} {l.tm_hour}:{l.tm_min:02d}"


def dia_texto(t, con_anio=False):
    """«14 de diciembre»"""
    l = time.localtime(t)
    return f"{l.tm_mday} de {MESES_L[l.tm_mon - 1]}" + (f" de {l.tm_year}" if con_anio else "")


def dia_semana(t):
    return DIAS_L[time.localtime(t).tm_wday]


def _e(s):
    return html.escape(s, quote=False)


def parrafos_html(texto, clase=""):
    """Texto plano → párrafos HTML (listas con «- », enlaces sin convertir)."""
    out = []
    for bloque in texto.strip().split("\n\n"):
        lineas = bloque.split("\n")
        if all(l.startswith("- ") for l in lineas):
            out.append("<ul>" + "".join(f"<li>{_e(l[2:])}</li>" for l in lineas) + "</ul>")
        else:
            out.append(f"<p{clase}>" + "<br>".join(_e(l) for l in lineas) + "</p>")
    return "".join(out)


def firma_html(firma):
    partes = firma.split("\n\n", 1)
    lineas = partes[0].split("\n")
    h = f'<div style="margin-top:14px;font-family:Arial,Helvetica,sans-serif;font-size:13px;line-height:18px;color:#555"><b style="color:#222">{_e(lineas[0])}</b>'
    h += "".join("<br>" + _e(l) for l in lineas[1:]) + "</div>"
    if len(partes) > 1:
        h += f'<p style="margin-top:12px;font-family:Arial,Helvetica,sans-serif;font-size:10px;line-height:14px;color:#999">{_e(partes[1])}</p>'
    return h


def documento(cuerpo):
    return '<html><head><meta http-equiv="Content-Type" content="text/html; charset=utf-8"></head><body>' + cuerpo + "</body></html>"


def dirs(lista):
    return [{"n": p.get("n", ""), "a": p["a"]} for p in lista]


class Mundo:
    def __init__(self, ahora, semilla=2026):
        self.ahora = int(ahora)
        self.rng = random.Random(semilla)
        self.semilla = semilla
        self.mensajes = []
        self._n = 0
        l = time.localtime(self.ahora)
        self.medianoche = int(time.mktime((l.tm_year, l.tm_mon, l.tm_mday, 0, 0, 0, 0, 0, -1)))

    # ------------------------------------------------------------- fechas
    def cuando(self, spec):
        """«45m», «5h», «3d 10:32» (hace tres días a las 10:32) o un número de segundos atrás."""
        if isinstance(spec, (int, float)):
            return int(self.ahora - spec)
        spec = spec.strip()
        if spec.endswith("m") and " " not in spec:
            return self.ahora - int(spec[:-1]) * 60
        if spec.endswith("h") and " " not in spec:
            return self.ahora - int(float(spec[:-1]) * 3600)
        d, _, hm = spec.partition(" ")
        dias = int(d.rstrip("d"))
        h, mi = (hm or "10:00").split(":")
        t = self.medianoche - dias * 86400 + int(h) * 3600 + int(mi) * 60
        if dias >= 3:
            dia = time.localtime(t).tm_wday
            if dia >= 5:                      # fin de semana → viernes anterior
                t -= (dia - 4) * 86400
        if t > self.ahora - 180:              # «hoy a las 17:00» cuando aún no son las 17:00
            t = self.ahora - 180 - self.rng.randint(0, 3000)
        return int(t)

    def mid(self, direccion, pista=""):
        self._n += 1
        h = hashlib.sha1(f"{self.semilla}|{pista}|{self._n}|{direccion}".encode()).hexdigest()
        dom = direccion.split("@")[-1]
        formas = [f"{h[:8]}-{h[8:12]}-{h[12:16]}-{h[16:20]}-{h[20:32]}@{dom}", f"CA{h[:38].upper()}@mail.{dom}", f"{h[:24]}.{self._n}@{dom}", f"{int(h[:12], 16)}.{h[12:20]}.{self._n}@smtp.{dom}"]
        return formas[int(h[-1], 16) % len(formas)]

    # ----------------------------------------------------------- mensajes
    def suelto(self, de, para, cuando, asunto, texto="", html="", **o):
        """Mensaje sin conversación. Opciones: cc, bcc, adj, noleido, destacado, carpeta, categoria,
        cabeceras, reply_to, mid, irt, refs, estado ({dirección: {carpeta, unread, starred}}), borrador."""
        m = {
            "from": {"n": de.get("n", ""), "a": de["a"]}, "to": dirs(para), "cc": dirs(o.get("cc", ())), "bcc": dirs(o.get("bcc", ())),
            "date": self.cuando(cuando), "subject": asunto, "text": texto, "html": html, "atts": list(o.get("adj", ())),
            "mid": o.get("mid") or self.mid(de["a"], asunto), "irt": o.get("irt", ""), "refs": list(o.get("refs", ())),
            "reply_to": o.get("reply_to", ""), "noleido": bool(o.get("noleido")), "destacado": bool(o.get("destacado")),
            "carpeta": o.get("carpeta", ""), "categoria": o.get("categoria", ""), "cabeceras": dict(o.get("cabeceras", {})),
            "estado": dict(o.get("estado", {})), "borrador": bool(o.get("borrador")), "hilo": o.get("hilo", ""),
        }
        m["hilo"] = m["hilo"] or m["mid"]
        self.mensajes.append(m)
        return m

    def _cab_cita(self, prev, estilo):
        nombre = prev["from"]["n"] or prev["from"]["a"]
        if estilo == "outlook":
            para = "; ".join(f"{p['n']} <{p['a']}>" if p["n"] else p["a"] for p in prev["to"])
            return ["-----Mensaje original-----", f"De: {nombre} <{prev['from']['a']}>", f"Enviado el: {fecha_larga(prev['date'])}", f"Para: {para}", f"Asunto: {prev['subject']}"]
        return [f"El {fecha_corta(prev['date'])}, {nombre} escribió:"]

    def _cita_txt(self, prev, estilo, nivel=1):
        cuerpo = prev["_propio"]
        if nivel < 3 and prev.get("_prev") and not prev.get("_sin_cita"):
            cuerpo += self._cita_txt(prev["_prev"], prev["_estilo"], nivel + 1)
        cab = self._cab_cita(prev, estilo)
        if estilo == "outlook":
            return "\n\n" + "\n".join(cab) + "\n\n" + cuerpo
        return "\n\n" + cab[0] + "\n\n" + "\n".join((">" + ("" if l.startswith(">") else " ") + l).rstrip() for l in cuerpo.split("\n"))

    def _cita_html(self, prev, estilo, nivel=1):
        dentro = prev["_propio_html"]
        if nivel < 3 and prev.get("_prev") and not prev.get("_sin_cita"):
            dentro += self._cita_html(prev["_prev"], prev["_estilo"], nivel + 1)
        cab = self._cab_cita(prev, estilo)
        if estilo == "outlook":
            campos = "<br>".join(f"<b>{_e(c.split(': ', 1)[0])}:</b> {_e(c.split(': ', 1)[1])}" for c in cab[1:])
            return ('<div style="border:none;border-top:solid #E1E1E1 1.0pt;padding:3.0pt 0cm 0cm 0cm;margin-top:14px"><p class="MsoNormal" style="font-family:Calibri,sans-serif;font-size:11pt">'
                    + campos + "</p></div>" + dentro)
        return ('<br><div class="gmail_quote"><div dir="ltr" class="gmail_attr">' + _e(cab[0]) + '<br></div><blockquote class="gmail_quote" '
                'style="margin:0px 0px 0px 0.8ex;border-left:1px solid rgb(204,204,204);padding-left:1ex">' + dentro + "</blockquote></div>")

    def hilo(self, asunto, pasos, **opc):
        """Conversación. `pasos` = [(quien, cuando, cuerpo, {opciones})].

        Opciones de paso: para, cc, adj, noleido, destacado, movil (respuesta corta desde el teléfono, solo texto),
        solo_texto, sin_cita, sin_firma, asunto, estado, carpeta. Opciones de hilo: cc, categoria, estado, carpeta.
        """
        out, prev = [], None
        clave = None
        for paso in pasos:
            quien, cuando, cuerpo = paso[:3]
            o = paso[3] if len(paso) > 3 else {}
            fecha = self.cuando(cuando)
            if prev and fecha <= prev["date"]:
                fecha = prev["date"] + self.rng.randint(6, 55) * 60
            fecha = min(fecha, self.ahora - 60)
            if prev and fecha <= prev["date"]:
                fecha = prev["date"] + 20
            if "para" in o:
                para = o["para"]
            elif prev is None:
                para = opc["para"]
            elif prev["from"]["a"] != quien["a"]:
                para = [prev["from"]] + [p for p in prev["to"] if p["a"] not in (quien["a"], prev["from"]["a"])][: 0 if not opc.get("todos") else 9]
            else:
                para = prev["to"]
            cc = o.get("cc", opc.get("cc", ()))
            cc = [c for c in cc if c["a"] != quien["a"] and c["a"] not in [p["a"] for p in para]]
            estilo = quien.get("estilo", "gmail")
            if prev is None:
                tema = asunto
            else:
                tema = o.get("asunto") or ("RE: " if estilo == "outlook" else "Re: ") + asunto
            movil = o.get("movil")
            propio = cuerpo.strip()
            if movil:
                propio += "\n\n" + (movil if isinstance(movil, str) else "Enviado desde mi iPhone")
            elif not o.get("sin_firma"):
                propio += "\n\n" + ("-- \n" if quien.get("sep") else "") + quien["firma"]
            if movil or o.get("sin_firma"):
                propio_html = f'<div dir="auto">{parrafos_html(propio)}</div>'
            elif estilo == "outlook":
                propio_html = ('<div class="WordSection1" style="font-family:Calibri,sans-serif;font-size:11pt">' + parrafos_html(cuerpo.strip(), ' class="MsoNormal"')
                               + firma_html(quien["firma"]) + "</div>")
            else:
                propio_html = '<div dir="ltr">' + parrafos_html(cuerpo.strip()) + firma_html(quien["firma"]) + "</div>"
            texto, cuerpo_html = propio, propio_html
            if prev and not o.get("sin_cita"):
                texto += self._cita_txt(prev, estilo)
                cuerpo_html += self._cita_html(prev, estilo)
            solo_texto = movil or o.get("solo_texto")
            m = self.suelto(quien, para, 0, tema, texto, "" if solo_texto else documento(cuerpo_html), cc=cc, adj=o.get("adj", ()),
                            noleido=o.get("noleido"), destacado=o.get("destacado"), carpeta=o.get("carpeta", opc.get("carpeta", "")),
                            categoria=opc.get("categoria", ""), estado=dict(opc.get("estado", {}), **o.get("estado", {})),
                            irt=prev["mid"] if prev else "", refs=(prev["refs"] + [prev["mid"]]) if prev else (), cabeceras=o.get("cabeceras", {}))
            m["date"] = fecha
            clave = clave or m["mid"]
            m["hilo"] = clave
            m.update(_propio=propio, _propio_html=propio_html, _prev=prev, _estilo=estilo, _sin_cita=bool(o.get("sin_cita")))
            out.append(m)
            prev = m
        return out

    # ---------------------------------------------------------- proyección
    def buzon(self, direccion, proveedor):
        """Mensajes de la cuenta `direccion`, ya con carpeta y estado, del más antiguo al más reciente."""
        out = []
        for m in self.mensajes:
            mia = m["from"]["a"] == direccion
            recibe = any(p["a"] == direccion for p in m["to"] + m["cc"] + m["bcc"])
            if not mia and not recibe:
                continue
            est = m["estado"].get(direccion, {})
            if mia and m["borrador"]:
                carpeta = "drafts"
            elif mia and not recibe:
                carpeta = est.get("carpeta") or "sent"
            else:
                carpeta = est.get("carpeta") or m["carpeta"] or "inbox"
            if proveedor != "google" and carpeta == "archive":
                carpeta = "inbox"            # el servidor IMAP simulado no tiene carpeta de archivo
            entrante = carpeta not in ("sent", "drafts")
            r = {k: v for k, v in m.items() if not k.startswith("_") and k not in ("estado", "noleido", "destacado", "carpeta", "borrador")}
            r.update(folder=carpeta, unread=bool(est.get("unread", m["noleido"] and entrante and not mia)), starred=bool(est.get("starred", m["destacado"])),
                     answered=False, bcc=m["bcc"] if mia else [], propio=mia)
            out.append(r)
        respondidos = {r["irt"] for r in out if r["propio"] and r["irt"] and r["folder"] == "sent"}
        for r in out:
            if not r["propio"] and r["mid"] in respondidos:
                r["answered"] = True
        out.sort(key=lambda r: (r["date"], r["mid"]))
        return out
