#!/usr/bin/env python3
"""Pruebas del conector de Google. Sin red, sin CRM y sin credenciales.

Un Gmail falso en memoria (clase Gmail) implementa la función `http` del conector. Las únicas
conexiones que se abren son sockets Unix temporales y, para probar la función `request`, un
servidor HTTP propio en 127.0.0.1. Todas las direcciones, claves y mensajes son ficticios.

    python3 google/test_connector.py            # todo
    python3 google/test_connector.py Envio      # solo las clases o casos que contengan «Envio»
"""
import base64, hashlib, html, http.server, json, os, re, socket, stat, subprocess, sys, tempfile, threading, time, unittest
from email import policy
from email.message import EmailMessage
from email.parser import BytesParser
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

sys.path.insert(0, str(Path(__file__).resolve().parent))
import connector as K
from connector import Connector, Failure, classify
from calendario_falso import Calendario
from cryptography.fernet import Fernet

ORIGIN = "https://crm.example"
REDIRECT = ORIGIN + "/crm/ajustes/correo/google/retorno"
CLIENT = {"id": "1234567890-falso.apps.googleusercontent.com", "secret": "secreto-de-cliente-falso-7c1"}
A, B, C = "ventas@taller.example", "soporte@taller.example", "direccion@taller.example"
WALL = 1_766_300_000            # «ahora» del Gmail falso (segundos)
FULL_MODIFY = K.SCOPE + "gmail.modify"
PIXEL = base64.b64decode("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNkYPhfDwAChwGA60e6kgAAAABJRU5ErkJggg==")


# ───────────────────────── Gmail falso ─────────────────────────

def mail(sender="Marta Ruiz <marta@cliente.example>", to=A, subject="Consulta", text="Hola, ¿qué tal?", page=None, mid=None, **headers):
    """Mensaje RFC 822 de prueba (bytes)."""
    m = EmailMessage(policy=policy.SMTP)
    m["From"], m["To"], m["Subject"] = sender, to, subject
    m["Message-ID"] = mid or "<%s@cliente.example>" % os.urandom(6).hex()
    for k, v in headers.items(): m[k.replace("_", "-")] = v
    if text is not None: m.set_content(text)
    if page is not None:
        if text is None: m.set_content(page, subtype="html")
        else: m.add_alternative(page, subtype="html")
    return m


class Box:
    def __init__(self, email, gmail):
        self.email, self.g = email, gmail
        self.msgs, self.hist, self.atts = {}, [], {}
        self.hid, self.floor, self.seq = 5000, 0, 0

    def bump(self, **change):
        self.hid += 1
        self.hist.append(dict(id=str(self.hid), **change))

    def brief(self, m): return dict(id=m["id"], threadId=m["threadId"], labelIds=list(m["labelIds"]))

    def add(self, raw, labels=("INBOX", "UNREAD"), age=0, thread=None):
        if isinstance(raw, EmailMessage): raw = raw.as_bytes()
        self.seq += 1
        self.g.n += 1
        mid = "%016x" % (0x19b0c0de00000000 + self.g.n)             # único en todo el Gmail falso
        parsed = BytesParser(policy=policy.default).parsebytes(raw)
        plain = parsed.get_body(preferencelist=("plain",))
        try: preview = plain.get_content() if plain else ""
        except Exception: preview = ""
        m = dict(id=mid, threadId=thread or mid, labelIds=list(labels), raw=raw, snippet=html.escape(" ".join(preview.split())[:90], quote=True),
                 internalDate=str(int(WALL - age * 86400) * 1000 + self.seq))
        self.msgs[mid] = m
        self.bump(messages=[self.brief(m)], messagesAdded=[dict(message=self.brief(m))])
        return mid

    def label(self, mid, add=(), remove=()):
        m = self.msgs[mid]
        for x in remove:
            if x in m["labelIds"]:
                m["labelIds"].remove(x)
                self.bump(messages=[self.brief(m)], labelsRemoved=[dict(message=self.brief(m), labelIds=[x])])
        for x in add:
            if x not in m["labelIds"]:
                m["labelIds"].append(x)
                self.bump(messages=[self.brief(m)], labelsAdded=[dict(message=self.brief(m), labelIds=[x])])

    def delete(self, mid):
        m = self.msgs.pop(mid)
        self.bump(messages=[self.brief(m)], messagesDeleted=[dict(message=self.brief(m))])

    def headers(self, part):
        return [dict(name=k, value=re.sub(r"\r?\n", "", str(v))) for k, v in part.items()]

    def part(self, m, p, pid):
        out = dict(partId=pid, mimeType=p.get_content_type(), filename=p.get_filename() or "", headers=self.headers(p))
        if p.get_content_maintype() == "multipart":
            out["body"] = dict(size=0)
            out["parts"] = [self.part(m, c, (pid + "." if pid else "") + str(i)) for i, c in enumerate(p.get_payload())]
            return out
        data = p.get_payload(0).as_bytes() if p.get_content_maintype() == "message" else (p.get_payload(decode=True) or b"")
        if out["filename"] or p.get_content_maintype() != "text" or len(data) > self.g.inline_max:
            ref = "ANGjdJ" + os.urandom(18).hex()        # distinto en cada lectura, como en Gmail
            self.atts[ref] = (m["id"], data)
            out["body"] = dict(attachmentId=ref, size=len(data))
        else:
            if self.g.transcode: data = data.decode(p.get_content_charset() or "utf-8", "replace").encode()
            out["body"] = dict(size=len(data), data=base64.urlsafe_b64encode(data).decode())
        return out

    def view(self, m, fmt, wanted=()):
        base = dict(id=m["id"], threadId=m["threadId"], labelIds=list(m["labelIds"]), snippet=m["snippet"], historyId=str(self.hid),
                    internalDate=m["internalDate"], sizeEstimate=len(m["raw"]))
        if fmt == "minimal": return base
        if fmt == "raw": return dict(base, raw=base64.urlsafe_b64encode(m["raw"]).decode())
        parsed = BytesParser(policy=policy.compat32).parsebytes(m["raw"])
        if fmt == "metadata":
            wanted = {w.lower() for w in wanted}
            return dict(base, payload=dict(mimeType=parsed.get_content_type(), headers=[h for h in self.headers(parsed) if h["name"].lower() in wanted]))
        self.atts = {k: v for k, v in self.atts.items() if v[0] != m["id"]}      # los attachmentId anteriores dejan de valer
        return dict(base, payload=self.part(m, parsed, ""))

    def accept(self, raw, thread):
        if thread and not any(m["threadId"] == thread for m in self.msgs.values()): raise classify(404, "notFound")
        parsed = BytesParser(policy=policy.default).parsebytes(raw)
        if parsed["From"].addresses[0].addr_spec != self.email: raise classify(400, "invalidArgument")
        mid = self.add(raw, labels=("SENT",), thread=thread or None)
        self.g.sent.append((self.email, parsed, raw))
        return dict(id=mid, threadId=self.msgs[mid]["threadId"], labelIds=["SENT"])


class Gmail:
    """Implementa la función http del conector: OAuth, perfil, mensajes, historial, adjuntos, envío y etiquetas."""
    def __init__(self):
        self.boxes, self.codes, self.refresh, self.access = {}, {}, {}, {}
        self.secrets = {CLIENT["secret"]}
        self.calls, self.faults, self.sent = [], [], []
        self.now, self.latency, self.n = 50_000.0, 0.0, 0
        self.inline_max, self.transcode = 10**9, False
        self.lock = threading.RLock()
        self.gate, self.flying, self.peak = None, 0, 0

    def box(self, email):
        with self.lock: return self.boxes.setdefault(email, Box(email, self))

    def secret(self, prefix):
        self.n += 1
        value = "%s-%d-%s" % (prefix, self.n, os.urandom(9).hex())
        self.secrets.add(value)
        return value

    def consent(self, url, email=None, scopes=None):
        """El usuario acepta en Google: devuelve (state, code) como llegarían a la URL de retorno."""
        q = parse_qs(urlsplit(url).query)
        assert url.startswith(K.AUTH) and q["client_id"] == [CLIENT["id"]] and q["redirect_uri"] == [REDIRECT], url
        assert q["code_challenge_method"] == ["S256"] and q["access_type"] == ["offline"] and q["response_type"] == ["code"], url
        code = self.secret("codigo")
        self.codes[code] = dict(email=email or q["login_hint"][0], scopes=q["scope"][0].split() if scopes is None else scopes, challenge=q["code_challenge"][0])
        return q["state"][0], code

    def revoke(self, email):
        for grant in self.refresh.values():
            if grant["email"] == email: grant["revoked"] = True

    def expire_access(self, email):
        for t in self.access.values():
            if t["email"] == email: t["exp"] = 0

    def fault(self, match, make, times=1, skip=0, after=False):
        """Las próximas `times` llamadas cuya URL contenga `match` (saltando `skip`) fallan; con after, tras ejecutarse."""
        self.faults.append(dict(match=match, make=make, left=times, skip=skip, after=after))

    def count(self, match): return sum(1 for c in self.calls if match in c[0])

    def token(self, fields):
        if fields.get("client_id") != CLIENT["id"] or fields.get("client_secret") != CLIENT["secret"]: raise classify(401, "invalid_client")
        if fields["grant_type"] == "authorization_code":
            self.secrets.add(fields["code_verifier"])
            grant = self.codes.pop(fields["code"], None)
            proof = base64.urlsafe_b64encode(hashlib.sha256(fields["code_verifier"].encode()).digest()).decode().rstrip("=")
            if not grant or proof != grant["challenge"] or fields["redirect_uri"] != REDIRECT: raise classify(400, "invalid_grant")
            rt = self.secret("refresh")
            self.refresh[rt] = dict(email=grant["email"], scopes=grant["scopes"], revoked=False)
        else:
            assert fields["grant_type"] == "refresh_token"
            rt = fields["refresh_token"]
            if rt not in self.refresh or self.refresh[rt]["revoked"]: raise classify(400, "invalid_grant")
        at = self.secret("access")
        grant = self.refresh[rt]
        self.access[at] = dict(email=grant["email"], scopes=grant["scopes"], exp=self.now + 3599, rt=rt)
        out = dict(access_token=at, expires_in=3599, scope=" ".join(grant["scopes"]), token_type="Bearer")
        if fields["grant_type"] == "authorization_code": out["refresh_token"] = rt
        return out

    def __call__(self, url, fields=None, token=None, **kw):
        with self.lock:
            self.calls.append((url, fields, token, kw))
            self.now += self.latency
            self.flying += 1
            self.peak = max(self.peak, self.flying)
        try:
            gate = self.gate
            if gate and gate[0] in url:
                gate[1].set()
                assert gate[2].wait(30)
            with self.lock:
                late = None
                for f in self.faults:
                    if f["match"] in url and f["left"] > 0:
                        if f["skip"] > 0:
                            f["skip"] -= 1
                            continue
                        f["left"] -= 1
                        if not f["after"]: raise f["make"]()
                        late = f["make"]()
                        break
                out = self.serve(url, fields, token, kw)
                if late: raise late
                return out
        finally:
            with self.lock: self.flying -= 1

    def serve(self, url, fields, token, kw):
        assert set(kw) <= {"limit", "timeout", "blob", "body", "ctype"}, kw
        if url == K.TOKEN:
            assert token is None
            return self.token(fields)
        if url == K.REVOKE:
            grant = self.refresh.get(fields["token"])
            if not grant: raise classify(400, "invalid_token")
            self.revoke(grant["email"])
            return {}
        t = self.access.get(token)
        if not t or t["exp"] <= self.now or self.refresh[t["rt"]]["revoked"]: raise classify(401, "authError")
        box = self.box(t["email"])
        if url == K.UPLOAD:
            if K.SCOPE + "gmail.send" not in t["scopes"]: raise classify(403, "insufficientPermissions")
            edge = re.search(r'boundary="?([^";]+)', kw["ctype"])[1].encode()
            assert kw["ctype"].startswith("multipart/related"), kw["ctype"]
            pieces = bytes(kw["body"]).split(b"--" + edge)
            assert len(pieces) == 4 and pieces[0] == b"" and pieces[3] == b"--\r\n", [p[:40] for p in pieces]
            head, meta = pieces[1].split(b"\r\n\r\n", 1)
            assert b"application/json" in head and pieces[2].startswith(b"\r\nContent-Type: message/rfc822\r\n\r\n")
            return box.accept(pieces[2].split(b"\r\n\r\n", 1)[1][:-2], json.loads(meta).get("threadId"))
        assert url.startswith(K.API), url
        path, _, query = url[len(K.API):].partition("?")
        result = self.route(box, t["scopes"], path, parse_qs(query), fields, kw)
        raw = json.dumps(result).encode()
        if len(raw) > kw.get("limit", K.LIMIT): raise Failure("large")          # como el tope de request()
        return K.unpack(bytearray(raw), kw.get("blob"))

    def route(self, box, scopes, path, q, fields, kw):
        one = lambda k, d="": q.get(k, [d])[0]
        if path == "profile": return dict(emailAddress=box.email, messagesTotal=len(box.msgs), threadsTotal=len(box.msgs), historyId=str(box.hid))
        if path == "messages" and fields is None:
            items = sorted(box.msgs.values(), key=lambda m: -int(m["internalDate"]))
            if one("includeSpamTrash") != "true": items = [m for m in items if not {"SPAM", "TRASH"} & set(m["labelIds"])]
            for label in q.get("labelIds", []): items = [m for m in items if label in m["labelIds"]]
            for term in one("q").split():
                kind, _, value = term.partition(":")
                if kind == "newer_than":
                    assert value.endswith("d")
                    items = [m for m in items if int(m["internalDate"]) // 1000 >= WALL - int(value[:-1]) * 86400]
                elif kind == "rfc822msgid":
                    items = [m for m in items if (BytesParser(policy=policy.compat32).parsebytes(m["raw"], headersonly=True)["Message-ID"] or "").strip("<>") == value.strip("<>")]
                else: raise classify(400, "invalidArgument")
            if one("pageToken") and not re.fullmatch(r"p\d+", one("pageToken")): raise classify(400, "invalidArgument")
            off, size = int(one("pageToken", "p0")[1:]), int(one("maxResults", "100"))
            out = dict(resultSizeEstimate=len(items))
            if items[off:off + size]: out["messages"] = [dict(id=m["id"], threadId=m["threadId"]) for m in items[off:off + size]]
            if off + size < len(items): out["nextPageToken"] = "p%d" % (off + size)
            return out
        if path == "history":
            assert set(q["historyTypes"]) == {"messageAdded", "messageDeleted", "labelAdded", "labelRemoved"}, q
            start = int(one("startHistoryId"))
            if start < box.floor: raise classify(404, "notFound")
            records = [r for r in box.hist if int(r["id"]) > start]
            off, size = int(one("pageToken", "h0")[1:]), int(one("maxResults", "100"))
            out = dict(historyId=str(box.hid))
            if records[off:off + size]: out["history"] = records[off:off + size]
            if off + size < len(records): out["nextPageToken"] = "h%d" % (off + size)
            return out
        if path == "messages/send":
            if K.SCOPE + "gmail.send" not in scopes: raise classify(403, "insufficientPermissions")
            return box.accept(base64.urlsafe_b64decode(fields["raw"]), fields.get("threadId"))
        if path == "messages/batchModify":
            if FULL_MODIFY not in scopes: raise classify(403, "insufficientPermissions")
            if any(i not in box.msgs for i in fields["ids"]): raise classify(404, "notFound")
            for i in fields["ids"]: box.label(i, fields.get("addLabelIds", ()), fields.get("removeLabelIds", ()))
            return {}
        m = re.fullmatch(r"messages/([A-Za-z0-9_-]+)(?:/(trash|untrash|modify|attachments/([A-Za-z0-9_-]+)))?", path)
        assert m, "ruta inesperada: " + path
        if m[1] not in box.msgs: raise classify(404, "notFound")
        msg = box.msgs[m[1]]
        if m[3]:
            assert fields is None
            if m[3] not in box.atts or box.atts[m[3]][0] != m[1]: raise classify(404, "notFound")
            data = box.atts[m[3]][1]
            return dict(size=len(data), data=base64.urlsafe_b64encode(data).decode())
        if m[2]:
            if m[2] == "modify": assert fields is not None, "debe ser POST con JSON"
            else: assert fields is None and kw.get("body") == b"", "trash y untrash llevan el cuerpo vacío"
            if FULL_MODIFY not in scopes: raise classify(403, "insufficientPermissions")
            if m[2] == "trash": box.label(m[1], ["TRASH"], ["INBOX"])
            elif m[2] == "untrash": box.label(m[1], [], ["TRASH"])
            else: box.label(m[1], fields.get("addLabelIds", ()), fields.get("removeLabelIds", ()))
            return box.view(msg, "minimal")
        assert fields is None
        return box.view(msg, one("format", "full"), q.get("metadataHeaders", ()))


# ───────────────────────── base de los casos ─────────────────────────

class Caso(unittest.TestCase):
    modify = False

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="pul-google-v2-")
        self.state, self.run = Path(self.tmp.name, "estado"), Path(self.tmp.name, "ejecucion")
        self.state.mkdir()
        self.run.mkdir()
        self.key = Fernet.generate_key()
        self.g = Gmail()
        self.wire, self.errors = [], []
        self.c = self.load()
        self.c.process(dict(v=2, op="client_set", modify=self.modify, **CLIENT))

    def tearDown(self):
        try: self.scan()
        finally: self.tmp.cleanup()

    def load(self, http=None):
        c = Connector(self.state, ORIGIN, self.key, http or self.g)
        c.clock = lambda: self.g.now
        return c

    def call(self, op, /, c=None, **kw):
        """Igual que Handler.handle: devuelve lo que viajaría por el socket, ya decodificado."""
        try: result = dict(ok=True, **(c or self.c).process(dict(v=2, op=op, **kw)))
        except Failure as e:
            self.errors.append(e)
            result = dict(ok=False, error=str(e), **e.extra)
        raw = b"".join(bytes(x) for x in K.reply(result))
        self.wire.append(raw)
        return json.loads(raw)

    def ok(self, op, /, **kw):
        r = self.call(op, **kw)
        self.assertIs(r["ok"], True, r)
        return r

    def err(self, expected, op, /, **kw):
        r = self.call(op, **kw)
        self.assertEqual((r["ok"], r.get("error")), (False, expected), r)
        return r

    def connect(self, email, c=None, session="sesion-1", extra=None, grant=None):
        start = self.call("start", c=c, email=email, session=session, **({"extra": extra} if extra else {}))
        self.assertTrue(start["ok"], start)
        state, code = self.g.consent(start["url"], scopes=grant)
        done = self.call("finish", c=c, state=state, code=code, session=session)
        self.assertEqual(done, dict(ok=True, address=email))
        return start["url"]

    def same(self, got, want, what="contenido"):
        """Igualdad de valores grandes sin que unittest intente dibujar la diferencia."""
        if got != want:
            where = next((i for i, (a, b) in enumerate(zip(got, want)) if a != b), min(len(got), len(want)))
            self.fail("%s distinto: longitudes %d y %d, primera diferencia en %d (%r / %r)" % (what, len(got), len(want), where, got[where:where + 30], want[where:where + 30]))

    def vault(self, name="accounts.enc"):
        return json.loads(Fernet(self.key).decrypt((self.state / name).read_bytes()))

    def accounts(self, c=None): return self.call("accounts", c=c)["accounts"]

    def sync_all(self, account, cursor="", **kw):
        """Llama a sync mientras haya más. Devuelve (mensajes, gone, cursor, respuestas)."""
        messages, gone, replies = [], [], []
        for _ in range(200):
            r = self.ok("sync", account=account, cursor=cursor, **kw)
            replies.append(r)
            messages += r["messages"]
            gone += r["gone"]
            cursor = r["cursor"]
            if not r["more"]: return messages, gone, cursor, replies
        self.fail("sync no termina")

    def scan(self):
        """Ningún secreto en archivos públicos, diario, respuestas ni excepciones; ni en claro en los almacenes."""
        blobs = {"respuestas": b"\n".join(self.wire)}
        for folder in (self.state, self.run):
            for f in folder.iterdir():
                if f.is_file(): blobs[f.name] = f.read_bytes()
        for e in self.errors: blobs["excepción %r" % (e,)] = (str(e) + repr(e) + repr(e.args) + repr(getattr(e, "extra", "")) + str(getattr(e, "reason", ""))).encode()
        for secret in self.g.secrets:
            for name, data in blobs.items(): self.assertNotIn(secret.encode(), data, "secreto en " + name)


