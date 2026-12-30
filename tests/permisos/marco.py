"""Marco de la batería funcional de «Equipo y permisos».

Reúne lo que comparten todos los bloques de `tests/permisos.py`:

* `Catalogo`: lee de `src/perms.rs` las acciones, los módulos, las plantillas de rol
  y la tabla de rutas, y calcula con ellas lo que cada perfil DEBE poder hacer. Las
  expectativas salen de ahí, nunca de lo que responde el servidor.
* `Bloque`: registro de comprobaciones con nombre legible, fallos, hallazgos
  conocidos del producto y comprobaciones no ejecutadas.
* `Empresa`: copia aislada de la empresa ficticia de `demo.py`, con inicio de sesión
  perezoso, códigos TOTP sin repetir, cliente del conector remoto (MCP), agente
  local y lectura del registro de actividad desde la copia de seguridad.

Todos los datos son ficticios y nada sale de la instancia de prueba.
"""
import base64, hashlib, hmac, html, http.client, json, os, pathlib, random, re, shutil, socket, struct, subprocess, sys, tempfile, time, urllib.parse

AQUI = pathlib.Path(__file__).resolve().parent
RAIZ = AQUI.parents[1]
sys.path.insert(0, str(AQUI))
sys.path.insert(0, str(AQUI.parent / "importacion"))
from demo import Instancia, montar, login, EQUIPO, OWNER, D, dia  # noqa: E402
from crm import acceso, Respuesta, text, forms, form, setv, leer_csv, Libro  # noqa: E402,F401

BIN = str(os.environ.get("BIN") or RAIZ / "target/release/pulsepyme")
EQ = "/ajustes/equipo"
US = EQ + "/usuarios"


