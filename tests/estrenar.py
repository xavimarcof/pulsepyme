#!/usr/bin/env python3
"""Entra en una instalación de verdad por su dirección, como lo haría una persona con su navegador.

    estrenar.py ENLACE             la estrena con el enlace del servidor y escribe la cuenta por la salida
    estrenar.py --entrar DIRECCION entra con la cuenta que recibe por la entrada

`SIN_COMPROBAR=1` admite un certificado de pruebas. La cuenta es ficticia.
"""
import base64, hashlib, hmac, json, os, re, ssl, struct, sys, time, urllib.error, urllib.parse, urllib.request

import acceso


def codigo(semilla, salto=0):
    mac = hmac.new(base64.b32decode(semilla), struct.pack(">Q", int(time.time() // 30) + salto), hashlib.sha1).digest()
    i = mac[-1] & 15
    return "%06d" % ((int.from_bytes(mac[i : i + 4], "big") & 0x7FFFFFFF) % 1000000)


class Navegador:
    """Guarda las cookies y no sigue las redirecciones: así se ve lo que contesta cada paso."""

    def __init__(self, origen):
        self.origen, self.cookies = origen, {}
        contexto = ssl.create_default_context()
        if os.environ.get("SIN_COMPROBAR"):
            contexto.check_hostname, contexto.verify_mode = False, ssl.CERT_NONE

        class Quieto(urllib.request.HTTPRedirectHandler):
            def redirect_request(self, *_):
                return None

        self.abre = urllib.request.build_opener(Quieto, urllib.request.HTTPSHandler(context=contexto)).open

    def __call__(self, ruta, datos=None):
        cuerpo = None if datos is None else urllib.parse.urlencode(datos).encode()
        pide = urllib.request.Request(f"{self.origen}/crm{ruta}", cuerpo, {"accept": "text/html"})
        if self.cookies:
            pide.add_header("cookie", "; ".join(f"{k}={v}" for k, v in self.cookies.items()))
        if cuerpo is not None:
            pide.add_header("origin", self.origen)
        try:
            r = self.abre(pide, timeout=30)
        except urllib.error.HTTPError as e:
            r = e
        r.text = r.read().decode("utf-8", "replace")
        r.headers = acceso.cabeceras(r.headers.items())
        for nombre, valor in re.findall(r"(?:^|\n)([^=;\s]+)=([^;\n]*)", r.headers.get("set-cookie", "")):
            self.cookies[nombre] = valor
        return r

    def dentro(self):
        """¿Se llega al programa, y no a la pantalla de entrar?"""
        r = self("/cuenta")
        return r.status == 200 and "value=entrar" not in r.text and "/crm/salir" in r.text


def main():
    if sys.argv[1] == "--entrar":
        cuenta = json.load(sys.stdin)
        n = Navegador(sys.argv[2])
        # Un código ya usado no vale otra vez: si se acaba de entrar, hay que esperar a los siguientes.
        for espera in (0, 31, 31):
            time.sleep(espera)
            for salto in (0, 1):
                acceso.entrar(n, cuenta["correo"], lambda: codigo(cuenta["semilla"], salto), cuenta["clave"])
                if n.dentro():
                    return
        sys.exit("No se ha podido entrar")
    enlace = urllib.parse.urlsplit(sys.argv[1])
    n = Navegador(f"{enlace.scheme}://{enlace.netloc}")
    correo = "ana@taller.example"
    r, semilla = acceso.estrenar(n, enlace.path.rsplit("/", 1)[1], correo, codigo)
    # Con la cuenta hecha falta decir de quién es: hasta entonces no se abre lo demás.
    if semilla:
        n("/estreno/empresa", {"name": "Taller Demo", "activity": "Reformas de cocinas", "ir": "seguir"})
    if not semilla or not n.dentro():
        sys.exit(f"No se ha podido estrenar: {r.status}\n{re.sub('<[^>]+>', ' ', r.text)[-600:]}")
    json.dump({"correo": correo, "clave": acceso.CLAVE, "semilla": semilla}, sys.stdout)


main()
