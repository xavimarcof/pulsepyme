"""Buzones de demostración del simulador de correo (empresa ficticia «Estudio Demo»).

Generador determinista: con la misma semilla y el mismo instante de referencia produce
exactamente los mismos mensajes, identificadores y adjuntos. Las fechas son relativas a
`ahora` (hace minutos, hoy, ayer, esta semana, semanas, meses y el año anterior).

    from datos import CUENTAS, CONTACTOS, generar
    buzones = generar(ahora=time.time(), semilla=2026)      # {dirección: [mensaje, …]}

`CONTACTOS` son los diez contactos de `tests/permisos/demo.py` (nombre, empresa, correo,
fase): quien monte la demostración debe darlos de alta en el CRM con esos mismos correos.
Muchos mensajes llegan de esas direcciones exactas; otros, de direcciones parecidas que
NO deben vincularse (ver `PARECIDOS`).
"""
import time, zlib

import gente
import hilos
import sueltos
from gente import CONTACTOS  # noqa: F401  (se exporta)
from mundo import D, Mundo, persona

SEMILLA = 2026
IMAP, GOOGLE = "imap", "google"
LECTURA = ["gmail.readonly", "gmail.send"]       # nombres cortos de los permisos de OAuth, como los da el operario
MODIFICAR = "gmail.modify"
CARPETAS = ["INBOX", "INBOX.Sent", "INBOX.Drafts", "INBOX.Trash", "INBOX.Junk"]

CUENTAS = [
    {"address": "hola@" + D, "provider": IMAP, "name": "Estudio Demo", "folders": CARPETAS, "buzon": "hola"},
    {"address": "ventas@" + D, "provider": IMAP, "name": "Ventas · Estudio Demo", "folders": [c for c in CARPETAS if c != "INBOX.Junk"], "buzon": "ventas"},
    {"address": "ana.garcia@" + D, "provider": GOOGLE, "name": "Ana García", "scopes": LECTURA, "buzon": "ana"},
    {"address": "carlos.mora@" + D, "provider": GOOGLE, "name": "Carlos Mora", "scopes": LECTURA, "buzon": "carlos"},
    {"address": "administracion@" + D, "provider": GOOGLE, "name": "Administración · Estudio Demo", "scopes": LECTURA + [MODIFICAR], "buzon": "administracion"},
]
PLANTILLAS = {c["buzon"]: c["address"] for c in CUENTAS}

# Direcciones que se parecen a las de un contacto y no deben vincularse a él.
PARECIDOS = [
    {"correo": gente.RAUL_FERRER["a"], "nombre": gente.RAUL_FERRER["n"], "se_parece_a": "marta@cliente1.example", "motivo": "mismo dominio, otra persona"},
    {"correo": gente.MARTA_OTRA["a"], "nombre": gente.MARTA_OTRA["n"], "se_parece_a": "marta@cliente1.example", "motivo": "mismo nombre, otro dominio"},
    {"correo": gente.NURIA_PUIG["a"], "nombre": gente.NURIA_PUIG["n"], "se_parece_a": "jordi@cliente2.example", "motivo": "mismo dominio, otra persona"},
    {"correo": gente.JORDI_OTRO["a"], "nombre": gente.JORDI_OTRO["n"], "se_parece_a": "jordi@cliente2.example", "motivo": "mismo nombre, otro dominio"},
    {"correo": gente.LUCIA_OTRA["a"], "nombre": gente.LUCIA_OTRA["n"], "se_parece_a": "lucia@cliente3.example", "motivo": "mismo nombre, dominio casi idéntico (cliente3.example.com)"},
    {"correo": gente.ANDRES_OTRO["a"], "nombre": gente.ANDRES_OTRO["n"], "se_parece_a": "andres@cliente4.example", "motivo": "mismo nombre, dominio parecido (cliente44)"},
    {"correo": gente.SERGIO_HIJO["a"], "nombre": gente.SERGIO_HIJO["n"], "se_parece_a": "sergio@cliente8.example", "motivo": "mismo dominio, otra persona"},
]


def _mundo(ahora, semilla):
    m = Mundo(ahora, semilla)
    hilos.sembrar(m)
    sueltos.hola(m)
    sueltos.ventas(m)
    sueltos.ana(m)
    sueltos.carlos(m)
    sueltos.admin(m)
    return m


def _renombrar(mensajes, vieja, nueva):
    """Adapta un buzón de plantilla a otra dirección (cuentas definidas con --config)."""
    if vieja == nueva:
        return mensajes
    cambia = lambda s: s.replace(vieja, nueva).replace(vieja.replace("@", "%40"), nueva.replace("@", "%40"))
    for r in mensajes:
        for k in ("text", "html", "reply_to"):
            r[k] = cambia(r[k])
        r["from"] = dict(r["from"], a=cambia(r["from"]["a"]))
        for k in ("to", "cc", "bcc"):
            r[k] = [dict(p, a=cambia(p["a"])) for p in r[k]]
    return mensajes