def attach(m, data, name, mime="application/pdf", cid=None):
    main, sub = mime.split("/")
    if cid: m.add_related(data, maintype=main, subtype=sub, cid="<%s>" % cid, filename=name, disposition="inline")
    else: m.add_attachment(data, maintype=main, subtype=sub, filename=name)
    return m


def parts(msg):
    return [p for p in msg.walk() if not p.is_multipart()]


# ───────────────────────── OAuth y cuentas ─────────────────────────

class OAuth(Caso):
    def test_alta_de_la_primera_cuenta(self):
        self.assertEqual(self.accounts(), [])
        url = self.connect(A)
        q = parse_qs(urlsplit(url).query)
        self.assertEqual(sorted(q["scope"][0].split()), sorted(K.SCOPES))
        self.assertEqual((q["login_hint"], q["prompt"], len(q["state"][0])), ([A], ["consent select_account"], 43))
        self.assertGreaterEqual(len(q["code_challenge"][0]), 43)
        (account,) = self.accounts()
        self.assertEqual((account["address"], account["state"], account["scopes"]), (A, "ok", ["gmail.readonly", "gmail.send"]))
        caps = account["caps"]
        for k in ("flags", "moves", "trash", "spam", "archive"): self.assertIs(caps[k], False, k)
        for k in ("raw", "attachments", "html", "send_attachments", "receipt"): self.assertIs(caps[k], True, k)
        self.assertIn("gmail.modify", caps["note"])
        self.assertEqual(caps["scopes"], ["gmail.readonly", "gmail.send"])
        for name in ("accounts.enc", "client.enc"): self.assertEqual(stat.S_IMODE((self.state / name).stat().st_mode), 0o600, name)
        self.assertEqual(set(self.vault()["accounts"][0]), {"email", "refresh", "client", "scopes", "state", "added"})
        self.assertEqual(list(self.run.iterdir()), [], "nada de las cuentas sale de su carpeta")

    def test_state_y_sesion_incorrectos(self):
        url = self.ok("start", email=A, session="sesion-1")["url"]
        state, code = self.g.consent(url)
        self.err("state", "finish", state=state, code=code, session="otra-sesion")
        self.err("state", "finish", state=state, code=code, session="sesion-1")           # el intento ya se ha consumido
        state2, code2 = self.g.consent(self.ok("start", email=A, session="sesion-1")["url"])
        self.err("state", "finish", state="x" * 43, code=code2, session="sesion-1")
        self.err("invalid", "finish", state=state2, code="", session="sesion-1")
        self.err("invalid", "start", email=A)
        self.err("account", "start", email="no es una dirección", session="s")
        self.assertEqual(self.accounts(), [])
        self.assertFalse((self.state / "accounts.enc").exists())
        self.assertEqual(self.g.count(K.TOKEN), 0)

    def test_cuenta_distinta_a_la_pedida(self):
        state, code = self.g.consent(self.ok("start", email=A, session="s")["url"], email=B)
        self.err("account", "finish", state=state, code=code, session="s")
        self.assertEqual(self.accounts(), [])

    def test_permisos_base_no_concedidos_o_codigo_caducado(self):
        state, code = self.g.consent(self.ok("start", email=A, session="s")["url"], scopes=[K.SCOPE + "gmail.readonly"])
        self.err("scope", "finish", state=state, code=code, session="s")
        state, code = self.g.consent(self.ok("start", email=A, session="s")["url"])
        self.err("state", "finish", state=state, code="codigo-caducado", session="s")
        self.assertEqual(self.accounts(), [])

    def test_varias_cuentas_aisladas(self):
        self.connect(A)
        self.connect(B, session="sesion-2")
        a1 = self.g.box(A).add(mail(subject="Para ventas"))
        b1 = self.g.box(B).add(mail(to=B, subject="Para soporte"))
        self.assertEqual([x["address"] for x in self.accounts()], [A, B])
        ma, _, cursor_a, _ = self.sync_all(A, window=30, limit=50, bodies=True)
        mb, _, cursor_b, _ = self.sync_all(B, window=30, limit=50, bodies=True)
        self.assertEqual([(m["pid"], m["subject"]) for m in ma], [(a1, "Para ventas")])
        self.assertEqual([(m["pid"], m["subject"]) for m in mb], [(b1, "Para soporte")])
        tokens = {c[2] for c in self.g.calls if c[2]}
        self.assertEqual({self.g.access[t]["email"] for t in tokens}, {A, B})
        self.err("gone", "body", account=B, pid=a1)                # el mensaje de A no existe para B
        self.ok("send", account=B, key="k-aisl-1", to=[dict(n="", a="cliente@cliente.example")], subject="Desde soporte", text="Hola")
        self.assertEqual([s[0] for s in self.g.sent], [B])
        self.err("account", "sync", account=C, cursor="")
        self.err("account", "send", account="nadie@taller.example", key="k2", to=[dict(a="x@cliente.example")], subject="s", text="t")
        # El cursor de una cuenta no vale para otra: lectura acotada nueva, nunca eliminaciones.
        r = self.ok("sync", account=B, cursor=cursor_a, window=30, limit=50)
        self.assertEqual((r["reset"], r["gone"]), (True, []))
        self.assertTrue(r["messages"] and all(m["pid"] in self.g.box(B).msgs for m in r["messages"]))

    def test_reautorizar_cuenta_existente(self):
        self.connect(A)
        self.connect(B)
        before = self.vault()["accounts"]
        self.connect(A, session="sesion-3")
        after = self.vault()["accounts"]
        self.assertEqual([x["email"] for x in after], [A, B])
        self.assertNotEqual(after[0]["refresh"], before[0]["refresh"])
        self.assertEqual((after[0]["added"], after[0]["state"], after[1]), (before[0]["added"], "ok", before[1]))
        self.ok("check", account=A, mid="nada@cliente.example")
        self.assertEqual(self.g.access[self.g.calls[-1][2]]["rt"], after[0]["refresh"])

    def test_extra_denegado_por_defecto(self):
        self.err("scope", "start", email=A, session="s", extra=["gmail.modify"])
        self.err("scope", "start", email=A, session="s", extra=[FULL_MODIFY])
        self.err("invalid", "start", email=A, session="s", extra="gmail.modify")
        url = self.ok("start", email=A, session="s", extra=[])["url"]
        self.assertEqual(sorted(parse_qs(urlsplit(url).query)["scope"][0].split()), sorted(K.SCOPES))

    def test_extra_permitido_si_la_aplicacion_lo_tiene(self):
        c = self.c
        self.ok("client_set", id=CLIENT["id"], secret="", modify="si")        # solo vale un verdadero
        self.err("scope", "start", email=A, session="s", extra=["gmail.modify"])
        self.ok("client_set", id=CLIENT["id"], secret="", modify=True)
        self.assertIs(self.ok("client_get")["modify"], True)
        url = self.connect(A, c=c, extra=["gmail.modify"])
        self.assertEqual(sorted(parse_qs(urlsplit(url).query)["scope"][0].split()), sorted(K.SCOPES | {FULL_MODIFY}))
        r = self.call("start", c=c, email=B, session="s", extra=["gmail.compose"])
        self.assertEqual(r.get("error"), "scope")
        (account,) = self.accounts(c)
        self.assertEqual(account["scopes"], ["gmail.modify", "gmail.readonly", "gmail.send"])
        self.assertEqual({k: v for k, v in account["caps"].items() if k != "scopes"},
                         dict(flags=True, moves=True, trash=True, spam=True, archive=True, raw=True, attachments=True, html=True, send_attachments=True, receipt=True, note=""))
        # Se pidió el permiso pero la persona no lo marcó: se guarda lo realmente concedido.
        self.connect(B, c=c, extra=["gmail.modify"], grant=sorted(K.SCOPES))
        second = self.accounts(c)[1]
        self.assertEqual((second["scopes"], second["caps"]["flags"]), (["gmail.readonly", "gmail.send"], False))

    def test_desconectar(self):
        self.connect(A)
        self.connect(B)
        self.connect(C)
        refresh = {x["email"]: x["refresh"] for x in self.vault()["accounts"]}
        self.assertEqual(self.ok("disconnect", account=B), dict(ok=True))
        self.assertTrue(self.g.refresh[refresh[B]]["revoked"])
        self.assertEqual([x["address"] for x in self.accounts()], [A, C])
        self.err("account", "sync", account=B, cursor="")
        self.ok("check", account=A, mid="x@cliente.example")
        self.ok("disconnect", account=A)
        self.assertEqual([x["address"] for x in self.accounts()], [C])
        # Google no confirma la revocación: el acceso local se retira igualmente.
        self.g.fault(K.REVOKE, lambda: classify(503))
        self.err("revocation", "disconnect", account=C)
        self.assertEqual(self.accounts(), [])
        self.assertEqual(self.vault(), {"accounts": []})
        self.err("account", "disconnect", account=C)


class Tokens(Caso):
    def test_cache_y_renovacion(self):
        self.connect(A)
        base = self.g.count(K.TOKEN)
        for _ in range(6): self.ok("check", account=A, mid="x@cliente.example")
        self.assertEqual(self.g.count(K.TOKEN) - base, 1)
        self.assertEqual(len({c[2] for c in self.g.calls if "messages?" in c[0]}), 1)
        self.g.now += 3400                       # aún válido
        self.ok("check", account=A, mid="x@cliente.example")
        self.assertEqual(self.g.count(K.TOKEN) - base, 1)
        self.g.now += 200                        # a punto de caducar: se renueva antes de usarlo
        self.ok("check", account=A, mid="x@cliente.example")
        self.assertEqual(self.g.count(K.TOKEN) - base, 2)
        self.assertEqual(self.g.count("401"), 0)

    def test_token_rechazado_se_renueva_una_sola_vez(self):
        self.connect(A)
        self.ok("check", account=A, mid="x@cliente.example")
        base = self.g.count(K.TOKEN)
        self.g.expire_access(A)                  # Google lo invalida antes de tiempo
        self.ok("check", account=A, mid="x@cliente.example")
        self.assertEqual(self.g.count(K.TOKEN) - base, 1)
        self.g.fault("messages?", lambda: classify(401, "authError"), times=5)
        self.err("auth", "check", account=A, mid="x@cliente.example")
        self.assertEqual(self.g.count(K.TOKEN) - base, 2)
        self.assertEqual(self.accounts()[0]["state"], "ok")

    def test_revocacion_marca_reconectar(self):
        self.connect(A)
        self.connect(B)
        self.g.box(A).add(mail())
        self.g.revoke(A)
        self.assertEqual(self.err("auth", "sync", account=A, cursor="", window=30, limit=10), dict(ok=False, error="auth"))
        self.assertEqual([(x["address"], x["state"]) for x in self.accounts()], [(A, "reauth"), (B, "ok")])
        calls = len(self.g.calls)
        self.err("auth", "check", account=A, mid="x@cliente.example")
        r = self.err("auth", "send", account=A, key="k-rev", to=[dict(a="x@cliente.example")], subject="s", text="t")
        self.assertEqual(r["sent"], "no")
        self.assertEqual(len(self.g.calls), calls, "con la cuenta en «reconectar» las operaciones no llaman a Google")
        self.ok("check", account=B, mid="x@cliente.example")
        again = self.load()                                                               # persiste tras reiniciar
        self.assertEqual([(x["address"], x["state"]) for x in self.accounts(again)], [(A, "reauth"), (B, "ok")])
        self.connect(A, c=again)
        self.assertEqual([(x["address"], x["state"]) for x in self.accounts(again)], [(A, "ok"), (B, "ok")])
        self.assertEqual(len(self.call("sync", c=again, account=A, cursor="", window=30, limit=10)["messages"]), 1)

    def test_fallo_temporal_de_google_no_marca_reconectar(self):
        self.connect(A)
        self.g.fault(K.TOKEN, lambda: classify(503))
        self.err("network", "check", account=A, mid="x@cliente.example")
        self.g.fault(K.TOKEN, lambda: Failure("network"))
        self.err("network", "check", account=A, mid="x@cliente.example")
        self.assertEqual(self.accounts()[0]["state"], "ok")
        self.ok("check", account=A, mid="x@cliente.example")


