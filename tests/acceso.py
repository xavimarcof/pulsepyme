"""Cómo entran las pruebas en el CRM: correo, contraseña y código, los mismos pasos que una persona.

`pedir(ruta, datos)` hace la petición (GET si `datos` es None) con la identidad de quien entra y
devuelve algo con `.status`, `.text` y `.headers`.
"""
import hashlib
import html
import itertools
import re
import secrets
import time

CLAVE = "tres tristes tigres 26"
COOKIE = "__Secure-PulsePyme"
EQUIPO = "__Secure-PulsePyme-Equipo"


def cabeceras(pares):
    """Las cabeceras en un diccionario. Las que se repiten (`set-cookie`) van seguidas, una por línea."""
    todas = {}
    for k, v in pares:
        k = k.lower()
        todas[k] = f"{todas[k]}\n{v}" if k in todas else v
    return todas


_ENVIOS = itertools.count(1)


def aparte(cookie, quien=None):
    """La cookie de un envío que no es la repetición de ninguno. Las pruebas mandan a menudo lo mismo dos veces sin
    mirar qué ha pasado; un navegador solo lo hace con un doble toque, y el CRM no lo atiende. Con `quien.doble`, tal
    cual, que es cuando se prueba eso."""
    if getattr(quien, "doble", False):
        return cookie
    return f"{cookie}; envio={next(_ENVIOS)}" if cookie else f"envio={next(_ENVIOS)}"


def sesion(r, nombre=COOKIE):
    """`nombre=valor` de la cookie que deja una respuesta, o None si no la deja."""
    m = re.search(rf"(?:^|\n)({nombre}=[^;\n]+)", r.headers.get("set-cookie", ""))
    return m[1] if m else None


def pase(pagina):
    """El que une los dos pasos de una entrada."""
    m = re.search(r"name=ticket value=(['\"])(.+?)\1", pagina)
    return html.unescape(m[2]) if m else None


def semilla(pagina):
    """La clave de una aplicación por vincular, escrita debajo del QR."""
    m = re.search(r"id=seed>([A-Z2-7]+)<", pagina)
    return m[1] if m else None


def vincular(pedir, r, codigo, ruta="/acceso"):
    """Con el QR delante, el primer código. Devuelve (respuesta, semilla)."""
    s, t = semilla(r.text), pase(r.text)
    if not s or not t:
        return r, None
    return pedir(ruta, {"ticket": t, "code": codigo(s)}), s


def alta(pedir, codigo, clave=CLAVE, ruta="/acceso"):
    """El primer acceso: elegir contraseña y vincular la aplicación. `ruta`: la del enlace, si se
    entra con uno. `codigo(semilla)` da el código que enseñaría. Devuelve (respuesta, semilla)."""
    if ruta == "/acceso":
        r = pedir(ruta, {"action": "crear", "clave": clave, "clave2": clave})
    else:
        r = pedir(ruta, {"clave": clave, "clave2": clave})
    return vincular(pedir, r, codigo, ruta)


def enlace():
    """Un enlace creado desde el servidor: (su clave, el valor de CRM_SETUP). Con la instalación vacía sirve
    para estrenarla; con gente dentro, para recuperar el acceso de quien tiene la propiedad."""
    llave = secrets.token_hex(32)
    return llave, f"{hashlib.sha256(llave.encode()).hexdigest()}:{int(time.time()) + 86400}"


def estrenar(pedir, llave, correo, codigo, clave=CLAVE, nivel="experto", nombre="Ana", **mas):
    """La primera vez de una instalación vacía: quién es, su contraseña y su aplicación. Devuelve
    (respuesta, semilla)."""
    ruta = "/unirse/" + llave
    datos = {"nivel": nivel, "nombre": nombre, "correo": correo, "clave": clave, "clave2": clave, "ir": "seguir", **mas}
    return vincular(pedir, pedir(ruta, datos), codigo, ruta)


def entrar(pedir, correo, codigo, clave=CLAVE):
    """Una entrada de quien ya tiene la aplicación vinculada. `codigo()` da el que enseña ahora."""
    r = pedir("/acceso", {"action": "entrar", "correo": correo, "clave": clave})
    t = pase(r.text)
    return pedir("/acceso", {"ticket": t, "code": codigo()}) if t else r
