//! Conversación con los operarios de proveedor (docs/interno/correo.md). El CRM no tiene
//! red: cada petición es un JSON por un socket Unix y la respuesta, otro JSON.
use super::store::{Account, Addr, Att, Caps, Incoming, Msg, Operator, Role};
use super::*;
use base64::Engine;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Debug, Clone, Default)]
pub struct Fail {
    pub code: String,
    /// Solo para envíos: `Some(false)` si consta que no salió; `None` si no se sabe.
    pub sent: Option<bool>,
    /// Segundos que pide esperar el proveedor.
    pub retry: u64,
    /// Causa técnica breve de un fallo de conexión (dns, tls, timeout…).
    pub why: String,
    /// Destinatarios que el servidor no ha admitido al enviar.
    pub refused: Vec<Refused>,
}
/// Lo que contestó el servidor al darle un destinatario.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Refused {
    pub a: String,
    /// Código SMTP: del 500 en adelante, el rechazo es definitivo.
    pub code: u16,
    pub text: String,
}
impl Fail {
    pub fn new(code: &str) -> Fail {
        Fail {
            code: code.into(),
            ..Default::default()
        }
    }
    /// Explicación para la persona, sin detalles internos.
    pub fn text(&self) -> &'static str {
        match explain_why(&self.why) {
            "" => explain(&self.code),
            t => t,
        }
    }
}
pub fn explain(code: &str) -> &'static str {
    match code {
        "auth" => "El proveedor ha rechazado la credencial. Hay que volver a conectar la cuenta.",
        "scope" => "La cuenta no tiene concedido el permiso necesario para esta acción.",
        "limit" => "El proveedor ha alcanzado su límite de uso. Se reintentará más tarde.",
        "account" => "El servicio de correo no conoce esta cuenta.",
        "gone" => "El mensaje ya no existe en el proveedor.",
        "large" => "El contenido supera el tamaño máximo permitido.",
        "invalid" => "El proveedor ha rechazado los datos del mensaje.",
        "unsupported" => "El proveedor no ofrece esta función.",
        "busy" => "Ya hay una operación en curso con esta cuenta.",
        "unassigned" => "Decide primero quién usa este buzón en Ajustes → Correo.",
        "missing" if crate::launch::lacking() => {
            "Falta instalar Python 3 y su módulo cryptography en el equipo del CRM. En un minuto se puede volver a probar."
        }
        "missing" => "El servicio que atiende este correo no está en marcha.",
        "config" => {
            "Falta la aplicación de Google o de Microsoft. Añádela en Ajustes → Integraciones."
        }
        "client" => {
            "Google o Microsoft no reconocen la aplicación. Revisa su identificador y su secreto en Ajustes → Integraciones."
        }
        "storage" => {
            "El servidor del CRM no puede guardar archivos: mira si queda espacio en el disco."
        }
        "unconfirmed" => "Un intento anterior quedó sin confirmar.",
        "draft" => "El alta ha caducado o pertenece a otra sesión. Vuelve a empezar.",
        "state" => "La autorización ha caducado o pertenece a otra sesión. Vuelve a empezar.",
        other => match explain_why(other) {
            "" => "El proveedor no responde. No se ha perdido ningún mensaje.",
            t => t,
        },
    }
}
/// Por qué no ha salido un correo, contado a quien lo ha escrito, y qué hacer.
pub fn unsent(f: &Fail) -> &'static str {
    match f.code.as_str() {
        "limit" => {
            "El servidor nos ha pedido esperar y el correo no ha salido. Vuelve a enviarlo dentro de unos minutos."
        }
        "invalid" => {
            "El servidor no ha aceptado el correo, quizá porque le parece publicidad. Cambia el texto, quita enlaces o adjuntos y vuelve a enviarlo."
        }
        "auth" => {
            "El correo no ha salido: el buzón está sin conexión. Hay que volver a conectarlo en Ajustes → Correo."
        }
        "large" => {
            "El correo pesa demasiado para el servidor. Quita adjuntos o repártelos en varios correos."
        }
        "files" => {
            "Falta uno de los adjuntos en el CRM. Quítalo, vuelve a adjuntarlo y envía el correo otra vez."
        }
        "network" | "" => {
            "El servidor de correo no ha contestado y el correo no ha salido. Vuelve a enviarlo dentro de unos minutos."
        }
        _ => f.text(),
    }
}
/// Explicación de una causa concreta de conexión, o vacío si no aporta nada.
pub fn explain_why(why: &str) -> &'static str {
    match why {
        "dns" => "No se encuentra el servidor de correo. Revisa que su nombre esté bien escrito.",
        "refused" => "El servidor de correo no acepta la conexión en ese puerto.",
        "timeout" => "El servidor de correo no ha contestado a tiempo.",
        "tls" => {
            "El certificado de seguridad del servidor no es válido. No se ha enviado ninguna contraseña."
        }
        "starttls" => {
            "El servidor no ofrece una conexión cifrada en ese puerto. No se ha enviado ninguna contraseña."
        }
        "host" => {
            "Esa dirección de servidor no está permitida: tiene que ser un servidor de correo público."
        }
        "disabled" => {
            "El proveedor tiene desactivado este tipo de acceso. Actívalo en su panel y vuelve a probar."
        }
        "sender" => "El proveedor no permite enviar con esa dirección de remitente.",
        "uidl" => {
            "El servidor POP3 no permite distinguir los mensajes ya descargados: no se puede usar sin riesgo de duplicados."
        }
        _ => "",
    }
}
fn socket(operator: Operator) -> Option<std::path::PathBuf> {
    match operator {
        Operator::Gmail => {
            Some(std::path::PathBuf::from(env::var_os("CRM_GOOGLE_DIR")?).join("google.sock"))
        }
        Operator::Imap => {
            Some(std::path::PathBuf::from(env::var_os("CRM_BUZONES_DIR")?).join("buzones.sock"))
        }
        Operator::Other(_) => None,
    }
}
/// ¿Está en marcha este operario?
pub fn available(operator: Operator) -> bool {
    socket(operator).is_some_and(|p| p.exists())
}
/// Nombre del proveedor que ve la persona, a partir de la marca de la cuenta.
pub fn label(mark: &str) -> &'static str {
    match mark {
        "imap" | "otro" => "Otro proveedor",
        m => catalog::mail(m).map_or("Correo", |p| p.nombre.as_str()),
    }
}
/// Como mucho tres conversaciones a la vez con los operarios: acota la memoria.
static GATE: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(3);

