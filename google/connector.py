"""One private Google connector per CRM installation. No CLI secrets or request logs.

Speaks the provider protocol described in docs/interno/correo.md ("v":2): several accounts, incremental
sync, bodies, attachments, idempotent sending and label changes.

The OAuth client belongs to whoever installs the CRM and arrives through the socket
(client_set, from Settings). It is kept in the state folder, encrypted like the accounts;
until there is one, connecting an account answers "config" and nothing else changes.

It also keeps, person by person, the calendar the CRM shares with them (the cal_ operations): one
calendar of its own in their Google account. It has no access to the rest of their calendars.
"""
import base64, binascii, hashlib, hmac, json, mmap, os, re, secrets, socketserver, threading, time
from html import unescape
from pathlib import Path
from email import policy
from email.headerregistry import Address
from email.message import EmailMessage
from email.utils import parsedate_to_datetime, formatdate, make_msgid, getaddresses
from urllib.parse import quote, urlencode
from urllib.request import build_opener, ProxyHandler, HTTPRedirectHandler, Request
from urllib.error import HTTPError
from cryptography.fernet import Fernet

SCOPE = "https://www.googleapis.com/auth/"
SCOPES = {SCOPE+"gmail.readonly", SCOPE+"gmail.send"}
API = "https://gmail.googleapis.com/gmail/v1/users/me/"
UPLOAD = "https://gmail.googleapis.com/upload/gmail/v1/users/me/messages/send?uploadType=multipart"
TOKEN = "https://oauth2.googleapis.com/token"
REVOKE = "https://oauth2.googleapis.com/revoke"
AUTH = "https://accounts.google.com/o/oauth2/v2/auth?"
CALENDARS = "https://www.googleapis.com/calendar/v3/calendars"
CAL_SCOPE = SCOPE+"calendar.app.created"    # only the calendars this application creates
CAL_SCOPES = {CAL_SCOPE, "openid", "email"}
# What the CRM writes in a description, also after Google's own editor has turned it into HTML.
CAL_NOTE = re.compile(r"(?:(?:Empresa|Teléfono): .*?(?:\n|<br\s*/?>))*Ficha en el CRM: (?:<a\s[^>]*>.*?</a>|[^\s<]+)")
CAL_STATE = "cal_"                          # the CRM tells by it, on the way back, what was being connected
CAL_MARK = "pulsepyme"                      # private property with the identifier of the activity

SMALL = 131072              # request size of every operation except a send
BIG = 40_000_000            # request size of a send
LIMIT = 4_000_000           # default size of a Google response
CEILING = 36_000_000        # absolute size of a Google response (attachments, originals)
FULL = 12_000_000           # one message in format=full when its body or an attachment is requested
MIME_MAX = 25_000_000       # largest message this connector sends
RAW_MAX = 4_000_000         # up to here messages/send with "raw"; above, the upload endpoint
TEXT_SYNC, HTML_SYNC = 256*1024, 512*1024
TEXT_BODY, HTML_BODY = 1<<20, 2<<20
SYNC_BYTES = 2_000_000      # approximate size of one sync response
BUDGET = 25                 # seconds one sync call may spend
JOURNAL_DAYS, JOURNAL_MAX = 7, 1000
MODIFY = "gmail.modify"
QUOTA = {"rateLimitExceeded", "userRateLimitExceeded", "dailyLimitExceeded", "quotaExceeded", "RESOURCE_EXHAUSTED"}
NO_SCOPE = {"insufficientPermissions", "ACCESS_TOKEN_SCOPE_INSUFFICIENT"}
REJECTED = (400, 401, 403, 404, 413, 429)   # Google answered and did not accept the message
HEADERS = ("From", "To", "Cc", "Bcc", "Subject", "Message-ID", "In-Reply-To", "References", "Reply-To",
           "Auto-Submitted", "List-Post", "List-Unsubscribe", "Precedence")
HISTORY = ("messageAdded", "messageDeleted", "labelAdded", "labelRemoved")
ID = re.compile(r"[A-Za-z0-9_-]{1,64}")
MSGID = re.compile(r"[!-;=?-~]{1,250}")
POL = policy.SMTP.clone(cte_type="7bit")
NOTE = ("Marcar como leído o destacado, archivar, mover a spam y eliminar en Gmail requiere el permiso "
        "gmail.modify. Hasta concederlo, esos cambios se guardan solo en el CRM.")

class Failure(Exception):
    """The message is only the protocol code. status and reason describe Google's answer; extra goes to the reply."""
    def __init__(self, code, status=0, reason="", **extra):
        super().__init__(code)
        self.status, self.reason, self.extra = status, reason, extra
class Expired(Exception): pass
class NoRedirect(HTTPRedirectHandler):
    def redirect_request(self,*args): return None
class Blob:
    """Base64 written to the socket in pieces, without another copy."""
    def __init__(self,*parts): self.parts=parts
    def __len__(self): return sum(len(p) for p in self.parts)

def classify(status, reason="", retry=None):
    """Google's HTTP status and error reason as a Failure. The response text is never kept."""
    if status==403 and reason in ("accessNotConfigured","SERVICE_DISABLED"): return Failure("disabled",status,reason)
    if status in (409,412): return Failure("conflict",status,reason)
    if status==410: return Failure("gone",status,reason)
    if status==429 or (status==403 and reason in QUOTA):
        return Failure("limit",status,reason,**({"retry":retry} if retry else {}))
    if status==404: return Failure("gone",status,reason)
    if status in (400,401,403): return Failure("auth",status,reason)
    return Failure("network",status,reason)

def reason_of(body):
    try: e=json.loads(body).get("error")
    except (ValueError,AttributeError): return ""
    r=""
    if isinstance(e,str): r=e
    elif isinstance(e,dict):
        for group in (e.get("errors"),e.get("details")):
            for item in group if isinstance(group,list) else []:
                if not r and isinstance(item,dict) and isinstance(item.get("reason"),str): r=item["reason"]
        r=r or e.get("status") or ""
    return r if isinstance(r,str) and re.fullmatch(r"[A-Za-z0-9_.-]{1,64}",r) else ""

class Area:
    """Bytes in anonymous memory, for the few buffers of tens of megabytes: it grows without copies, only what
    is written counts against the 128 MB of the service, and it goes back to the system as soon as it is dropped."""
    def __init__(self, cap, front=0):
        self.view=memoryview(mmap.mmap(-1,front+cap+1))
        self.start=self.end=front
        self.cap=front+cap
    def __len__(self): return self.end-self.start
    def __iadd__(self, data):
        end=self.end+len(data)
        if end>self.cap: raise Failure("large")
        self.view[self.end:end]=data
        self.end=end
        return self
    def fill(self, readinto):
        """Reads until the end of the stream. False if it does not fit."""
        while self.end<=self.cap:
            got=readinto(self.view[self.end:])
            if not got: return True
            self.end+=got
        return False
    def endswith(self, tail): return len(self)>=len(tail) and self.view[self.end-len(tail):self.end]==tail
    def body(self, before=b"", after=b""):
        """The content as one buffer, optionally framed (before fits in the room reserved at the front)."""
        self+=after
        self.start-=len(before)
        self.view[self.start:self.start+len(before)]=before
        return self.view[self.start:self.end]

def slurp(f, cap):
    """Body of a response, cap bytes at most."""
    if cap>FULL:
        area=Area(cap)
        if not area.fill(f.readinto): raise Failure("large")
        return area.body()
    buf=bytearray()
    while True:
        chunk=f.read(min(1<<18,cap+1-len(buf)))
        if not chunk: return buf
        buf+=chunk
        if len(buf)>cap: raise Failure("large")

def unpack(buf, blob=None):
    """JSON of a response. A long base64 member named by blob stays as a view of buf instead of being copied."""
    if blob:
        m=re.search(rb'"'+blob.encode()+rb'"\s*:\s*"([A-Za-z0-9_\-+/=]{65536,})"',buf)
        if m:
            rest=json.loads(bytes(buf[:m.start(1)])+bytes(buf[m.end(1):]))
            rest[blob]=memoryview(buf)[m.start(1):m.end(1)]
            return rest
    return json.loads((bytes(buf) if isinstance(buf,memoryview) else buf) or b'{}')

