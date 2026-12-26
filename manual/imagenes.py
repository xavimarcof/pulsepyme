#!/usr/bin/env python3
"""Deja en `manual/imagenes` las capturas del manual, a un peso razonable para el repositorio.

    python3 manual/imagenes.py /ruta/capturas     las que ha hecho capturas.cjs (necesita Pillow)

Solo las que cita algún capítulo; las que sobran se quitan.
"""
import pathlib, re, sys

from PIL import Image

AQUI = pathlib.Path(__file__).resolve().parent
CAPTURAS, SALIDA = pathlib.Path(sys.argv[1]), AQUI / "imagenes"
ANCHO = 1600  # Dan para una pantalla de densidad doble en lo que ocupa una página de GitHub.

citadas = {x for f in AQUI.glob("*.md") for x in re.findall(r"\]\(imagenes/([\w-]+)\.webp\)", f.read_text())}
SALIDA.mkdir(exist_ok=True)
for f in SALIDA.glob("*.webp"):
    if f.stem not in citadas:
        f.unlink()
total = 0
for nombre in sorted(citadas):
    with Image.open(CAPTURAS / f"{nombre}.png") as im:
        im = im.convert("RGB")
        if im.width > ANCHO:
            im = im.resize((ANCHO, round(im.height * ANCHO / im.width)), Image.LANCZOS)
        im.save(SALIDA / f"{nombre}.webp", quality=82, method=6)
    total += (SALIDA / f"{nombre}.webp").stat().st_size
print(len(citadas), "imágenes,", round(total / 1e6, 1), "MB")