# ───────────────────────── sincronización ─────────────────────────

class Sincronizacion(Caso):
    def setUp(self):
        super().setUp()
        self.connect(A)
        self.box = self.g.box(A)

    def fill(self, n, **kw):
        return [self.box.add(mail(subject="Mensaje %d" % i, text="Cuerpo %d" % i), **kw) for i in range(n)]

    def test_terminar_antes_la_primera_sincronizacion(self):
        """`finish`: se conserva lo leído, no se elimina nada y desde ahí solo entran los cambios."""
        self.fill(30, age=3)
        r = self.ok("sync", account=A, cursor="", window=30, limit=10, bodies=True)
        self.assertEqual((len(r["messages"]), r["more"]), (10, True))
        r = self.ok("sync", account=A, cursor=r["cursor"], window=30, limit=10, bodies=True, finish=True)
        self.assertEqual((r["messages"], r["gone"], r["more"], r["reset"]), ([], [], False, False))
        self.assertEqual(self.ok("sync", account=A, cursor=r["cursor"], window=30, limit=10)["messages"], [])
        nuevo = self.box.add(mail(subject="Recién llegado"), age=0)
        r = self.ok("sync", account=A, cursor=r["cursor"], window=30, limit=10, bodies=True)
        self.assertEqual([m["pid"] for m in r["messages"]], [nuevo])

    def test_primera_sincronizacion_paginada_con_ventana(self):
        old = self.fill(5, age=45)
        recent = self.fill(25, age=3)
        spam = self.box.add(mail(subject="Oferta"), labels=("SPAM",), age=1)
        trash = self.box.add(mail(subject="Borrado"), labels=("TRASH",), age=1)
        messages, gone, cursor, replies = self.sync_all(A, window=30, limit=10, bodies=True)
        expected = [trash, spam] + recent[::-1]
        self.assertEqual([m["pid"] for m in messages], expected, "de más reciente a más antiguo, sin repetir ni saltar")
        self.assertFalse(set(old) & {m["pid"] for m in messages})
        self.assertEqual((gone, [r["reset"] for r in replies]), ([], [False] * len(replies)))
        self.assertEqual([len(r["messages"]) for r in replies], [10, 10, 7])
        self.assertEqual([r["more"] for r in replies], [True, True, False])
        self.assertEqual({r["total"] for r in replies}, {27})
        self.assertEqual({m["folder"] for m in messages[:2]}, {"spam", "trash"})
        self.assertTrue(all(m["text"].startswith("Cuerpo") and not m["cut"] and not m["meta"] for m in messages[2:]))
        urls = [c[0] for c in self.g.calls if c[0].startswith(K.API)]
        self.assertTrue(urls[0].endswith("/profile"), "el historyId se toma antes de listar")
        lists = [parse_qs(urlsplit(u).query) for u in urls if "/messages?" in u]
        self.assertEqual(len(lists), 3)
        for q in lists: self.assertEqual((q["q"], q["includeSpamTrash"], q["maxResults"]), (["newer_than:30d"], ["true"], ["10"]))
        self.assertEqual(sum("format=full" in u for u in urls), 27)
        # Terminada, el cursor es incremental: sin cambios no devuelve nada ni vuelve a listar.
        r = self.ok("sync", account=A, cursor=cursor, window=30, limit=10, bodies=True)
        self.assertEqual((r["messages"], r["gone"], r["more"], r["reset"]), ([], [], False, False))
        self.assertEqual(sum("/messages?" in c[0] for c in self.g.calls), 3)

    def test_ventana_cero_lee_todo_y_sin_cuerpos_pide_metadatos(self):
        ids = self.fill(4, age=400) + self.fill(3, age=1)
        messages, _, _, replies = self.sync_all(A, window=0, limit=100, bodies=False)
        self.assertEqual([m["pid"] for m in messages], ids[::-1])
        self.assertEqual(replies[0]["total"], 7)
        lists = [parse_qs(urlsplit(c[0]).query) for c in self.g.calls if "/messages?" in c[0]]
        self.assertTrue(all("q" not in q for q in lists))
        gets = [parse_qs(urlsplit(c[0]).query) for c in self.g.calls if "/messages/" in c[0]]
        self.assertTrue(all(q["format"] == ["metadata"] and set(q["metadataHeaders"]) == set(K.HEADERS) for q in gets))
        m = messages[0]
        self.assertEqual((m["subject"], m["from"], m["to"], m["text"], m["html"], m["cut"], m["meta"]),
                         ("Mensaje 2", dict(n="Marta Ruiz", a="marta@cliente.example"), [dict(n="", a=A)], "", "", True, False))

    def test_buzon_vacio(self):
        r = self.ok("sync", account=A, cursor="", window=30, limit=10, bodies=True)
        self.assertEqual((r["messages"], r["gone"], r["more"], r["reset"], r["total"]), ([], [], False, False, 0))
        mid = self.box.add(mail())
        self.assertEqual([m["pid"] for m in self.ok("sync", account=A, cursor=r["cursor"], limit=10, bodies=True)["messages"]], [mid])

    def test_reanudacion_por_presupuesto_de_tiempo(self):
        ids = self.fill(30, age=2)
        self.g.latency = 3.0                     # cada llamada a Google «tarda» 3 s; el presupuesto es de 25 s
        messages, gone, cursor, replies = self.sync_all(A, window=30, limit=100, bodies=True)
        self.assertEqual([m["pid"] for m in messages], ids[::-1])
        self.assertGreater(len(replies), 3)
        self.assertTrue(all(0 < len(r["messages"]) <= 9 for r in replies[:-1]), [len(r["messages"]) for r in replies])
        self.assertTrue(all(r["more"] for r in replies[:-1]) and not replies[-1]["more"])
        self.assertEqual(sum("format=full" in c[0] for c in self.g.calls), 30, "al continuar no se vuelve a pedir nada")
        self.assertEqual(sum("/messages?" in c[0] for c in self.g.calls), 1, "ni se vuelve a listar la página")
        self.assertEqual(self.g.count("/profile"), 2)              # una del alta y una sola de la sincronización

    def test_incremental_nuevo_cambio_de_etiquetas_y_eliminado(self):
        keep, change, drop = self.fill(3, age=2)
        _, _, cursor, _ = self.sync_all(A, window=30, limit=50, bodies=True)
        base = len(self.g.calls)
        fresh = self.box.add(mail(subject="Recién llegado", text="Texto nuevo", page="<p>Texto <b>nuevo</b></p>"))
        self.box.label(change, add=["STARRED"], remove=["UNREAD", "INBOX"])
        self.box.delete(drop)
        r = self.ok("sync", account=A, cursor=cursor, window=30, limit=50, bodies=True)
        self.assertEqual((r["gone"], r["more"], r["reset"]), ([drop], False, False))
        by = {m["pid"]: m for m in r["messages"]}
        self.assertEqual(set(by), {fresh, change})
        self.assertEqual((by[fresh]["meta"], by[fresh]["subject"], by[fresh]["text"].strip(), by[fresh]["html"].strip(), by[fresh]["unread"]),
                         (False, "Recién llegado", "Texto nuevo", "<p>Texto <b>nuevo</b></p>", True))
        self.assertEqual({k: by[change].get(k) for k in ("meta", "unread", "starred", "folder", "path")},
                         dict(meta=True, unread=False, starred=True, folder="archive", path="STARRED"))
        self.assertNotIn("text", by[change])
        urls = [c[0] for c in self.g.calls[base:]]
        q = parse_qs(urlsplit(next(u for u in urls if "/history?" in u)).query)
        self.assertEqual(set(q["historyTypes"]), set(K.HISTORY))
        self.assertTrue(any(fresh in u and "format=full" in u for u in urls))
        self.assertTrue(any(change in u and "format=minimal" in u for u in urls))
        self.assertFalse(any(drop in u for u in urls), "un mensaje eliminado no se pide")
        self.assertFalse(any("/messages?" in u for u in urls), "el incremental no lista el buzón")
        r2 = self.ok("sync", account=A, cursor=r["cursor"], limit=50, bodies=True)
        self.assertEqual((r2["messages"], r2["gone"], r2["more"]), ([], [], False))

    def test_incremental_paginado_y_reanudable(self):
        _, _, cursor, _ = self.sync_all(A, window=30, limit=10, bodies=True)
        ids = self.fill(35)
        self.box.label(ids[0], remove=["UNREAD"])
        self.g.latency = 2.0
        messages, gone, cursor, replies = self.sync_all(A, cursor=cursor, window=30, limit=10, bodies=True)
        self.assertEqual(sorted(m["pid"] for m in messages if not m["meta"]), sorted(ids), "cada mensaje nuevo, completo y una sola vez")
        # El cambio de etiquetas de un mensaje nuevo puede llegar además como aviso de estado en otra llamada.
        self.assertTrue({m["pid"] for m in messages if m["meta"]} <= {ids[0]})
        self.assertFalse(next(m for m in messages if m["pid"] == ids[0])["unread"])
        self.assertGreater(len(replies), 3)
        self.assertTrue(all(len(r["messages"]) <= 10 for r in replies))
        self.assertEqual(gone, [])
        self.assertEqual(self.ok("sync", account=A, cursor=cursor, limit=10)["messages"], [])

    def test_mensaje_que_llega_durante_la_primera_sincronizacion(self):
        self.fill(12, age=1)
        r = self.ok("sync", account=A, cursor="", window=30, limit=5, bodies=True)
        late = self.box.add(mail(subject="Llega a mitad"))
        messages, _, cursor, _ = self.sync_all(A, cursor=r["cursor"], window=30, limit=5, bodies=True)
        r = self.ok("sync", account=A, cursor=cursor, limit=5, bodies=True)
        seen = [m["pid"] for m in messages] + [m["pid"] for m in r["messages"]]
        self.assertIn(late, seen, "el historyId guardado es anterior al listado: no se pierde nada")

    def test_anadido_y_eliminado_a_la_vez_y_404_suelto(self):
        _, _, cursor, _ = self.sync_all(A, window=30, limit=10)
        base = len(self.g.calls)
        ghost = self.box.add(mail(subject="Fugaz"))
        self.box.delete(ghost)
        lost, kept = self.box.add(mail(subject="Desaparece sin aviso")), self.box.add(mail(subject="Sigue"))
        del self.box.msgs[lost]                  # Gmail responde 404 pero el historial no lo marca como eliminado
        r = self.ok("sync", account=A, cursor=cursor, limit=10, bodies=True)
        self.assertEqual(([m["pid"] for m in r["messages"]], r["gone"]), ([kept], [ghost]))
        self.assertFalse(any(ghost in c[0] for c in self.g.calls[base:]))

    def test_historial_caducado_reinicia_sin_eliminar_nada(self):
        old = self.fill(3, age=60)
        recent = self.fill(4, age=2)
        _, _, cursor, _ = self.sync_all(A, window=30, limit=3, bodies=True)
        self.box.floor = self.box.hid + 1        # Gmail ya no conserva ese historial: 404
        self.box.bump()
        fresh = self.box.add(mail(subject="Posterior"))
        messages, gone, cursor2, replies = self.sync_all(A, cursor=cursor, window=30, limit=3, bodies=True)
        self.assertEqual(replies[0]["reset"], True)
        self.assertEqual(gone, [], "un historial caducado nunca se traduce en eliminaciones")
        self.assertEqual([m["pid"] for m in messages], [fresh] + recent[::-1])
        self.assertFalse(set(old) & {m["pid"] for m in messages}, "la lectura nueva respeta la ventana")
        self.assertTrue(all(not m["meta"] for m in messages))
        self.box.floor = 0
        r = self.ok("sync", account=A, cursor=cursor2, limit=3)
        self.assertEqual((r["reset"], r["messages"], r["gone"]), (False, [], []))

    def test_cursor_ilegible_reinicia_sin_error(self):
        ids = self.fill(2, age=1)
        for bad in ("next", "no-es-un-cursor", base64.urlsafe_b64encode(b'{"k":"hist","h":"1"}').decode(), "e30"):
            r = self.ok("sync", account=A, cursor=bad, window=30, limit=10)
            self.assertEqual((r["reset"], r["gone"], [m["pid"] for m in r["messages"]]), (True, [], ids[::-1]), bad)
        self.err("invalid", "sync", account=A, cursor=["x"])

    def test_cuota_devuelve_limit_con_espera(self):
        self.fill(3, age=1)
        self.g.fault("/messages?", lambda: classify(429, "rateLimitExceeded", 7))
        self.assertEqual(self.err("limit", "sync", account=A, cursor="", window=30, limit=10), dict(ok=False, error="limit", retry=7))
        for reason in ("rateLimitExceeded", "userRateLimitExceeded"):
            self.g.fault("/profile", lambda reason=reason: classify(403, reason))
            self.assertEqual(self.err("limit", "sync", account=A, cursor="", window=30, limit=10), dict(ok=False, error="limit"))
        self.assertEqual(self.accounts()[0]["state"], "ok")
        self.assertEqual(len(self.sync_all(A, window=30, limit=10)[0]), 3)

    def test_cuota_a_medias_conserva_lo_hecho_y_continua(self):
        ids = self.fill(8, age=1)
        self.g.fault("format=full", lambda: classify(429, "rateLimitExceeded", 30), times=1, skip=3)
        r = self.ok("sync", account=A, cursor="", window=30, limit=10, bodies=True)
        self.assertEqual(([m["pid"] for m in r["messages"]], r["more"], r["gone"]), (ids[::-1][:3], True, []))
        self.assertEqual(r["quota_retry"], 30)
        self.g.fault("format=full", lambda: classify(429, "rateLimitExceeded", 30))
        self.assertEqual(self.err("limit", "sync", account=A, cursor=r["cursor"], limit=10, bodies=True)["retry"], 30)
        rest, gone, _, _ = self.sync_all(A, cursor=r["cursor"], limit=10, bodies=True)
        self.assertEqual(([m["pid"] for m in rest], gone), (ids[::-1][3:], []))

    def test_caida_del_proveedor_es_network_y_nunca_gone(self):
        ids = self.fill(4, age=1)
        for make in (lambda: classify(503), lambda: Failure("network"), lambda: classify(500, "backendError")):
            self.g.fault("/messages?", make)
            self.assertEqual(self.err("network", "sync", account=A, cursor="", window=30, limit=10), dict(ok=False, error="network"))
        messages, _, cursor, _ = self.sync_all(A, window=30, limit=10, bodies=True)
        self.assertEqual([m["pid"] for m in messages], ids[::-1])
        fresh = self.box.add(mail())
        self.g.fault("/history?", lambda: classify(503))
        self.assertEqual(self.err("network", "sync", account=A, cursor=cursor, limit=10), dict(ok=False, error="network"))
        self.g.fault("format=full", lambda: classify(502))
        self.assertEqual(self.err("network", "sync", account=A, cursor=cursor, limit=10, bodies=True), dict(ok=False, error="network"))
        self.g.fault("/history?", lambda: ValueError("respuesta que no es JSON"))
        self.err("network", "sync", account=A, cursor=cursor, limit=10)
        r = self.ok("sync", account=A, cursor=cursor, limit=10, bodies=True)
        self.assertEqual(([m["pid"] for m in r["messages"]], r["gone"], r["reset"]), ([fresh], [], False))
        self.assertEqual(set(self.box.msgs), set(ids) | {fresh})

    def test_mensaje_enorme_se_entrega_sin_cuerpo(self):
        small = self.box.add(mail(subject="Normal"), age=2)
        big = self.box.add(mail(subject="Enorme", text="x" * 4_300_000), age=1)
        messages, _, _, _ = self.sync_all(A, window=30, limit=10, bodies=True)
        by = {m["pid"]: m for m in messages}
        self.assertEqual((by[big]["subject"], by[big]["text"], by[big]["cut"]), ("Enorme", "", True))
        self.assertEqual((by[small]["cut"], by[small]["text"].strip()), (False, "Hola, ¿qué tal?"))

    def test_respuesta_de_sync_acotada(self):
        self.fill(0)
        for i in range(12): self.box.add(mail(subject="Largo %d" % i, text="p" * 200_000, page="<p>" + "h" * 500_000 + "</p>"), age=1)
        messages, _, _, replies = self.sync_all(A, window=30, limit=100, bodies=True)
        self.assertEqual(len(messages), 12)
        self.assertGreater(len(replies), 1)
        self.assertTrue(all(len(json.dumps(r)) < 6_000_000 for r in replies))


