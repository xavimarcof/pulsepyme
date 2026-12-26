#!/usr/bin/env python3
"""Escribe, a partir de `src/ui/logos/logos.json`, lo que se compila (`src/ui/logos.inc`) y la tabla de docs/logotipos.md."""
import json
import re
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[2]
DIR = RAIZ / "src/ui/logos"
MIME = {".svg": "image/svg+xml", ".png": "image/png"}
GRUPOS = {"correo": "Correo", "ia": "Inteligencia artificial", "otros": "Calendarios, mensajes y automatización"}
FUENTES = {"marca": "La marca", "simple-icons": "simple-icons 16.41.0", "lobe-icons": "lobe-icons 1.107.0", "propio": "Dibujo propio"}


def cambios(x):
    if x["fuente"] == "propio":
        return "—"
    partes = []
    if x.get("solo"):
        partes.append("solo el símbolo")
    if x["fuente"] == "simple-icons":
        partes.append("con el color de la marca")
    if x.get("fondo"):
        partes.append("sobre el fondo de su icono" if x.get("margen") else "con el blanco de las letras")
    if x.get("esquinas"):
        partes.append("con las esquinas redondeadas de un icono")
    if x.get("tintas_oscuro"):
        partes.append("con una versión clara para el tema oscuro")
    return ", ".join(["encuadrado"] + partes)


def tabla(logos):
    out = []
    for grupo, titulo in GRUPOS.items():
        out += [f"### {titulo}", "", "| Marca | Archivo | De dónde sale | Licencia del archivo | Qué se ha tocado | Guía de la marca |", "|---|---|---|---|---|---|"]
        for x in (x for x in logos if x["grupo"] == grupo):
            origen = FUENTES[x["fuente"]]
            if x["origen"]:
                origen = f"[{origen}]({x['origen']})"
            if x.get("dentro"):
                origen += f", `{x['dentro'].removeprefix('package/icons/')}`"
            archivos = f"`{x['archivo']}`" + (f" y `{x['oscuro']}`" if x.get("oscuro") else "")
            guia = f"[enlace]({x['guia']})" if x["guia"] else "—"
            out.append(f"| **{x['nombre']}** `{x['clave']}` | {archivos} | {origen} | {x['licencia']} | {cambios(x)} | {guia} |")
        out.append("")
    return "\n".join(out)


def main():
    logos = json.loads((DIR / "logos.json").read_text(encoding="utf-8"))["logos"]
    filas = []
    for x in sorted(logos, key=lambda x: x["clave"]):
        for f in (x["archivo"], x.get("oscuro")):
            if f and not (DIR / f).is_file():
                sys.exit(f"falta {f}")
        oscuro = f'Some(include_bytes!("logos/{x["oscuro"]}"))' if x.get("oscuro") else "None"
        filas.append(f'Logo{{key:"{x["clave"]}",mime:"{MIME[Path(x["archivo"]).suffix]}",'
                     f'light:include_bytes!("logos/{x["archivo"]}"),dark:{oscuro}}}')
    (RAIZ / "src/ui/logos.inc").write_text("&[\n" + ",\n".join(filas) + "\n]\n", encoding="utf-8")
    doc = RAIZ / "docs/logotipos.md"
    texto = doc.read_text(encoding="utf-8")
    marca = re.compile(r"(<!-- tabla -->\n).*?(<!-- /tabla -->)", re.S)
    if marca.search(texto):
        doc.write_text(marca.sub(lambda m: m[1] + "\n" + tabla(logos) + "\n" + m[2], texto), encoding="utf-8")
    print(len(filas), "logotipos")


if __name__ == "__main__":
    main()