def buzon_pequeno(direccion, nombre="", ahora=None, proveedor=GOOGLE, semilla=SEMILLA):
    """Buzón reducido (una quincena de mensajes) para cuentas dadas de alta con el OAuth simulado."""
    m = Mundo(ahora or time.time(), semilla + zlib.crc32(direccion.encode()) % 1000)
    yo = persona(nombre or direccion.split("@")[0].replace(".", " ").title(), direccion, "", "Estudio Demo")
    B = {"n": yo["n"], "a": direccion}
    sueltos.alerta_google(m, B, "3m", "acceso", noleido=True)
    sueltos.alerta_google(m, B, "2d 09:00", "verificacion")
    sueltos.boletin(m, B, "pymedigital", 0, "0d 07:05", noleido=True)
    sueltos.boletin(m, B, "avanza", 0, "4d 11:15")
    sueltos.boletin(m, B, "nimbo", 0, "9d 10:00", carpeta="trash")
    m.hilo("Bienvenida y accesos", [
        (gente.BRUNO, "6d 09:00", f"Hola:\n\nYa tienes activa tu cuenta de correo ({direccion}). En el documento adjunto están las normas de uso y la firma corporativa. Cualquier duda, me dices.", {"adj": [hilos.A("Normas de uso del correo.pdf", hilos.PDF, hilos.adj.pdf("Normas de uso del correo", ["Documento ficticio de demostración."]))]}),
        (yo, "6d 09:40", "Gracias, Bruno. Todo funciona. ¿La firma la configuro yo o lo hacéis vosotros?"),
        (gente.BRUNO, "6d 10:05", "La configuras tú: copia la del documento y cambia el nombre y el cargo.", {"sin_firma": True}),
    ], para=[B])
    m.suelto(gente.MARTA, [B], "1d 11:30", "Una consulta rápida", "Buenos días:\n\n¿Con quién tengo que hablar para ampliar el mantenimiento de la web de la clínica? Me han dado esta dirección.\n\n" + gente.MARTA["firma"], noleido=True)
    m.suelto(gente.SILVIA, [B], "3d 18:20", "Clases de yoga para empresas", "Hola:\n\nOfrecemos clases de yoga en oficinas, una vez por semana. Si os interesa para el equipo, os paso información.\n\n" + gente.SILVIA["firma"])
    m.suelto(gente.CARLA, [B], "0d 08:55", "Reunión del lunes", "Te he añadido a la reunión de seguimiento del lunes a las 9:30. Trae tus dudas.\n\nCarla", noleido=True)
    m.suelto(B, [gente.CARLA], "0d 09:05", "Re: Reunión del lunes", "Allí estaré. Gracias.")
    m.suelto(B, [], "1d 17:00", "Notas de mi primera semana", "- Pedir acceso al CRM\n- Revisar plantillas de propuestas\n", borrador=True)
    sueltos.indeseado(m, B, "paquete", "2d 14:02")
    sueltos.indeseado(m, B, "premio", "5d 01:30")
    return m.buzon(direccion, proveedor)


def generar(ahora=None, semilla=SEMILLA, cuentas=None):
    """Devuelve {dirección: [mensajes]} para las cuentas indicadas (por defecto, `CUENTAS`)."""
    ahora = int(ahora or time.time())
    cuentas = CUENTAS if cuentas is None else cuentas
    m = None
    out = {}
    for c in cuentas:
        plantilla = c.get("buzon") or next((k for k, v in PLANTILLAS.items() if v == c["address"]), "pequeno")
        if plantilla == "vacio":
            out[c["address"]] = []
        elif plantilla in PLANTILLAS:
            m = m or _mundo(ahora, semilla)
            base = PLANTILLAS[plantilla]
            mensajes = m.buzon(base, c["provider"])
            out[c["address"]] = _renombrar([dict(r) for r in mensajes], base, c["address"])
        else:
            out[c["address"]] = buzon_pequeno(c["address"], c.get("name", ""), ahora, c["provider"], semilla)
    return out


# ------------------------------------------------- Mensajes sintéticos (carga)
PASO = 600          # segundos entre dos mensajes sintéticos consecutivos
_ASUNTOS = ["Seguimiento del proyecto", "Cambios en la página de inicio", "Consulta sobre el mantenimiento", "Fotos para la galería", "Revisión de textos",
            "Fecha de publicación", "Acceso al panel", "Factura del mes", "Propuesta de ampliación", "Dudas sobre el formulario", "Copia de seguridad",
            "Nueva sección de la web", "Reunión de revisión", "Campaña de primavera", "Actualización del catálogo", "Incidencia en el móvil",
            "Horario de atención", "Renovación del dominio", "Solicitud de presupuesto", "Alta de un usuario nuevo", "Estadísticas de visitas",
            "Cambio de logotipo", "Traducción al inglés", "Aviso de cookies"]