# ───────────────────────── análisis de mensajes ─────────────────────────

class Cuerpos(Caso):
    def setUp(self):
        super().setUp()
        self.connect(A)
        self.box = self.g.box(A)

    def one(self, raw, labels=("INBOX", "UNREAD"), **kw):
        mid = self.box.add(raw, labels=labels, **kw)
        return mid, self.ok("body", account=A, pid=mid)["message"]

    def test_multipart_alternative(self):
        mid, m = self.one(mail(text="Texto plano\ncon dos líneas", page="<html><body><p>Texto <b>rico</b> ñ</p></body></html>"))
        self.assertEqual((m["text"].strip(), m["html"].strip()), ("Texto plano\ncon dos líneas", "<html><body><p>Texto <b>rico</b> ñ</p></body></html>"))
        self.assertEqual((m["atts"], m["cut"], m["meta"], m["pid"], m["thread"], m["answered"]), ([], False, False, mid, mid, False))

    def test_solo_html(self):
        _, m = self.one(mail(text=None, page="<div>Solo <i>HTML</i> — sin texto plano</div>"))
        self.assertEqual((m["text"], m["html"].strip(), m["cut"]), ("", "<div>Solo <i>HTML</i> — sin texto plano</div>", False))

    def test_iso_8859_1(self):
        raw = (b"From: =?iso-8859-1?Q?Jos=E9_Mu=F1oz?= <jose@cliente.example>\r\nTo: ventas@taller.example\r\n"
               b"Subject: =?ISO-8859-1?Q?Reparaci=F3n_del_cami=F3n?=\r\nMessage-ID: <latin@cliente.example>\r\n"
               b"MIME-Version: 1.0\r\nContent-Type: text/plain; charset=\"ISO-8859-1\"\r\nContent-Transfer-Encoding: 8bit\r\n\r\n"
               b"Se\xf1or Mu\xf1oz: el cami\xf3n estar\xe1 ma\xf1ana. 100 \xb5m \xbfvale?\r\n")
        for transcode in (False, True):          # Gmail puede entregar la parte tal cual o ya convertida a UTF-8
            self.g.transcode = transcode
            _, m = self.one(raw)
            self.assertEqual(m["text"].strip(), "Señor Muñoz: el camión estará mañana. 100 µm ¿vale?", transcode)
            self.assertEqual((m["from"], m["subject"]), (dict(n="José Muñoz", a="jose@cliente.example"), "Reparación del camión"))

    def test_charset_desconocido_o_bytes_rotos_no_fallan(self):
        raw = (b"From: a@cliente.example\r\nTo: ventas@taller.example\r\nSubject: =?x-inventado?B?SG9sYQ==?= =?utf-8?B?4oKs?= =?utf-8?Q?roto=E2?=\r\n"
               b"Content-Type: text/plain; charset=x-inventado\r\nContent-Transfer-Encoding: 8bit\r\n\r\nprecio \xff\xfe 10\r\n")
        _, m = self.one(raw)
        self.assertIn("precio", m["text"])
        self.assertIn("10", m["text"])
        self.assertTrue(m["subject"].startswith("Hola€"), m["subject"])

    def test_asunto_y_direcciones_rfc2047(self):
        raw = mail(subject="x").as_bytes().split(b"\r\n\r\n", 1)[1]
        head = (b"From: =?UTF-8?B?TcOzbmljYSBHw7NtZXosIFMuTC4=?= <monica@cliente.example>\r\n"
                b"To: \"Ventas, Taller\" <VENTAS@Taller.example>, =?utf-8?q?Jos=C3=A9_?= =?utf-8?q?P=C3=A9rez?= <jose@otro.example>,\r\n sin-nombre@otro.example\r\n"
                b"Cc: =?UTF-8?Q?Se=C3=B1ora_?=\r\n =?UTF-8?Q?N=C3=BA=C3=B1ez?= <nunez@otro.example>\r\n"
                b"Bcc: oculto@otro.example\r\nReply-To: Respuestas <responder@cliente.example>\r\n"
                b"Subject: =?UTF-8?B?UHJlc3VwdWVzdG8gbsK6IDEyIOKAlCBjYW1pw7Nu?=\r\n =?UTF-8?Q?_y_gr=C3=BAa?=\r\n"
                b"Message-ID: <abc.123@cliente.example>\r\nIn-Reply-To: <previo@taller.example>\r\n"
                b"References: <raiz@taller.example>\r\n <previo@taller.example>\r\n"
                b"MIME-Version: 1.0\r\nContent-Type: text/plain; charset=utf-8\r\n\r\n")
        _, m = self.one(head + raw)
        self.assertEqual(m["from"], dict(n="Mónica Gómez, S.L.", a="monica@cliente.example"))
        self.assertEqual(m["to"], [dict(n="Ventas, Taller", a="ventas@taller.example"), dict(n="José Pérez", a="jose@otro.example"), dict(n="", a="sin-nombre@otro.example")])
        self.assertEqual((m["cc"], m["bcc"]), ([dict(n="Señora Núñez", a="nunez@otro.example")], [dict(n="", a="oculto@otro.example")]))
        self.assertEqual(m["subject"], "Presupuesto nº 12 — camión y grúa")
        self.assertEqual((m["mid"], m["irt"], m["refs"], m["reply_to"]),
                         ("abc.123@cliente.example", "previo@taller.example", ["raiz@taller.example", "previo@taller.example"], "responder@cliente.example"))

    def test_correo_masivo_y_automatico(self):
        for bulk, headers in ((False, {}), (True, dict(List_Unsubscribe="<https://b.example/baja>")), (True, dict(Precedence="Bulk", List_Post="NO")),
                              (True, dict(Auto_Submitted="auto-replied; owner=a")),
                              (False, dict(Auto_Submitted="no", Precedence="list", List_Unsubscribe="<mailto:baja@b.example>", List_Post="<mailto:grupo@b.example>"))):
            self.assertEqual(self.one(mail(**headers))[1]["bulk"], bulk, headers)

    def test_adjuntos_e_imagen_en_linea(self):
        pdf = b"%PDF-1.4 " + bytes(range(256)) * 40
        m = mail(text="Va el presupuesto", page='<p>Logo: <img src="cid:logo1@taller"></p>')
        attach(m.get_payload()[1], PIXEL, "logo.png", "image/png", cid="logo1@taller")
        attach(m, pdf, "presupuesto año 2026.pdf")
        attach(m, b"BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n", "cita.ics", "text/calendar")
        mid, got = self.one(m)
        self.assertEqual((got["text"].strip(), got["html"].strip(), got["cut"]), ("Va el presupuesto", '<p>Logo: <img src="cid:logo1@taller"></p>', False))
        atts = {a["name"]: a for a in got["atts"]}
        self.assertEqual(set(atts), {"logo.png", "presupuesto año 2026.pdf", "cita.ics"})
        self.assertEqual(atts["logo.png"], dict(pid="0.1.1", name="logo.png", mime="image/png", size=len(PIXEL), cid="logo1@taller", inline=True))
        self.assertEqual(atts["presupuesto año 2026.pdf"], dict(pid="1", name="presupuesto año 2026.pdf", mime="application/pdf", size=len(pdf), cid="", inline=False))
        self.assertEqual((atts["cita.ics"]["mime"], atts["cita.ics"]["inline"]), ("text/calendar", False))
        self.assertNotIn("VCALENDAR", got["text"])
        # En sync los adjuntos llevan los mismos identificadores (partId), no los attachmentId de Gmail.
        synced = self.sync_all(A, window=30, limit=10, bodies=True)[0][0]
        self.assertEqual(synced["atts"], got["atts"])
        self.assertFalse(any("ANGjdJ" in json.dumps(x) for x in (synced, got)))

    def test_parte_sin_nombre_y_mensaje_adjunto(self):
        inner = mail(subject="Mensaje reenviado", text="TEXTO INTERIOR que no es el cuerpo")
        m = mail(text="Te reenvío esto")
        m.add_attachment(inner)                                               # message/rfc822 sin nombre
        m.add_attachment(b"BEGIN:VCALENDAR\r\n", maintype="application", subtype="ics")
        del m.get_payload()[2]["Content-Disposition"]                         # parte binaria sin nombre ni disposición
        _, got = self.one(m)
        self.assertEqual(got["text"].strip(), "Te reenvío esto")
        self.assertEqual([(a["pid"], a["mime"], a["name"]) for a in got["atts"]], [("1", "message/rfc822", "adjunto-1.eml"), ("2", "application/ics", "adjunto-2")])

    def test_recorte_con_cut(self):
        text = ("línea de texto con eñes ñ " * 40 + "\n") * 300              # ~320 KB
        page = "<p>" + "párrafo " * 100_000 + "</p>"                         # ~900 KB
        mid = self.box.add(mail(text=text, page=page), age=1)
        synced = self.sync_all(A, window=30, limit=10, bodies=True)[0][0]
        self.assertTrue(synced["cut"])
        self.assertLessEqual(len(synced["text"].encode()), 256 * 1024)
        self.assertLessEqual(len(synced["html"].encode()), 512 * 1024)
        self.assertGreater(len(synced["text"].encode()), 250 * 1024)
        self.assertTrue(text.startswith(synced["text"]) and page.startswith(synced["html"]))
        self.assertNotIn("\ufffd", synced["text"] + synced["html"])
        full = self.ok("body", account=A, pid=mid)["message"]
        self.assertFalse(full["cut"])
        self.same(full["text"].strip(), text.strip())
        self.same(full["html"].strip(), page)
        huge = self.box.add(mail(text="t" * 1_200_000, page="<p>" + "h" * 2_300_000 + "</p>"))
        got = self.ok("body", account=A, pid=huge)["message"]
        self.assertTrue(got["cut"])
        self.assertEqual((len(got["text"]), len(got["html"])), (1 << 20, 2 << 20))

    def test_texto_que_gmail_entrega_aparte(self):
        self.g.inline_max = 1000                 # Gmail no incrusta las partes de texto grandes: da un attachmentId
        text = "Texto largo que no viene incrustado. " * 200
        mid = self.box.add(mail(text=text, page="<p>corto</p>"), age=1)
        synced = self.sync_all(A, window=30, limit=10, bodies=True)[0][0]
        self.assertEqual((synced["text"], synced["html"].strip(), synced["cut"], synced["atts"]), ("", "<p>corto</p>", True, []))
        got = self.ok("body", account=A, pid=mid)["message"]
        self.assertEqual((got["text"].strip(), got["cut"], got["atts"]), (text.strip(), False, []))

    def test_carpetas_marcas_y_campos(self):
        cases = [(("INBOX", "UNREAD", "CATEGORY_PERSONAL"), "inbox"), (("SENT",), "sent"), (("SENT", "INBOX"), "inbox"), (("DRAFT",), "drafts"),
                 (("TRASH", "INBOX"), "trash"), (("SPAM", "INBOX"), "spam"), (("STARRED", "Label_7"), "archive"), ((), "archive"), (("DRAFT", "TRASH"), "trash")]
        for labels, folder in cases:
            mid, m = self.one(mail(text='Precio < 10 & "oferta" de O\'Brien'), labels=labels, thread="hilo-77")
            self.assertEqual((m["folder"], m["path"], m["unread"], m["starred"], m["thread"]),
                             (folder, ",".join(labels), "UNREAD" in labels, "STARRED" in labels, "hilo-77"), labels)
            self.assertEqual(m["date"], int(self.box.msgs[mid]["internalDate"]) // 1000)
            self.assertEqual(m["snippet"], 'Precio < 10 & "oferta" de O\'Brien')
            self.assertEqual(m["size"], len(self.box.msgs[mid]["raw"]))

    def test_mensaje_inexistente_o_identificador_invalido(self):
        self.err("gone", "body", account=A, pid="19b0c0de0000ffff")
        self.err("gone", "raw", account=A, pid="19b0c0de0000ffff")
        self.err("gone", "attachment", account=A, pid="19b0c0de0000ffff", att="1")
        for bad in ("../profile", "a/b", "", "x?format=raw", 7, None):
            self.err("invalid", "body", account=A, pid=bad)
        self.err("unsupported", "borrar", account=A, pid="x")


class Adjuntos(Caso):
    def setUp(self):
        super().setUp()
        self.connect(A)
        self.box = self.g.box(A)
        self.data = bytes(range(256)) * 1200 + b"fin"                         # 307 KB con todos los bytes
        m = attach(mail(text="Adjunto"), self.data, "plano.bin", "application/octet-stream")
        attach(m, b"hola", "nota.txt", "text/plain")
        self.mid = self.box.add(m, age=1)

    def test_adjunto_por_partid_con_attachmentid_cambiante(self):
        att = self.sync_all(A, window=30, limit=10, bodies=True)[0][0]["atts"][0]
        self.assertEqual((att["pid"], att["size"]), ("1", len(self.data)))
        refs = []
        for _ in range(3):
            r = self.ok("attachment", account=A, pid=self.mid, att=att["pid"], max=1_000_000)
            self.same(base64.b64decode(r["data"], validate=True), self.data)
            self.assertEqual(r["size"], len(self.data))
            refs.append(self.g.calls[-1][0].rsplit("/", 1)[1])
            self.assertTrue(self.g.calls[-2][0].endswith(self.mid + "?format=full"), "el mensaje se vuelve a pedir cada vez")
        self.assertEqual(len(set(refs)), 3, "Gmail dio un attachmentId distinto en cada lectura")
        self.assertIn(b"+", self.wire[-1])
        self.assertIn(b"/", self.wire[-1])
        self.assertNotIn(b"_", self.wire[-1].split(b'"data":"')[1])
        r = self.ok("attachment", account=A, pid=self.mid, att="2", max=1000)
        self.assertEqual((base64.b64decode(r["data"], validate=True), r["size"]), (b"hola", 4))

    def test_limites_y_errores(self):
        base = self.g.count("/attachments/")
        self.err("large", "attachment", account=A, pid=self.mid, att="1", max=len(self.data) - 1)
        self.assertEqual(self.g.count("/attachments/"), base, "si no cabe, ni se descarga")
        self.ok("attachment", account=A, pid=self.mid, att="1", max=len(self.data))
        self.err("gone", "attachment", account=A, pid=self.mid, att="7")
        for bad in ("../1", "1/2", "", None, "a"): self.err("invalid", "attachment", account=A, pid=self.mid, att=bad)
        self.g.fault("/attachments/", lambda: classify(503))
        self.err("network", "attachment", account=A, pid=self.mid, att="1")
        self.g.fault("/attachments/", lambda: classify(429, "rateLimitExceeded", 3))
        self.assertEqual(self.err("limit", "attachment", account=A, pid=self.mid, att="1")["retry"], 3)

    def test_parte_incrustada_sin_attachmentid(self):
        m = mail(text="Cita")
        m.add_attachment("BEGIN:VCALENDAR\r\nSUMMARY:Revisión\r\nEND:VCALENDAR\r\n", subtype="calendar")
        del m.get_payload()[1]["Content-Disposition"]
        mid = self.box.add(m)
        got = self.ok("body", account=A, pid=mid)["message"]
        self.assertEqual([(a["pid"], a["mime"], a["name"]) for a in got["atts"]], [("1", "text/calendar", "adjunto-1.ics")])
        base = self.g.count("/attachments/")
        r = self.ok("attachment", account=A, pid=mid, att="1")
        self.assertIn(b"SUMMARY:Revisi", base64.b64decode(r["data"], validate=True))
        self.assertEqual(self.g.count("/attachments/"), base)

    def test_original(self):
        r = self.ok("raw", account=A, pid=self.mid, max=5_000_000)
        raw = self.box.msgs[self.mid]["raw"]
        self.same(base64.b64decode(r["data"], validate=True), raw)
        self.assertEqual(r["size"], len(raw))
        self.assertIn("format=raw", self.g.calls[-1][0])
        self.err("large", "raw", account=A, pid=self.mid, max=100_000)
        small = self.box.add(mail(text="corto"))
        r = self.ok("raw", account=A, pid=small)
        self.assertEqual(base64.b64decode(r["data"], validate=True), self.box.msgs[small]["raw"])


# ───────────────────────── envío ─────────────────────────

class Envio(Caso):
    def setUp(self):
        super().setUp()
        self.connect(A)
        self.box = self.g.box(A)
        self.base = dict(account=A, from_name="Taller Hermanos Núñez", to=[dict(n="Marta Ruiz", a="marta@cliente.example")], subject="Presupuesto nº 7", text="Hola, Marta:\n\nAdjunto lo acordado.")

    def sends(self): return self.g.count("messages/send")

    def journal(self): return [json.loads(x) for x in (self.state / "sent.journal").read_text().splitlines()] if (self.state / "sent.journal").exists() else []

    def test_cabeceras_y_cuerpo(self):
        r = self.ok("send", key="k-1", mid="crm.1.abc@taller.example", html="<p>Hola, <b>Marta</b>: adjunto lo acordado — ñ.</p>",
                    cc=[dict(n="Jefe de Taller, S.L.", a="jefe@cliente.example")], bcc=[dict(n="", a="archivo@taller.example")], **self.base)
        self.assertEqual(set(r), {"ok", "id", "thread", "confirmed"})
        self.assertIs(r["confirmed"], True)
        (who, m, raw), = self.g.sent
        self.assertEqual((r["id"], r["thread"]), (self.box.msgs[r["id"]]["id"], self.box.msgs[r["id"]]["threadId"]))
        self.assertEqual((m["From"].addresses[0].display_name, m["From"].addresses[0].addr_spec), ("Taller Hermanos Núñez", A))
        self.assertEqual([(a.display_name, a.addr_spec) for a in m["To"].addresses], [("Marta Ruiz", "marta@cliente.example")])
        self.assertEqual([(a.display_name, a.addr_spec) for a in m["Cc"].addresses], [("Jefe de Taller, S.L.", "jefe@cliente.example")])
        self.assertEqual([a.addr_spec for a in m["Bcc"].addresses], ["archivo@taller.example"])
        self.assertEqual((m["Subject"], m["Message-ID"], m["MIME-Version"]), ("Presupuesto nº 7", "<crm.1.abc@taller.example>", "1.0"))
        self.assertIsNotNone(m["Date"].datetime)
        self.assertIsNone(m["In-Reply-To"])
        self.assertEqual(m.get_content_type(), "multipart/alternative")
        self.assertEqual([p.get_content_type() for p in m.iter_parts()], ["text/plain", "text/html"])
        self.assertEqual(m.get_body(("plain",)).get_content().replace("\r\n", "\n").strip(), "Hola, Marta:\n\nAdjunto lo acordado.")
        self.assertEqual(m.get_body(("html",)).get_content().strip(), "<p>Hola, <b>Marta</b>: adjunto lo acordado — ñ.</p>")
        self.assertTrue(raw.isascii() and all(len(x) <= 998 for x in raw.split(b"\r\n")) and b"\n" not in raw.replace(b"\r\n", b""))
        self.assertNotIn("threadId", self.g.calls[-1][1])
        self.assertEqual(self.journal(), [dict(key="k-1", state="started", id="", thread="", at=self.journal()[0]["at"]),
                                          dict(key="k-1", state="done", id=r["id"], thread=r["thread"], at=self.journal()[1]["at"])])

    def test_solo_texto_y_message_id_generado(self):
        self.ok("send", key="k-2", **self.base)
        m = self.g.sent[0][1]
        self.assertEqual((m.get_content_type(), m.get_content().replace("\r\n", "\n").strip()), ("text/plain", "Hola, Marta:\n\nAdjunto lo acordado."))
        self.assertRegex(m["Message-ID"], r"^<[^<>@\s]+@taller\.example>$")

    def test_respuesta_en_hilo(self):
        first = self.box.add(mail(subject="Consulta", mid="<pregunta@cliente.example>"), thread="hilo-9")
        long_id = "x" * 120 + "@mail.cliente.example"
        r = self.ok("send", key="k-3", **dict(self.base, subject="Re: Consulta"),
                    reply=dict(pid=first, thread="hilo-9", mid="pregunta@cliente.example", refs=["raiz@cliente.example", long_id, "con espacio@x", "pregunta@cliente.example"], path="INBOX"))
        self.assertEqual(r["thread"], "hilo-9")
        self.assertEqual(self.g.calls[-1][1]["threadId"], "hilo-9")
        m = self.g.sent[0][1]
        self.assertEqual(m["In-Reply-To"], "<pregunta@cliente.example>")
        self.assertEqual(str(m["References"]).split(), ["<raiz@cliente.example>", "<%s>" % long_id, "<pregunta@cliente.example>"])
        self.assertEqual(m["Subject"], "Re: Consulta")
        # Hilo que Gmail no reconoce: rechazo expreso (404), el mensaje no ha salido.
        r = self.err("gone", "send", key="k-4", **self.base, reply=dict(thread="hilo-inexistente", mid="otro@cliente.example", refs=[]))
        self.assertEqual(r["sent"], "no")
        self.err("invalid", "send", key="k-5", **self.base, reply=dict(thread="hilo/../x", mid="otro@cliente.example"))
        self.assertEqual(len(self.g.sent), 1)

    def test_adjuntos_e_imagen_en_linea(self):
        pdf = b"%PDF-1.7\n" + bytes(range(256)) * 500
        atts = [dict(name="presupuesto año 2026.pdf", mime="application/pdf", data=base64.b64encode(pdf).decode(), cid="", inline=False),
                dict(name="logo.png", mime="image/png", data=base64.b64encode(PIXEL).decode(), cid="logo@taller.example", inline=True),
                dict(name="../../etc/notas\r\n.txt", mime="texto raro", data=base64.b64encode(b"nota").decode())]
        self.ok("send", key="k-6", html='<p>Hola <img src="cid:logo@taller.example"></p>', atts=atts, **self.base)
        m = self.g.sent[0][1]
        self.assertEqual(m.get_content_type(), "multipart/mixed")
        body, one, two = list(m.iter_parts())
        self.assertEqual(body.get_content_type(), "multipart/alternative")
        plain, related = list(body.iter_parts())
        self.assertEqual((plain.get_content_type(), related.get_content_type()), ("text/plain", "multipart/related"))
        page, logo = list(related.iter_parts())
        self.assertEqual((page.get_content_type(), logo.get_content_type(), logo["Content-ID"], logo.get_content_disposition(), logo.get_content()),
                         ("text/html", "image/png", "<logo@taller.example>", "inline", PIXEL))
        self.assertEqual((one.get_content_type(), one.get_filename(), one.get_content_disposition()), ("application/pdf", "presupuesto año 2026.pdf", "attachment"))
        self.same(one.get_content(), pdf)
        self.assertEqual((two.get_content_type(), two.get_filename(), two.get_content()), ("application/octet-stream", ".._.._etc_notas__.txt", b"nota"))
        self.assertEqual(m.get_body(("html",)).get_content().strip(), '<p>Hola <img src="cid:logo@taller.example"></p>')

    def test_inyeccion_de_cabeceras_rechazada(self):
        evil = "x@cliente.example"
        bad = [dict(subject="Hola\r\nBcc: " + evil), dict(subject="Hola\nX-Inyectada: 1"), dict(subject="nulo\0"),
               dict(from_name="Taller\r\nBcc: " + evil), dict(to=[dict(n="Marta\nBcc: " + evil, a="marta@cliente.example")]),
               dict(to=[dict(n="", a="marta@cliente.example\r\nBcc: " + evil)]), dict(to=[dict(n="", a="marta@cliente.example, " + evil)]),
               dict(to=[dict(n="", a="Marta <marta@cliente.example>")]), dict(cc=[dict(n="", a="sin-arroba")]), dict(bcc=["marta@cliente.example"]),
               dict(to=[]), dict(mid="id@taller.example>\r\nBcc: " + evil), dict(mid="sin-arroba"), dict(mid="con espacio@taller.example"),
               dict(atts=[dict(name="a.txt", mime="text/plain", data="aG9sYQ==", cid="x>\r\nBcc: " + evil, inline=True)]),
               dict(atts=[dict(name="a.txt", mime="text/plain", data="no es base64 !!")]), dict(atts=[dict(name="a.txt", mime="text/plain", data="aG9sYQ")]),
               dict(atts="x"), dict(text=7), dict(html="<p>\0</p>"), dict(reply=dict(thread="hilo 9"))]
        for i, change in enumerate(bad):
            r = self.err("invalid", "send", key="k-mal-%d" % i, **dict(self.base, **change))
            self.assertEqual(r, dict(ok=False, error="invalid", sent="no"), change)
        for key in ("", "con espacio", "x" * 201, None, 5):
            self.assertEqual(self.err("invalid", "send", **dict(self.base, key=key))["sent"], "no")
        self.assertEqual((self.sends(), self.g.sent, self.journal()), (0, [], []))
        # Una cabecera In-Reply-To o References malformada (viene de correo ajeno) se omite, no se inyecta.
        self.ok("send", key="k-ok", **self.base, reply=dict(thread="", mid="a@b>\r\nBcc: " + evil, refs=["ok@cliente.example", "x>\r\nBcc: " + evil]))
        raw = self.g.sent[0][2]
        self.assertNotIn(b"Bcc", raw)
        self.assertNotIn(b"In-Reply-To", raw)
        self.assertIn(b"References: <ok@cliente.example>\r\n", raw)

    def test_misma_clave_dos_veces_un_solo_envio(self):
        first = self.ok("send", key="k-dup", **self.base)
        second = self.ok("send", key="k-dup", **dict(self.base, subject="Otro texto, misma clave"))
        self.assertEqual(second, dict(first, dup=True))
        self.assertEqual((self.sends(), len(self.g.sent)), (1, 1))
        again = self.load()                                                   # el diario sobrevive a un reinicio
        third = self.call("send", c=again, key="k-dup", **self.base)
        self.assertEqual(third, dict(first, dup=True))
        self.assertEqual((self.sends(), len(self.g.sent)), (1, 1))
        other = self.ok("send", key="k-otra", **self.base)
        self.assertNotEqual(other["id"], first["id"])
        self.assertEqual(self.sends(), 2)

    def test_iniciado_sin_resultado_es_unknown(self):
        (self.state / "sent.journal").write_text(json.dumps(dict(key="k-corte", state="started", id="", thread="", at=int(time.time()))) + "\n")
        c = self.load()                                                       # el proceso murió entre «started» y la respuesta de Google
        r = self.call("send", c=c, key="k-corte", **self.base)
        self.assertEqual(r, dict(ok=False, error="unconfirmed", sent="unknown"))
        self.assertEqual((self.sends(), self.g.sent), (0, []))
        self.assertTrue(self.call("send", c=c, key="k-nueva", **self.base)["ok"])

    def test_started_se_escribe_antes_de_llamar_a_google(self):
        seen = []
        def spy(url, fields=None, token=None, **kw):
            if "messages/send" in url: seen.append(self.journal())
            return self.g(url, fields, token, **kw)
        c = self.load(http=spy)
        self.assertTrue(self.call("send", c=c, key="k-orden", **self.base)["ok"])
        self.assertEqual([(e["key"], e["state"]) for e in seen[0]], [("k-orden", "started")])

    def test_error_500_y_cortes_son_unknown(self):
        cases = [("k-500", lambda: classify(500, "backendError"), False), ("k-503", lambda: classify(503), False), ("k-red", lambda: Failure("network"), False),
                 ("k-json", lambda: ValueError("no es JSON"), False), ("k-raro", lambda: RuntimeError("fallo inesperado"), False),
                 ("k-tarde", lambda: Failure("network"), True)]            # Gmail lo aceptó pero la respuesta no llegó
        for n, (key, make, after) in enumerate(cases, 1):
            self.g.fault("messages/send", make, after=after)
            r = self.err("network", "send", key=key, mid="%s@taller.example" % key, **self.base)
            self.assertEqual(r, dict(ok=False, error="network", sent="unknown"), key)
            self.assertEqual(self.sends(), n)
            self.assertEqual(self.err("unconfirmed", "send", key=key, **self.base)["sent"], "unknown")
            self.assertEqual(self.sends(), n, "una clave sin confirmar no se reintenta nunca")
            self.assertEqual(self.journal()[-1]["state"], "started")
        self.assertEqual(len(self.g.sent), 1)
        # El CRM lo aclara con check: solo el último salió de verdad.
        self.assertEqual(self.ok("check", account=A, mid="k-tarde@taller.example"), dict(ok=True, found=True, id=self.g.sent[0][1] and list(self.box.msgs)[-1]))
        self.assertEqual(self.ok("check", account=A, mid="k-500@taller.example"), dict(ok=True, found=False, id=""))

    def test_respuesta_sin_id_es_unknown(self):
        def odd(url, fields=None, token=None, **kw):
            out = self.g(url, fields, token, **kw)
            return {"labelIds": ["SENT"]} if "messages/send" in url else out
        c = self.load(http=odd)
        self.assertEqual(self.call("send", c=c, key="k-sin-id", **self.base), dict(ok=False, error="network", sent="unknown"))
        self.assertEqual(self.call("send", c=c, key="k-sin-id", **self.base), dict(ok=False, error="unconfirmed", sent="unknown"))

    def test_rechazo_400_es_no_y_se_puede_reintentar(self):
        self.g.fault("messages/send", lambda: classify(400, "invalidArgument"))
        self.assertEqual(self.err("invalid", "send", key="k-400", **self.base), dict(ok=False, error="invalid", sent="no"))
        self.assertEqual([e["state"] for e in self.journal()], ["started", "rejected"])
        self.g.fault("messages/send", lambda: classify(403, "insufficientPermissions"))
        self.assertEqual(self.err("scope", "send", key="k-400", **self.base), dict(ok=False, error="scope", sent="no"))
        self.g.fault("messages/send", lambda: classify(403, "domainPolicy"))
        self.assertEqual(self.err("auth", "send", key="k-400", **self.base), dict(ok=False, error="auth", sent="no"))
        self.g.fault("messages/send", lambda: classify(429, "rateLimitExceeded", 60))
        self.assertEqual(self.err("limit", "send", key="k-400", **self.base), dict(ok=False, error="limit", sent="no", retry=60))
        self.g.fault("messages/send", lambda: classify(401, "authError"), times=2)
        self.assertEqual(self.err("auth", "send", key="k-400", **self.base), dict(ok=False, error="auth", sent="no"))
        self.assertEqual(self.g.sent, [])
        r = self.ok("send", key="k-400", **self.base)                         # tras un rechazo se puede reintentar con la misma clave
        self.assertEqual((len(self.g.sent), r["confirmed"], self.journal()[-1]["state"]), (1, True, "done"))
        self.assertEqual(self.ok("send", key="k-400", **self.base), dict(r, dup=True))
        self.assertEqual(self.accounts()[0]["state"], "ok")

    def test_401_y_renovacion_caida_es_no(self):
        self.ok("check", account=A, mid="x@cliente.example")
        self.g.expire_access(A)
        self.g.fault(K.TOKEN, lambda: classify(503))
        self.assertEqual(self.call("send", key="k-401-red", **self.base), dict(ok=False, error="network", sent="no"))
        self.assertEqual(([e["state"] for e in self.journal()], self.g.sent), (["started", "rejected"], []))
        r = self.ok("send", key="k-401-red", **self.base)
        self.assertEqual((len(self.g.sent), r["confirmed"]), (1, True))

    def test_token_caducado_al_enviar_no_duplica(self):
        self.ok("check", account=A, mid="x@cliente.example")
        self.g.expire_access(A)
        r = self.ok("send", key="k-401", **self.base)
        self.assertEqual((len(self.g.sent), self.sends()), (1, 2))            # el primer intento fue un 401: no llegó a aceptarse
        self.assertTrue(r["confirmed"])

    def test_claves_simultaneas(self):
        gate = (threading.Event(), threading.Event())
        self.g.gate = ("messages/send", *gate)
        out = {}
        t = threading.Thread(target=lambda: out.update(first=self.call("send", key="k-par", **self.base)))
        t.start()
        self.assertTrue(gate[0].wait(10))
        self.assertEqual(self.call("send", key="k-par", **self.base), dict(ok=False, error="unconfirmed", sent="unknown"))
        self.g.gate = None
        gate[1].set()
        t.join(10)
        self.assertTrue(out["first"]["ok"])
        self.assertEqual(len(self.g.sent), 1)

    def test_diario_se_poda(self):
        now = int(time.time())
        rows = [dict(key="vieja-%d" % i, state="done", id="m%d" % i, thread="t", at=now - 8 * 86400) for i in range(50)]
        rows += [dict(key="k-%d" % i, state="done", id="m%d" % i, thread="t", at=now - 3600 + i) for i in range(1200)]
        (self.state / "sent.journal").write_text("".join(json.dumps(r) + "\n" for r in rows) + "línea rota {\n")
        c = self.load()
        kept = self.journal()
        self.assertEqual((len(kept), kept[0]["key"], kept[-1]["key"]), (1000, "k-200", "k-1199"))
        self.assertEqual(self.call("send", c=c, key="k-1199", **self.base), dict(ok=True, id="m1199", thread="t", confirmed=True, dup=True))
        self.assertTrue(self.call("send", c=c, key="vieja-1", **self.base)["ok"])   # pasados 7 días la clave se olvida
        self.assertEqual(stat.S_IMODE((self.state / "sent.journal").stat().st_mode), 0o600)

    def test_mensaje_de_mas_de_4_mb_por_el_endpoint_de_subida(self):
        first = self.box.add(mail(mid="<previo@cliente.example>"), thread="hilo-5")
        data = os.urandom(4_500_000)
        r = self.ok("send", key="k-grande", **self.base, atts=[dict(name="video.bin", mime="application/octet-stream", data=base64.b64encode(data).decode())],
                    reply=dict(pid=first, thread="hilo-5", mid="previo@cliente.example", refs=[]))
        url, fields, token, kw = self.g.calls[-1]
        self.assertEqual((url, fields, r["thread"]), (K.UPLOAD, None, "hilo-5"))
        self.assertTrue(kw["ctype"].startswith("multipart/related; boundary="))
        self.assertEqual(self.sends(), 1)
        m = self.g.sent[0][1]
        self.same(parts(m)[1].get_content(), data)
        self.assertEqual(m["In-Reply-To"], "<previo@cliente.example>")
        self.assertEqual(self.ok("send", key="k-grande", **self.base), dict(r, dup=True))
        # Justo por debajo del umbral sale por messages/send con raw.
        small = os.urandom(2_800_000)
        self.ok("send", key="k-mediano", **self.base, atts=[dict(name="b.bin", mime="application/octet-stream", data=base64.b64encode(small).decode())])
        self.assertTrue(self.g.calls[-1][0].endswith("messages/send") and "raw" in self.g.calls[-1][1])
        self.same(parts(self.g.sent[1][1])[1].get_content(), small)

    def test_mensaje_de_mas_de_25_mb_rechazado_sin_enviar(self):
        data = base64.b64encode(b"\0" * 19_500_000).decode()
        r = self.err("large", "send", key="k-enorme", **self.base, atts=[dict(name="a.bin", mime="application/octet-stream", data=data)])
        self.assertEqual((r["sent"], self.sends(), self.journal()), ("no", 0, []))


# ───────────────────────── etiquetas y comprobación ─────────────────────────

class Etiquetas(Caso):
    modify = True

    def test_modify_sin_permiso(self):
        self.connect(A)
        mid = self.g.box(A).add(mail())
        for change in (dict(unread=False), dict(starred=True), dict(move="archive"), dict(move="trash"), dict(move="spam"), dict(move="inbox")):
            self.assertEqual(self.err("scope", "modify", account=A, items=[dict(pid=mid, path="INBOX,UNREAD")], **change), dict(ok=False, error="scope"))
        self.assertEqual(len([c for c in self.g.calls if c[1] is not None and c[0].startswith(K.API)]), 0, "sin permiso no se intenta ningún cambio")
        self.assertEqual(self.g.box(A).msgs[mid]["labelIds"], ["INBOX", "UNREAD"])

    def test_modify_con_permiso(self):
        self.connect(A, extra=["gmail.modify"])
        box = self.g.box(A)
        one, two, three = (box.add(mail(subject="M%d" % i)) for i in range(3))
        labels = lambda i: sorted(box.msgs[i]["labelIds"])
        item = lambda i: dict(pid=i, path=",".join(box.msgs[i]["labelIds"]))
        r = self.ok("modify", account=A, items=[item(one), item(two)], unread=False, starred=True)
        self.assertEqual(r, dict(ok=True, done=2, moved=[]))
        self.assertEqual(self.g.calls[-1][0], K.API + "messages/batchModify")
        self.assertEqual(self.g.calls[-1][1], dict(ids=[one, two], addLabelIds=["STARRED"], removeLabelIds=["UNREAD"]))
        self.assertEqual((labels(one), labels(three)), (["INBOX", "STARRED"], ["INBOX", "UNREAD"]))
        r = self.ok("modify", account=A, items=[item(one)], starred=False, unread=True)
        self.assertEqual(labels(one), ["INBOX", "UNREAD"])
        r = self.ok("modify", account=A, items=[item(one)], move="archive")
        self.assertEqual((labels(one), r["moved"]), (["UNREAD"], [dict(pid=one, new_pid=one, path="UNREAD")]))
        r = self.ok("modify", account=A, items=[item(two)], move="spam")
        self.assertEqual((labels(two), r["moved"][0]["path"].split(",")[-1]), (["SPAM", "STARRED"], "SPAM"))
        r = self.ok("modify", account=A, items=[item(two)], move="inbox")
        self.assertEqual(labels(two), ["INBOX", "STARRED"])
        self.assertEqual(self.g.count("/untrash"), 0)
        r = self.ok("modify", account=A, items=[item(three), item(one)], move="trash", unread=False)
        self.assertEqual((r["done"], labels(three), labels(one)), (2, ["TRASH"], ["TRASH"]))
        self.assertEqual([c[0].rsplit("/", 1)[1] for c in self.g.calls if "/trash" in c[0]], ["trash", "trash"])
        self.assertEqual({m["pid"]: m["path"] for m in r["moved"]}[three].split(",")[-1], "TRASH")
        r = self.ok("modify", account=A, items=[item(three)], move="inbox")
        self.assertEqual((labels(three), self.g.count(three + "/untrash")), (["INBOX"], 1))
        self.assertEqual(set(box.msgs), {one, two, three}, "nunca se elimina definitivamente")
        self.assertFalse(any("delete" in c[0].lower() for c in self.g.calls))
        # Los cambios hechos desde el CRM vuelven por el incremental como cambios de etiquetas.
        _, _, cursor, _ = self.sync_all(A, window=30, limit=10)
        self.ok("modify", account=A, items=[item(two)], unread=True)
        r = self.ok("sync", account=A, cursor=cursor, limit=10)
        self.assertEqual([(m["pid"], m["meta"], m["unread"]) for m in r["messages"]], [(two, True, True)])

    def test_modify_validacion_y_mensajes_inexistentes(self):
        self.connect(A, extra=["gmail.modify"])
        box = self.g.box(A)
        mid = box.add(mail())
        for bad in (dict(items=[]), dict(items="x"), dict(items=[dict(pid="a/b")]), dict(items=[mid]), dict(items=[dict(pid=mid)], move="delete"),
                    dict(items=[dict(pid=mid)] * 101)):
            self.err("invalid", "modify", account=A, **bad)
        # Un identificador que ya no existe no impide aplicar el cambio al resto.
        r = self.ok("modify", account=A, items=[dict(pid="19b0c0de0000ffff"), dict(pid=mid, path="INBOX,UNREAD")], unread=False, move="archive")
        self.assertEqual((r["done"], box.msgs[mid]["labelIds"]), (2, []))
        r = self.ok("modify", account=A, items=[dict(pid="19b0c0de0000ffff"), dict(pid=mid)], move="trash")
        self.assertEqual(box.msgs[mid]["labelIds"], ["TRASH"])
        self.g.fault("batchModify", lambda: classify(503))
        self.err("network", "modify", account=A, items=[dict(pid=mid)], starred=True)

    def test_google_niega_el_permiso_guardado(self):
        self.connect(A, extra=["gmail.modify"])
        mid = self.g.box(A).add(mail())
        for grant in self.g.refresh.values(): grant["scopes"] = sorted(K.SCOPES)          # el permiso se retiró en Google
        self.g.expire_access(A)
        self.assertEqual(self.err("scope", "modify", account=A, items=[dict(pid=mid)], unread=False), dict(ok=False, error="scope"))
        self.assertEqual(self.accounts()[0]["state"], "ok")

    def test_check(self):
        self.connect(A)
        box = self.g.box(A)
        mid = box.add(mail(mid="<enviado.77@taller.example>"), labels=("SENT",))
        self.assertEqual(self.ok("check", account=A, mid="enviado.77@taller.example"), dict(ok=True, found=True, id=mid))
        self.assertEqual(self.ok("check", account=A, mid="<enviado.77@taller.example>"), dict(ok=True, found=True, id=mid))
        self.assertEqual(parse_qs(urlsplit(self.g.calls[-1][0]).query)["q"], ["rfc822msgid:enviado.77@taller.example"])
        self.assertEqual(self.ok("check", account=A, mid="otro@taller.example"), dict(ok=True, found=False, id=""))
        for bad in ("", "con espacio@x", "a@b OR in:anywhere", None): self.err("invalid", "check", account=A, mid=bad)
        self.g.fault("messages?", lambda: classify(503))
        self.err("network", "check", account=A, mid="otro@taller.example")


# ───────────────────────── la aplicación de Google de quien instala ─────────────────────────

class Aplicacion(Caso):
    OTHER = dict(id="9876543210-otro.apps.googleusercontent.com", secret="otro-secreto-ficticio-5b")

    def test_sin_aplicacion_no_se_conecta_nada(self):
        c = Connector(self.run, ORIGIN, self.key, self.g)
        self.assertEqual(self.call("client_get", c=c), dict(ok=True, ready=False, id="", modify=False, redirect=REDIRECT, accounts=0))
        self.assertEqual(self.call("start", c=c, email=A, session="s"), dict(ok=False, error="config"))
        self.assertEqual(self.accounts(c), [])

    def test_se_guarda_cifrada_y_el_secreto_no_vuelve(self):
        c = self.load()                                                       # sigue ahí al arrancar otra vez
        self.assertEqual(self.call("client_get", c=c), dict(ok=True, ready=True, id=CLIENT["id"], modify=False, redirect=REDIRECT, accounts=0))
        self.assertEqual(self.vault("client.enc"), dict(CLIENT, modify=False))
        self.assertNotIn(CLIENT["id"].encode(), (self.state / "client.enc").read_bytes())
        with self.assertRaises(Exception): Connector(self.state, ORIGIN, Fernet.generate_key(), self.g)

    def test_lo_que_no_vale_no_sustituye_a_lo_guardado(self):
        for field, bad in (("id", ""), ("id", "cliente.example"), ("id", "x.apps.googleusercontent.com.example"), ("secret", "corto"), ("secret", "con espacios en medio"), ("secret", None)):
            r = self.err("invalid", "client_set", **dict(self.OTHER, **{field: bad}))
            self.assertEqual(r["field"], field)
        self.assertEqual(self.vault("client.enc"), dict(CLIENT, modify=False))
        self.ok("client_set", id=CLIENT["id"], secret="")                     # sin secreto, el que había
        self.assertEqual(self.vault("client.enc"), dict(CLIENT, modify=False))

    def test_otra_aplicacion_obliga_a_volver_a_autorizar(self):
        self.connect(A)
        state, code = self.g.consent(self.ok("start", email=B, session="s")["url"])
        self.g.secrets.add(self.OTHER["secret"])
        self.ok("client_set", **self.OTHER)
        self.assertEqual([(x["address"], x["state"]) for x in self.accounts()], [(A, "reauth")])
        self.err("state", "finish", state=state, code=code, session="s")      # la autorización era de la otra
        self.err("auth", "check", account=A, mid="x@cliente.example")
        self.ok("client_set", **CLIENT)
        self.connect(A)
        self.assertEqual([(x["address"], x["state"]) for x in self.accounts()], [(A, "ok")])
        self.ok("client_drop")
        self.assertFalse((self.state / "client.enc").exists())
        self.assertEqual([(x["address"], x["state"]) for x in self.accounts()], [(A, "reauth")])
        self.assertEqual(self.ok("client_get")["accounts"], 1)
        self.ok("disconnect", account=A)

    def test_secreto_equivocado_o_renovado(self):
        self.connect(A)
        self.g.secrets.add(self.OTHER["secret"])
        self.ok("client_set", id=CLIENT["id"], secret=self.OTHER["secret"])
        self.assertEqual(self.accounts()[0]["state"], "ok", "cambiar solo el secreto no desconecta")
        self.err("client", "check", account=A, mid="x@cliente.example")
        r = self.err("client", "send", account=A, key="k-cli", to=[dict(a="x@cliente.example")], subject="s", text="t")
        self.assertEqual((r["sent"], self.accounts()[0]["state"]), ("no", "ok"))
        self.ok("client_set", **CLIENT)
        self.ok("check", account=A, mid="x@cliente.example")

    def test_cambiar_la_direccion_del_crm_no_desconecta(self):
        self.connect(A)
        c = Connector(self.state, "https://otra.example/", self.key, self.g)
        c.clock = lambda: self.g.now
        self.assertEqual(self.call("client_get", c=c)["redirect"], "https://otra.example/crm/ajustes/correo/google/retorno")
        self.assertTrue(self.call("check", c=c, account=A, mid="x@cliente.example")["ok"])

    def test_peticiones_sin_version_o_mal_formadas(self):
        for r in ({}, {"op": "accounts"}, {"v": 1, "op": "accounts"}, [], "texto", None):
            with self.assertRaises(Failure) as e: self.c.process(r)
            self.assertEqual(str(e.exception), "unsupported", r)


# ───────────────────────── servidor ─────────────────────────

def rpc(path, request=None, raw=None, timeout=60):
    s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
    s.settimeout(timeout)
    s.connect(str(path))
    try:
        s.sendall(raw if raw is not None else json.dumps(request).encode())
        s.shutdown(socket.SHUT_WR)
        chunks = []
        while True:
            chunk = s.recv(1 << 20)
            if not chunk: break
            chunks.append(chunk)
    finally: s.close()
    return b"".join(chunks)


class Servidor(Caso):
    def setUp(self):
        super().setUp()
        self.connect(A)
        self.connect(B)
        self.sock = self.run / "google.sock"
        self.server = K.Server(str(self.sock), self.c)
        self.thread = threading.Thread(target=self.server.serve_forever, kwargs=dict(poll_interval=0.02), daemon=True)
        self.thread.start()

    def tearDown(self):
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(5)
        super().tearDown()

    def ask(self, raw=None, **request):
        data = rpc(self.sock, request, raw)
        self.wire.append(data)
        return json.loads(data)

    def test_sync_largo_no_bloquea_envio_y_segundo_sync_ocupado(self):
        self.g.box(A).add(mail())
        self.g.box(B).add(mail(to=B))
        opened, release = threading.Event(), threading.Event()
        self.g.gate = ("/messages?", opened, release)
        out = {}
        t = threading.Thread(target=lambda: out.update(sync=self.ask(v=2, op="sync", account=A, cursor="", window=30, limit=10)))
        t.start()
        self.assertTrue(opened.wait(10))
        started = time.monotonic()
        self.assertEqual(self.ask(v=2, op="sync", account=A, cursor="", window=30, limit=10), dict(ok=False, error="busy"))
        sent = self.ask(v=2, op="send", account=A, key="k-srv", to=[dict(a="x@cliente.example")], subject="Mientras sincroniza", text="t")
        self.assertTrue(sent["ok"] and sent["confirmed"], sent)
        self.assertEqual(len(self.ask(v=2, op="accounts")["accounts"]), 2)
        self.assertLess(time.monotonic() - started, 5)
        self.assertFalse(out, "el primer sync sigue en curso")
        self.g.gate = None
        release.set()
        t.join(10)
        self.assertEqual((out["sync"]["ok"], sorted(m["folder"] for m in out["sync"]["messages"])), (True, ["inbox", "sent"]))
        again = self.ask(v=2, op="sync", account=A, cursor=out["sync"]["cursor"], limit=10)
        self.assertEqual((again["ok"], again["more"]), (True, False))

    def test_maximo_de_cuatro_peticiones_a_la_vez(self):
        opened, release = threading.Event(), threading.Event()
        self.g.gate = ("rfc822msgid", opened, release)
        out = []
        threads = [threading.Thread(target=lambda i=i: out.append(self.ask(v=2, op="check", account=A if i % 2 else B, mid="m%d@cliente.example" % i))) for i in range(9)]
        for t in threads: t.start()
        self.assertTrue(opened.wait(10))
        time.sleep(0.5)
        self.assertEqual(self.g.flying, 4, "las demás esperan en la cola del socket")
        release.set()
        for t in threads: t.join(20)
        self.assertEqual((len(out), all(r == dict(ok=True, found=False, id="") for r in out), self.g.peak), (9, True, 4))

    def test_tamano_de_peticion(self):
        pad = "x" * 140_000
        self.assertEqual(self.ask(v=2, op="check", account=A, mid="m@cliente.example", relleno=pad), dict(ok=False, error="large"))
        self.assertEqual(self.ask(v=2, op="sync", account=A, cursor="", relleno="A" * 140_000), dict(ok=False, error="large"))
        self.assertEqual(self.ask(raw=b"{no es json"), dict(ok=False, error="network"))
        self.assertEqual(self.ask(raw=b""), dict(ok=False, error="network"))
        self.assertEqual(self.ask(raw=b'{"v":2,"op":"send","x":"' + b"A" * 41_000_000 + b'"}'), dict(ok=False, error="large", sent="no"))
        self.assertEqual(self.g.sent, [])
        self.assertTrue(self.ask(v=2, op="accounts")["ok"])

    def test_envio_grande_por_el_socket(self):
        data = os.urandom(6_000_000)
        notes = "línea con eñes y comillas \" \\ \n" * 4000                    # texto largo que no es base64
        page = "QUJD" * 40_000                                                # «HTML» de 160 KB que parece base64: no debe confundirse
        r = self.ask(v=2, op="send", account=B, key="k-socket", from_name="Soporte", to=[dict(n="Cliente", a="cliente@cliente.example")],
                     subject="Con adjunto grande", text=notes, html=page,
                     atts=[dict(name="copia.bin", mime="application/octet-stream", data=base64.b64encode(data).decode(), cid="", inline=False),
                           dict(name="logo.png", mime="image/png", data=base64.b64encode(PIXEL).decode(), cid="", inline=False)])
        self.assertTrue(r["ok"] and r["confirmed"], r)
        self.assertEqual(self.g.calls[-1][0], K.UPLOAD)
        (who, m, _), = self.g.sent
        self.assertEqual(who, B)
        self.assertEqual([p.get_content_type() for p in parts(m)], ["text/plain", "text/html", "application/octet-stream", "image/png"])
        self.same(parts(m)[2].get_content(), data)
        self.assertEqual(parts(m)[3].get_content(), PIXEL)
        self.same(parts(m)[0].get_content().replace("\r\n", "\n").strip(), notes.strip())
        self.same(parts(m)[1].get_content().strip(), page)
        self.assertEqual(self.ask(v=2, op="send", account=B, key="k-socket", to=[dict(a="cliente@cliente.example")], subject="s", text="t"), dict(r, dup=True))
        # Base64 inválido dentro de una petición grande: rechazo sin llamar a Google.
        bad = self.ask(v=2, op="send", account=B, key="k-socket-mal", to=[dict(a="cliente@cliente.example")], subject="s", text="t",
                       atts=[dict(name="x.bin", mime="application/octet-stream", data="-_" * 100_000)])
        self.assertEqual(bad, dict(ok=False, error="invalid", sent="no"))
        self.assertEqual(len(self.g.sent), 1)

    def test_adjunto_y_original_por_el_socket(self):
        data = os.urandom(900_000)
        mid = self.g.box(A).add(attach(mail(text="Adjunto"), data, "foto.jpg", "image/jpeg"))
        r = self.ask(v=2, op="attachment", account=A, pid=mid, att="1", max=2_000_000)
        self.assertEqual((r["ok"], r["size"]), (True, len(data)))
        self.same(base64.b64decode(r["data"], validate=True), data)
        r = self.ask(v=2, op="raw", account=A, pid=mid, max=3_000_000)
        self.same(base64.b64decode(r["data"], validate=True), self.g.box(A).msgs[mid]["raw"])
        self.assertTrue(self.c.heavy.acquire(timeout=5), "el cerrojo de operaciones grandes queda libre")
        self.c.heavy.release()

    def test_caracteres_sueltos_no_rompen_la_respuesta(self):
        mid = self.g.box(A).add(mail(subject="x"))
        real = self.g.serve
        def odd(url, fields, token, kw):
            out = real(url, fields, token, kw)
            if "format=full" in url: out["snippet"] = "medio emoji \ud83d y fin"
            return out
        self.g.serve = odd
        r = self.ask(v=2, op="body", account=A, pid=mid)
        self.assertTrue(r["ok"])
        self.assertIn("medio emoji", r["message"]["snippet"])


# ───────────────────────── función request y errores ─────────────────────────

class Peticiones(unittest.TestCase):
    """request() contra un servidor HTTP propio en 127.0.0.1 (nunca sale de la máquina)."""

    @classmethod
    def setUpClass(cls):
        seen = cls.seen = []
        class H(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a): pass
            def answer(self, status, body, **headers):
                self.send_response(status)
                for k, v in headers.items(): self.send_header(k.replace("_", "-"), v)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)
            def do_GET(self): self.route(None)
            def do_POST(self): self.route(self.rfile.read(int(self.headers.get("Content-Length") or 0)))
            def route(self, body):
                seen.append((self.command, self.path, dict(self.headers), body))
                p = self.path
                if p == "/ok": self.answer(200, b'{"id":"1","texto":"\xc3\xb1"}')
                elif p == "/vacio": self.answer(204, b"")
                elif p == "/eco": self.answer(200, json.dumps(dict(n=len(body), sha=hashlib.sha256(body).hexdigest())).encode())
                elif p == "/grande": self.answer(200, b'{"x":"' + b"A" * 300_000 + b'"}')
                elif p == "/adjunto": self.answer(200, b'{"size": 150000, "data": "' + b"-_8A" * 50_000 + b'"}')
                elif p == "/malo": self.answer(200, b"<html>no es json</html>")
                elif p == "/redir": self.answer(302, b"", Location="/ok")
                elif p == "/revocado": self.answer(400, b'{"error":"invalid_grant","error_description":"Token has been expired or revoked. token=secreto-en-el-cuerpo"}')
                elif p == "/cuota": self.answer(403, b'{"error":{"code":403,"message":"User-rate limit exceeded. secreto-en-el-cuerpo","errors":[{"domain":"usageLimits","reason":"userRateLimitExceeded"}]}}')
                elif p == "/permiso": self.answer(403, b'{"error":{"code":403,"status":"PERMISSION_DENIED","errors":[{"reason":"insufficientPermissions"}]}}')
                elif p == "/429": self.answer(429, b'{"error":{"code":429,"status":"RESOURCE_EXHAUSTED"}}', Retry_After="17")
                elif p == "/429-futura": self.answer(429, b"", Retry_After="Mon, 01 Jan 2040 00:00:00 GMT")
                elif p == "/429-fecha": self.answer(429, b"", Retry_After="Wed, 21 Oct 2026 07:28:00 GMT")
                elif p == "/404": self.answer(404, b'{"error":{"code":404,"errors":[{"reason":"notFound"}]}}')
                elif p == "/401": self.answer(401, b'{"error":{"code":401,"status":"UNAUTHENTICATED"}}')
                elif p == "/motivo-raro": self.answer(400, b'{"error":"un motivo con espacios y secreto-en-el-cuerpo"}')
                else: self.answer(500, b"error interno secreto-en-el-cuerpo")
        try: cls.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), H)
        except OSError as e: raise unittest.SkipTest("no se puede abrir un puerto local: %s" % e)
        cls.url = "http://127.0.0.1:%d" % cls.httpd.server_address[1]
        cls.thread = threading.Thread(target=cls.httpd.serve_forever, kwargs=dict(poll_interval=0.02), daemon=True)
        cls.thread.start()

    @classmethod
    def tearDownClass(cls):
        cls.httpd.shutdown()
        cls.httpd.server_close()

    def failure(self, path, **kw):
        with self.assertRaises(Failure) as c: K.request(self.url + path, **kw)
        e = c.exception
        for text in (str(e), repr(e), e.reason, repr(e.extra)): self.assertNotIn("secreto", text)
        return str(e), e.status, e.reason, e.extra

    def test_respuestas_correctas_y_formato_de_las_peticiones(self):
        self.assertEqual(K.request(self.url + "/ok"), dict(id="1", texto="ñ"))
        self.assertEqual(self.seen[-1][0], "GET")
        self.assertNotIn("Authorization", self.seen[-1][2])
        self.assertEqual(K.request(self.url + "/vacio", {"a": 1}, "tok"), {})
        method, _, headers, body = self.seen[-1]
        self.assertEqual((method, headers["Authorization"], headers["Content-Type"], body), ("POST", "Bearer tok", "application/json", b'{"a": 1}'))
        K.request(self.url + "/ok", dict(grant_type="refresh_token", refresh_token="r/1 +"))
        method, _, headers, body = self.seen[-1]
        self.assertEqual((method, headers["Content-Type"], body), ("POST", "application/x-www-form-urlencoded", b"grant_type=refresh_token&refresh_token=r%2F1+%2B"))
        self.assertEqual(K.request(self.url + "/ok", {}, "tok"), dict(id="1", texto="ñ"))
        self.assertEqual((self.seen[-1][0], self.seen[-1][3]), ("POST", b"{}"))
        # trash y untrash: POST con el cuerpo vacío (la referencia de Gmail exige que lo esté).
        self.assertEqual(K.request(self.url + "/ok", None, "tok", body=b"", ctype="application/json"), dict(id="1", texto="ñ"))
        method, _, headers, body = self.seen[-1]
        self.assertEqual((method, headers["Content-Length"], body, headers.get("Transfer-Encoding")), ("POST", "0", b"", None))

    def test_subida_de_un_cuerpo_grande_sin_copiarlo(self):
        body = bytearray(os.urandom(5_000_000))
        r = K.request(self.url + "/eco", None, "tok", body=body, ctype='multipart/related; boundary="b"', timeout=30)
        self.assertEqual(r, dict(n=len(body), sha=hashlib.sha256(body).hexdigest()))
        self.assertEqual(self.seen[-1][2]["Content-Type"], 'multipart/related; boundary="b"')

    def test_tope_por_llamada(self):
        self.assertEqual(self.failure("/grande", limit=100_000)[0], "large")
        self.assertEqual(len(K.request(self.url + "/grande", limit=400_000)["x"]), 300_000)
        self.assertEqual(self.failure("/grande", limit=10**12)[0] if K.CEILING < 300_000 else "ok", "ok")
        self.assertEqual(K.CEILING, 36_000_000)

    def test_respuesta_grande_en_memoria_anonima(self):
        got = K.request(self.url + "/grande", limit=K.FULL + 1)
        self.assertEqual(len(got["x"]), 300_000)
        r = K.request(self.url + "/adjunto", token="tok", blob="data", limit=K.CEILING)
        blob, size = K.standard(r["data"])
        self.assertEqual((size, b"".join(bytes(p) for p in blob.parts)), (150_000, b"+/8A" * 50_000))
        area = K.Area(10)
        area += b"0123456789"
        with self.assertRaises(Failure): area += b"x"
        self.assertEqual((len(area), bytes(area.body()), area.endswith(b"89"), area.endswith(b"x")), (10, b"0123456789", True, False))

    def test_base64_grande_sin_copias(self):
        r = K.request(self.url + "/adjunto", token="tok", blob="data")
        self.assertEqual(r["size"], 150000)
        self.assertIsInstance(r["data"], memoryview)
        blob, size = K.standard(r["data"])
        self.assertEqual((size, b"".join(bytes(p) for p in blob.parts)), (150_000, b"+/8A" * 50_000))
        self.assertEqual(json.loads(b"".join(bytes(x) for x in K.reply(dict(ok=True, size=size, data=blob)))), dict(ok=True, size=150_000, data="+/8A" * 50_000))
        self.assertIsInstance(K.request(self.url + "/adjunto", token="tok")["data"], str)

    def test_clasificacion_de_errores(self):
        self.assertEqual(self.failure("/revocado"), ("auth", 400, "invalid_grant", {}))
        self.assertEqual(self.failure("/cuota"), ("limit", 403, "userRateLimitExceeded", {}))
        self.assertEqual(self.failure("/permiso"), ("auth", 403, "insufficientPermissions", {}))
        self.assertEqual(self.failure("/429"), ("limit", 429, "RESOURCE_EXHAUSTED", {"retry": 17}))
        self.assertEqual(self.failure("/429-futura"), ("limit", 429, "", {"retry":86400}))
        self.assertEqual(self.failure("/429-fecha"), ("limit", 429, "", {}))
        self.assertEqual(self.failure("/404"), ("gone", 404, "notFound", {}))
        self.assertEqual(self.failure("/401"), ("auth", 401, "UNAUTHENTICATED", {}))
        self.assertEqual(self.failure("/motivo-raro"), ("auth", 400, "", {}))
        self.assertEqual(self.failure("/500"), ("network", 500, "", {}))
        self.assertEqual(self.failure("/redir"), ("network", 302, "", {}))
        with self.assertRaises(ValueError): K.request(self.url + "/malo")
        with self.assertRaises(Failure) as c: K.request("http://127.0.0.1:1/cerrado", timeout=2)
        self.assertEqual((str(c.exception), c.exception.status), ("network", 0))

    def test_motivos_y_funciones_auxiliares(self):
        self.assertEqual(K.reason_of(b'{"error":{"details":[{"@type":"x","reason":"ACCESS_TOKEN_SCOPE_INSUFFICIENT"}],"status":"PERMISSION_DENIED"}}'), "ACCESS_TOKEN_SCOPE_INSUFFICIENT")
        for junk in (b"", b"[]", b'{"error":7}', b'{"error":{"errors":"x"}}', b"\xff\xfe"): self.assertEqual(K.reason_of(junk), "")
        self.assertEqual([str(classify(s, r)) for s, r in ((429, ""), (403, "rateLimitExceeded"), (403, "userRateLimitExceeded"), (403, "x"), (404, ""), (400, ""), (401, ""), (500, ""), (503, ""))],
                         ["limit", "limit", "limit", "auth", "gone", "auth", "auth", "network", "network"])
        self.assertEqual(K.words("=?UTF-8?B?4oKsIDEw?= =?UTF-8?Q?_de_descuento?="), "€ 10 de descuento")
        self.assertEqual(K.words("=?utf-8?B?w6E=?= texto =?utf-8?Q?=C3=A9?="), "á texto é")
        self.assertEqual(K.words("=?utf-8?B?4oI=?= =?utf-8?B?rA==?="), "€", "un carácter partido entre dos palabras codificadas")
        self.assertEqual(K.words("sin codificar =? raro"), "sin codificar =? raro")
        self.assertEqual(K.text_of("año".encode("utf-16"), "utf-16"), "año")
        self.assertEqual(K.folder_of(["SENT"]), "sent")

    def test_se_escribe_a_direcciones_con_signos(self):
        for a in ("d'angelo@x.es", "info&ventas@x.es", "a=b@x.es", "Ana.Gil+web@sub.x.es"):
            self.assertEqual([p.addr_spec for p in K.people_out([{"n": "Pérez, Juan", "a": a}])], [a])
        for a in ("a b@x.es", "a,b@x.es", 'a"b@x.es', "a<b@x.es", "a@x'y.es", "a..b@x.es", ".a@x.es", "a@x", "a@x.es\r\nBcc: b@y.es"):
            with self.assertRaises(K.Failure, msg=a):
                K.people_out([{"n": "", "a": a}])


