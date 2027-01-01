//! Firma remota de un contrato: el código que se entrega al firmante y la aceptación.
//!
//! Las invitaciones viven solo en la memoria de este proceso. Con la ficha no se guarda ninguna
//! credencial.
use super::*;
use crate::states::choices;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, sync::Mutex};

mod pages;
mod store;
pub use pages::{invite, panel, router};

type Key = (u64, usize);
choices! {
    /// Lo que se puede hacer con la invitación a firmar un contrato.
    enum InviteOp {
        /// Generar un código y anular el anterior.
        Issue = "issue",
        Revoke = "revoke",
    }
}
choices! {
    /// Lo que puede hacer el firmante con su código.
    enum SignOp {
        View = "view",
        Sign = "sign",
    }
}
struct Grant {
    hash: String,
    expires: i64,
    code: [u8; 32],
    preview: Option<[u8; 32]>,
    brand: String,
}
static GRANTS: Mutex<BTreeMap<Key, Grant>> = Mutex::new(BTreeMap::new());
/// Un código con el que ya se ha firmado. Si vuelve el mismo envío, por un doble toque o porque se cortó la
/// conexión, se repite el justificante: decirle que no ha firmado sería mentira.
struct Spent {
    code: [u8; 32],
    expires: i64,
    number: String,
    sig: String,
}
static SPENT: Mutex<Vec<Spent>> = Mutex::new(vec![]);
/// Por qué no se hace lo que se pide.
#[derive(Clone, Copy, PartialEq)]
enum Refusal {
    /// Falla la base, el generador de azar o el almacén de invitaciones.
    Broken,
    /// Lo que llega no vale.
    Invalid,
    /// No existe la ficha o el presupuesto.
    Missing,
    /// El contrato no está para firmar o ya no es el que se estaba viendo.
    Changed,
    /// La invitación no existe, ha caducado o su contrato ha cambiado.
    Gone,
}
#[derive(Default, Deserialize)]
#[serde(default)]
struct Input {
    op: SignOp,
    code: String,
    name: String,
    consent: String,
}
/// Lo que se enseña al firmante, ya comprobado que está todo.
struct Reading {
    brand: String,
    client: String,
    quote: Quote,
    contract: docs::Contract,
    /// Código de un solo uso con el que se firma lo que se está leyendo.
    preview: String,
    /// El nombre con el que se ha intentado firmar y lo que falta, si no se ha podido.
    name: String,
    lacks: Option<Lack>,
}
/// Lo que falta en una firma. El código sigue valiendo para corregirlo.
#[derive(Clone, Copy, PartialEq)]
enum Lack {
    Name,
    Consent,
}
/// Lo que se consigue con un código.
enum Reply {
    Read(Box<Reading>),
    /// El presupuesto firmado y la aceptación, tal como queda en el contrato.
    Signed(String, String),
}
fn origin() -> Option<String> {
    let o = env::var("CRM_MCP_ORIGIN").ok()?;
    (env::var("CRM_SIGNING").as_deref() == Ok("1")
        && o.starts_with("https://")
        && o[8..]
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b))
        && o.len() > 8)
        .then_some(o)
}
fn token() -> Result<String, Refusal> {
    let mut buf = [0u8; 24];
    getrandom::getrandom(&mut buf).map_err(|_| Refusal::Broken)?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}
