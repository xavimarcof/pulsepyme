//! Cómo entra un mensaje del proveedor: extracto, texto de búsqueda, ficha y categoría.
use super::store::{Incoming, Ingested};
use super::*;

/// Vincula por coincidencia exacta de dirección, y solo si una única ficha la tiene.
pub struct Linker {
    by: HashMap<String, Option<u64>>,
}
impl Linker {
    pub fn new(db: &Database) -> Linker {
        let mut by: HashMap<String, Option<u64>> = HashMap::new();
        for c in stored_contacts(db).unwrap_or_default() {
            let e = c.email.trim().to_ascii_lowercase();
            if e.is_empty() {
                continue;
            }
            by.entry(e).and_modify(|v| *v = None).or_insert(Some(c.id));
        }
        Linker { by }
    }
    pub fn find(&self, address: &str) -> Option<u64> {
        self.by.get(address).copied().flatten()
    }
    fn of(&self, m: &Incoming) -> Option<u64> {
        if m.folder.outbound() {
            // Un envío se vincula si va a una sola persona.
            let mut all = m.to.iter().chain(&m.cc);
            match (all.next(), all.next()) {
                (Some(one), None) => self.find(&one.a),
                _ => None,
            }
        } else {
            self.find(&m.from.a)
        }
    }
}
/// Incorpora un mensaje del proveedor: extracto, texto de búsqueda, vínculo exacto y regla.
pub fn take(account: &Account, m: Incoming, linker: &Linker, set: &rules::Set) -> Res<Ingested> {
    take_as(account, m, linker, set, false)
}
/// El primer día que puede llevar un correo: el 1 de enero de 1980.
const EARLIEST: i64 = 315_532_800;
/// Igual; con `soft`, dentro de un lote que termina en una escritura forzada a disco.
pub fn take_as(
    account: &Account,
    mut m: Incoming,
    linker: &Linker,
    set: &rules::Set,
    soft: bool,
) -> Res<Ingested> {
    // Un correo sin fecha, o con una imposible, se quedaría para siempre al fondo o arriba del todo.
    if !(EARLIEST..=now() + 86_400).contains(&m.date) {
        m.date = now()
    }
    let snippet = if m.text.is_empty() && m.html.is_empty() {
        clean::snippet(&m.subject, &m.snippet, "")
    } else {
        clean::snippet(&m.subject, &m.text, &m.html)
    };
    let people = std::iter::once(&m.from)
        .chain(&m.to)
        .chain(&m.cc)
        .map(|a| format!("{} {}", a.n, a.a))
        .collect::<Vec<_>>()
        .join(" ");
    let search = clean::search_text(&m.subject, &people, &m.text, &m.html);
    let inbound = !m.folder.outbound();
    let done = store().ingest(account.id, m, snippet, search, soft, |m| linker.of(m))?;
    if done.fresh && inbound {
        if let Ok(Some(msg)) = store().msg(done.id) {
            let body = store().body(done.id).unwrap_or_default();
            if let Some(hit) = set.classify(account, &msg, &body) {
                let _ = store().edit_as(done.id, soft, |m| {
                    if !m.cat_ok {
                        m.cat = hit.cat;
                        m.cat_ok = hit.sure;
                        for l in &hit.labels {
                            if !m.labels.contains(l) {
                                m.labels.push(l.clone())
                            }
                        }
                    }
                });
            }
        }
    }
    Ok(done)
}
