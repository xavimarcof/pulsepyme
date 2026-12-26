//! El contrato de un presupuesto aceptado: sus versiones, su huella y la aceptación presencial.
use super::*;
use sha2::{Digest, Sha256};

mod pages;
pub use pages::{import, mail, panel, pdf};

#[derive(Clone, Serialize, Deserialize)]
struct Revision {
    body: String,
    hash: String,
    replaced: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Contract {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    versions: Vec<Revision>,
    pub(crate) body: String,
    pub(crate) hash: String,
    pub(crate) signature: Option<String>,
}
pub fn valid(q: &Quote, d: &Contract) -> bool {
    hash(q, &d.body).is_ok_and(|v| v == d.hash)
}
fn hash(q: &Quote, body: &str) -> Res<String> {
    let mut copy = q.clone();
    copy.contract = None;
    Ok(format!(
        "{:x}",
        Sha256::digest(serde_json::to_vec(&(copy, body)).map_err(err)?)
    ))
}
pub fn update(c: &mut Contact, a: &Action) -> Res<String> {
    let q = c.quotes.get_mut(a.index).ok_or("Presupuesto inexistente")?;
    if q.status != QuoteStatus::Accepted {
        return Err("Requiere un presupuesto aceptado".into());
    }
    if q.contract.as_ref().is_some_and(|d| d.signature.is_some()) {
        return Err("Contrato ya firmado".into());
    }
    if q.client.is_none() {
        q.client = Some((c.name.clone(), c.email.clone()))
    }
    if a.op == Op::Contract && !a.text.trim().is_empty() {
        let body = a.text.trim().to_owned();
        let hash = hash(q, &body)?;
        let mut versions = vec![];
        if let Some(old) = q.contract.take() {
            if !a.status.is_empty() && a.status != old.hash {
                return Err("El contrato cambió. Actualiza la ficha antes de editar.".into());
            }
            versions = old.versions;
            if old.hash != hash {
                versions.insert(
                    0,
                    Revision {
                        body: old.body,
                        hash: old.hash,
                        replaced: format!("{} · {}", Utc::now().to_rfc3339(), team::actor()),
                    },
                );
                versions.truncate(10);
            }
        }
        q.contract = Some(Contract {
            versions,
            body,
            hash: hash.clone(),
            signature: None,
        });
        return Ok(format!("Contrato {} · Versión {hash}", q.number));
    }
    let d = q.contract.as_ref().ok_or("Falta contrato")?;
    if a.op != Op::Sign
        || a.status != d.hash
        || a.status != hash(q, &d.body)?
        || a.name.trim().len() < 3
        || a.name.len() > 160
        || a.name.chars().any(char::is_control)
        || a.stage != "acepto"
    {
        return Err("Revisa la versión, el nombre y la aceptación".into());
    }
    let sig = format!(
        "Aceptación presencial · {} · {} · Huella SHA-256 {}",
        a.name.trim(),
        Utc::now().to_rfc3339(),
        d.hash
    );
    q.contract.as_mut().ok_or("Falta contrato")?.signature = Some(sig.clone());
    Ok(sig)
}
/// El contrato de un presupuesto, si es de verdad el de esos datos.
pub fn checked(q: &Quote) -> Res<&Contract> {
    let d = q.contract.as_ref().ok_or("Sin contrato")?;
    if valid(q, d) {
        Ok(d)
    } else {
        Err("Versión inconsistente".into())
    }
}
/// Una aceptación guardada, por partes: cómo, quién y cuándo. Lo guardado es lo que acredita la firma.
pub struct Accepted<'a> {
    pub how: &'a str,
    pub who: &'a str,
    pub at: chrono::DateTime<chrono::Local>,
}
pub fn accepted(sig: &str) -> Option<Accepted<'_>> {
    // El nombre lo escribe una persona: puede llevar el mismo separador.
    let (rest, _) = sig.rsplit_once(" · Huella SHA-256 ")?;
    let (rest, at) = rest.rsplit_once(" · ")?;
    let (how, who) = rest.split_once(" · ")?;
    let at = dates::instant(at)?;
    Some(Accepted { how, who, at })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn una_firma_guardada_se_lee_por_partes_sin_cambiarla() {
        let mark = "ab".repeat(32);
        for (how, who) in [
            ("Aceptación presencial", "Eva Ruiz"),
            ("Aceptación remota por código", "Eva · Ruiz"),
        ] {
            let sig =
                format!("{how} · {who} · 2019-06-03T08:00:12.5+00:00 · Huella SHA-256 {mark}");
            let a = accepted(&sig).unwrap();
            assert_eq!((a.how, a.who), (how, who));
            assert_eq!(a.at.timestamp(), 1_559_548_812);
        }
        assert!(accepted("Firmado en papel").is_none());
    }
}
