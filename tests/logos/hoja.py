#!/usr/bin/env python3
"""Una hoja con todos los logotipos a 18, 22 y 40 px, en claro y en oscuro, para mirarlos de una vez.

    python3 -I tests/logos/hoja.py SALIDA.html
"""
import json
import sys
from pathlib import Path

LOGOS = Path(__file__).resolve().parents[2] / "src/ui/logos"


def main():
    logos = json.loads((LOGOS / "logos.json").read_text(encoding="utf-8"))["logos"]
    out = "<!doctype html><meta charset=utf-8><style>body{margin:0;font:12px system-ui}section{padding:16px;display:grid;grid-template-columns:repeat(6,1fr);gap:14px 18px}" \
          ".o{background:#161B26;color:#E6E9F0}.c{background:#fff;color:#111827}div{display:flex;align-items:center;gap:8px}img{object-fit:contain}</style>"
    for tema in "co":
        out += f"<section class={tema}>"
        for x in logos:
            f = (LOGOS / (x.get("oscuro") if tema == "o" and x.get("oscuro") else x["archivo"])).as_uri()
            out += "<div>" + "".join(f"<img src='{f}' width={p} height={p} alt=''>" for p in (18, 22, 40)) + x["nombre"] + "</div>"
        out += "</section>"
    Path(sys.argv[1]).write_text(out, encoding="utf-8")


if __name__ == "__main__":
    main()
