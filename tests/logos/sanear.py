#!/usr/bin/env python3
"""Sanea un logotipo SVG descargado para servirlo como archivo propio. Lo usa `preparar.py`; suelto:

    python3 -I tests/logos/sanear.py ORIGINAL.svg DESTINO.svg

Trabaja con lista blanca: lo invisible (metadatos, títulos, comentarios, DOCTYPE, atributos de editor)
se descarta; lo que sí se vería pero no es seguro o portable (scripts, foreignObject, imágenes, texto,
referencias externas…) detiene el proceso con error, para no alterar la marca sin que nadie se entere.
Una hoja de estilo con clases sueltas (`.st0{fill:#fff}`) se pasa a cada elemento; cualquier otra no vale.
No toca trazados, colores ni proporciones. Imprime el SHA-256 del original y del resultado.
"""
import hashlib
import re
import sys
import xml.etree.ElementTree as ET

SVG = "http://www.w3.org/2000/svg"
XLINK = "http://www.w3.org/1999/xlink"
MAXIMO = 20 * 1024

ELEMENTOS = {
    "svg", "g", "defs", "path", "rect", "circle", "ellipse", "line", "polyline", "polygon", "use",
    "clipPath", "mask", "linearGradient", "radialGradient", "stop",
    # Filtros que solo tratan el propio dibujo. «feImage», que puede traer otro, no está.
    "filter", "feFlood", "feBlend", "feGaussianBlur", "feOffset", "feColorMatrix", "feComposite", "feMerge",
    "feMergeNode",
}
INVISIBLES = {"title", "desc", "metadata"}
ATRIBUTOS = {
    "viewBox", "preserveAspectRatio", "id", "d", "x", "y", "x1", "x2", "y1", "y2", "cx", "cy", "r", "rx", "ry",
    "fx", "fy", "width", "height", "points", "transform", "fill", "fill-rule", "fill-opacity", "clip-rule",
    "clip-path", "clipPathUnits", "mask", "maskUnits", "maskContentUnits", "opacity", "stroke", "stroke-width",
    "stroke-linecap", "stroke-linejoin", "stroke-miterlimit", "stroke-dasharray", "stroke-opacity", "offset",
    "stop-color", "stop-opacity", "gradientUnits", "gradientTransform", "spreadMethod", "style", "href",
    "filter", "filterUnits", "primitiveUnits", "color-interpolation-filters", "in", "in2", "mode", "result",
    "stdDeviation", "flood-color", "flood-opacity", "dx", "dy", "type", "values", "operator", "k1", "k2", "k3", "k4",
}
# Únicas propiedades admitidas en style="…"; el resto detiene el proceso. «display:block» se descarta.
ESTILOS = ATRIBUTOS & {
    "fill", "fill-rule", "fill-opacity", "clip-rule", "clip-path", "mask", "opacity", "stroke", "stroke-width",
    "stroke-linecap", "stroke-linejoin", "stroke-miterlimit", "stroke-opacity", "stop-color", "stop-opacity",
} | {"mask-type"}
# Colocan la imagen en una página o no los usa ningún navegador: no cambian el dibujo.
COLOCACION = {"flex", "line-height", "enable-background", "margin-right"}
REGLA = re.compile(r"\s*((?:\.[\w-]+\s*,?\s*)+)\{([^{}]*)\}")
URL = re.compile(r"url\(\s*['\"]?([^)'\"]*)['\"]?\s*\)", re.I)


class Rechazado(Exception):
    pass


def local(nombre):
    return nombre.rsplit("}", 1)[-1]


def valor_seguro(valor):
    if re.search(r"(?i)javascript:|data:|https?:|expression|@import|[\\<>]", valor):
        raise Rechazado(f"valor no permitido: {valor[:80]}")
    for destino in URL.findall(valor):
        if not destino.startswith("#"):
            raise Rechazado(f"referencia externa: {destino[:80]}")
    return valor


def clases(origen):
    """Pasa a cada elemento lo que su clase dice en una hoja de estilo sencilla, y quita la hoja."""
    reglas = {}
    for padre in origen.iter():
        for hoja in [h for h in padre if isinstance(h.tag, str) and local(h.tag) == "style"]:
            texto = re.sub(r"/\*.*?\*/", "", hoja.text or "", flags=re.S)
            if REGLA.sub("", texto).strip():
                raise Rechazado("hoja de estilo que no es de clases sueltas")
            for nombres, cuerpo in REGLA.findall(texto):
                for nombre in re.findall(r"\.([\w-]+)", nombres):
                    reglas[nombre] = reglas.get(nombre, "") + cuerpo.strip().rstrip(";") + ";"
            padre.remove(hoja)
    for e in origen.iter():
        propias = "".join(reglas.get(c, "") for c in e.attrib.get("class", "").split())
        if propias:
            e.set("style", propias + e.get("style", ""))


