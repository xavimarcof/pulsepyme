#!/usr/bin/env python3
"""Operario de IA simulado: contesta en `DIR/provider.sock` como `pulsepyme provider-worker`, sin red y
sin coste.

    python3 ia_simulada.py DIR

Claves ficticias: `clave-ficticia-buena…` funciona; `clave-ficticia-mala…` se rechaza;
`clave-ficticia-sinsaldo…`, `clave-ficticia-limite…` y `clave-ficticia-caida…` reproducen esos fallos.
Anota cada petición, sin la clave, en `DIR/ia.jsonl`.
"""
import json, os, pathlib, socketserver, sys, threading

MODELOS = {"openai": ["gpt-6-luna", "gpt-6.1-terra"], "anthropic": ["claude-haiku-5-5", "claude-sonnet-5-6"], "generativelanguage": ["gemini-4-hydrogen"],
           "deepseek": ["deepseek-flash"], "mistral": ["mistral-small-latest"], "grok": ["grok-4.3"], "openrouter": ["openrouter/auto"], "ollama": ["gemma4:31b"]}


def fallo(clave):
    for k, v in (("mala", "auth"), ("sinsaldo", "credit"), ("limite", "limit"), ("caida", "network")):
        if clave.startswith("clave-ficticia-" + k):
            return v
    return None if clave.startswith("clave-ficticia-buena") else "auth"


def main():
    d = pathlib.Path(sys.argv[1])
    candado = threading.Lock()

    def anota(x):
        with candado, open(d / "ia.jsonl", "a") as f:
            f.write(json.dumps(x, ensure_ascii=False) + "\n")

    class Prov(socketserver.StreamRequestHandler):
        def handle(self):
            r = json.loads(self.rfile.read(1 << 20))
            if isinstance(r, dict):
                p = r["probe"]
                anota({"op": "probe", "url": p["models_url"], "cabecera": p["header"]})
                e = fallo(p["secret"])
                lista = next((v for k, v in MODELOS.items() if k in p["models_url"]), ["modelo-1"])
                uso = {"balance_infos": [{"currency": "USD", "total_balance": "12.40"}]} if "deepseek" in p["usage_url"] else None
                out = {"error": e} if e else {"models": lista, "usage": uso}
            else:
                api, texto = r
                anota({"op": "generar", "kind": api["kind"], "url": api["url"], "modelo": api["model"], "largo": len(texto), "texto": texto[:4000]})
                e = fallo(api["secret"])
                chat = '{"tipo":"consulta"' in texto
                out = {"error": e} if e else {"text": json.dumps({"tipo": "consulta", "respuesta": f"Respuesta simulada de {api['model']}."}) if chat else f"Texto simulado de {api['model']}."}
            self.wfile.write(json.dumps(out).encode())

    class S(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
        daemon_threads = True

    ruta = d / "provider.sock"
    ruta.unlink(missing_ok=True)
    s = S(str(ruta), Prov)
    os.chmod(ruta, 0o666)
    threading.Thread(target=s.serve_forever, daemon=True).start()
    print("listo", flush=True)
    threading.Event().wait()


if __name__ == "__main__":
    main()
