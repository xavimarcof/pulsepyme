//! Los PDF originales de las facturas emitidas: cuáles se archivan y cómo se recuperan. Una vez
//! archivados no se sobrescriben.
use super::*;

mod pages;
mod store;
pub(in crate::dashboard) use pages::card;
pub use pages::{download, upload};
pub use store::FILES;

pub const MAX: usize = 5 * 1024 * 1024;
/// ¿Es un PDF entero y de un tamaño que se admite?
fn admits(bytes: &[u8]) -> bool {
    bytes.len() <= MAX && bytes.starts_with(b"%PDF-") && bytes.trim_ascii_end().ends_with(b"%%EOF")
}
pub fn digest(b: &[u8]) -> String {
    format!("{:x}", Sha256::digest(b))
}
choices! {
    /// Documento emitido del que se archiva el PDF original.
    pub enum Paper {
        Invoice = "factura",
        /// La rectificativa de abono total.
        Credit = "abono",
    }
}
impl Paper {
    /// Clave con la que se archiva el PDF de una factura.
    pub fn slot(self, key: &str) -> String {
        format!("{key}/{self}")
    }
}
/// ¿Puede la persona descargar este documento de una ficha de `c`? El del abono pide además el permiso de
/// las rectificativas, que no tiene alcance.
fn may_download(paper: Paper, c: &Contact) -> bool {
    use perms::{A, M};
    let bills = |a| team::reach(M::Facturacion, a, &c.assigned, &c.shared);
    (paper != Paper::Credit || team::can(M::Rectificativas, A::Descargar))
        && bills(A::Ver)
        && bills(A::Descargar)
        && !team::preview()
}
/// ¿Y archivarlo?
fn may_attach(c: &Contact) -> bool {
    use perms::{A, M};
    team::can(M::Documentos, A::Crear)
        && team::reach(M::Facturacion, A::Editar, &c.assigned, &c.shared)
}
fn reference<'a>(s: &'a Settings, key: &str, paper: Paper) -> Option<&'a str> {
    let i = s.invoices.get(key)?;
    match paper {
        Paper::Invoice => Some(&i.reference),
        Paper::Credit => Some(&i.credit.as_ref()?.reference),
        Paper::Unknown => None,
    }
}
/// Archiva el PDF de un documento registrado, que ya ha pasado por `admits`. Solo si la ficha sigue
/// como se veía al enviarlo (`rev`) y ni el documento tenía ya el suyo ni ese archivo está en otro.
fn attach(
    db: &Database,
    key: &str,
    paper: Paper,
    rev: Option<String>,
    bytes: &[u8],
) -> Result<(), Refusal> {
    let mut s = read(db).map_err(|_| Refusal::Failed)?;
    let r = reference(&s, key, paper)
        .ok_or(Refusal::Missing)?
        .to_owned();
    let mut cs =
        work::bill(db, key, perms::M::Facturacion, perms::A::Ver).map_err(|_| Refusal::Failed)?;
    cs.retain(|c| team::bills(perms::M::Facturacion, perms::A::Ver, c));
    let (_, _, q) = work::accepted(&cs)
        .find(|(_, _, q)| q.number == key)
        .ok_or(Refusal::Missing)?;
    let id = paper.slot(key);
    let hash = digest(bytes);
    if rev.ok_or(Refusal::Invalid)? != revision(&s, q).map_err(|_| Refusal::Failed)?
        || s.originals.contains_key(&id)
        || s.originals.values().any(|h| h == &hash)
    {
        return Err(Refusal::Conflict);
    }
    s.originals.insert(id, hash.clone());
    s.record(format!("PDF archivado · {paper} · {r}"));
    store::save(db, &hash, bytes, &s).map_err(|_| Refusal::Failed)
}
/// El PDF archivado de un documento, comprobado con su huella.
fn stored(db: &Database, key: &str, paper: Paper) -> Result<Vec<u8>, Refusal> {
    let s = read(db).map_err(|_| Refusal::Failed)?;
    reference(&s, key, paper).ok_or(Refusal::Missing)?;
    let hash = s.originals.get(&paper.slot(key)).ok_or(Refusal::Missing)?;
    let bytes = store::load(db, hash)
        .map_err(|_| Refusal::Failed)?
        .ok_or(Refusal::Failed)?;
    if digest(&bytes) != *hash {
        return Err(Refusal::Failed);
    }
    Ok(bytes)
}
/// PDF original de una factura, con el mismo control que la descarga. Para adjuntarlo a un correo.
pub fn original(db: &Database, key: &str, paper: Paper) -> Option<Vec<u8>> {
    use perms::{A, M};
    if paper != Paper::Invoice || !team::can(M::Facturacion, A::Descargar) || team::preview() {
        return None;
    }
    if !work::reaches(db, key, M::Facturacion, A::Ver)
        || !work::reaches(db, key, M::Facturacion, A::Descargar)
    {
        return None;
    }
    stored(db, key, paper).ok()
}