def request(url, fields=None, token=None, *, body=None, ctype=None, limit=LIMIT, timeout=7, blob=None, method=None, match=None):
    data=None
    headers={}
    if token: headers["Authorization"]="Bearer "+token
    if body is not None:
        data=body
        headers["Content-Type"]=ctype or "application/octet-stream"
    elif fields is not None:
        if token:
            headers["Content-Type"]="application/json"
            data=json.dumps(fields).encode()
        else: data=urlencode(fields).encode()
    if match: headers["If-Match"]=match
    opener=build_opener(ProxyHandler({}),NoRedirect())
    try:
        with opener.open(Request(url,data,headers,method=method),timeout=timeout) as f:
            buf=slurp(f,min(limit,CEILING))
    except HTTPError as e:
        try: detail=e.read(65536)
        except Exception: detail=b""
        wait=(e.headers.get("Retry-After") or "").strip() if e.headers else ""
        retry=None
        if wait.isascii() and wait.isdigit() and len(wait)<7:
            retry=min(int(wait),86400)
        elif wait:
            try:
                delta=parsedate_to_datetime(wait).timestamp()-time.time()
                if delta>0: retry=min(int(delta)+1,86400)
            except (ValueError,TypeError,OverflowError,OSError): pass
        raise classify(e.code,reason_of(detail),retry) from None
    except Failure: raise
    except Exception: raise Failure("network") from None
    return unpack(buf,blob)

def atomic(path, data, mode=0o600):
    tmp=path.with_name(path.name+".tmp")
    with open(tmp,"wb") as f:
        f.write(data)
        f.flush()
        os.fsync(f.fileno())
    tmp.chmod(mode)
    tmp.replace(path)

def address(s):
    return bool(re.fullmatch(r"[a-z0-9_+.-]+@[a-z0-9.-]+\.[a-z0-9-]+",s)) and len(s)<=254

def recipient(s):
    """A quién se escribe: la misma regla que el CRM, con signos como el apóstrofo que una cuenta de Google no lleva."""
    return bool(re.fullmatch(r"[a-z0-9!#$%&'*+/=?^_`{|}~-]+(\.[a-z0-9!#$%&'*+/=?^_`{|}~-]+)*@[a-z0-9-]+(\.[a-z0-9-]+)+",s)) and len(s)<=254

# ── Scopes and capabilities ──

def short(scope): return scope[len(SCOPE):] if scope.startswith(SCOPE) else scope
def full(scope): return scope if "://" in scope else SCOPE+scope
BASE = sorted(short(s) for s in SCOPES)

def can_modify(scopes): return MODIFY in scopes or "https://mail.google.com/" in scopes

def caps(scopes):
    change=can_modify(scopes)
    return dict(flags=change,moves=change,trash=change,spam=change,archive=change,raw=True,attachments=True,
                html=True,send_attachments=True,receipt=True,note="" if change else NOTE,scopes=list(scopes))

# ── Gmail message → Incoming ──

def bound(value, low, high, default):
    return max(low,min(high,value)) if isinstance(value,int) and not isinstance(value,bool) else default

def words(s):
    """RFC 2047 encoded words → text. Unknown charsets and broken words are kept or replaced, never fatal."""
    if "=?" not in s: return s
    out=[]
    pos=0
    for m in re.finditer(r"=\?([^?\s]{1,40})\?([bBqQ])\?([^?\s]*)\?=",s):
        gap=s[pos:m.start()]
        pos=m.end()
        try: raw=binascii.a2b_base64(m[3]+"===") if m[2] in "bB" else binascii.a2b_qp(m[3].encode("ascii","replace"),header=True)
        except (binascii.Error,ValueError):
            out.append(gap+m[0])
            continue
        charset=m[1].split("*")[0].lower()
        if out and isinstance(out[-1],tuple) and not gap.strip():
            if out[-1][0]==charset: out[-1]=(charset,out[-1][1]+raw)
            else: out.append((charset,raw))
        else:
            out.append(gap)
            out.append((charset,raw))
    out.append(s[pos:])
    return "".join(x if isinstance(x,str) else text_of(x[1],x[0]) for x in out)

def text_of(data, charset):
    """Bytes of a text part → str. Gmail may deliver the part already converted to UTF-8 while the
    Content-Type header still names the original charset, so valid UTF-8 wins over a single-byte guess."""
    charset=(charset or "utf-8").strip().strip('"\'').lower()
    if charset not in ("utf-8","utf8","us-ascii","ascii"):
        if not data.isascii() and not charset.startswith(("utf-16","utf-32","utf16","utf32")):
            try: return data.decode("utf-8")
            except UnicodeDecodeError: pass
        try: return data.decode(charset,"replace")
        except (LookupError,ValueError): pass
    return data.decode("utf-8","replace")

def tidy(s, mime):
    s=s.replace("\0","")
    return s.replace("\r\n","\n") if mime=="text/plain" else s

def clip(s, cap):
    raw=s.encode("utf-8","replace")
    return (s,False) if len(raw)<=cap else (raw[:cap].decode("utf-8","ignore"),True)

def line(s, cap):
    return re.sub(r"[\x00-\x1f\x7f]+"," ",s).strip()[:cap]

def headers_of(part):
    out={}
    for h in part.get("headers") or []:
        if isinstance(h,dict) and isinstance(h.get("name"),str) and isinstance(h.get("value"),str):
            out.setdefault(h["name"].lower(),h["value"])
    return out

def people_in(value):
    """Address header → [{n,a}]. Parsed first and decoded after, so an encoded comma cannot split a name."""
    if not value: return []
    try: pairs=getaddresses([value[:20000]],strict=False)
    except TypeError: pairs=getaddresses([value[:20000]])
    out=[]
    for name,addr in pairs[:200]:
        addr=addr.strip().lower()
        if "@" in addr and not re.search(r"[\s<>\x00-\x1f]",addr) and len(addr)<=254: out.append(dict(n=line(words(name),200),a=addr))
    return out

def ids_in(value):
    found=re.findall(r"<([^<>\s]{1,250})>",value or "")
    return found or [x for x in (value or "").split() if len(x)<=250][:1]

def folder_of(labels):
    for label,folder in (("TRASH","trash"),("SPAM","spam"),("DRAFT","drafts"),("INBOX","inbox")):
        if label in labels: return folder
    return "sent" if "SENT" in labels else "archive"

def b64url(data, size):
    """First `size` bytes (rounded up to a multiple of 3) of a base64url string, and whether there was more."""
    if not isinstance(data,(str,bytes,bytearray,memoryview)): return b"",False
    if not isinstance(data,str): data=str(data,"ascii","replace")
    data=data.rstrip("=")
    need=(size+2)//3*4
    part=data[:need]
    try: return base64.urlsafe_b64decode(part+"="*(-len(part)%4)),len(data)>need
    except (binascii.Error,ValueError): return b"",False

def att_name(name, mime, pid):
    name=line(words(name),255).replace("/","_").replace("\\","_")
    if name: return name
    ext={"text/calendar":".ics","image/png":".png","image/jpeg":".jpg","image/gif":".gif","application/pdf":".pdf",
         "message/rfc822":".eml","text/plain":".txt","text/html":".html"}.get(mime,"")
    return "adjunto-"+pid+ext

def is_attachment(part):
    disposition=headers_of(part).get("content-disposition","").strip().lower()
    return bool(part.get("filename") or disposition.startswith("attachment"))

def walk(payload):
    """Leaves of a Gmail payload in document order. Attached messages are not opened."""
    stack=[payload]
    seen=0
    while stack and seen<1000:
        part=stack.pop()
        seen+=1
        if not isinstance(part,dict): continue
        kids=part.get("parts")
        if isinstance(kids,list) and kids and not is_attachment(part) and not (part.get("body") or {}).get("attachmentId"):
            stack.extend(reversed(kids[:500]))
        else: yield part

def body_of(payload, text_cap, html_cap):
    """text, html, attachments, cut and the text parts Gmail keeps apart (reachable only with attachments.get;
    cut does not count them)."""
    found={"text/plain":[],"text/html":[]}
    room={"text/plain":text_cap,"text/html":html_cap}
    atts=[]
    apart=[]
    cut=False
    for part in walk(payload):
        mime=str(part.get("mimeType") or "").lower()
        body=part.get("body") if isinstance(part.get("body"),dict) else {}
        head=headers_of(part)
        size=bound(body.get("size"),0,0xFFFFFFFF,0)
        pid=str(part.get("partId") or "") or "-"
        if mime in found and not is_attachment(part):
            charset=re.search(r"charset\s*=\s*\"?([^\";\s]+)",head.get("content-type",""),re.I)
            charset=charset[1] if charset else ""
            if body.get("attachmentId") and not body.get("data"):
                apart.append((mime,pid,charset))
                continue
            if room[mime]<=0:
                cut=cut or size>0
                continue
            data,more=b64url(body.get("data"),room[mime]+4)
            piece,clipped=clip(tidy(text_of(data,charset),mime),room[mime])
            if clipped or more:
                cut=True
                piece=piece.rstrip("\ufffd")
            room[mime]-=max(1,len(piece.encode("utf-8","replace")))
            found[mime].append(piece)
            continue
        if mime.startswith("multipart/") or not (size or body.get("attachmentId") or body.get("data") or part.get("filename")): continue
        if len(atts)>=200:
            cut=True
            continue
        disposition=head.get("content-disposition","").strip().lower()
        cid=line(head.get("content-id",""),250).strip("<>")
        atts.append(dict(pid=pid,name=att_name(str(part.get("filename") or ""),mime,pid),mime=line(mime,120) or "application/octet-stream",
                         size=size,cid=cid,inline=disposition.startswith("inline") or bool(cid and not disposition)))
    return "\n".join(found["text/plain"]),"\n".join(found["text/html"]),atts,cut,apart

