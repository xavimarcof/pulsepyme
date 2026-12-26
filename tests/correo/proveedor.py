"""Cliente mínimo del protocolo de proveedores de correo (v2) para pruebas.

    from proveedor import rpc
    rpc("/ruta/buzones.sock", {"v": 2, "op": "accounts"})

Una petición JSON por conexión: se envía, se cierra la mitad de escritura y se lee la
respuesta JSON completa. Solo usa sockets Unix; no abre conexiones de red.
"""
import json, socket, sys


def rpc(socket_path, peticion, timeout=120):
    """Envía `peticion` (dict) al socket Unix y devuelve la respuesta (dict)."""
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    try:
        s.connect(str(socket_path))
        s.sendall(json.dumps(peticion, ensure_ascii=False).encode("utf-8"))
        s.shutdown(socket.SHUT_WR)
        trozos = []
        while True:
            b = s.recv(1 << 16)
            if not b:
                break
            trozos.append(b)
    finally:
        s.close()
    return json.loads(b"".join(trozos))


def v2(socket_path, op, **campos):
    """Atajo: petición v2. v2(sock, "sync", account="…", cursor="", window=30, limit=50, bodies=True)"""
    return rpc(socket_path, {"v": 2, "op": op, **campos})


def sincroniza(socket_path, cuenta, cursor="", window=0, limit=100, bodies=False):
    """Repite `sync` mientras haya más páginas. Devuelve (mensajes, idos, cursor, respuestas)."""
    mensajes, idos, respuestas = [], [], []
    while True:
        r = v2(socket_path, "sync", account=cuenta, cursor=cursor, window=window, limit=limit, bodies=bodies)
        respuestas.append(r)
        if not r.get("ok"):
            return mensajes, idos, cursor, respuestas
        mensajes += r["messages"]
        idos += r["gone"]
        cursor = r["cursor"]
        if not r["more"]:
            return mensajes, idos, cursor, respuestas


if __name__ == "__main__":
    # python3 proveedor.py /ruta/al.sock '{"v":2,"op":"accounts"}'
    print(json.dumps(rpc(sys.argv[1], json.loads(sys.argv[2])), ensure_ascii=False, indent=1))
