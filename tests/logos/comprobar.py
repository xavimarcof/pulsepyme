#!/usr/bin/env python3
"""Comprueba src/ui/logos: python3 -I tests/logos/comprobar.py   (código de salida ≠ 0 si algo falla).

Todas las claves existen, cada archivo está registrado y coincide con su huella, los SVG son XML válido, están
ya saneados (volver a sanearlos no cambia nada), no llevan nada activo ni externo y no pasan del tamaño.
"""
import hashlib
import json
import re
import struct
import sys
from pathlib import Path

AQUI = Path(__file__).resolve().parent
sys.dont_write_bytecode = True
sys.path.insert(0, str(AQUI))
from sanear import MAXIMO, Rechazado, sanear  # noqa: E402

LOGOS = AQUI.parent.parent / "src/ui/logos"
CLAVES = """gmail google workspace google-calendar gemini microsoft outlook microsoft365 microsoft-calendar hostinger icloud
yahoo zoho proton ionos ovh arsys dinahosting cdmon nominalia movistar telefonica gmx aol fastmail aruba openai anthropic
claude deepseek mistral xai grok openrouter qwen alibaba meta groq kimi moonshot zai zhipu minimax cohere perplexity
huggingface together cerebras ollama lmstudio llamacpp whatsapp make n8n zapier mcp imap servidor""".split()
PROPIOS = {"imap", "servidor"}
CAMPOS = "clave nombre grupo fuente archivo oscuro origen licencia guia fecha sha256".split()
LICENCIAS = {"simple-icons": "CC0 1.0", "lobe-icons": "MIT"}
PELIGRO = re.compile(rb"(?i)<script|<foreignobject|<image|<style|<a[\s>]|<!doctype|<!entity|\son[a-z]+\s*=|javascript:"
                     rb"|data:|@import|(?:href|src)\s*=\s*['\"](?!#)|url\(\s*['\"]?(?!#)")


def main():
    fallos = []
    registro = json.loads((LOGOS / "logos.json").read_text(encoding="utf-8"))["logos"]
    claves = [x["clave"] for x in registro]
    fallos += [f"falta la clave {c}" for c in CLAVES if c not in claves]
    fallos += [f"clave repetida {c}" for c in set(claves) if claves.count(c) > 1]
    documento = (AQUI.parent.parent / "docs/logotipos.md").read_text(encoding="utf-8")
    usados = set()
    for x in registro:
        c = x["clave"]
        fallos += [f"{c}: falta el campo {k}" for k in CAMPOS if k not in x]
        if x.get("fuente") == "propio":
            if c not in PROPIOS:
                fallos.append(f"{c}: es de una marca y lleva un dibujo propio")
        else:
            fallos += [f"{c}: sin {k}" for k in ("origen", "guia", "licencia", "encuadre", "sha256_original")
                       if not x.get(k)]
            if x.get("licencia") != LICENCIAS.get(x.get("fuente"), x.get("licencia")):
                fallos.append(f"{c}: la licencia no es la de {x['fuente']}")
        if f"`{c}`" not in documento:
            fallos.append(f"{c}: no aparece en docs/logotipos.md")
        for archivo, huella in ((x.get("archivo"), x.get("sha256")), (x.get("oscuro"), x.get("sha256_oscuro"))):
            if not archivo:
                continue
            usados.add(archivo)
            ruta = LOGOS / archivo
            if not re.fullmatch(r"[a-z0-9-]+\.(svg|png)", archivo) or not ruta.is_file():
                fallos.append(f"{c}: no existe {archivo}")
                continue
            datos = ruta.read_bytes()
            if len(datos) > MAXIMO:
                fallos.append(f"{archivo}: {len(datos)} bytes")
            if hashlib.sha256(datos).hexdigest() != huella:
                fallos.append(f"{archivo}: no coincide con la huella del registro")
            if archivo.endswith(".png"):
                ancho, alto = struct.unpack(">LL", datos[16:24])
                if datos[:8] != b"\x89PNG\r\n\x1a\n" or ancho != alto or not 48 <= ancho <= 144:
                    fallos.append(f"{archivo}: no es un PNG cuadrado de 48 a 144 px")
                continue
            if PELIGRO.search(datos):
                fallos.append(f"{archivo}: contenido activo o externo")
            try:
                if sanear(datos) != datos:
                    fallos.append(f"{archivo}: no está saneado")
            except (Rechazado, ValueError, SyntaxError) as error:
                fallos.append(f"{archivo}: {error}")
    for ruta in LOGOS.iterdir():
        if ruta.name not in ("logos.json", "LICENCIAS.txt") and ruta.name not in usados:
            fallos.append(f"{ruta.name}: archivo sin registrar")
    for fallo in fallos:
        print("FALLO", fallo)
    print(f"{len(registro)} logotipos ({len(PROPIOS)} de dibujo propio), {len(usados)} archivos, {len(fallos)} fallos")
    return 1 if fallos else 0


if __name__ == "__main__":
    sys.exit(main())
