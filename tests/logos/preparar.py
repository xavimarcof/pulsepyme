#!/usr/bin/env python3
"""Rehace los archivos de `src/ui/logos` a partir de los originales y de lo que dice `logos.json`.

    python3 -I tests/logos/preparar.py CARPETA [--bajar] [--medir] [clave…]

CARPETA guarda los originales, uno por clave. Con `--bajar` se piden a su `origen` los que falten; de un
paquete (.tgz o .zip) se saca solo el archivo que hace falta, en memoria: nada de lo que trae se ejecuta.
Con `--medir` se vuelve a calcular el encuadre con Chromium (`medir.cjs`), para que todos pesen lo mismo a la vista.

De cada logotipo se cambia únicamente lo que consta en su entrada:

    encuadre        [x, y, lado] del cuadrado que se ve: quita márgenes desiguales, no toca el dibujo
    tintas          color que sustituye a otro («currentColor» o el negro que deja el paquete de una sola tinta)
    tintas_oscuro   lo mismo para el archivo del tema oscuro
    solo            qué figuras se conservan, si el original trae al lado el nombre escrito
    esquinas        redondea un icono que la marca entrega cuadrado para que lo recorte quien lo enseña
    fondo           color bajo un dibujo calado, o el del icono con el que la marca enseña su símbolo; en ese
                    caso `margen` dice qué parte del ancho ocupa el símbolo

Después pone las huellas en `logos.json` y llama a `generar.py`. Comprueba el resultado con `comprobar.py`.
"""
import hashlib
import io
import json
import subprocess
import sys
import tarfile
import tempfile
import urllib.request
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

AQUI = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(AQUI))
import generar  # noqa: E402
from sanear import SVG, Rechazado, local, sanear  # noqa: E402

LOGOS = AQUI.parent.parent / "src/ui/logos"
FIGURAS = {"path", "rect", "circle", "ellipse", "polygon", "polyline", "line"}
NAVEGADOR = {"User-Agent": "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 Chrome/140 Safari/537.36"}
paquetes = {}


def bajar(x, dentro):
    url = x["origen"]
    if url not in paquetes:
        with urllib.request.urlopen(urllib.request.Request(url, headers=NAVEGADOR), timeout=60) as r:
            paquetes[url] = r.read()
    datos = paquetes[url]
    if url.endswith(".zip"):
        return zipfile.ZipFile(io.BytesIO(datos)).read(dentro)
    if url.endswith(".tgz"):
        with tarfile.open(fileobj=io.BytesIO(datos)) as t:
            return t.extractfile(dentro).read()
    if dentro:  # un <svg id=…> dentro de la página de la marca
        texto = datos.decode("utf-8", "replace")
        i = texto.rindex("<svg", 0, texto.rindex(f'id="{dentro}"'))
        return texto[i:texto.index("</svg>", i) + 6].encode()
    return datos


def original(carpeta, x, oscuro, permiso):
    dentro = x.get("dentro_oscuro" if oscuro else "dentro", "")
    sufijo = Path(x["archivo"]).suffix
    ruta = carpeta / (x["clave"] + ("-oscuro" if oscuro else "") + sufijo)
    if not ruta.is_file():
        if not permiso:
            sys.exit(f"falta {ruta} (usa --bajar)")
        ruta.write_bytes(bajar(x, dentro))
    return ruta.read_bytes()


def pintar(raiz, tintas):
    """Cambia unos colores por otros. «currentColor» sin nadie que lo diga es negro, igual que no poner nada."""
    negro = tintas.get("currentColor")
    for e in raiz.iter():
        for a in ("fill", "stroke", "stop-color"):
            if e.get(a) in tintas:
                e.set(a, tintas[e.get(a)])
        if e.get("style"):
            e.set("style", ";".join(
                f"{p}:{tintas.get(v, v)}" for p, _, v in (t.partition(":") for t in e.get("style").split(";"))))
    if negro and not raiz.get("fill"):
        raiz.set("fill", negro)