# ─────────────────────────── catálogo de permisos ───────────────────────────
class Catalogo:
    """Lo que dice `src/perms.rs`, leído como texto: es la referencia de las pruebas."""

    def __init__(self, fuente=RAIZ / "src/perms.rs"):
        s = pathlib.Path(fuente).read_text(encoding="utf-8")
        pares = lambda nombre: re.findall(r"(\w+) = \"([a-z_-]+)\"", re.search(r"catalog!\(" + nombre + r",.*?\{(.*?)\}\);", s, re.S)[1])
        self.acciones = dict(pares("A"))  # Ver → ver
        self.modulos = dict(pares("M"))  # Mando → mando
        self.campos = dict(pares("Field"))
        self.letras = {l: self.acciones[a] for a, l in re.findall(r"A::(\w+) => '([A-Z])'", s)}
        self.niveles = {n: int(v) for n, v in re.findall(r"pub const (NONE|OWN|SHARED|TEAM|DEPT|ALL): u8 = (\d);", s)}
        m = lambda x: self.modulos[x]
        a = lambda x: self.acciones[x]
        # Módulos: acciones que existen y módulos que hay que poder ver.
        self.existe, self.necesita, self.con_alcance = {}, {}, {}
        cuerpo = s[s.index("pub const INFO") : s.index("impl M {")]
        for trozo in cuerpo.split("Info {")[1:]:
            mod = m(re.search(r"m: M::(\w+)", trozo)[1])
            actos = trozo[trozo.index("acts:") : trozo.index("needs:")]
            self.existe[mod] = [a(x) for x in re.findall(r"A::(\w+)", actos)]
            self.necesita[mod] = [m(x) for x in re.findall(r"M::(\w+)", trozo[trozo.index("needs:") :])]
            self.con_alcance[mod] = "scoped: true" in trozo
        self.con_precio = [m(x) for x in re.findall(r"M::(\w+)", re.search(r"pub const PRICED[^=]*=\s*\[(.*?)\];", s, re.S)[1])]
        self.con_dinero = [a(x) for x in re.findall(r"A::(\w+)", re.search(r"const WITH_MONEY[^=]*=\s*\[(.*?)\];", s, re.S)[1])]
        # Plantillas de rol.
        consts = dict(re.findall(r"pub const (OWNER|ADMIN|SALES|CUSTOM): &str = \"([a-z-]+)\";", s))
        self.propietario, self.administrador = consts["OWNER"], consts["ADMIN"]
        self.plantillas, self.ocultos, self.nombres = {}, {}, {}
        cuerpo = s[s.index("pub const TEMPLATES") : s.index("impl Template {")]
        for trozo in cuerpo.split("Template {")[1:]:
            ident = re.search(r"id: (?:\"([a-z-]+)\"|(\w+)),", trozo)
            rol = ident[1] or consts[ident[2]]
            self.nombres[rol] = re.search(r"name: \"([^\"]+)\"", trozo)[1]
            celdas = {}
            for mod, letras, nivel in re.findall(r"\(M::(\w+), \"([A-Z]+)\", (\w+)\)", trozo):
                for l in letras:
                    celdas[(m(mod), self.letras[l])] = self.niveles[nivel]
            if rol in (self.propietario, self.administrador):
                celdas = {(mod, act): self.niveles["ALL"] for mod, actos in self.existe.items() for act in actos}
            self.plantillas[rol] = celdas
            self.ocultos[rol] = {self.campos[f] for f in re.findall(r"Field::(\w+)", trozo[trozo.index("hidden:") :])}
        # Tabla de rutas.
        lista = lambda t: [(m(x), a(y)) for x, y in re.findall(r"\(M::(\w+), A::(\w+)\)", t)]
        nombradas = {n: (tipo.lower(), lista(t)) for n, tipo, t in re.findall(r"const (\w+): Need = Need::(Any|All)\(&\[(.*?)\]\);", s, re.S)}
        cuerpo = s[s.index("const RULES: &[Rule]") : s.index("fn matches(")]
        self.reglas = []
        for verbo, ruta, need in re.findall(r"\b(get|post)\(\s*\"([^\"]+)\",\s*(Need::Open|Need::(?:Any|All)\(&\[.*?\]\)|[A-Z_]+),\s*M::\w+,?\s*\)", cuerpo, re.S):
            if need == "Need::Open":
                exige = ("open", [])
            elif need.startswith("Need::"):
                exige = (need[6:9].lower(), lista(need))
            else:
                exige = nombradas[need]
            self.reglas.append((verbo == "post", ruta, exige))
        assert len(self.plantillas) == 12 and len(self.reglas) > 80, "no se ha podido leer src/perms.rs"

    # Reproduce `Cells::normalized`: lo que no se puede ver no concede nada.
    def normalizar(self, celdas):
        c = dict(celdas)
        g = lambda mod, act: c.get((mod, act), 0)
        for _ in range(3):
            for mod in self.modulos.values():
                tapado = any(g(n, "ver") == 0 and not (n == "contactos" and g("leads", "ver") > 0) for n in self.necesita[mod])
                ver = 0 if tapado else g(mod, "ver")
                for act in self.acciones.values():
                    tope = ver if act in self.existe[mod] else 0
                    # Lo que lleva importes no llega más lejos que el permiso de verlos.
                    if mod in self.con_precio and act in self.con_dinero:
                        tope = min(tope, g(mod, "importes"))
                    elif mod == "contratos" and act in ("descargar", "enviar"):
                        tope = min(tope, g("presupuestos", "importes"))
                    c[(mod, act)] = min(g(mod, act), tope)
        return {k: v for k, v in c.items() if v}

    def rol(self, ident):
        """Celdas efectivas de un rol predefinido."""
        return self.normalizar(self.plantillas[ident])

    def exige(self, post, ruta):
        """Lo que pide una ruta (gana la regla más concreta). `None`: la ruta no existe."""
        ruta = ("/crm" + ruta).rstrip("/")
        mejor, peso = None, -1
        for p, patron, need in self.reglas:
            if p != post:
                continue
            a, b = patron.split("/"), ruta.split("/")
            if len(a) != len(b) or any(not (x == y or (x == "*" and y)) for x, y in zip(a, b)):
                continue
            literales = sum(1 for x in a if x != "*")
            if literales >= peso:
                mejor, peso = need, literales
        return mejor

    @staticmethod
    def cumple(need, celdas):
        tipo, lista = need
        if tipo == "open":
            return True
        tiene = [celdas.get(par, 0) > 0 for par in lista]
        return all(tiene) if tipo == "all" else any(tiene)

    def puede(self, celdas, mod, act):
        return celdas.get((mod, act), 0) > 0