_FRASES = ["Le escribo para comentar el estado del asunto que tratamos la semana pasada.", "Hemos revisado la propuesta y nos encaja en líneas generales.",
           "¿Podrían confirmarnos la fecha prevista de entrega?", "Adjuntamos la documentación solicitada para continuar.", "Nos gustaría concertar una llamada breve esta semana.",
           "El equipo ha detectado un pequeño detalle que conviene corregir.", "Agradecemos la rapidez de la respuesta anterior.", "Quedamos a la espera de sus comentarios para seguir avanzando.",
           "Por nuestra parte no hay inconveniente en mantener el calendario.", "Hemos actualizado los textos y las imágenes de la sección.", "Necesitaríamos una estimación del coste antes de decidir.",
           "La versión de pruebas funciona correctamente en el ordenador y en el móvil.", "Les recordamos que el plazo termina a final de mes.", "Si necesitan más información, no duden en indicárnoslo.",
           "Hemos trasladado la consulta al departamento técnico.", "Confirmamos la recepción del pago correspondiente."]
_REMITENTES = [(c["nombre"], c["correo"], c["empresa"]) for c in CONTACTOS] + [(p["n"], p["a"], "") for p in (gente.INIGO, gente.NOELIA, gente.RUBEN, gente.PATRICIA, gente.MATEO, gente.SILVIA, gente.GONZALO, gente.BEATRIZ, gente.DANIEL, gente.VICTOR)]


def fecha_sintetica(base, i):
    return int(base) - 3600 - i * PASO


def mid_sintetico(direccion, i):
    return f"sint-{i}.{zlib.crc32(direccion.encode()):08x}@carga.{direccion.split('@')[1]}"


def carpeta_sintetica(i):
    """Carpeta lógica del sintético `i` (el simulador la necesita para calcular su pid sin generarlo)."""
    g, pos = divmod(i, 3)
    saliente = pos == 1 if g % 4 == 0 else i % 11 == 3
    return "sent" if saliente else ("archive" if i % 29 == 5 else "inbox")


def sintetico(direccion, i, base, nombre=""):
    """Mensaje sintético número `i` de la cuenta (0 = el más reciente). No guarda nada: se calcula por índice."""
    k = (i * 2654435761 + zlib.crc32(direccion.encode())) & 0xFFFFFFFF
    g, pos = divmod(i, 3)
    en_hilo = g % 4 == 0
    kg = (g * 2246822519 + zlib.crc32(direccion.encode())) & 0xFFFFFFFF
    quien = _REMITENTES[(kg if en_hilo else k) % len(_REMITENTES)]
    yo = {"n": nombre, "a": direccion}
    otro = {"n": quien[0], "a": quien[1]}
    saliente = (en_hilo and pos == 1) or (not en_hilo and i % 11 == 3)
    asunto = _ASUNTOS[((kg if en_hilo else k) >> 8) % len(_ASUNTOS)] + f" (ref. {(g if en_hilo else i) + 1000})"
    irt, refs = "", []
    if en_hilo and pos < 2:
        asunto = "Re: " + asunto
        irt = mid_sintetico(direccion, i + 1)
        refs = [mid_sintetico(direccion, 3 * g + 2)] + ([irt] if pos == 0 else [])
    frases = [_FRASES[(k >> s) % len(_FRASES)] for s in (0, 5, 11, 17)]
    saludo = "Buenos días:" if k % 3 else "Hola:"
    firma = (nombre or "Estudio Demo") if saliente else quien[0] + (("\n" + quien[2]) if quien[2] else "")
    texto = f"{saludo}\n\n{frases[0]} {frases[1]}\n\n{frases[2]} {frases[3]}\n\nUn saludo,\n{firma}\n\n(Mensaje sintético n.º {i} para pruebas de carga.)"
    html = ("<html><body><div dir=\"ltr\"><p>" + saludo + "</p><p>" + frases[0] + " " + frases[1] + "</p><p>" + frases[2] + " " + frases[3] + "</p><p>Un saludo,<br>"
            + firma.replace("\n", "<br>") + f"</p><p style=\"color:#888;font-size:11px\">(Mensaje sintético n.º {i} para pruebas de carga.)</p></div></body></html>")
    atts = []
    if i % 17 == 0:
        atts = [{"name": f"detalle-{i}.csv", "mime": "text/csv", "data": f"referencia;importe\r\n{i + 1000};{(k % 90000) / 100:.2f}\r\n".encode(), "cid": "", "inline": False}]
    carpeta = carpeta_sintetica(i)
    return {
        "from": yo if saliente else otro, "to": [otro if saliente else yo], "cc": [], "bcc": [], "date": fecha_sintetica(base, i), "subject": asunto,
        "text": texto, "html": html if i % 5 else "", "atts": atts, "mid": mid_sintetico(direccion, i), "irt": irt, "refs": refs, "reply_to": "",
        "categoria": "", "cabeceras": {}, "hilo": mid_sintetico(direccion, 3 * g + 2 if en_hilo else i), "folder": carpeta,
        "unread": (not saliente) and i % 23 == 0, "starred": i % 97 == 0, "answered": en_hilo and pos == 2, "propio": saliente,
    }


if __name__ == "__main__":
    import collections
    b = generar()
    for cuenta, mensajes in b.items():
        por = collections.Counter(r["folder"] for r in mensajes)
        print(f"{cuenta}: {len(mensajes)} mensajes · " + ", ".join(f"{k} {v}" for k, v in sorted(por.items())) + f" · sin leer {sum(r['unread'] for r in mensajes)}")
