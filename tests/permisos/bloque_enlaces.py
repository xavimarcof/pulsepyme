"""Bloque 22 · Lo que se ofrece se puede abrir. Cada persona recorre el CRM desde el inicio, siguiendo los
enlaces que ve, y ninguno le contesta que no tiene permiso o que no existe."""
from marco import *
import bloque_importes as importes

# Ni salir de la sesión ni lo que sirve el propio programa (tipos de letra, iconos).
FUERA = ("/salir", "/app/", "/font", "/acceso")
TOPE = 600


def enlaces(texto):
    for x in re.findall(r"\s(?:href|src)=(?:'([^']*)'|\"([^\"]*)\"|([^\s>]+))", texto):
        x = html.unescape("".join(x)).split("#")[0]
        if x.startswith("/crm"):
            yield x[4:]


def recorre(cli):
    """Sigue los enlaces y devuelve cuántas direcciones ha abierto y las que no se dejan: [(estado, página, enlace)]."""
    vistas, cola, malas, formas = {""}, [("", "")], [], {}
    while cola and len(vistas) < TOPE:
        donde, ruta = cola.pop(0)
        r = cli.get(ruta)
        if r.status in (403, 404):
            malas.append((r.status, donde, ruta))
            continue
        if r.status != 200 or "<main" not in r.text:
            continue
        for x in enlaces(r.text):
            # De cada forma de dirección bastan unas cuantas: hay calendarios sin fin.
            forma = re.sub(r"\d+|[0-9a-f]{16,}", "N", x)
            if x in vistas or x.startswith(FUERA) or formas.get(forma, 0) >= 6:
                continue
            formas[forma] = formas.get(forma, 0) + 1
            vistas.add(x)
            cola.append((ruta, x))
    return len(vistas), malas


def ejecutar(b):
    with Empresa() as c:
        importes.sembrar(c)
        # Una vuelta que no se puede abrir no sale, y las demás siguen en su sitio.
        vuelta = lambda quien, ruta: re.findall(r"class=back href='/crm([^']*)'", c.como(quien).get(ruta).text)
        b.igual("La ficha fiscal vuelve a su factura en Cobros", vuelta("ana", "/facturas/P-0008-001"), ["/cobros?ver=P-0008-001#P-0008-001"])
        b.igual("El redactor, a la bandeja solo a quien la tiene", (vuelta("ana", "/buzon/redactar?ct=1"), vuelta("carlos", "/buzon/redactar?ct=1")), (["/buzon"], []))
        gente = [(clave, rol) for clave, _, _, _, rol, *_ in EQUIPO if clave in c.ids]
        for clave, rol in gente:
            n, malas = recorre(c.como(clave))
            b.ok(f"{clave} · {rol}: los {n} enlaces que encuentra se abren", n > 15 and not malas, (n, sorted(set(malas))[:60]))