def is_bulk(h):
    """Bulk or automatic mail, as its headers say. A list people can write to (List-Post) is not: a company's
    address may be a group, and its customers arrive through it."""
    if h.get("auto-submitted","").split(";")[0].strip().lower() not in ("","no"): return True
    if h.get("list-post","NO").strip().upper()[:2]!="NO": return False
    return bool(h.get("list-unsubscribe")) or h.get("precedence","").strip().lower() in ("bulk","junk")

def normalize(m, pid, limits=None, meta=False):
    """Gmail message → (Incoming, text parts kept apart, cut without counting those parts).
    limits=(text,html) reads the body from payload; without it only the headers are valid (cut)."""
    labels=[str(x) for x in m.get("labelIds") or [] if isinstance(x,str)]
    try: date=int(m.get("internalDate") or 0)//1000
    except (ValueError,TypeError): date=0
    out=dict(pid=pid,thread=str(m.get("threadId") or ""),folder=folder_of(labels),path=",".join(labels),
             unread="UNREAD" in labels,starred="STARRED" in labels,answered=False,date=date,
             size=bound(m.get("sizeEstimate"),0,0xFFFFFFFF,0),snippet=line(unescape(str(m.get("snippet") or "")),400),meta=meta)
    if meta: return out,[],False
    payload=m.get("payload") if isinstance(m.get("payload"),dict) else {}
    h=headers_of(payload)
    sender=people_in(h.get("from"))
    out.update({"from":sender[0] if sender else dict(n=line(words(h.get("from","")),200),a="")},
               to=people_in(h.get("to")),cc=people_in(h.get("cc")),bcc=people_in(h.get("bcc")),
               subject=line(words(h.get("subject","")),1000),mid=(ids_in(h.get("message-id"))+[""])[0],
               irt=(ids_in(h.get("in-reply-to"))+[""])[0],refs=ids_in(h.get("references"))[-50:],
               reply_to=", ".join(p["a"] for p in people_in(h.get("reply-to"))[:5]),bulk=is_bulk(h),text="",html="",atts=[],cut=True)
    apart=[]
    cut=True
    if limits:
        out["text"],out["html"],out["atts"],cut,apart=body_of(payload,*limits)
        out["cut"]=cut or bool(apart)
    return out,apart,cut

def find_part(payload, pid):
    stack=[payload]
    seen=0
    while stack and seen<1000:
        part=stack.pop()
        seen+=1
        if not isinstance(part,dict): continue
        if (str(part.get("partId") or "") or "-")==pid: return part
        if isinstance(part.get("parts"),list): stack.extend(part["parts"][:500])

def standard(data):
    """Gmail's URL-safe base64 → standard alphabet with padding, in place when the buffer allows it. Returns Blob, size."""
    if isinstance(data,str): data=data.encode("ascii","replace")
    view=memoryview(data)
    n=len(view)
    while n and view[n-1]==61: n-=1
    view=view[:n]
    table=bytes.maketrans(b"-_",b"+/")
    if view.readonly: view=memoryview(bytes(view).translate(table))
    else:
        for i in range(0,n,1<<20): view[i:i+(1<<20)]=bytes(view[i:i+(1<<20)]).translate(table)
    if n%4==1 or not re.fullmatch(rb"[A-Za-z0-9+/]*",view): raise Failure("network")
    return Blob(view,b"="*(-n%4)),n*3//4

# ── Outgoing MIME ──

def display(value):
    if not isinstance(value,str) or len(value)>200 or re.search(r"[\x00-\x1f\x7f]",value): raise Failure("invalid")
    return value.strip()

def people_out(items):
    out=[]
    for p in items or []:
        if not isinstance(p,dict) or not isinstance(p.get("a"),str) or not recipient(p["a"].lower()): raise Failure("invalid")
        out.append(Address(display_name=display(p.get("n") or ""),addr_spec=p["a"]))
    return out

def fold(message):
    return b"".join(POL.fold_binary(k,v) for k,v in message.raw_items())

def leaf(content, subtype):
    part=EmailMessage(policy=POL)
    part.set_content(content,subtype=subtype,charset="utf-8")
    del part["MIME-Version"]
    return part.as_bytes()

def wrap(data, out):
    """Appends unwrapped standard base64 to out as 76-column lines, validating it block by block."""
    if isinstance(data,str): data=data.encode("ascii")
    view=memoryview(data)
    if len(view)%4: raise Failure("invalid")
    for i in range(0,len(view),58368):
        try: raw=binascii.a2b_base64(view[i:i+58368],strict_mode=True)
        except binascii.Error: raise Failure("invalid") from None
        out+=base64.encodebytes(raw).replace(b"\n",b"\r\n")

def attached(att):
    """(headers, base64) of one attachment."""
    if not isinstance(att,dict) or not isinstance(att.get("data"),(str,memoryview)): raise Failure("invalid")
    name=re.sub(r"[\x00-\x1f\x7f/\\]","_",att.get("name") or "")[:255].strip() or "adjunto"
    mime=str(att.get("mime") or "").lower()
    if not re.fullmatch(r"[a-z0-9!#$&^_.+-]{1,60}/[a-z0-9!#$&^_.+-]{1,60}",mime) or mime.startswith(("message/","multipart/")): mime="application/octet-stream"
    cid=att.get("cid") or ""
    if cid and not MSGID.fullmatch(cid): raise Failure("invalid")
    head=EmailMessage(policy=POL)
    head.add_header("Content-Type",mime,name=name)
    head["Content-Transfer-Encoding"]="base64"
    head.add_header("Content-Disposition","inline" if att.get("inline") and cid else "attachment",filename=name)
    if cid: head["Content-ID"]="<"+cid+">"
    return ("att",fold(head)+b"\r\n",att["data"])

def emit(node, out):
    if isinstance(node,bytes): out+=node
    elif node[0]=="att":
        out+=node[1]
        wrap(node[2],out)
    else:
        edge=("=_pul_"+secrets.token_hex(16)).encode()
        out+=b'Content-Type: multipart/'+node[0].encode()+b'; boundary="'+edge+b'"\r\n\r\n'
        for child in node[1]:
            out+=b"--"+edge+b"\r\n"
            emit(child,out)
            if not out.endswith(b"\r\n"): out+=b"\r\n"
        out+=b"--"+edge+b"--\r\n"
    if len(out)>MIME_MAX: raise Failure("large")

def compose(r, sender):
    """RFC 822 message of a send in an Area, and the Gmail thread it continues ("" if none)."""
    try: return _compose(r,sender)
    except Failure: raise
    except Exception: raise Failure("invalid") from None

def _compose(r, sender):
    to,cc,bcc=(people_out(r.get(k)) for k in ("to","cc","bcc"))
    subject,text,html=(r.get(k) or "" for k in ("subject","text","html"))
    atts=r.get("atts") or []
    if not 0<len(to)+len(cc)+len(bcc)<=100 or not all(isinstance(x,str) for x in (subject,text,html)): raise Failure("invalid")
    if len(subject)>998 or re.search(r"[\x00-\x1f\x7f]",subject) or "\0" in text or "\0" in html: raise Failure("invalid")
    if not isinstance(atts,list) or len(atts)>100: raise Failure("invalid")
    if sum(len(a.get("data") or "") if isinstance(a,dict) else 0 for a in atts)+len(text)+len(html)>MIME_MAX: raise Failure("large")
    mid=r.get("mid") or make_msgid(domain=sender.split("@")[1]).strip("<>")
    if not isinstance(mid,str) or not MSGID.fullmatch(mid) or "@" not in mid: raise Failure("invalid")
    head=EmailMessage(policy=POL)
    head["From"]=Address(display_name=display(r.get("from_name") or ""),addr_spec=sender)
    for name,value in (("To",to),("Cc",cc),("Bcc",bcc)):
        if value: head[name]=value
    head["Subject"]=subject
    head["Date"]=formatdate(localtime=False)
    out=Area(MIME_MAX,1024)
    out+=fold(head)
    out+=b"Message-ID: <"+mid.encode()+b">\r\n"
    reply=r.get("reply") or {}
    thread=reply.get("thread") or ""
    if not isinstance(thread,str) or (thread and not ID.fullmatch(thread)): raise Failure("invalid")
    refs=[x for x in reply.get("refs") or [] if isinstance(x,str) and MSGID.fullmatch(x)]
    parent=reply.get("mid") or ""
    if isinstance(parent,str) and MSGID.fullmatch(parent):
        out+=b"In-Reply-To: <"+parent.encode()+b">\r\n"
        refs=[x for x in refs if x!=parent]+[parent]
    if len(refs)>30: refs=refs[:1]+refs[-29:]
    if refs: out+=b"References: "+b"\r\n ".join(b"<"+x.encode()+b">" for x in refs)+b"\r\n"
    out+=b"MIME-Version: 1.0\r\n"
    parts=[attached(a) for a in atts]
    inline=[p for p,a in zip(parts,atts) if html and a.get("inline") and a.get("cid")]
    files=[p for p in parts if not any(p is x for x in inline)]
    body=leaf(text,"plain")
    if html:
        rich=leaf(html,"html")
        body=("alternative",[body,("related",[rich,*inline]) if inline else rich])
    emit(("mixed",[body,*files]) if files else body,out)
    return out,thread