# ───────────────────────────── comprobaciones ─────────────────────────────
class Bloque:
    def __init__(self, clave, titulo, hallazgos, detalle=False):
        self.clave, self.titulo, self.catalogo_hallazgos, self.detalle = clave, titulo, hallazgos, detalle
        self.n, self.fallos, self.conocidos, self.corregidos, self.omitidas, self.notas = 0, [], [], [], [], []

    def ok(self, nombre, cond, detalle=""):
        """Comprobación normal: debe cumplirse."""
        self.n += 1
        if not cond:
            self.fallos.append((nombre, str(detalle)[:700]))
        if self.detalle:
            print(f"    {'ok   ' if cond else 'FALLO'} {nombre}", flush=True)
        return bool(cond)

    def igual(self, nombre, obtenido, esperado):
        return self.ok(nombre, obtenido == esperado, f"obtenido {obtenido!r}; esperado {esperado!r}")

    def estado(self, nombre, r, *esperados):
        return self.ok(nombre, r.status in esperados, f"respuesta {r.status} {resumen(r)}; esperado {' o '.join(map(str, esperados))}")

    def contiene(self, nombre, r, *textos):
        cuerpo = r if isinstance(r, str) else r.text
        faltan = [t for t in textos if t not in cuerpo]
        return self.ok(nombre, not faltan, f"falta {faltan!r} en: {resumen(r)}")

    def sin(self, nombre, r, *textos):
        cuerpo = r if isinstance(r, str) else r.text
        sobran = [t for t in textos if t in cuerpo]
        return self.ok(nombre, not sobran, f"aparece {sobran!r}")

    def hallazgo(self, clave, nombre, cond, detalle=""):
        """Comprobación que hoy NO se cumple por un defecto conocido del producto.

        No se rebaja: sigue comprobando el comportamiento correcto. Si falla, se anota
        como fallo esperado con su etiqueta; si pasa, avisa de que ya no se reproduce."""
        assert clave in self.catalogo_hallazgos, clave
        self.n += 1
        (self.corregidos if cond else self.conocidos).append((clave, nombre, str(detalle)[:700]))
        if self.detalle:
            print(f"    {'ok    (hallazgo ' + clave + ' ya no se reproduce)' if cond else 'FALLO ESPERADO [' + clave + ']'} {nombre}", flush=True)
        return bool(cond)

    def omitir(self, nombre, motivo):
        self.omitidas.append((nombre, motivo))

    def nota(self, texto):
        self.notas.append(texto)


MESES = ("enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre")


def dicha(t):
    """Una fecha con su hora, como se dice en pantalla: «24 dic · 21:52», con el año si no es el actual."""
    d = time.localtime(t)
    return f"{d.tm_mday} {MESES[d.tm_mon - 1][:3]}" + ("" if d.tm_year == time.localtime().tm_year else f" {d.tm_year}") + time.strftime(" · %H:%M", d)


def resumen(r, n=260):
    """Texto visible de una respuesta, para los mensajes de fallo."""
    cuerpo = r if isinstance(r, str) else r.text
    return visible(cuerpo)[-n:] if len(cuerpo) > 4000 else visible(cuerpo)[:n]


def visible(pagina):
    """Texto que una persona lee en la página: sin estilos, guiones ni etiquetas."""
    s = re.sub(r"<(script|style|svg)\b.*?</\1>", " ", pagina, flags=re.S)
    s = re.sub(r"<[^>]+>", " ", s)
    return re.sub(r"\s+", " ", html.unescape(s)).strip()


def principal(pagina):
    """Texto de la zona principal (sin el menú lateral ni la cabecera)."""
    m = re.search(r"<main[^>]*>(.*)</main>", pagina, re.S)
    return visible(m.group(1) if m else pagina)


def menu(pagina):
    """Enlaces del menú lateral."""
    return set(re.findall(r"href='(/crm[^'#?]*)", "".join(re.findall(r"<nav.*?</nav>", pagina, re.S))))


def totp(semilla, paso):
    mac = hmac.new(base64.b32decode(semilla), struct.pack(">Q", paso), hashlib.sha1).digest()
    i = mac[-1] & 15
    return "%06d" % ((int.from_bytes(mac[i : i + 4], "big") & 0x7FFFFFFF) % 1000000)