def montar(datos, x, tintas):
    raiz = ET.fromstring(sanear(datos))
    pintar(raiz, tintas)
    if x.get("solo"):
        padres = {h: p for p in raiz.iter() for h in p}
        defs = {h for d in raiz.iter() if local(d.tag) in ("defs", "clipPath", "mask") for h in d.iter()}
        dibujo = [e for e in raiz.iter() if local(e.tag) in FIGURAS and e not in defs]
        for i, e in enumerate(dibujo):
            if i not in x["solo"]:
                padres[e].remove(e)
        for e in [g for g in raiz.iter() if local(g.tag) == "g" and not any(local(h.tag) in FIGURAS for h in g.iter())]:
            padres[e].remove(e)
    if x.get("encuadre"):
        ex, ey, lado = x["encuadre"]
        if x.get("esquinas") or x.get("fondo"):
            bx, by, ancho = x["placa"]
            n = "{" + SVG + "}"
            dentro = list(raiz)
            for h in dentro:
                raiz.remove(h)
            medidas = dict(x=f"{bx:g}", y=f"{by:g}", width=f"{ancho:g}", height=f"{ancho:g}", rx=f"{ancho * .22:g}")
            if x.get("fondo"):
                ET.SubElement(raiz, n + "rect", fill=x["fondo"], **medidas)
            if x.get("esquinas"):
                ET.SubElement(ET.SubElement(raiz, n + "clipPath", id="esquinas"), n + "rect", **medidas)
                g = ET.SubElement(raiz, n + "g", {"clip-path": "url(#esquinas)"})
                g.extend(dentro)
            else:
                raiz.extend(dentro)
        raiz.set("viewBox", f"{ex:g} {ey:g} {lado:g} {lado:g}")
    ET.register_namespace("", SVG)
    return sanear(ET.tostring(raiz))


def montar_png(datos, x):
    from PIL import Image  # solo hace falta con los que la marca da en PNG
    im = Image.open(io.BytesIO(datos)).convert("RGBA")
    if x.get("encuadre"):
        ex, ey, lado = x["encuadre"]
        hoja = Image.new("RGBA", (round(lado), round(lado)), (0, 0, 0, 0))
        hoja.paste(im, (round(-ex), round(-ey)))
        im = hoja.resize((144, 144), Image.LANCZOS) if lado > 144 else hoja
    b = io.BytesIO()
    im.save(b, "PNG", optimize=True)
    return b.getvalue()


def montado(carpeta, x, oscuro, permiso):
    datos = original(carpeta, x, oscuro and "dentro_oscuro" in x, permiso)
    if x["archivo"].endswith(".png"):
        return datos, montar_png(datos, x)
    return datos, montar(datos, x, x.get("tintas_oscuro" if oscuro else "tintas") or {})


def main():
    args = sys.argv[1:]
    permiso, medir = "--bajar" in args, "--medir" in args
    args = [a for a in args if not a.startswith("--")]
    if not args:
        sys.exit(__doc__)
    carpeta, elegidas = Path(args[0]), args[1:]
    registro = json.loads((LOGOS / "logos.json").read_text(encoding="utf-8"))
    lista = [x for x in registro["logos"] if x["fuente"] != "propio" and (not elegidas or x["clave"] in elegidas)]
    if medir:
        with tempfile.TemporaryDirectory() as d:
            for x in lista:
                limpio = {k: v for k, v in x.items() if k not in ("encuadre", "esquinas", "fondo")}
                Path(d, x["archivo"]).write_bytes(montado(carpeta, limpio, False, permiso)[1])
            r = subprocess.run(["node", AQUI / "medir.cjs", d], stdout=subprocess.PIPE, check=True)
        for x in lista:
            m = json.loads(r.stdout)[x["archivo"]]
            x["encuadre"] = m["encuadre"]
            if x.get("esquinas") or x.get("fondo"):
                px, py, lado = m["placa"]
                aire = lado / x.get("margen", 1) - lado
                x["placa"] = [round(v, 3) for v in (px - aire / 2, py - aire / 2, lado + aire)]
                if aire:
                    px, py, lado = x["placa"]
                    x["encuadre"] = [round(v, 3) for v in (px - lado * .08, py - lado * .08, lado * 1.16)]
    for x in lista:
        try:
            crudo, listo = montado(carpeta, x, False, permiso)
            (LOGOS / x["archivo"]).write_bytes(listo)
            x["sha256_original"] = hashlib.sha256(crudo).hexdigest()
            if x.get("oscuro"):
                (LOGOS / x["oscuro"]).write_bytes(montado(carpeta, x, True, permiso)[1])
        except (Rechazado, ValueError, KeyError) as error:
            sys.exit(f"{x['clave']}: {error}")
    for x in registro["logos"]:
        for archivo, huella in (("archivo", "sha256"), ("oscuro", "sha256_oscuro")):
            if x.get(archivo):
                x[huella] = hashlib.sha256((LOGOS / x[archivo]).read_bytes()).hexdigest()
    (LOGOS / "logos.json").write_text(json.dumps(registro, ensure_ascii=False, indent=1) + "\n", encoding="utf-8")
    generar.main()


if __name__ == "__main__":
    main()