/// Las operaciones con archivos (adjuntos, originales, envíos) van de una en una.
static HEAVY: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);

fn verdict(v: Value) -> Result<Value, Fail> {
    if v["ok"] == true {
        return Ok(v);
    }
    Err(Fail {
        code: v["error"]
            .as_str()
            .unwrap_or("network")
            .chars()
            .take(24)
            .collect(),
        sent: (v["sent"] == "no").then_some(false),
        retry: v["retry"].as_u64().unwrap_or(0).min(86400),
        why: v["why"]
            .as_str()
            .unwrap_or_default()
            .chars()
            .take(24)
            .collect(),
        refused: serde_json::from_value(v["refused"].clone()).unwrap_or_default(),
    })
}
/// La versión del protocolo y la clave con la que los operarios saben que pregunta el CRM.
fn sign(req: &mut Value) -> Result<(), Fail> {
    req["v"] = json!(2);
    req["servicio"] = json!(admin::key().map_err(|_| Fail::new("missing"))?);
    Ok(())
}
/// Respuesta en bruto, sin interpretar: para contenidos grandes.
async fn exchange(
    operator: Operator,
    mut req: Value,
    secs: u64,
    max: u64,
) -> Result<Vec<u8>, Fail> {
    let path = socket(operator).ok_or_else(|| Fail::new("missing"))?;
    sign(&mut req)?;
    let _permit = GATE.acquire().await.map_err(|_| Fail::new("network"))?;
    let payload = serde_json::to_vec(&req).map_err(|_| Fail::new("invalid"))?;
    drop(req);
    let run = async {
        let mut s = tokio::net::UnixStream::connect(&path)
            .await
            .map_err(|_| Fail {
                code: "missing".into(),
                sent: Some(false),
                ..Default::default()
            })?;
        s.write_all(&payload)
            .await
            .map_err(|_| Fail::new("network"))?;
        drop(payload);
        s.shutdown().await.map_err(|_| Fail::new("network"))?;
        let mut data = vec![];
        s.take(max + 1)
            .read_to_end(&mut data)
            .await
            .map_err(|_| Fail::new("network"))?;
        if data.len() as u64 > max {
            return Err(Fail::new("large"));
        }
        Ok(data)
    };
    tokio::time::timeout(std::time::Duration::from_secs(secs), run)
        .await
        .unwrap_or_else(|_| Err(Fail::new("network")))
}
/// Separa el campo `data` (base64) del resto de la respuesta sin duplicarlo en memoria.
fn payload(mut raw: Vec<u8>) -> Result<Vec<u8>, Fail> {
    const KEY: &[u8] = b"\"data\"";
    let found = raw.windows(KEY.len()).position(|w| w == KEY).and_then(|k| {
        let from = k + KEY.len();
        let start = from + raw[from..].iter().position(|b| *b == b'"')? + 1;
        let end = start + raw[start..].iter().position(|b| *b == b'"')?;
        Some((k, start, end))
    });
    let Some((k, start, end)) = found else {
        let v: Value = serde_json::from_slice(&raw).map_err(|_| Fail::new("network"))?;
        verdict(v)?;
        return Err(Fail::new("partial"));
    };
    let mut rest = raw[..k].to_vec();
    rest.extend_from_slice(b"\"data\":\"\"");
    rest.extend_from_slice(&raw[end + 1..]);
    verdict(serde_json::from_slice(&rest).map_err(|_| Fail::new("network"))?)?;
    raw.truncate(end);
    raw.drain(..start);
    raw.retain(|b| *b != b'\\');
    base64::engine::general_purpose::STANDARD
        .decode(&raw)
        .map_err(|_| Fail::new("partial"))
}
pub async fn call(operator: Operator, mut req: Value, secs: u64, max: u64) -> Result<Value, Fail> {
    let path = socket(operator).ok_or_else(|| Fail::new("missing"))?;
    sign(&mut req)?;
    let sending = req["op"] == "send";
    let _permit = GATE.acquire().await.map_err(|_| Fail::new("network"))?;
    let payload = serde_json::to_vec(&req).map_err(|_| Fail::new("invalid"))?;
    drop(req);
    let run = async {
        let mut s = tokio::net::UnixStream::connect(&path)
            .await
            .map_err(|_| Fail {
                code: "missing".into(),
                sent: Some(false),
                ..Default::default()
            })?;
        s.write_all(&payload)
            .await
            .map_err(|_| Fail::new("network"))?;
        s.shutdown().await.map_err(|_| Fail::new("network"))?;
        let mut data = vec![];
        s.take(max + 1)
            .read_to_end(&mut data)
            .await
            .map_err(|_| Fail::new("network"))?;
        if data.len() as u64 > max {
            return Err(Fail::new("large"));
        }
        let v: Value = serde_json::from_slice(&data).map_err(|_| Fail::new("network"))?;
        drop(data);
        verdict(v)
    };
    match tokio::time::timeout(std::time::Duration::from_secs(secs), run).await {
        Ok(r) => r.map_err(|mut f| {
            if !sending {
                f.sent = None
            }
            f
        }),
        Err(_) => Err(Fail::new("network")),
    }
}
fn base(a: &Account, op: &str) -> Value {
    json!({"op": op, "account": a.address})
}
pub async fn accounts(operator: Operator) -> Result<Vec<(String, String, Caps)>, Fail> {
    let v = call(operator, json!({"op":"accounts"}), 20, 1 << 20).await?;
    Ok(v["accounts"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|a| {
                    let address = a["address"].as_str()?.to_ascii_lowercase();
                    let mut caps: Caps =
                        serde_json::from_value(a["caps"].clone()).unwrap_or_default();
                    if caps.scopes.is_empty() {
                        caps.scopes = a["scopes"]
                            .as_array()
                            .map(|s| {
                                s.iter()
                                    .filter_map(|x| x.as_str().map(String::from))
                                    .collect()
                            })
                            .unwrap_or_default();
                    }
                    Some((
                        address,
                        a["state"].as_str().unwrap_or("ok").to_owned(),
                        caps,
                    ))
                })
                .collect()
        })
        .unwrap_or_default())
}
pub struct Batch {
    pub messages: Vec<Incoming>,
    pub gone: Vec<String>,
    pub cursor: String,
    pub more: bool,
    pub reset: bool,
    pub quota_retry: Option<u64>,
    /// Mensajes de la ventana según el proveedor, entregados hasta ahora y si es fiable.
    pub total: u64,
    pub done: Option<u64>,
    pub exact: bool,
    /// Carpetas renumeradas por el servidor: prefijos de identificador que ya no valen.
    pub renumbered: Vec<String>,
}
pub async fn sync(
    a: &Account,
    cursor: &str,
    window: u16,
    limit: u16,
    bodies: bool,
    finish: bool,
) -> Result<Batch, Fail> {
    let mut req = base(a, "sync");
    req["cursor"] = json!(cursor);
    req["window"] = json!(window);
    req["limit"] = json!(limit);
    req["bodies"] = json!(bodies);
    if finish {
        req["finish"] = json!(true);
    }
    if a.provider == Operator::Imap && !a.folders.is_empty() {
        req["folders"] = json!(a.folders);
    }
    let mut v = call(a.provider, req, 75, 48 << 20).await?;
    let messages: Vec<Incoming> =
        serde_json::from_value(v["messages"].take()).map_err(|_| Fail::new("partial"))?;
    Ok(Batch {
        messages,
        gone: v["gone"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
        cursor: v["cursor"].as_str().unwrap_or_default().to_owned(),
        more: v["more"] == true,
        reset: v["reset"] == true,
        quota_retry: v["quota_retry"].as_u64().map(|n| n.min(86400)),
        total: v["total"].as_u64().unwrap_or(0),
        done: v["done"].as_u64(),
        exact: v["exact"] == true,
        renumbered: v["renumbered"]
            .as_array()
            .map(|l| {
                l.iter()
                    .filter_map(|x| x["prefix"].as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default(),
    })
}
pub async fn body(a: &Account, m: &Msg) -> Result<Incoming, Fail> {
    let mut req = base(a, "body");
    req["pid"] = json!(m.pid);
    req["path"] = json!(m.path);
    let mut v = call(a.provider, req, 40, 8 << 20).await?;
    serde_json::from_value(v["message"].take()).map_err(|_| Fail::new("partial"))
}
pub async fn attachment(a: &Account, m: &Msg, att: &Att, max: u64) -> Result<Vec<u8>, Fail> {
    let mut req = base(a, "attachment");
    req["pid"] = json!(m.pid);
    req["path"] = json!(m.path);
    req["att"] = json!(att.pid);
    req["max"] = json!(max);
    let _one = HEAVY.acquire().await.map_err(|_| Fail::new("network"))?;
    let data = payload(exchange(a.provider, req, 60, max * 4 / 3 + 4096).await?)?;
    if data.len() as u64 > max {
        return Err(Fail::new("large"));
    }
    Ok(data)
}
pub async fn raw(a: &Account, m: &Msg, max: u64) -> Result<Vec<u8>, Fail> {
    let mut req = base(a, "raw");
    req["pid"] = json!(m.pid);
    req["path"] = json!(m.path);
    req["max"] = json!(max);
    let _one = HEAVY.acquire().await.map_err(|_| Fail::new("network"))?;
    payload(exchange(a.provider, req, 60, max * 4 / 3 + 4096).await?)
}
pub struct File {
    pub name: String,
    pub mime: String,
    pub data: Vec<u8>,
    pub cid: String,
    pub inline: bool,
}
pub struct Letter<'a> {
    pub key: &'a str,
    /// Alias desde el que se escribe; vacío = la dirección de la cuenta.
    pub from: &'a str,
    pub from_name: &'a str,
    pub to: &'a [Addr],
    pub cc: &'a [Addr],
    pub bcc: &'a [Addr],
    pub subject: &'a str,
    pub text: &'a str,
    pub html: &'a str,
    pub mid: &'a str,
    /// Dejar una copia en la carpeta de enviados, si no la guarda ya el proveedor.
    pub keep: bool,
    pub files: Vec<File>,
    /// Mensaje al que se responde.
    pub reply: Option<&'a Msg>,
    /// Mensaje que se reenvía.
    pub forward: Option<&'a Msg>,
}
pub struct Receipt {
    pub id: String,
    pub thread: String,
}
pub async fn send(a: &Account, l: Letter<'_>) -> Result<Receipt, Fail> {
    let mut req = base(a, "send");
    let b64 = base64::engine::general_purpose::STANDARD;
    req["key"] = json!(l.key);
    req["from_name"] = json!(l.from_name);
    if !l.from.is_empty() {
        req["from"] = json!(l.from);
    }
    req["to"] = json!(l.to);
    req["cc"] = json!(l.cc);
    req["bcc"] = json!(l.bcc);
    req["subject"] = json!(l.subject);
    req["text"] = json!(l.text);
    req["html"] = json!(l.html);
    req["mid"] = json!(l.mid);
    if !l.keep {
        req["keep"] = json!(false);
    }
    req["atts"] = Value::Array(
        l.files
            .into_iter()
            .map(|f| json!({"name": f.name, "mime": f.mime, "data": b64.encode(&f.data), "cid": f.cid, "inline": f.inline}))
            .collect(),
    );
    req["reply"] = match l.reply {
        Some(m) => {
            json!({"pid": m.pid, "thread": m.pthread, "mid": m.mid, "refs": m.refs, "path": m.path})
        }
        None => Value::Null,
    };
    req["forward"] = match l.forward {
        Some(m) => json!({"pid": m.pid, "path": m.path}),
        None => Value::Null,
    };
    let _one = HEAVY.acquire().await.map_err(|_| Fail::new("network"))?;
    let v = call(a.provider, req, 120, 1 << 20).await?;
    Ok(Receipt {
        id: v["id"].as_str().unwrap_or_default().to_owned(),
        thread: v["thread"].as_str().unwrap_or_default().to_owned(),
    })
}
#[derive(Default, Clone)]
pub struct Change {
    pub unread: Option<bool>,
    pub starred: Option<bool>,
    /// Bandeja de entrada, archivo, papelera o spam (`Role::destination`).
    pub to: Option<Role>,
    /// Carpeta concreta del buzón (solo si `caps.folders`).
    pub path: Option<String>,
}
/// Aplica un cambio en el proveedor. Devuelve los identificadores que han cambiado al mover.
pub async fn modify(
    a: &Account,
    items: &[&Msg],
    c: &Change,
) -> Result<Vec<(String, String, String)>, Fail> {
    let mut req = base(a, "modify");
    req["items"] = Value::Array(
        items
            .iter()
            .map(|m| json!({"pid": m.pid, "path": m.path}))
            .collect(),
    );
    if let Some(u) = c.unread {
        req["unread"] = json!(u)
    }
    if let Some(s) = c.starred {
        req["starred"] = json!(s)
    }
    if let Some(t) = c.to {
        req["move"] = json!(t.text())
    }
    if let Some(p) = &c.path {
        req["move_path"] = json!(p)
    }
    let v = call(a.provider, req, 60, 4 << 20).await?;
    Ok(v["moved"]
        .as_array()
        .map(|l| {
            l.iter()
                .filter_map(|x| {
                    Some((
                        x["pid"].as_str()?.to_owned(),
                        x["new_pid"].as_str()?.to_owned(),
                        x["path"].as_str().unwrap_or_default().to_owned(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default())
}
/// ¿Existe en el proveedor un mensaje con este Message-ID? Para comprobar envíos dudosos.
pub async fn check(a: &Account, mid: &str) -> Result<Option<String>, Fail> {
    let mut req = base(a, "check");
    req["mid"] = json!(mid);
    let v = call(a.provider, req, 30, 1 << 20).await?;
    Ok((v["found"] == true).then(|| v["id"].as_str().unwrap_or_default().to_owned()))
}
/// ¿Puede el proveedor aplicar este cambio en la cuenta?
pub fn can(caps: &Caps, c: &Change) -> bool {
    (c.path.is_none() || caps.folders)
        && (c.unread.is_none() && c.starred.is_none() || caps.flags)
        && match c.to {
            None => true,
            Some(Role::Archive) => caps.archive,
            Some(Role::Trash) => caps.trash,
            Some(Role::Spam) => caps.spam,
            Some(_) => caps.moves,
        }
}
/// Petición de ajustes al operario de buzones (altas, pruebas, retirada de credenciales).
pub async fn setup(req: Value, secs: u64) -> Result<Value, Fail> {
    call(Operator::Imap, req, secs, 4 << 20).await
}
/// Comprueba que la cuenta responde, con una consulta de lectura que no cambia nada.
pub async fn ping(a: &Account) -> Result<(), Fail> {
    let mut b = [0u8; 12];
    let _ = getrandom::getrandom(&mut b);
    let mid = format!(
        "{}@comprobacion.invalid",
        b.iter().map(|x| format!("{x:02x}")).collect::<String>()
    );
    match check(a, &mid).await {
        Ok(_) => Ok(()),
        Err(f) if f.code == "unsupported" => Ok(()),
        Err(f) => Err(f),
    }
}