fn digest(s: &str) -> [u8; 32] {
    Sha256::digest(s.as_bytes()).into()
}
pub fn revoke(key: Key) {
    if let Ok(mut grants) = GRANTS.lock() {
        grants.remove(&key);
    }
}
/// Olvida las invitaciones de una ficha que se borra.
pub fn forget(card: u64) {
    if let Ok(mut grants) = GRANTS.lock() {
        grants.retain(|key, _| key.0 != card);
    }
}
/// ¿Hay una invitación en vigor para este contrato?
fn active(key: Key) -> bool {
    GRANTS
        .lock()
        .ok()
        .and_then(|g| g.get(&key).map(|a| a.expires > Utc::now().timestamp()))
        .unwrap_or(false)
}
/// Genera una invitación, que anula la anterior, o revoca la que hay. Devuelve el código si se
/// ha generado: no se vuelve a enseñar.
fn invitation(
    db: &Database,
    key: Key,
    op: InviteOp,
    hash: String,
) -> Result<Option<String>, Refusal> {
    let (id, i) = key;
    let tx = store::begin(db)?;
    let mut grants = GRANTS.lock().map_err(|_| Refusal::Broken)?;
    let now = Utc::now();
    grants.retain(|_, g| g.expires > now.timestamp());
    let code = token()?;
    let issuing = match op {
        InviteOp::Issue => true,
        InviteOp::Revoke => false,
        InviteOp::Unknown => return Err(Refusal::Invalid),
    };
    store::edit(&tx, id, |c| {
        let q = c.quotes.get(i).ok_or(Refusal::Missing)?;
        if !q.contract.as_ref().is_some_and(|d| {
            q.status == QuoteStatus::Accepted
                && d.hash == hash
                && d.signature.is_none()
                && docs::valid(q, d)
        }) {
            return Err(Refusal::Changed);
        }
        c.history.push(format!(
            "{} · {} · {} · Invitación de firma {} · {}",
            now.to_rfc3339(),
            team::actor(),
            q.number,
            if issuing { "generada" } else { "revocada" },
            hash
        ));
        Ok(())
    })?;
    store::commit(tx)?;
    grants.remove(&key);
    if !issuing {
        return Ok(None);
    }
    grants.insert(
        key,
        Grant {
            code: digest(&code),
            preview: None,
            hash,
            expires: now.timestamp() + 48 * 3600,
            brand: control::brand(),
        },
    );
    Ok(Some(code))
}
/// Enseña el contrato a quien trae la invitación o registra su firma.
fn process(db: &Database, f: Input) -> Result<Reply, Refusal> {
    const INVALID: Refusal = Refusal::Gone;
    let signing = match f.op {
        SignOp::View => false,
        SignOp::Sign => true,
        SignOp::Unknown => return Err(INVALID),
    };
    if f.code.len() != 32 {
        return Err(INVALID);
    }
    let hash = digest(&f.code);
    let mut grants = GRANTS.lock().map_err(|_| Refusal::Broken)?;
    let now = Utc::now();
    grants.retain(|_, g| g.expires > now.timestamp());
    let mut spent = SPENT.lock().map_err(|_| Refusal::Broken)?;
    spent.retain(|s| s.expires > now.timestamp());
    if signing && let Some(s) = spent.iter().find(|s| s.code == hash) {
        return Ok(Reply::Signed(s.number.clone(), s.sig.clone()));
    }
    let (&key, g) = grants
        .iter_mut()
        .find(|(_, g)| {
            if signing {
                g.preview == Some(hash)
            } else {
                g.code == hash
            }
        })
        .ok_or(INVALID)?;
    let (id, i) = key;
    let mut c = store::contact(db, id)?.ok_or(INVALID)?;
    let q = c.quotes.get_mut(i).ok_or(INVALID)?;
    let d = q
        .contract
        .as_ref()
        .filter(|d| {
            q.status == QuoteStatus::Accepted
                && d.signature.is_none()
                && g.hash == d.hash
                && docs::valid(q, d)
                && g.brand == control::brand()
        })
        .ok_or(INVALID)?;
    let name = f.name.trim();
    let lacks = if !signing {
        None
    } else if !(3..=120).contains(&name.chars().count()) || name.chars().any(char::is_control) {
        Some(Lack::Name)
    } else {
        (f.consent != "yes").then_some(Lack::Consent)
    };
    if !signing || lacks.is_some() {
        let preview = if signing { f.code.clone() } else { token()? };
        g.preview = Some(digest(&preview));
        return Ok(Reply::Read(Box::new(Reading {
            brand: g.brand.clone(),
            client: q.client.as_ref().ok_or(INVALID)?.0.clone(),
            quote: q.clone(),
            contract: d.clone(),
            preview,
            name: name.to_owned(),
            lacks,
        })));
    }
    let sig = format!(
        "Aceptación remota por código · {name} · {} · Huella SHA-256 {}",
        now.to_rfc3339(),
        d.hash
    );
    q.contract.as_mut().ok_or(INVALID)?.signature = Some(sig.clone());
    let number = q.number.clone();
    c.history.push(format!("{number} · {sig}"));
    // The current-thread runtime cannot interleave another edit before commit.
    store::save(db, id, &c)?;
    let expires = grants.remove(&key).map_or(0, |g| g.expires);
    spent.push(Spent {
        code: hash,
        expires,
        number: number.clone(),
        sig: sig.clone(),
    });
    Ok(Reply::Signed(number, sig))
}