def pedir(ruta_socket, metodo, url, cabeceras, cuerpo=None):
    """Una petición HTTP por un socket Unix. La petición sale entera en un solo envío:
    si el servidor responde y cierra antes de leer el cuerpo, la respuesta se lee igual."""
    if isinstance(cuerpo, str):
        cuerpo = cuerpo.encode("utf-8")
    cuerpo = cuerpo or b""
    todas = {"host": "localhost", "connection": "close", **cabeceras}
    lineas = [f"{metodo} {url} HTTP/1.1"] + [f"{k}: {v}" for k, v in todas.items()]
    if metodo == "POST":
        lineas.append(f"content-length: {len(cuerpo)}")
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(120)
    s.connect(ruta_socket)
    try:
        try:
            s.sendall("\r\n".join(lineas).encode("latin-1", "replace") + b"\r\n\r\n" + cuerpo)
        except (BrokenPipeError, ConnectionResetError):
            pass
        r = http.client.HTTPResponse(s, method=metodo)
        r.begin()
        datos = r.read()
        return r.status, acceso.cabeceras(r.getheaders()), datos
    finally:
        s.close()


# ───────────────────────────── empresa ficticia ─────────────────────────────
_MOLDE = {}


def molde():
    """Monta una vez la empresa ficticia de `demo.py` y la deja parada como molde."""
    if not _MOLDE:
        raiz = tempfile.mkdtemp(prefix="pul-permisos-")
        os.makedirs(raiz + "/molde")
        c = Instancia(dir=raiz + "/molde", exe=BIN).start()
        try:
            info = montar(c)
        finally:
            c.stop()
        _MOLDE.update(raiz=raiz, info=info, paso=int(time.time() // 30))
    return _MOLDE


def limpiar():
    if _MOLDE:
        shutil.rmtree(_MOLDE["raiz"], ignore_errors=True)
        _MOLDE.clear()


_RELOJ = {}


def reloj_compilado():
    """Compila el reloj de pruebas (`reloj.c`). Devuelve la ruta o None si no hay compilador."""
    if "so" not in _RELOJ:
        _RELOJ["so"] = None
        cc = shutil.which("gcc") or shutil.which("cc")
        if cc:
            destino = os.path.join(molde()["raiz"], "reloj.so")
            r = subprocess.run([cc, "-shared", "-fPIC", "-O2", "-o", destino, str(AQUI / "reloj.c"), "-ldl"], capture_output=True)
            if r.returncode == 0:
                _RELOJ["so"] = destino
    return _RELOJ["so"]


class Empresa(Instancia):
    """Copia aislada del molde. `con Empresa() as c:` → `c.como("laura").get("/contactos")`."""

    _n = 0

    def __init__(self, reloj=None, env=None, exe=None, vacia=False):
        mo = molde()
        if reloj is None:
            # Con el reloj de pruebas, pedir varios códigos TOTP seguidos no obliga a esperar
            # al siguiente intervalo de 30 s. MOS_SIN_RELOJ=1 lo desactiva (la batería tarda más).
            reloj = not os.environ.get("MOS_SIN_RELOJ") and hay_reloj()
        Empresa._n += 1
        destino = f"{mo['raiz']}/copia{Empresa._n}"
        if vacia:
            os.makedirs(destino)
        else:
            shutil.copytree(mo["raiz"] + "/molde", destino, ignore=shutil.ignore_patterns("*.sock", "salida.log", "demo.json"))
        extra = dict(env or {})
        self.archivo_reloj = None
        if reloj:
            so = reloj_compilado()
            if not so:
                raise RuntimeError("sin compilador de C: no se puede usar el reloj de pruebas")
            self.archivo_reloj = destino + "/reloj.bin"
            pathlib.Path(self.archivo_reloj).write_bytes(struct.pack("<qq", 0, 0))
            extra.update(LD_PRELOAD=so, MOS_RELOJ=self.archivo_reloj)
        super().__init__(env=extra, dir=destino, exe=exe or BIN)
        self.mono, self.real = 0, 0
        self.info = mo["info"]
        self.ids = {} if vacia else {k: v["id"] for k, v in self.info["usuarios"].items()}
        self.grupos = {} if vacia else dict(self.info["grupos"])
        self.rol_a_medida = self.info["rol_a_medida"]
        if not vacia:
            self.seeds = dict(self.info["semillas"])
        self.pasos = {} if vacia else {w: mo["paso"] for w in self.seeds}
        self.sin_acceso = set()

    def close(self):
        self.stop()
        shutil.rmtree(self.dir, ignore_errors=True)

    # ── reloj de pruebas ──
    def adelantar(self, sesiones=0, fechas=0):
        """Adelanta el reloj monótono (sesiones) y/o el de pared (fechas) de esta instancia."""
        assert self.archivo_reloj, "instancia sin reloj de pruebas"
        self.mono += sesiones
        self.real += fechas
        with open(self.archivo_reloj, "r+b") as f:
            f.write(struct.pack("<qq", self.mono, self.real))

    # ── segundo factor ──
    def ahora(self):
        return int((time.time() + self.real) // 30)

    def codigo(self, who=OWNER):
        """Código válido ahora y que `who` no ha usado todavía en esta instancia."""
        who = login(who) if "@" not in who else who
        while True:
            ahora = self.ahora()
            paso = max(self.pasos.get(who, 0) + 1, ahora - 1)
            if paso <= ahora + 1:
                break
            if self.archivo_reloj:
                self.adelantar(fechas=30)
            else:
                time.sleep(1)
        self.pasos[who] = paso
        return totp(self.seeds[who], paso)

    def codigo_malo(self, who=OWNER):
        """Seis cifras que no son ninguno de los códigos válidos en este momento."""
        who = login(who) if "@" not in who else who
        buenos = {totp(self.seeds[who], self.ahora() + d) for d in range(-3, 4)}
        return next(x for x in ("000000", "123456", "654321", "111111", "999999", "424242", "135790", "246802") if x not in buenos)

    def alta_2fa(self, who, enlace=None):
        """Primer acceso, con su enlace si ha recibido uno: elige contraseña y vincula la aplicación
        autenticadora. Devuelve la respuesta final."""

        def primero(semilla):
            self.seeds[who], self.pasos[who] = semilla, self.ahora()
            return totp(semilla, self.pasos[who])

        r, semilla = acceso.alta(self.puerta(who), primero, ruta="/unirse/" + enlace if enlace else "/acceso")
        if not semilla:
            return None
        if acceso.sesion(r):
            self.sessions[who] = acceso.sesion(r)
        return r

    def con_clave(self, who, clave=acceso.CLAVE):
        """El primer paso de una entrada: correo y contraseña. Devuelve el pase para el segundo, o None."""
        who = login(who) if "@" not in who else who
        return acceso.pase(self.post("/acceso", {"action": "entrar", "correo": who, "clave": clave}, who=who, cookie="").text)

    def con_codigo(self, who, codigo, clave=acceso.CLAVE):
        """Una entrada con la contraseña buena y ese código. Devuelve la respuesta al código."""
        who = login(who) if "@" not in who else who
        return self.post("/acceso", {"ticket": self.con_clave(who, clave) or "", "code": codigo}, who=who, cookie="")

    def entrar(self, who=OWNER, guardar=True):
        """Abre una sesión nueva con la contraseña y el segundo factor. Devuelve la cookie o None."""
        who = login(who) if "@" not in who else who
        cookie = acceso.sesion(acceso.entrar(self.puerta(who), who, lambda: self.codigo(who)))
        if not cookie:
            self.sin_acceso.add(who)
            return None
        self.sin_acceso.discard(who)
        if guardar:
            self.sessions[who] = cookie
        return cookie

    def req(self, method, path, body=None, ctype=None, who=None, origin=None, cookie=None, headers=None):
        who = who or OWNER
        if cookie is None and who not in self.sessions and who in self.seeds and who not in self.sin_acceso and self.proc:
            self.entrar(who)
        h = {"tailscale-user-login": who, "cookie": self.sessions.get(who, "") if cookie is None else cookie, "accept": "text/html"}
        origin = self.origen if origin is None else origin
        if method == "POST":
            h["cookie"] = acceso.aparte(h["cookie"], self)
            if origin:
                h["origin"] = origin
            h["content-type"] = ctype or "application/x-www-form-urlencoded"
        h.update(headers or {})
        return Respuesta(*pedir(self.sock, method, "/crm" + path, h, body))

    def reiniciar(self, exe=None):
        """Para y arranca la instancia (las sesiones viven en memoria: se pierden)."""
        self.stop()
        if exe:
            self.exe = exe
        self.sessions.clear()
        self.sin_acceso.clear()
        return self.start()

    # ── estado, por la copia de seguridad ──
    def salida(self):
        """Lo que el proceso ha escrito por su salida estándar y de errores."""
        self.log.flush()
        return open(os.path.join(self.dir, "salida.log"), encoding="utf-8", errors="replace").read()

    def copia(self, exe=None):
        r = subprocess.run([exe or self.exe, "snapshot"], env=self.env(), capture_output=True, timeout=120)
        if r.returncode != 0:
            raise RuntimeError("la copia de seguridad falla: " + r.stderr.decode("utf-8", "replace")[-300:])
        return r.stdout

    def estado(self):
        """Cabecera de la copia: fichas, tablero, directorio…"""
        return json.loads(self.copia().split(b"\n", 1)[0])

    def registro(self):
        """Apuntes del registro de actividad (tal como salen en la copia)."""
        raw = self.copia()
        cab = json.loads(raw.split(b"\n", 1)[0])
        n = cab.get("audit", 0)
        lineas = [l for l in raw.split(b"\n") if l]
        # Correo: detrás del registro van las líneas del correo (cuentas, mensajes, salida y ajustes).
        fin = len(lineas) - sum((cab.get("mail") or {}).values()) - cab.get("whatsapp", 0)
        return [json.loads(l) for l in lineas[fin - n : fin]] if n else []

    def usuario(self, ident):
        """Ficha de directorio de una persona, por clave de la plantilla, id o login."""
        if isinstance(ident, str) and "@" not in ident:
            ident = self.ids[ident]
        for u in self.estado()["org"]["users"]:
            if u["id"] == ident or u["login"] == ident:
                return u
        return None

    def ficha(self, ident):
        return next((x for x in self.estado()["contacts"] if x["id"] == ident), None)

    # ── conector remoto (MCP) ──
    def mcp(self, clave, metodo, params=None, origen=None):
        cab = {"content-type": "application/json", "accept": "application/json, text/event-stream"}
        if clave:
            cab["authorization"] = "Bearer " + clave
        if origen:
            cab["origin"] = origen
        msg = {"jsonrpc": "2.0", "id": 1, "method": metodo}
        if params is not None:
            msg["params"] = params
        estado, _, cuerpo = pedir(self.dir + "/mcp.sock", "POST", "/mcp", cab, json.dumps(msg))
        try:
            return estado, json.loads(cuerpo.decode("utf-8", "replace"))
        except ValueError:
            return estado, cuerpo.decode("utf-8", "replace")

    def herramientas(self, clave):
        st, b = self.mcp(clave, "tools/list")
        return sorted(t["name"] for t in b["result"]["tools"]) if st == 200 and isinstance(b, dict) and "result" in b else (st, b)

    def usar(self, clave, nombre, **args):
        """Llama a una herramienta. Devuelve (correcto, datos o mensaje de error)."""
        st, b = self.mcp(clave, "tools/call", {"name": nombre, "arguments": args})
        if st != 200 or not isinstance(b, dict):
            return False, f"HTTP {st} {str(b)[:200]}"
        if "error" in b:
            return False, b["error"].get("message", "")
        res = b["result"]
        texto = res["content"][0]["text"] if res.get("content") else ""
        if res.get("isError"):
            return False, texto
        try:
            return True, json.loads(texto)
        except ValueError:
            return True, texto

    def clave_mcp(self, who, etiqueta, permisos, codigo=None):
        """Crea una clave de conector. Devuelve (clave o None, respuesta)."""
        datos = [("op", "create"), ("label", etiqueta)] + [(p, "on") for p in permisos]
        if codigo:
            datos.append(("codigo", codigo))
        r = self.post("/ajustes/mcp", datos, who=login(who) if "@" not in who else who)
        m = re.search(r"value='(pul_[^']+)'", r.text)
        return (m[1] if m else None), r

    # ── asistente de IA ──
    def preguntar(self, who, pregunta):
        """Pregunta al asistente. Devuelve (respuesta en texto, tarjeta de la propuesta nueva o '',
        id de la solicitud que ha creado esta pregunta o None, respuesta HTTP)."""
        cli = self.como(who)
        antes = {x["id"] for x in self.estado()["org"]["requests"]}
        r = cli.post("/chat", {"id": 0, "q": pregunta})
        pagina = cli.get("/chat").text
        respuestas = re.findall(r"<div class='bubble reply'><small>Asistente</small>(.*?)</div>", pagina, re.S)
        texto = visible(respuestas[-1].replace("<br>", "\n")) if respuestas and r.status == 303 else ""
        nuevas = [x["id"] for x in self.estado()["org"]["requests"] if x["id"] not in antes]
        ident = nuevas[-1] if nuevas else None
        tarjeta = ""
        for t in re.findall(r"<article class=review>(.*?)</article>", pagina, re.S):
            if ident and re.search(rf"name=id value='?{ident}\b", t):
                tarjeta = t
        return texto, tarjeta, ident, r


ELEGIDA = {"clave": acceso.CLAVE, "clave2": acceso.CLAVE}  # la contraseña, escrita las dos veces


def enlace_invitacion(r_o_texto):
    """Enlace de un solo uso que el CRM enseña una vez tras invitar o restablecer el acceso."""
    cuerpo = r_o_texto if isinstance(r_o_texto, str) else r_o_texto.text
    m = re.search(r"/crm/unirse/([0-9a-f]{64})", cuerpo)
    return m[1] if m else None


def seguir(c, r, who=None):
    """Sigue la redirección de un POST y devuelve la página resultante (con el aviso)."""
    if r.status in (302, 303) and r.location:
        return c.get(r.location, who=who)
    return r


# ───────────────────────── formularios de permisos ─────────────────────────
def matriz_de(pagina):
    """Campos de la matriz de un rol tal como los enviaría el navegador."""
    campos = []
    for m in re.finditer(r"<select name='([vwi]\.[a-z_-]+)'[^>]*>(.*?)</select>", pagina, re.S):
        sel = re.search(r"<option value='(\d)' selected", m.group(2))
        if sel:
            campos.append((m.group(1), sel.group(1)))
    for m in re.finditer(r"<input type=checkbox name='((?:a\.[a-z_-]+\.[a-z]+)|(?:c\.[a-z]+))'[^>]*>", pagina):
        if " checked" in m.group(0):
            campos.append((m.group(1), "ocultar" if m.group(1).startswith("c.") else "on"))
    return campos


def guardar_rol(c, who, rol, nombre, quitar=(), poner=(), alcance=None, descripcion="", codigo=None):
    """Guarda la matriz de un rol desde su formulario, quitando o marcando casillas.

    `quitar` y `poner` son listas de "modulo.accion" (o "c.campo" para ocultar un dato);
    `alcance` es {"v.modulo", "w.modulo" o "i.modulo": nivel}, como «Ve», «Actúa sobre» y «Ve importes de»."""
    cli = c.como(who)
    pagina = cli.get(f"{EQ}/roles/{rol}").text
    campos = [(n, v) for n, v in matriz_de(pagina) if n[2:] not in quitar and n not in quitar]
    for p in poner:
        nombre_campo = p if p.startswith("c.") else "a." + p
        if nombre_campo not in [n for n, _ in campos]:
            campos.append((nombre_campo, "ocultar" if p.startswith("c.") else "on"))
    for n, v in (alcance or {}).items():
        campos = [(x, y) for x, y in campos if x != n] + [(n, str(v))]
    campos += [("nombre", nombre), ("descripcion", descripcion), ("guardar", "1")]
    if codigo:
        campos.append(("codigo", codigo))
    return cli.post(f"{EQ}/roles/{rol}", campos)


def tal_cual(pagina, accion):
    """Los campos del formulario de la matriz (el de un rol o el de una persona), como los mandaría un
    navegador sin tocar nada."""
    f = next(x for x in re.findall(rf"<form method=post action='/crm{accion}'[^>]*>(.*?)</form>", pagina, re.S) if "class=mxg" in x)
    campos = []
    for m in re.finditer(r"<select name='([^']+)'[^>]*>(.*?)</select>|<input ([^>]*)>", f, re.S):
        if m[1]:
            campos.append((m[1], re.search(r"<option value='([^']*)' selected", m[2])[1]))
            continue
        nombre, valor = (re.search(rf"\b{x}='?([^' ]*)", m[3]) for x in ("name", "value"))
        if nombre and ("type=checkbox" not in m[3] or " checked" in m[3]):
            campos.append((nombre[1], html.unescape(re.search(r"value='([^']*)'", m[3])[1]) if "value='" in m[3] else valor[1] if valor else "on"))
    return campos


def cambia(campos, **por):
    """Los mismos campos con otros valores: `cambia(campos, ov__contactos=3)`. None quita el campo."""
    por = {k.replace("__", "."): v for k, v in por.items()}
    return [(k, v) for k, v in campos if k not in por] + [(k, str(v)) for k, v in por.items() if v is not None]


def celdas_rol(c, rol):
    """Celdas guardadas de un rol, como {(módulo, acción): alcance}."""
    r = next((x for x in c.estado()["org"]["roles"] if x["id"] == rol), None)
    if r is None:
        return None
    return {(m, a): v for m, fila in r["cells"].items() for a, v in fila.items()}


def rol_por_nombre(c, nombre):
    return next((x for x in c.estado()["org"]["roles"] if x["name"] == nombre), None)


def ultimo(c, accion=None, **campos):
    """Último apunte del registro que casa con la acción y los campos dados (subcadenas)."""
    for e in reversed(c.registro()):
        if accion and e["action"] != accion:
            continue
        if all(str(v) in str(e.get(k, "")) for k, v in campos.items()):
            return e
    return None


def personales(c, who, destino, campos=()):
    """Guarda los ajustes personales de una persona: `p.<módulo>.<acción>` = alcance
    (0 = denegación expresa) y `c.<campo>` = ocultar|mostrar. Sustituye los anteriores."""
    uid = c.ids[destino] if isinstance(destino, str) else destino
    return c.como(who).post(f"{US}/{uid}", [("convertido", "1")] + list(campos))


def efectivos(c, who, destino):
    """Página «Permisos efectivos» de una persona: {(módulo, acción): (concedido, origen)} y su texto."""
    uid = c.ids[destino] if isinstance(destino, str) else destino
    r = c.como(who).get(f"{US}/{uid}?ver=permisos")
    filas = {}
    for d in re.findall(r"<details class=eff>(.*?)</details>", r.text, re.S):
        mod = html.unescape(re.search(r"<b>(.*?)</b>", d)[1])
        for marca, origen in re.findall(r"<dt>(.*?)<dd>(.*?)<small>", d, re.S):
            filas[(mod, html.unescape(marca[2:]))] = (marca.startswith("✓"), html.unescape(origen))
    return filas, principal(r.text), r


def hay_reloj():
    """¿Se puede usar el reloj de pruebas (hace falta un compilador de C)?"""
    return reloj_compilado() is not None


def en_disco(c, *secretos):
    """Archivos de datos de la instancia que contienen alguno de los textos dados (en claro
    o, si son hexadecimales, también en binario). Para comprobar que un secreto no se guarda."""
    agujas = []
    for s in secretos:
        agujas.append(s.encode())
        try:
            agujas.append(bytes.fromhex(s))
        except ValueError:
            pass
    donde = []
    for p in sorted(pathlib.Path(c.dir).iterdir()):
        if p.is_file() and not p.name.endswith((".sock", ".so", ".bin")):
            datos = p.read_bytes()
            if any(a in datos for a in agujas):
                donde.append(p.name)
    return donde


def personas(pagina):
    """Nombres que aparecen en la lista de usuarios, en orden."""
    return [html.unescape(x) for x in re.findall(r"<a class=person[^>]*>.*?<b>(.*?)</b>", pagina, re.S)]


def invitacion(c, usuario):
    """Última invitación (o enlace de restablecimiento) creada para una persona."""
    uid = usuario if isinstance(usuario, int) else c.usuario(usuario)["id"]
    lista = [i for i in c.estado()["org"]["invites"] if i["user"] == uid]
    return lista[-1] if lista else None