# ── Requests larger than SMALL ──

def hoist(buf):
    """JSON of a large request. Long base64 values are not copied: under the key "data" they stay as views of buf."""
    tag="\0"+secrets.token_hex(8)+":"
    pieces=[]
    views=[]
    pos=0
    for m in re.finditer(rb':\s*"([A-Za-z0-9+/=_\-]{65536,})"',buf):
        pieces+=[bytes(buf[pos:m.start(1)]),b"\\u0000"+tag[1:].encode()+str(len(views)).encode()]
        views.append(memoryview(buf)[m.start(1):m.end(1)])
        pos=m.end(1)
    pieces.append(bytes(buf[pos:]))
    if sum(len(p) for p in pieces)>8_000_000: raise Failure("large",sent="no")
    def restore(x, key=None):
        if isinstance(x,str) and x.startswith(tag): return views[int(x[len(tag):])] if key=="data" else str(views[int(x[len(tag):])],"ascii")
        if isinstance(x,list): return [restore(i) for i in x]
        if isinstance(x,dict): return {k:restore(v,k) for k,v in x.items()}
        return x
    return restore(json.loads(b"".join(pieces)))

def reply(result):
    """Chunks of the JSON answer. A Blob under "data" is written as it is."""
    blob=result.get("data")
    if not isinstance(blob,Blob): return [json.dumps(result,ensure_ascii=False).encode("utf-8","replace")]
    head=json.dumps({k:v for k,v in result.items() if k!="data"},ensure_ascii=False).encode("utf-8","replace")
    return [head[:-1]+b',"data":"',*blob.parts,b'"}']

def etag(found):
    value=found.get("etag") if isinstance(found,dict) else None
    return value if isinstance(value,str) and len(value)<=200 else ""

def event(e):
    """A calendar event as the CRM reads it, or None if it is a loose occurrence of one that repeats."""
    if not isinstance(e,dict) or not isinstance(e.get("id"),str) or len(e["id"])>1024 or e.get("recurringEventId"): return None
    mark=((e.get("extendedProperties") or {}).get("private") or {}).get(CAL_MARK)
    out=dict(id=e["id"],etag=etag(e),uid=mark if isinstance(mark,str) else "",gone=e.get("status")=="cancelled")
    if out["gone"]: return out
    start,end=e.get("start") or {},e.get("end") or {}
    people=[str(x.get("email") or "").lower()[:254] for x in e.get("attendees") or [] if isinstance(x,dict) and not x.get("self")]
    return dict(out,title=line(str(e.get("summary") or ""),1000),place=line(str(e.get("location") or ""),500),repeats=bool(e.get("recurrence")),
                day=str(start.get("date") or ""),start=str(start.get("dateTime") or ""),end=str(end.get("dateTime") or ""),people=people[:20])

def renote(text, note):
    """The description with our lines renewed and the person's own kept. None if they have removed ours."""
    if not text.strip(): return note
    new,n=CAL_NOTE.subn(lambda _: note,text,count=1)
    return new if n else None