def limpiar(origen, raiz=True):
    nombre = local(origen.tag)
    if nombre not in ELEMENTOS or not origen.tag.startswith("{" + SVG + "}"):
        raise Rechazado(f"elemento <{nombre}> no permitido (cambiaría el aspecto si se quitara)")
    if (origen.text or "").strip():
        raise Rechazado(f"texto dentro de <{nombre}>")
    nuevo = ET.Element("{" + SVG + "}" + nombre)
    for clave, valor in origen.attrib.items():
        corta = local(clave)
        if clave.startswith("{") and clave != "{" + XLINK + "}href":
            continue  # atributos de editor (inkscape, sodipodi, xml:space…)
        if corta.lower().startswith("on"):
            continue
        if raiz and corta in ("width", "height"):
            continue
        if corta == "href":
            if not valor.startswith("#"):
                raise Rechazado(f"enlace externo: {valor[:80]}")
            nuevo.set("href", valor)
            continue
        if corta == "style":
            partes = []
            for trozo in filter(None, (t.strip() for t in valor.split(";"))):
                propiedad, _, contenido = (p.strip() for p in trozo.partition(":"))
                if propiedad in COLOCACION or (propiedad == "display" and contenido == "block"):
                    continue
                if propiedad not in ESTILOS:
                    raise Rechazado(f"estilo no permitido: {trozo[:80]}")
                partes.append(f"{propiedad}:{valor_seguro(contenido)}")
            if partes:
                nuevo.set("style", ";".join(partes))
            continue
        if corta in ATRIBUTOS:
            nuevo.set(corta, valor_seguro(valor))
        elif corta not in ("class", "version", "baseProfile", "role", "focusable", "enable-background") \
                and not corta.startswith(("data-", "aria-")):
            raise Rechazado(f"atributo no previsto en <{nombre}>: {corta}")
    for hijo in origen:
        if not isinstance(hijo.tag, str) or local(hijo.tag) in INVISIBLES:
            continue
        if not hijo.tag.startswith("{" + SVG + "}"):
            continue  # elementos de editor en otro espacio de nombres
        nuevo.append(limpiar(hijo, False))
    return nuevo


def sanear(datos):
    texto = datos.decode("utf-8-sig")
    if re.search(r"<!ENTITY", texto, re.I):
        raise Rechazado("declara entidades XML")
    texto = re.sub(r"<!DOCTYPE[^>\[]*>", "", texto, flags=re.I)
    if "<!DOCTYPE" in texto.upper():
        raise Rechazado("DOCTYPE con subconjunto interno")
    texto = re.sub(r"<!--.*?-->|<\?.*?\?>", "", texto, flags=re.S)
    origen = ET.fromstring(texto)
    if origen.tag != "{" + SVG + "}svg":
        raise Rechazado("la raíz no es <svg>")
    clases(origen)
    nuevo = limpiar(origen)
    if not nuevo.get("viewBox"):
        medidas = [re.fullmatch(r"\s*([\d.]+)(px)?\s*", origen.get(m, "")) for m in ("width", "height")]
        if not all(medidas):
            raise Rechazado("sin viewBox ni medidas de las que deducirlo")
        nuevo.set("viewBox", f"0 0 {medidas[0][1]} {medidas[1][1]}")
    ET.register_namespace("", SVG)
    salida = ET.tostring(nuevo, encoding="unicode") + "\n"
    if len(salida.encode()) > MAXIMO:
        raise Rechazado(f"pesa {len(salida)} bytes (máximo {MAXIMO})")
    return salida.encode()


if __name__ == "__main__":
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    with open(sys.argv[1], "rb") as f:
        original = f.read()
    try:
        limpio = sanear(original)
    except (Rechazado, ET.ParseError, UnicodeDecodeError) as error:
        sys.exit(f"RECHAZADO {sys.argv[1]}: {error}")
    with open(sys.argv[2], "wb") as f:
        f.write(limpio)
    print(f"original  {hashlib.sha256(original).hexdigest()}  {len(original)} bytes")
    print(f"resultado {hashlib.sha256(limpio).hexdigest()}  {len(limpio)} bytes  {sys.argv[2]}")
