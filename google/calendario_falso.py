"""Un Google Calendar falso, en memoria: la parte de la API que usa el conector.

Lo comparten las pruebas del conector y las del CRM entero. Las personas, las direcciones y las claves son
inventadas. No abre ninguna conexión.
"""
import base64, hashlib, json, os, re, time
from urllib.parse import parse_qs, unquote, urlsplit

import connector as K

CLIENT = {"id": "1234567890-falso.apps.googleusercontent.com", "secret": "secreto-de-cliente-falso-7c1"}


class Calendario:
    """Hace de `http` del conector. `mueve`, `apunta` y `borra` son lo que hace la persona desde su móvil."""

    def __init__(self):
        self.codes, self.refresh, self.access, self.calendars = {}, {}, {}, {}
        self.calls, self.faults, self.told, self.n, self.seq = [], [], [], 0, 1
        self.floor = 0                      # los cursores anteriores ya no valen
        self.page = 250

    # ── la persona, en Google ──
    def consent(self, url, email, scopes=None):
        q = parse_qs(urlsplit(url).query)
        assert url.startswith(K.AUTH) and q["code_challenge_method"] == ["S256"] and "login_hint" not in q, url
        self.n += 1
        code = "codigo-%d" % self.n
        self.codes[code] = dict(email=email, scopes=q["scope"][0].split() if scopes is None else scopes, challenge=q["code_challenge"][0], back=q["redirect_uri"][0])
        return q["state"][0], code

    def revoke(self, email):
        for g in self.refresh.values():
            if g["email"] == email: g["revoked"] = True

    def of(self, email): return [c for c in self.calendars.values() if c["owner"] == email]

    def live(self, email): return [e for c in self.of(email) for e in c["events"].values() if e["status"] != "cancelled"]

    def _touch(self, e, **change):
        self.seq += 1
        e.update(change, etag='"%d"' % self.seq, seq=self.seq)
        return e

    def move(self, email, find, **change):
        e = next(e for e in self.live(email) if find in e.get("summary", ""))
        return self._touch(e, **change)

    def note(self, email, summary, start, end, **more):
        cal = self.of(email)[0]
        self.n += 1
        ident = "propia%d" % self.n
        cal["events"][ident] = dict(id=ident, status="confirmed", summary=summary, start=start, end=end, **more)
        return self._touch(cal["events"][ident])

    def erase(self, email, find=""):
        for e in [e for e in self.live(email) if find in e.get("summary", "")]: self._touch(e, status="cancelled")

    # ── la API ──
    def fault(self, match, status, reason="", times=1): self.faults.append([match, status, reason, times])

    def __call__(self, url, fields=None, token=None, method=None, match=None, **kw):
        method = method or ("POST" if fields is not None else "GET")
        self.calls.append((method, url, fields))
        for f in self.faults:
            if f[0] in url and f[3] > 0:
                f[3] -= 1
                raise K.classify(f[1], f[2])
        if url == K.TOKEN: return self.token(fields)
        if url == K.REVOKE:
            grant = self.refresh.get(fields["token"])
            if grant: self.revoke(grant["email"])
            return {}
        grant = self.access.get(token)
        if not grant or self.refresh[grant["refresh"]]["revoked"]: raise K.classify(401, "authError")
        assert K.CAL_SCOPE in grant["scopes"] and url.startswith(K.CALENDARS), url
        parts = urlsplit(url)
        q = {k: v[-1] for k, v in parse_qs(parts.query).items()}
        path = [unquote(x) for x in parts.path[len(urlsplit(K.CALENDARS).path):].split("/") if x]
        if not path:
            assert method == "POST" and fields["summary"] and fields["timeZone"]
            self.n += 1
            ident = "c%d@group.calendar.google.com" % self.n
            self.calendars[ident] = dict(owner=grant["email"], name=fields["summary"], events={})
            return dict(id=ident)
        cal = self.calendars.get(path[0])
        if not cal or cal["owner"] != grant["email"]: raise K.classify(404, "notFound")
        if len(path) == 1:
            assert method == "DELETE"
            del self.calendars[path[0]]
            return {}
        if len(path) == 2 and method == "GET": return self.list(cal, q)
        if len(path) == 2: return self.insert(cal, fields, q)
        e = cal["events"].get(path[2])
        if not e or (method == "DELETE" and e["status"] == "cancelled"): raise K.classify(410 if e else 404, "deleted")
        if match and match != e["etag"]: raise K.classify(412, "conditionNotMet")
        if method == "GET": return self.told_as(e)
        if q.get("sendUpdates") == "all": self.told.append((method, e.get("summary")))
        if method == "DELETE":
            self._touch(e, status="cancelled")
            return {}
        assert method == "PATCH", method
        self.check(fields)
        return dict(self._touch(e, **fields))

    def check(self, f):
        s, e = ({k: v for k, v in f[x].items() if v} for x in ("start", "end"))
        assert set(s) == set(e) and set(s) in ({"date"}, {"dateTime"}), f
        assert list(s.values()) < list(e.values()), f

    def insert(self, cal, f, q):
        assert re.fullmatch(r"[a-v0-9]{5,1024}", f["id"]), f["id"]
        self.check(f)
        if f["id"] in cal["events"]: raise K.classify(409, "duplicate")
        cal["events"][f["id"]] = dict(f)
        return dict(self._touch(cal["events"][f["id"]]))

    def list(self, cal, q):
        assert q["showDeleted"] == "true" and q["singleEvents"] == "false"
        since = int(q.get("syncToken") or 0)
        if since and since < self.floor: raise K.classify(410, "fullSyncRequired")
        all = sorted((e for e in cal["events"].values() if e["seq"] > since), key=lambda e: e["seq"])
        at = int(q.get("pageToken") or 0)
        out = dict(items=[self.told_as(e) for e in all[at:at + self.page]])
        if at + self.page < len(all): return dict(out, nextPageToken=str(at + self.page))
        return dict(out, nextSyncToken=str(self.seq))

    def told_as(self, e):
        if e["status"] == "cancelled": return dict(id=e["id"], status="cancelled", etag=e["etag"])
        return json.loads(json.dumps(e))

    def token(self, f):
        if f["client_id"] != CLIENT["id"] or f["client_secret"] != CLIENT["secret"]: raise K.classify(401, "invalid_client")
        out = {}
        if f["grant_type"] == "authorization_code":
            grant = self.codes.pop(f["code"], None)
            proof = base64.urlsafe_b64encode(hashlib.sha256(f["code_verifier"].encode()).digest()).decode().rstrip("=")
            if not grant or proof != grant["challenge"] or f["redirect_uri"] != grant["back"]: raise K.classify(400, "invalid_grant")
            self.n += 1
            ident = "refresco-%d" % self.n
            self.refresh[ident] = dict(email=grant["email"], scopes=grant["scopes"], revoked=False)
            claims = base64.urlsafe_b64encode(json.dumps(dict(email=grant["email"])).encode()).decode().rstrip("=")
            out = dict(refresh_token=ident, id_token="x.%s.x" % claims)
        else: ident = f["refresh_token"]
        grant = self.refresh.get(ident)
        if not grant or grant["revoked"]: raise K.classify(400, "invalid_grant")
        self.n += 1
        token = "acceso-%d" % self.n
        self.access[token] = dict(grant, refresh=ident)
        return dict(out, access_token=token, expires_in=3599, scope=" ".join(grant["scopes"]))