class Connector:
    def __init__(self, folder, origin, key, http=request):
        self.redirect=origin.rstrip("/")+"/crm/ajustes/correo/google/retorno"
        self.keep=folder/'client.enc'
        self.store=folder/'accounts.enc'
        self.shelf=folder/'calendars.enc'
        self.ledger=folder/'sent.journal'
        self.cipher=Fernet(key)
        self.pending={}
        self.http=http
        self.clock=time.monotonic
        self.budget=BUDGET
        self.lock=threading.RLock()              # client, accounts, files, pending authorizations, token cache
        self.oauth=threading.Lock()
        self.heavy=threading.Semaphore(1)        # one large request or large download at a time (128 MB)
        self.sync_slots=threading.BoundedSemaphore(2)
        self.guards={}
        self.tokens={}
        self.sending=set()
        self.client=self.sealed(self.keep)
        self.accounts=(self.sealed(self.store) or {"accounts":[]})["accounts"]
        self.links=(self.sealed(self.shelf) or {"links":[]})["links"]
        self.adopt()
        self.journal={}
        self.appended=0
        self.journal_lock=threading.Lock()
        self.journal_load()

    # ── files ──
    def sealed(self, path):
        return json.loads(self.cipher.decrypt(path.read_bytes())) if path.exists() else None

    def seal(self, path, value):
        atomic(path,self.cipher.encrypt(json.dumps(value).encode()))

    def commit(self):
        """Caller holds self.lock."""
        self.seal(self.store,{"accounts":self.accounts})

    def file(self):
        """The calendars. Caller holds self.lock."""
        self.seal(self.shelf,{"links":self.links})

    # ── OAuth client ──
    def adopt(self):
        """Google gives each authorization to one client: with another one, or with none, the account has to be
        authorized again. Its mail stays where it is. Caller holds self.lock, or nobody else is running yet."""
        lost=[a for a in self.accounts if a["state"]=="ok" and a["client"]!=(self.client or {}).get("id")]
        for a in lost: a["state"]="reauth"
        if lost: self.commit()
        lost=[a for a in self.links if a["state"]=="ok" and a["client"]!=(self.client or {}).get("id")]
        for a in lost: a["state"]="reauth"
        if lost: self.file()

    def client_get(self):
        with self.lock:
            return dict(ready=bool(self.client),id=(self.client or {}).get("id",""),modify=self.wider(),
                        redirect=self.redirect,accounts=len(self.accounts))

    def wider(self):
        """Whoever registered the client says that Google lets it ask for gmail.modify."""
        return bool(self.client and self.client["modify"])

    def client_set(self, r):
        """Never logged and never returned: only the identifier can be read back."""
        cid,secret=(r[k].strip() if isinstance(r.get(k),str) else "" for k in ("id","secret"))
        if not re.fullmatch(r"[A-Za-z0-9_-]{6,120}\.apps\.googleusercontent\.com",cid): raise Failure("invalid",field="id")
        with self.lock:
            # Leaving the secret empty keeps the one that was saved, for the same client.
            if not secret and self.client and self.client["id"]==cid: secret=self.client["secret"]
            if not re.fullmatch(r"[!-~]{8,200}",secret): raise Failure("invalid",field="secret")
            fresh=dict(id=cid,secret=secret,modify=r.get("modify") is True)
            self.seal(self.keep,fresh)
            self.client=fresh
            self.pending.clear()
            self.tokens.clear()
            self.adopt()
        return {}

    def client_drop(self):
        with self.lock:
            self.keep.unlink(missing_ok=True)
            self.client=None
            self.pending.clear()
            self.tokens.clear()
            self.adopt()
        return {}

    # ── accounts ──
    def find(self, email):
        """An account by its address, or the calendar of a person by its key ("cal:12")."""
        return next((a for a in self.links if a["email"]==email),None) if email.startswith("cal:") else next((a for a in self.accounts if a["email"]==email),None)

    def guard(self, kind, email):
        with self.lock: return self.guards.setdefault((kind,email),threading.Lock())

    def forget(self, email):
        with self.lock:
            self.accounts=[a for a in self.accounts if a["email"]!=email]
            self.tokens.pop(email,None)
            self.commit()

    # ── OAuth ──
    def token(self, **args):
        with self.lock: client=self.client
        if not client: raise Failure("config")
        try: return self.http(TOKEN,dict(client_id=client["id"],client_secret=client["secret"],**args))
        except Failure as e:
            # Not the person's fault: the identifier or the secret saved in Settings are wrong.
            if e.reason in ("invalid_client","unauthorized_client","deleted_client"): raise Failure("client",e.status,e.reason) from None
            raise

    def begin(self, r, scopes, prefix=""):
        now=time.monotonic()
        if not prefix and not address(r["email"]): raise Failure("account")
        with self.lock: client=self.client
        if not client: raise Failure("config")
        state=secrets.token_urlsafe(32)
        while not prefix and state.startswith(CAL_STATE): state=secrets.token_urlsafe(32)
        state=(prefix+state)[:43]
        verifier=secrets.token_urlsafe(64)
        challenge=base64.urlsafe_b64encode(hashlib.sha256(verifier.encode()).digest()).decode().rstrip('=')
        with self.lock:
            self.pending={k:v for k,v in self.pending.items() if now-v[0]<600}
            if len(self.pending)>=16: self.pending.pop(next(iter(self.pending)))
            self.pending[state]=(now,r["session"],r["email"],verifier,client["id"])
        return dict(url=AUTH+urlencode(dict(client_id=client["id"],redirect_uri=self.redirect,
            response_type="code",access_type="offline",prompt="consent select_account",scope=" ".join(sorted(scopes)),
            **({} if prefix else dict(login_hint=r["email"])),state=state,code_challenge=challenge,code_challenge_method="S256")))

    def finish(self, r):
        now=time.monotonic()
        with self.lock:
            self.pending={k:v for k,v in self.pending.items() if now-v[0]<600}
            attempt=self.pending.pop(r["state"],None)
        if not attempt or attempt[1]!=r["session"] or not r["code"]: raise Failure("state")
        # Whoever asks says what it was for: a calendar never ends up registered as a mailbox.
        if attempt[2].startswith("cal:")!=(r.get("calendar") is True): raise Failure("state")
        try: t=self.token(code=r["code"],code_verifier=attempt[3],grant_type="authorization_code",redirect_uri=self.redirect)
        except Failure as e:
            if e.reason=="invalid_grant": raise Failure("state",e.status,e.reason) from None
            raise
        granted=set(t.get("scope","").split())
        if not t.get("refresh_token"): raise Failure("auth")
        if attempt[2].startswith("cal:"): return self.cal_finish(attempt,t,granted)
        if not SCOPES.issubset(granted): raise Failure("scope")
        email=self.http(API+"profile",token=t["access_token"])["emailAddress"].lower()
        if email!=attempt[2]: raise Failure("account")
        with self.lock:
            known=self.find(email)
            if not known and len(self.accounts)>=25: raise Failure("unsupported")
            # Another client may have been saved while Google answered: this authorization belongs to the first one.
            if not self.client or self.client["id"]!=attempt[4]: raise Failure("state")
            fresh=dict(refresh=t["refresh_token"],scopes=sorted(short(s) for s in granted),state="ok",client=attempt[4])
            if known: known.update(fresh)
            else: self.accounts.append(dict(email=email,added=int(time.time()),**fresh))
            self.tokens.pop(email,None)
            self.commit()
        return dict(address=email)

    def revoke(self, refresh):
        try: self.http(REVOKE,dict(token=refresh))
        except Exception: raise Failure("revocation") from None
        return {}

    def access(self, email, stale=None):
        """Access token of an account, cached until shortly before it expires."""
        with self.guard("token",email):
            with self.lock:
                a=self.find(email)
                if not a: raise Failure("account")
                if a["state"]!="ok": raise Failure("auth")
                refresh=a["refresh"]
                hit=self.tokens.get(email)
            if hit and hit[0]!=stale and hit[1]>self.clock(): return hit[0]
            try: t=self.token(grant_type="refresh_token",refresh_token=refresh)
            except Failure as e:
                if e.reason!="invalid_grant": raise
                with self.lock:
                    a=self.find(email)
                    if a and a["refresh"]==refresh:
                        a["state"]="reauth"
                        self.tokens.pop(email,None)
                        self.file() if email.startswith("cal:") else self.commit()
                raise Failure("auth",e.status,e.reason) from None
            value=t["access_token"]
            life=t.get("expires_in")
            with self.lock:
                if isinstance(life,(int,float)) and life>120: self.tokens[email]=(value,self.clock()+life-90)
                else: self.tokens.pop(email,None)
            return value

    def api(self, email, path, query=None, fields=None, token=None, **options):
        """One Gmail call. Retries once with a new token after a 401."""
        url=(path if path.startswith("https://") else API+path)+("?"+urlencode(query) if query else "")
        token=token or self.access(email)
        for last in (False,True):
            try: return self.http(url,fields,token,**options)
            except Failure as e:
                if e.status==401 and not last:
                    # Google refused this call: whatever happens to the renewal, the call itself did nothing.
                    try: token=self.access(email,stale=token)
                    except Failure as again: raise Failure(str(again),401,again.reason,**again.extra) from None
                    continue
                if e.status==400: raise Failure("invalid",e.status,e.reason,**e.extra) from None
                if e.status==403 and e.reason in NO_SCOPE: raise Failure("scope",e.status,e.reason) from None
                raise
            except ValueError: raise Failure("network") from None

    # ── dispatch ──
    def process(self, r):
        if not isinstance(r,dict) or r.get("v")!=2: raise Failure("unsupported")
        op=r.get("op")
        if op=="client_get": return self.client_get()
        if op=="client_set": return self.client_set(r)
        if op=="client_drop": return self.client_drop()
        if op=="accounts":
            with self.lock: return dict(accounts=[dict(address=a["email"],state=a["state"],scopes=list(a["scopes"]),caps=caps(a["scopes"])) for a in self.accounts])
        if op in ("start","finish"):
            if not all(isinstance(r.get(k),str) and r[k] for k in (("email","session") if op=="start" else ("state","session","code"))): raise Failure("invalid")
            if op=="finish":
                with self.oauth: return self.finish(r)
            extra=r.get("extra") or []
            if not isinstance(extra,list) or not all(isinstance(x,str) and re.fullmatch(r"[A-Za-z0-9:/._-]{1,120}",x) for x in extra): raise Failure("invalid")
            if any(short(x) not in BASE and not (short(x)==MODIFY and self.wider()) for x in extra): raise Failure("scope")
            return self.begin(dict(r,email=r["email"].lower()),SCOPES|{full(x) for x in extra})
        if isinstance(op,str) and op.startswith("cal_"): return self.cal(op,r)
        with self.lock:
            a=self.find(str(r.get("account") or "").lower())
            a=a and dict(a)
        if not a: raise Failure("account")
        email=a["email"]
        if op=="disconnect":
            self.forget(email)
            with self.lock: shared=any(l["google"]==email for l in self.links)
            # Google withdraws everything a person granted at once: it would also take their calendar.
            return {} if shared else self.revoke(a["refresh"])
        run={"sync":self.sync,"body":self.body,"attachment":self.attachment,"raw":self.raw,"send":self.send,
             "modify":self.modify,"check":self.check}.get(op)
        if not run: raise Failure("unsupported")
        if a["state"]!="ok": raise Failure("auth",**({"sent":"no"} if op=="send" else {}))
        if op!="sync": return run(a,r)
        guard=self.guard("sync",email)
        if not guard.acquire(blocking=False): raise Failure("busy")
        try:
            if not self.sync_slots.acquire(blocking=False): raise Failure("busy")
            try: return run(a,r)
            finally: self.sync_slots.release()
        finally: guard.release()

    # ── the calendar of each person ──
    def cal(self, op, r):
        if op=="cal_links":
            with self.lock: return dict(links=[dict(user=a["user"],google=a["google"],state=a["state"]) for a in self.links])
        user=r.get("user")
        if not isinstance(user,int) or isinstance(user,bool) or not 0<user<1<<53: raise Failure("invalid")
        key="cal:%d"%user
        if op=="cal_start":
            if not isinstance(r.get("session"),str) or not r["session"]: raise Failure("invalid")
            return self.begin(dict(email=key,session=r["session"]),CAL_SCOPES,CAL_STATE)
        with self.lock:
            a=self.find(key)
            a=a and dict(a)
        if not a: raise Failure("account")
        run={"cal_pull":self.cal_pull,"cal_push":self.cal_push,"cal_off":self.cal_off}.get(op)
        if not run: raise Failure("unsupported")
        if a["state"]!="ok" and op!="cal_off": raise Failure("auth")
        with self.guard("sync",key): return run(a,r)

    def cal_finish(self, attempt, t, granted):
        if CAL_SCOPE not in granted: raise Failure("scope")
        # The identity arrives straight from Google over TLS, in the answer to our own request.
        try: google=json.loads(base64.urlsafe_b64decode(t["id_token"].split(".")[1]+"==="))["email"].lower()
        except (KeyError,ValueError,IndexError,AttributeError,TypeError): raise Failure("auth") from None
        key=attempt[2]
        with self.lock:
            if not self.client or self.client["id"]!=attempt[4]: raise Failure("state")
            known=self.find(key)
            if not known and len(self.links)>=200: raise Failure("unsupported")
            fresh=dict(refresh=t["refresh_token"],scopes=sorted(short(s) for s in granted),state="ok",client=attempt[4])
            # The calendar belongs to a Google account and to the application that created it.
            if known and known["google"]==google and known["maker"]==attempt[4]: known.update(fresh)
            else:
                self.links=[a for a in self.links if a["email"]!=key]
                self.links.append(dict(email=key,user=int(key[4:]),google=google,calendar="",maker=attempt[4],added=int(time.time()),**fresh))
            self.tokens.pop(key,None)
            self.file()
        return dict(address=google,calendar=True)

    def cal_api(self, a, path, query=None, fields=None, **options):
        try: return self.api(a["email"],CALENDARS+path,query,fields,**options)
        except Failure as e:
            if str(e)=="invalid" and e.reason=="fullSyncRequired": raise Failure("gone",e.status,e.reason) from None
            raise

    def cal_home(self, a, r):
        """The path of their calendar. It is created the first time."""
        if not a["calendar"]:
            made=self.cal_api(a,"",None,dict(summary=line(str(r.get("title") or ""),80) or "PulsePyme",timeZone=str(r.get("zone") or "Europe/Madrid")[:60]),timeout=10).get("id")
            if not isinstance(made,str) or not 0<len(made)<=1024: raise Failure("network")
            with self.lock:
                now=self.find(a["email"])
                if not now: raise Failure("account")
                now["calendar"]=a["calendar"]=made
                self.file()
        return "/"+quote(a["calendar"],safe="")

    def cal_pull(self, a, r):
        """What has changed since the cursor. Without one, or when Google no longer accepts it, everything there is."""
        given=r.get("cursor") or ""
        if not isinstance(given,str) or len(given)>4000: raise Failure("invalid")
        fresh=not a["calendar"]
        home=self.cal_home(a,r)
        if fresh: given=""
        def read(sync):
            events,page=[],""
            for _ in range(40):
                query=[("maxResults",250),("singleEvents","false"),("showDeleted","true")]
                if sync: query.append(("syncToken",sync))
                if page: query.append(("pageToken",page))
                found=self.cal_api(a,home+"/events",query,timeout=15)
                events+=[x for x in map(event,found.get("items") or []) if x]
                page=found.get("nextPageToken") or ""
                if not page: return events,str(found.get("nextSyncToken") or "")
            raise Failure("large")
        try:
            try: events,cursor=read(given)
            except Failure as e:
                # An old cursor: read again from the start. If the calendar itself is missing, that fails too.
                if str(e)!="gone" or not given: raise
                given=""
                events,cursor=read("")
        except Failure as e:
            if str(e)!="gone": raise
            with self.lock:
                now=self.find(a["email"])
                if now:
                    now["calendar"]=""
                    self.file()
            raise Failure("lost") from None
        return dict(events=events,cursor=cursor,whole=not given)

    def cal_push(self, a, r):
        """Writes a batch, one by one. Each answer goes in the place of its item; what does not fit in the time is left out."""
        items=r.get("items")
        if not isinstance(items,list) or not 0<len(items)<=50 or not all(isinstance(x,dict) and isinstance(x.get("id"),str) and re.fullmatch(r"[a-v0-9]{5,200}|[A-Za-z0-9_]{5,200}",x["id"]) for x in items): raise Failure("invalid")
        home=self.cal_home(a,r)+"/events"
        until=self.clock()+self.budget
        out=[]
        for x in items:
            if self.clock()>until: break
            try: out.append(dict(ok=True,etag=self.cal_write(a,home,x)))
            except Failure as e:
                if str(e) not in ("gone","conflict","invalid"):
                    if not out: raise
                    break
                out.append(dict(ok=False,error=str(e)))
        return dict(done=out)

    def cal_write(self, a, home, x):
        place=home+"/"+x["id"]
        tell=[("sendUpdates","all" if x.get("tell") is True else "none")]
        match=x.get("etag") if isinstance(x.get("etag"),str) else None
        if x.get("drop") is True:
            try: self.cal_api(a,place,tell,method="DELETE",timeout=8)
            except Failure as e:
                if str(e)!="gone": raise
            return ""
        body=dict(summary=line(str(x.get("title") or ""),1000),location=line(str(x.get("place") or ""),500),status="confirmed",
                  transparency="opaque" if x.get("start") else "transparent",
                  extendedProperties=dict(private={CAL_MARK:str(x.get("uid") or "")[:200]}))
        # Changing between a time and a whole day needs the other form emptied.
        for side in ("start","end"):
            moment=x.get(side)
            body[side]=dict(dateTime=moment,date=None) if moment else dict(date=str(x.get("day" if side=="start" else "until") or ""),dateTime=None,timeZone=None)
        if x.get("new") is True:
            body=dict(body,id=x["id"],description=str(x.get("note") or "")[:2000])
            for side in ("start","end"): body[side]={k:v for k,v in body[side].items() if v}
            try: return etag(self.cal_api(a,home,tell,body,timeout=8))
            except Failure as e:
                if e.status!=409: raise
                # Written before, and the answer was lost.
                match=None
                body.pop("id")
        elif x.get("renote") is True:
            now=self.cal_api(a,place,timeout=8)
            text=renote(str(now.get("description") or ""),str(x.get("note") or "")[:2000])
            if text is not None: body["description"]=text
        return etag(self.cal_api(a,place,tell,body,method="PATCH",match=match,timeout=8))

    def cal_off(self, a, r):
        """Takes the calendar away from their account, with what the CRM wrote in it, and forgets the authorization."""
        cleared=not a["calendar"]
        if a["state"]=="ok" and a["calendar"]:
            try:
                self.cal_api(a,"/"+quote(a["calendar"],safe=""),method="DELETE",timeout=10)
                cleared=True
            except Failure as e:
                cleared=str(e)=="gone"
                if str(e) in ("network","limit") and r.get("force") is not True: raise
        with self.lock:
            self.links=[l for l in self.links if l["email"]!=a["email"]]
            self.tokens.pop(a["email"],None)
            self.file()
            shared=any(l["google"]==a["google"] for l in self.links+[dict(google=m["email"]) for m in self.accounts])
        if not shared:
            try: self.revoke(a["refresh"])
            except Failure: pass
        return dict(cleared=cleared)

    # ── sync ──
    def cursor(self, text, tag):
        """Decoded cursor, or None when it is empty, unreadable or belongs to another account."""
        try:
            c=json.loads(base64.urlsafe_b64decode(text+"="*(-len(text)%4)))
            if c["k"] not in ("list","hist") or c["a"]!=tag or not re.fullmatch(r"[0-9]{1,20}",c["h"]): return None
            if not all(isinstance(c[k],t) for k,t in (("w",int),("t",int),("p",str),("e",str),("q",list))) or len(c["p"])>4000 or len(c["q"])>2000: return None
            if not all(isinstance(x,str) and ID.fullmatch(x.lstrip("~")) for x in c["q"]) or not re.fullmatch(r"[0-9]{0,20}",c["e"]): return None
            return dict(k=c["k"],a=tag,h=c["h"],w=c["w"],t=c["t"],p=c["p"],e=c["e"],q=list(c["q"]),s=c["s"] is True)
        except (ValueError,TypeError,KeyError,AttributeError): return None

    def sync(self, a, r):
        email=a["email"]
        limit=bound(r.get("limit"),1,100,50)
        bodies=bool(r.get("bodies"))
        tag=hashlib.sha256(email.encode()).hexdigest()[:8]
        given=r.get("cursor") or ""
        if not isinstance(given,str) or len(given)>100000: raise Failure("invalid")
        c=self.cursor(given,tag)
        window=bound(r.get("window"),0,36500,bound(c and c["w"],0,36500,30))
        reset=bool(given) and c is None
        deadline=self.clock()+self.budget
        messages=[]
        gone=[]
        seen=set()
        work=dict(steps=0,size=0)
        def call(path, query):
            return self.api(email,path,query,timeout=max(3,min(10,deadline+5-self.clock())))
        def full_stop():
            return work["steps"] and (len(messages)>=limit or work["size"]>SYNC_BYTES or self.clock()>deadline)
        def soft(e):
            # Quota or outage with something already read: return it, the cursor continues at this exact point.
            if str(e) not in ("limit","network") or not (messages or gone): return False
            if str(e)=="limit": work["retry"]=max(1,e.extra.get("retry",0))
            return True
        def fetch(mid, state_only):
            try:
                if state_only: return normalize(call("messages/"+mid,[("format","minimal")]),mid,meta=True)[0]
                if bodies:
                    try: return self.reading(call("messages/"+mid,[("format","full")]),mid,(TEXT_SYNC,HTML_SYNC))
                    except Failure as e:
                        if str(e)!="large": raise
                return self.reading(call("messages/"+mid,[("format","metadata")]+[("metadataHeaders",h) for h in HEADERS]),mid,None)
            except Failure as e:
                if str(e) in ("gone","large"): return None
                raise
        def drain(c):
            while c["q"]:
                if full_stop(): return False
                mid=c["q"][0].lstrip("~")
                if mid not in seen:
                    try: m=fetch(mid,c["q"][0].startswith("~"))
                    except Failure as e:
                        if soft(e): return False
                        raise
                    seen.add(mid)
                    work["steps"]+=1
                    if m:
                        messages.append(m)
                        work["size"]+=1000+len(m.get("text",""))+len(m.get("html",""))
                c["q"].pop(0)
            return True
        def page(c, path, query, restartable):
            try: found=call(path,query+([("pageToken",c["p"])] if c["p"] else []))
            except Failure as e:
                if restartable and str(e) in ("gone","invalid"): raise Expired from None
                if soft(e): return None
                raise
            work["steps"]+=1
            c["p"]=str(found.get("nextPageToken") or "")
            c["s"]=True
            return found
        def advance(c):
            if c is None:
                profile=call("profile",None)
                c=dict(k="list",a=tag,h=str(profile["historyId"]),w=window,t=bound(profile.get("messagesTotal"),0,1<<53,0) if not window else -1,p="",e="",q=[],s=False)
                if not re.fullmatch(r"[0-9]{1,20}",c["h"]): raise Failure("network")
            while c["k"]=="hist":
                if c["q"]:
                    if not drain(c): return c
                elif c["s"] and not c["p"]: return dict(c,h=c["e"] or c["h"],e="",s=False)
                elif full_stop(): return c
                else:
                    found=page(c,"history",[("startHistoryId",c["h"]),("maxResults",limit)]+[("historyTypes",x) for x in HISTORY],True)
                    if found is None: return c
                    c["e"]=str(found.get("historyId") or "") if re.fullmatch(r"[0-9]{1,20}",str(found.get("historyId") or "")) else c["e"]
                    added,changed,deleted=[],[],[]
                    for record in found.get("history") or []:
                        for key,box in (("messagesAdded",added),("messagesDeleted",deleted),("labelsAdded",changed),("labelsRemoved",changed)):
                            for item in record.get(key) or []:
                                mid=(item.get("message") or {}).get("id")
                                if isinstance(mid,str) and ID.fullmatch(mid) and mid not in box: box.append(mid)
                    for mid in deleted:
                        if mid not in gone: gone.append(mid)
                        seen.add(mid)
                    messages[:]=[m for m in messages if m["pid"] not in deleted]
                    c["q"]=[mid for mid in added if mid not in deleted]+["~"+mid for mid in changed if mid not in deleted and mid not in added]
            while c["k"]=="list":
                if c["q"]:
                    if not drain(c): return c
                elif c["s"] and not c["p"]: return dict(c,k="hist",s=False)
                elif full_stop(): return c
                else:
                    found=page(c,"messages",[("maxResults",limit),("includeSpamTrash","true")]+([("q","newer_than:%dd"%c["w"])] if c["w"] else []),bool(c["p"]))
                    if found is None: return c
                    if c["t"]<0: c["t"]=bound(found.get("resultSizeEstimate"),0,1<<53,0)
                    c["q"]=[x["id"] for x in found.get("messages") or [] if isinstance(x,dict) and isinstance(x.get("id"),str) and ID.fullmatch(x["id"])]
            return c
        if r.get("finish") and c is not None and c["k"]=="list":
            # The person stops the first download: keep what was read and follow changes from its starting point.
            c=dict(c,k="hist",p="",e="",q=[],s=False)
        try: c=advance(c)
        except Expired:
            # The history (or a page of it) is no longer available: bounded first sync again, nothing is reported gone.
            reset=True
            try: c=advance(None)
            except Expired: raise Failure("network") from None
        more=c["k"]=="list" or c["s"] or bool(c["q"])
        text=base64.urlsafe_b64encode(json.dumps(c,separators=(",",":")).encode()).decode().rstrip("=")
        result=dict(messages=messages,gone=gone,cursor=text,more=more,reset=reset,total=max(0,c["t"]))
        if "retry" in work: result["quota_retry"]=work["retry"]
        return result

    def reading(self, m, pid, limits):
        """Incoming from a Gmail message; if the body cannot be understood, the headers alone (cut)."""
        try: return normalize(m,pid,limits)[0]
        except (ValueError,TypeError,KeyError,LookupError,RecursionError,AttributeError):
            try: return normalize(m,pid,None)[0]
            except (ValueError,TypeError,KeyError,LookupError,RecursionError,AttributeError): return None

    # ── reading one message ──
    def pid(self, r, key="pid"):
        value=r.get(key)
        if not isinstance(value,str) or not ID.fullmatch(value): raise Failure("invalid")
        return value

    def body(self, a, r):
        pid=self.pid(r)
        email=a["email"]
        try: m=self.api(email,"messages/"+pid,[("format","full")],limit=FULL,timeout=20)
        except Failure as e:
            if str(e)!="large": raise
            m=self.api(email,"messages/"+pid,[("format","metadata")]+[("metadataHeaders",h) for h in HEADERS],timeout=20)
            return dict(message=normalize(m,pid,None)[0])
        out,apart,cut=normalize(m,pid,(TEXT_BODY,HTML_BODY))
        payload=m.get("payload") or {}
        pending={part for _,part,_ in apart}
        for mime,part,charset in apart[:4]:
            # Text that Gmail keeps apart from the message: it is read like an attachment, up to the same limits.
            key,cap=("text",TEXT_BODY) if mime=="text/plain" else ("html",HTML_BODY)
            room=cap-len(out[key].encode("utf-8","replace"))
            ref=((find_part(payload,part) or {}).get("body") or {}).get("attachmentId")
            if room<=0 or not isinstance(ref,str) or not re.fullmatch(r"[A-Za-z0-9_-]{1,2000}",ref): continue
            try: data=self.api(email,"messages/"+pid+"/attachments/"+ref,limit=cap*4//3+65536,timeout=20).get("data")
            except Failure as e:
                if str(e) in ("large","gone"): continue
                raise
            data,more=b64url(data,room+4)
            piece,clipped=clip(tidy(text_of(data,charset),mime),room)
            if clipped or more: piece=piece.rstrip("\ufffd")
            else: pending.discard(part)
            out[key]=(out[key]+"\n"+piece) if out[key] else piece
        out["cut"]=cut or bool(pending)
        return dict(message=out)

    def attachment(self, a, r):
        pid=self.pid(r)
        att=r.get("att")
        most=bound(r.get("max"),1,CEILING*3//4,CEILING*3//4)
        if not isinstance(att,str) or not re.fullmatch(r"[0-9.]{1,40}|-",att): raise Failure("invalid")
        email=a["email"]
        # Gmail's attachmentId changes from one call to the next: the part is found again by its partId.
        m=self.api(email,"messages/"+pid,[("format","full")],limit=FULL,timeout=20)
        part=find_part(m.get("payload") or {},att)
        body=(part or {}).get("body") or {}
        if not part: raise Failure("gone")
        if bound(body.get("size"),0,1<<40,0)>most: raise Failure("large")
        data=body.get("data")
        del m
        ref=body.get("attachmentId")
        if isinstance(ref,str) and ref:
            if not re.fullmatch(r"[A-Za-z0-9_-]{1,2000}",ref): raise Failure("network")
            data=self.api(email,"messages/"+pid+"/attachments/"+ref,limit=min(CEILING,most*4//3+65536),timeout=60,blob="data").get("data")
        if not isinstance(data,(str,bytes,bytearray,memoryview)): data=""
        blob,size=standard(data)
        if size>most: raise Failure("large")
        return dict(size=size,data=blob)

    def raw(self, a, r):
        pid=self.pid(r)
        most=bound(r.get("max"),1,CEILING*3//4,CEILING*3//4)
        m=self.api(a["email"],"messages/"+pid,[("format","raw")],limit=min(CEILING,most*4//3+65536),timeout=60,blob="raw")
        data=m.get("raw")
        del m
        if not isinstance(data,(str,bytes,bytearray,memoryview)): raise Failure("network")
        blob,size=standard(data)
        if size>most: raise Failure("large")
        return dict(size=size,data=blob)

    # ── sending ──
    def journal_load(self):
        entries={}
        lines=0
        try:
            with open(self.ledger,"rb") as f:
                for row in f.read(8_000_000).splitlines():
                    lines+=1
                    try:
                        e=json.loads(row)
                        if isinstance(e["key"],str) and e["state"] in ("started","done","rejected") and isinstance(e["at"],int):
                            entries.pop(e["key"],None)
                            entries[e["key"]]=dict(key=e["key"],state=e["state"],id=str(e.get("id") or ""),thread=str(e.get("thread") or ""),at=e["at"])
                    except (ValueError,TypeError,KeyError): continue
        except FileNotFoundError: return
        self.journal=entries
        self.journal_trim()
        if lines!=len(self.journal): self.journal_rewrite()

    def journal_trim(self):
        oldest=int(time.time())-JOURNAL_DAYS*86400
        kept=[e for e in self.journal.values() if e["at"]>=oldest][-JOURNAL_MAX:]
        self.journal={e["key"]:e for e in kept}

    def journal_rewrite(self):
        atomic(self.ledger,"".join(json.dumps(e)+"\n" for e in self.journal.values()).encode())
        self.appended=0

    def journal_put(self, key, state, id="", thread=""):
        """Appends one state and waits until it is on disk."""
        entry=dict(key=key,state=state,id=id,thread=thread,at=int(time.time()))
        with self.journal_lock:
            fd=os.open(self.ledger,os.O_WRONLY|os.O_APPEND|os.O_CREAT,0o600)
            try:
                os.write(fd,(json.dumps(entry)+"\n").encode())
                os.fsync(fd)
            finally: os.close(fd)
            self.journal.pop(key,None)
            self.journal[key]=entry
            self.appended+=1
            if self.appended>=JOURNAL_MAX:
                self.journal_trim()
                self.journal_rewrite()

    def send(self, a, r):
        key=r.get("key")
        if not isinstance(key,str) or not re.fullmatch(r"[!-~]{1,200}",key): raise Failure("invalid",sent="no")
        with self.journal_lock:
            before=self.journal.get(key)
            if before and before["state"]=="done": return dict(id=before["id"],thread=before["thread"],confirmed=True,dup=True)
            if (before and before["state"]=="started") or key in self.sending: raise Failure("unconfirmed",sent="unknown")
            self.sending.add(key)
        try:
            email=a["email"]
            try:
                mime,thread=compose(r,email)
                for att in r.get("atts") or []: att["data"]=""      # the request's copy is no longer needed
                token=self.access(email)
            except Failure as e: raise Failure(str(e),e.status,e.reason,**dict(e.extra,sent="no")) from None
            try: self.journal_put(key,"started")
            except OSError: raise Failure("storage",sent="no") from None
            try:
                if len(mime)<=RAW_MAX:
                    fields=dict(raw=base64.urlsafe_b64encode(mime.body()).decode())
                    if thread: fields["threadId"]=thread
                    sent=self.api(email,"messages/send",None,fields,token,timeout=30)
                else:
                    edge="=_pul_"+secrets.token_hex(16)
                    framed=mime.body(("--%s\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n%s\r\n--%s\r\nContent-Type: message/rfc822\r\n\r\n"
                                      %(edge,json.dumps({"threadId":thread} if thread else {}),edge)).encode(),("\r\n--%s--\r\n"%edge).encode())
                    sent=self.api(email,UPLOAD,None,None,token,body=framed,ctype="multipart/related; boundary=\""+edge+"\"",timeout=120)
                found=sent.get("id") if isinstance(sent,dict) else None
                if not isinstance(found,str) or not found: raise Failure("network")
            except Failure as e:
                if e.status in REJECTED:
                    try: self.journal_put(key,"rejected")
                    except OSError: raise Failure(str(e),e.status,e.reason,sent="unknown") from None
                    raise Failure("large" if e.status==413 else str(e),e.status,e.reason,**dict(e.extra,sent="no")) from None
                raise Failure(str(e),e.status,e.reason,sent="unknown") from None
            except Exception: raise Failure("network",sent="unknown") from None
            thread=sent.get("threadId") if isinstance(sent.get("threadId"),str) else ""
            try: self.journal_put(key,"done",found,thread)
            except OSError: pass
            return dict(id=found,thread=thread,confirmed=True)
        finally:
            with self.journal_lock: self.sending.discard(key)

    # ── labels ──
    def modify(self, a, r):
        if not can_modify(a["scopes"]): raise Failure("scope")
        items=r.get("items")
        move=r.get("move") or ""
        if not isinstance(items,list) or not 0<len(items)<=100 or move not in ("","inbox","archive","trash","spam"): raise Failure("invalid")
        ids=[self.pid(x) if isinstance(x,dict) else self.pid({}) for x in items]
        paths=[[p for p in str(x.get("path") or "").split(",") if p] for x in items]
        add,remove=set(),set()
        for key,label in (("unread","UNREAD"),("starred","STARRED")):
            if isinstance(r.get(key),bool): (add if r[key] else remove).add(label)
        if move=="archive": remove.add("INBOX")
        if move=="spam":
            add.add("SPAM")
            remove.add("INBOX")
        if move=="inbox":
            add.add("INBOX")
            remove|={"SPAM","TRASH"}
        email=a["email"]
        deadline=self.clock()+self.budget
        def post(path, fields=None):
            # trash and untrash take an empty body; the label calls take JSON.
            try: self.api(email,path,None,fields,timeout=10,**({} if fields is not None else dict(body=b"",ctype="application/json")))
            except Failure as e:
                if str(e)!="gone": raise
                return False
            return True
        done=len(ids)
        if move in ("trash","inbox"):
            # Never a permanent deletion: messages/{id}/trash and untrash only move between labels.
            for n,(pid,path) in enumerate(zip(ids,paths)):
                if n and self.clock()>deadline:
                    done=n
                    break
                if move=="trash": post("messages/"+pid+"/trash")
                elif "TRASH" in path: post("messages/"+pid+"/untrash")
        ids,paths=ids[:done],paths[:done]
        labels={}
        if add: labels["addLabelIds"]=sorted(add)
        if remove: labels["removeLabelIds"]=sorted(remove)
        if labels and not post("messages/batchModify",dict(ids=ids,**labels)):
            for pid in ids: post("messages/"+pid+"/modify",labels)
        if move=="trash": add=add|{"TRASH"}
        moved=[dict(pid=pid,new_pid=pid,path=",".join([p for p in path if p not in remove and p not in add]+sorted(add)))
               for pid,path in zip(ids,paths) if move and path]
        return dict(done=done,moved=moved)

    def check(self, a, r):
        mid=r.get("mid")
        if not isinstance(mid,str) or not MSGID.fullmatch(mid.strip("<>")): raise Failure("invalid")
        found=self.api(a["email"],"messages",[("q","rfc822msgid:"+mid.strip("<>")),("maxResults",1),("includeSpamTrash","true")]).get("messages") or []
        first=found[0].get("id") if found and isinstance(found[0],dict) else ""
        return dict(found=bool(first),id=first or "")

class Handler(socketserver.StreamRequestHandler):
    def handle(self):
        self.connection.settimeout(8)
        connector=self.server.connector
        held=False
        try:
            data=self.rfile.read(SMALL+1)
            if len(data)<=SMALL: r=json.loads(data)
            else:
                # Only a send may be larger. One at a time, and its attachments are never copied whole.
                held=connector.heavy.acquire(timeout=25)
                self.connection.settimeout(30)
                area=Area(BIG if held else 0)
                area+=data[:area.cap]
                if not area.fill(self.rfile.readinto):
                    # A refused request is still read to its end (within reason) so that the answer reaches the client.
                    for _ in range(2*BIG>>18):
                        if not self.rfile.read(1<<18): break
                    raise Failure("large" if held else "busy",sent="no")
                r=hoist(area.body())
                data=area=None      # from here on only the attachments in r keep the request in memory
                if not isinstance(r,dict) or r.get("op")!="send": raise Failure("large")
                data=None
            if isinstance(r,dict) and not self.server.trusted(r.pop("servicio","")): raise Failure("denied",sent="no")
            if not held and isinstance(r,dict) and r.get("op") in ("body","attachment","raw"):
                held=connector.heavy.acquire(timeout=25)
                if not held: raise Failure("busy")
            result=dict(ok=True,**connector.process(r))
        except Failure as e: result=dict(ok=False,error=str(e),**e.extra)
        except Exception: result=dict(ok=False,error="network")
        try:
            for chunk in reply(result): self.wfile.write(chunk)
        except OSError: pass
        finally:
            r=data=area=result=None
            if held: connector.heavy.release()

class Server(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    """At most four requests at a time; the rest wait in the listen queue."""
    daemon_threads=True
    request_queue_size=32
    def __init__(self, path, connector, slots=4, service=""):
        super().__init__(path,Handler)
        self.connector,self.service=connector,service
        self.slots=threading.BoundedSemaphore(slots)
    def process_request(self, request, client_address):
        self.slots.acquire()
        try: super().process_request(request,client_address)
        except BaseException:
            self.slots.release()
            raise
    def process_request_thread(self, request, client_address):
        try: super().process_request_thread(request,client_address)
        finally: self.slots.release()
    def handle_error(self, request, client_address): pass
    def trusted(self, key):
        """Only the CRM is served: the internet-facing door runs as the same user and can reach this socket too."""
        return not self.service or isinstance(key,str) and hmac.compare_digest(key.encode(),self.service.encode())

def serve(connector,runtime,service=""):
    sock=runtime/'google.sock'
    sock.unlink(missing_ok=True)
    with Server(str(sock),connector,service=service) as server:
        sock.chmod(0o660)
        server.serve_forever()

def main():
    """The launcher says where everything is: the key of the vault, its own folder and the one with the socket."""
    os.umask(0o077)
    key=(Path(os.environ['CREDENTIALS_DIRECTORY'])/'vault.key').read_bytes().strip()
    service=Path(os.environ['CRM_SERVICIO']).read_text().strip() if os.environ.get('CRM_SERVICIO') else ''
    serve(Connector(Path(os.environ['STATE_DIRECTORY']),os.environ['CRM_ORIGIN'],key),Path(os.environ['RUNTIME_DIRECTORY']),service)

if __name__=="__main__": main()