class Memoria(unittest.TestCase):
    def test_envio_de_24_mb_y_adjunto_de_25_mb_caben_en_128_mb(self):
        """Proceso aparte con el servidor real y un Google mínimo; se mide su memoria residente máxima."""
        with tempfile.TemporaryDirectory(prefix="pul-google-mem-") as d:
            child = subprocess.Popen([sys.executable, __file__, "--memoria", d], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
            try:
                self.assertEqual(child.stdout.readline().strip(), "listo")
                sock = Path(d, "google.sock")
                size = 18_200_000
                att = base64.b64encode(os.urandom(57) * (size // 57))
                raw = (b'{"v":2,"op":"send","account":"%s","key":"k-mem","to":[{"n":"","a":"cliente@cliente.example"}],"subject":"Grande","text":"t",'
                       b'"atts":[{"name":"copia.bin","mime":"application/octet-stream","data":"' % A.encode()) + att + b'"}]}'
                self.assertGreater(len(raw), 24_000_000)
                sent = json.loads(rpc(sock, raw=raw, timeout=120))
                self.assertEqual(sent, dict(ok=True, id="m-subido", thread="t-subido", confirmed=True))
                got = rpc(sock, dict(v=2, op="attachment", account=A, pid="19b0c0de00000001", att="1", max=26_000_000), timeout=120)
                self.assertGreater(len(got), 33_000_000)
                head, tail = got[:60], got[-8:]
                self.assertTrue(head.startswith(b'{"ok": true, "size": 25000002,"data":"+/AB+/AB') and tail.endswith(b'"}'), (head, tail))
                original = rpc(sock, dict(v=2, op="raw", account=A, pid="19b0c0de00000001", max=26_000_000), timeout=120)
                self.assertGreater(len(original), 33_000_000)
                child.stdin.write("fin\n")
                child.stdin.flush()
                report = json.loads(child.stdout.readline())
            finally:
                child.kill()
                child.wait()
        self.assertEqual(report["subido"] > 24_000_000, True, report)
        self.assertLess(report["maxrss_kb"], 100_000, "memoria residente máxima del conector: %d KB" % report["maxrss_kb"])
        Memoria.maxrss = report["maxrss_kb"]


def memory_child(folder):
    """Servidor real con un Google mínimo que no guarda nada: lo que se mide es el conector."""
    import resource
    folder = Path(folder)
    key = Fernet.generate_key()
    account = dict(email=A, refresh="r", client=CLIENT["id"], scopes=K.BASE, state="ok", added=0)
    for name, value in (("client.enc", CLIENT), ("accounts.enc", dict(accounts=[account]))): (folder / name).write_bytes(Fernet(key).encrypt(json.dumps(value).encode()))
    seen = {}
    class Stream:
        """Respuesta HTTP de 33 MB generada al vuelo, leída con el mismo código que usa request()."""
        def __init__(self, prefix): self.left = [prefix] + [b"-_AB" * 65536] * 127 + [b"-_AB" * 10262, b'"}']
        def readinto(self, view):
            if not self.left: return 0
            chunk = self.left[0][:len(view)]
            view[:len(chunk)] = chunk
            if len(chunk) == len(self.left[0]): self.left.pop(0)
            else: self.left[0] = self.left[0][len(chunk):]
            return len(chunk)
    def answer(prefix, kw):
        assert kw["limit"] > K.FULL, kw
        return K.unpack(K.slurp(Stream(prefix), kw["limit"]), kw.get("blob"))
    def lean(url, fields=None, token=None, **kw):
        if url == K.TOKEN: return dict(access_token="t", expires_in=3599)
        if url == K.UPLOAD:
            seen["subido"] = len(kw["body"])
            return dict(id="m-subido", threadId="t-subido")
        if "/attachments/" in url: return answer(b'{"size":25000002,"data":"', kw)
        if "format=raw" in url: return answer(b'{"id":"19b0c0de00000001","raw":"', kw)
        if "format=full" in url:
            return dict(id="19b0c0de00000001", payload=dict(partId="", mimeType="multipart/mixed", parts=[
                dict(partId="0", mimeType="text/plain", body=dict(size=2, data="aG8")),
                dict(partId="1", mimeType="application/zip", filename="copia.zip", body=dict(size=25_000_002, attachmentId="ANGjdJ8x"))]))
        raise AssertionError(url)
    connector = Connector(folder, ORIGIN, key, lean)
    server = K.Server(str(folder / "google.sock"), connector)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    print("listo", flush=True)
    sys.stdin.readline()
    # VmHWM es el máximo de este proceso; ru_maxrss arrastraría el del proceso de pruebas que lo lanzó.
    peak = re.search(r"VmHWM:\s+(\d+) kB", Path("/proc/self/status").read_text())
    print(json.dumps(dict(maxrss_kb=int(peak[1]) if peak else resource.getrusage(resource.RUSAGE_SELF).ru_maxrss, **seen)), flush=True)


# ───────────────────────── El calendario de cada persona ─────────────────────────

class Agenda(unittest.TestCase):
    """Un conector con su carpeta y un Google Calendar falso."""
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory(prefix="pul-google-cal-")
        self.g, self.key = Calendario(), Fernet.generate_key()
        self.c = Connector(Path(self.tmp.name), ORIGIN, self.key, self.g)
        self.ask("client_set", **CLIENT)

    def tearDown(self): self.tmp.cleanup()

    def ask(self, op, **kw):
        return self.c.process(dict(v=2, op=op, **kw))

    def bad(self, wanted, op, **kw):
        with self.assertRaises(Failure) as e: self.ask(op, **kw)
        self.assertEqual(str(e.exception), wanted)

    def link(self, user=7, email="ana@correo.example", **kw):
        state, code = self.g.consent(self.ask("cal_start", user=user, session="s1")["url"], email, **kw)
        return self.ask("finish", state=state, code=code, session="s1", calendar=True)

    def put(self, uid="seg-1", ident="abc123", **kw):
        item = dict(id=ident, uid=uid, title="Llamada · Marta: precio", place="", start="2030-01-02T09:00:00Z", end="2030-01-02T09:30:00Z", new=True, note="nota")
        return self.ask("cal_push", user=7, items=[dict(item, **kw)])["done"][0]

    def test_conectar_pide_solo_su_calendario(self):
        url = self.ask("cal_start", user=7, session="s1")["url"]
        q = parse_qs(urlsplit(url).query)
        self.assertEqual(set(q["scope"][0].split()), {K.SCOPE + "calendar.app.created", "openid", "email"})
        self.assertTrue(q["state"][0].startswith("cal_") and len(q["state"][0]) == 43 and "login_hint" not in q)
        self.assertEqual(self.link(), dict(address="ana@correo.example", calendar=True))
        self.assertEqual(self.ask("cal_links")["links"], [dict(user=7, google="ana@correo.example", state="ok")])
        self.assertEqual(self.ask("accounts")["accounts"], [], "no es un buzón")
        for f in Path(self.tmp.name).iterdir(): self.assertNotIn(b"refresco", f.read_bytes())

    def test_un_calendario_no_acaba_de_buzon_ni_al_reves(self):
        state, code = self.g.consent(self.ask("cal_start", user=7, session="s1")["url"], "ana@correo.example")
        self.bad("state", "finish", state=state, code=code, session="s1")
        state, code = self.g.consent(self.ask("cal_start", user=7, session="s1")["url"], "ana@correo.example")
        self.bad("state", "finish", state=state, code=code, session="otra", calendar=True)
        with self.assertRaises(Failure) as e: self.link(scopes=["openid", "email"])
        self.assertEqual(str(e.exception), "scope")
        self.assertEqual(self.ask("cal_links")["links"], [])
        for user in (0, -1, "7", True, None): self.bad("invalid", "cal_start", user=user, session="s1")
        self.bad("account", "cal_pull", user=7)

    def test_escribir_leer_y_no_repetir(self):
        self.link()
        first = self.ask("cal_pull", user=7, title="Taller", zone="Europe/Madrid")
        self.assertEqual((first["events"], first["whole"], self.g.of("ana@correo.example")[0]["name"]), ([], True, "Taller"))
        tag = self.put()["etag"]
        self.assertTrue(tag)
        self.assertTrue(self.put()["ok"], "si se perdió la respuesta, se escribe encima")
        self.assertEqual(len(self.g.live("ana@correo.example")), 1)
        got = self.ask("cal_pull", user=7, cursor=first["cursor"])
        self.assertEqual([(e["uid"], e["title"], e["start"], e["gone"]) for e in got["events"]], [("seg-1", "Llamada · Marta: precio", "2030-01-02T09:00:00Z", False)])
        self.assertFalse(got["whole"])
        self.assertEqual(self.ask("cal_pull", user=7, cursor=got["cursor"])["events"], [])
        # Cambiar con una marca vieja no pisa lo que ha cambiado la persona.
        self.g.move("ana@correo.example", "Marta", location="Bar")
        self.assertEqual(self.put(new=False, etag=tag), dict(ok=False, error="conflict"))
        self.assertTrue(self.put(new=False, etag="", start="", end="", day="2030-01-02", until="2030-01-03")["ok"])
        event = self.g.live("ana@correo.example")[0]
        self.assertEqual({k: v for k, v in event["start"].items() if v}, {"date": "2030-01-02"})
        self.assertEqual(event["description"], "nota", "lo que haya apuntado allí no se toca")
        self.assertEqual(self.ask("cal_push", user=7, items=[dict(id="abc123", drop=True)])["done"], [dict(ok=True, etag="")])
        self.assertEqual(self.ask("cal_push", user=7, items=[dict(id="abc123", drop=True)])["done"], [dict(ok=True, etag="")])
        self.assertTrue(self.put()["ok"], "una borrada se recupera")
        self.assertEqual(self.g.live("ana@correo.example")[0]["status"], "confirmed")

    def test_los_detalles_se_renuevan_sin_pisar_lo_apuntado(self):
        self.link(), self.ask("cal_pull", user=7)
        ficha = "Ficha en el CRM: https://crm.example/crm/f/1"
        old, new = "Empresa: Bar Rosa\nTeléfono: 600\n" + ficha, "Teléfono: 700\n" + ficha
        self.put(note=ficha)
        event = lambda: self.g.live("ana@correo.example")[0]
        again = lambda note: self.assertTrue(self.put(new=False, etag="", renote=True, note=note)["ok"])
        again(old)
        self.assertEqual(event()["description"], old, "las de antes solo llevaban el enlace")
        for before, after in [(old + "\nLlevar el metro", new + "\nLlevar el metro"), ("Traer café\n" + old, "Traer café\n" + new), ("", new), ("Solo lo mío", "Solo lo mío"),
                              ('Empresa: Bar Rosa<br>Teléfono: 600<br>Ficha en el CRM: <a href="https://crm.example/crm/f/1">https://crm.example/crm/f/1</a><br>Mío', new + "<br>Mío")]:
            self.g.move("ana@correo.example", "Marta", description=before)
            again(new)
            self.assertEqual(event()["description"], after)

    def test_paginas_y_cursor_caducado(self):
        self.link()
        cursor = self.ask("cal_pull", user=7)["cursor"]
        self.g.page = 2
        for n in range(5): self.g.note("ana@correo.example", "Cita %d" % n, {"date": "2030-01-0%d" % (n + 1)}, {"date": "2030-01-0%d" % (n + 2)})
        got = self.ask("cal_pull", user=7, cursor=cursor)
        self.assertEqual(([e["title"][-1] for e in got["events"]], got["whole"]), (list("01234"), False))
        self.g.floor = 10**6
        got = self.ask("cal_pull", user=7, cursor=got["cursor"])
        self.assertEqual((len(got["events"]), got["whole"]), (5, True))
        self.g.note("ana@correo.example", "Suelta", {"date": "2030-01-01"}, {"date": "2030-01-02"}, recurringEventId="x")
        self.g.note("ana@correo.example", "Cada lunes", {"date": "2030-01-01"}, {"date": "2030-01-02"}, recurrence=["RRULE:FREQ=WEEKLY"])
        self.g.floor = 0
        got = self.ask("cal_pull", user=7, cursor=got["cursor"])["events"]
        self.assertEqual([(e["title"], e["repeats"]) for e in got], [("Cada lunes", True)])

    def test_calendario_borrado_y_api_sin_activar(self):
        self.link()
        self.g.fault("/calendars", 403, "accessNotConfigured")
        self.bad("disabled", "cal_pull", user=7)
        cursor = self.ask("cal_pull", user=7)["cursor"]
        self.g.calendars.clear()
        self.bad("lost", "cal_pull", user=7, cursor=cursor)
        self.assertEqual((self.ask("cal_pull", user=7, cursor=cursor)["whole"], len(self.g.calendars)), (True, 1))

    def test_permiso_retirado_y_otra_aplicacion(self):
        self.link()
        self.ask("cal_pull", user=7)
        self.g.revoke("ana@correo.example")
        self.bad("auth", "cal_pull", user=7)
        self.assertEqual(self.ask("cal_links")["links"][0]["state"], "reauth")
        self.link()
        self.ask("cal_pull", user=7)
        self.assertEqual(len(self.g.calendars), 1, "vuelve a su calendario de antes")
        self.link(email="otra@correo.example")
        self.ask("cal_pull", user=7)
        self.assertEqual(len(self.g.of("otra@correo.example")), 1)
        self.ask("client_drop")
        self.assertEqual(self.ask("cal_links")["links"][0]["state"], "reauth")

    def test_desconectar_borra_solo_lo_suyo(self):
        self.link()
        self.link(user=8, email="leo@correo.example")
        for user in (7, 8): self.ask("cal_pull", user=user)
        self.g.fault("/calendars/", 503)
        self.bad("network", "cal_off", user=7)
        self.assertEqual(self.ask("cal_off", user=7), dict(cleared=True))
        self.assertEqual((len(self.g.of("ana@correo.example")), len(self.g.of("leo@correo.example"))), (0, 1))
        self.assertEqual([l["user"] for l in Connector(Path(self.tmp.name), ORIGIN, self.key, self.g).links], [8])
        # Con el correo de la misma cuenta conectado no se retira el permiso: se llevaría los dos.
        self.c.accounts.append(dict(email="leo@correo.example", refresh="r", scopes=[], state="ok", client=CLIENT["id"], added=0))
        self.ask("cal_off", user=8)
        self.assertFalse(any(g["revoked"] for g in self.g.refresh.values() if g["email"] == "leo@correo.example"))

    def test_peticion_con_if_match_y_metodo(self):
        seen = []
        class H(http.server.BaseHTTPRequestHandler):
            def do_PATCH(h):
                seen.append((h.command, h.headers.get("If-Match")))
                h.send_response(200)
                h.end_headers()
                h.wfile.write(b"{}")
            def log_message(self, *a): pass
        with http.server.HTTPServer(("127.0.0.1", 0), H) as server:
            threading.Thread(target=server.handle_request, daemon=True).start()
            K.request("http://127.0.0.1:%d/" % server.server_port, {"a": 1}, "t", method="PATCH", match='"3"')
        self.assertEqual(seen, [("PATCH", '"3"')])


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--memoria":
        memory_child(sys.argv[2])
        sys.exit(0)
    wanted = sys.argv[1:]
    suite = unittest.defaultTestLoader.loadTestsFromModule(sys.modules[__name__])
    if wanted:
        chosen = unittest.TestSuite()
        def pick(s):
            for t in s:
                if isinstance(t, unittest.TestSuite): pick(t)
                elif any(w.lower() in t.id().lower() for w in wanted): chosen.addTest(t)
        pick(suite)
        suite = chosen
    result = unittest.TextTestRunner(verbosity=1).run(suite)
    failed = len(result.failures) + len(result.errors)
    extra = " · memoria máxima del conector con 24–25 MB: %d KB" % Memoria.maxrss if hasattr(Memoria, "maxrss") else ""
    print("%s: %d casos, %d fallos, %d omitidos%s" % ("OK" if result.wasSuccessful() else "FALLO", result.testsRun, failed, len(result.skipped), extra))
    sys.exit(0 if result.wasSuccessful() else 1)
