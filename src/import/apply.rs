//! Aplicación de un plan de importación y reversión de un lote.
//!
//! Ambas operaciones se ejecutan en el hilo principal y en una única transacción: o se guarda
//! todo (registros, lote y diario) o no se guarda nada.
use super::analysis::{self, Counts, Op, Outcome, Target};
use super::fields::Kind;
use super::records::{
    self, BATCHES, Batch, BatchState, Changed, Entry, JOURNALS, Journal, Line, Made, PAST, Past,
};
use crate::*;
use std::collections::{HashMap, HashSet};

mod revert;
mod write;
pub use revert::{LINKED, MISSING, undo};
pub use write::{Request, commit};

pub const FORBIDDEN: &str = "Ya no tienes permiso para importar estos datos.";
pub const STALE: &str = "Los datos del CRM han cambiado desde que se revisó el archivo.";

/// Tabla de fichas, productos, facturas históricas, lotes o diarios, abierta para escribir.
type Rows<'a> = redb::Table<'a, u64, &'static str>;
fn read<T: serde::de::DeserializeOwned>(t: &Rows, id: u64) -> Res<Option<T>> {
    t.get(id)
        .map_err(err)?
        .map(|v| serde_json::from_str(v.value()))
        .transpose()
        .map_err(err)
}
/// Guarda el registro y devuelve el texto guardado, del que sale su huella.
fn save<T: Serialize>(t: &mut Rows, id: u64, item: &T) -> Res<String> {
    let json = records::json(item)?;
    t.insert(id, json.as_str()).map_err(err)?;
    Ok(json)
}
fn settings(tx: &redb::WriteTransaction) -> Res<dashboard::Settings> {
    let t = tx.open_table(dashboard::SETTINGS).map_err(err)?;
    match t.get(0).map_err(err)? {
        Some(v) => serde_json::from_str(v.value()).map_err(err),
        None => Ok(dashboard::Settings::default()),
    }
}
fn save_settings(tx: &redb::WriteTransaction, s: &dashboard::Settings) -> Res<()> {
    tx.open_table(dashboard::SETTINGS)
        .map_err(err)?
        .insert(0, records::json(s)?.as_str())
        .map_err(err)?;
    nivel::learn(s);
    Ok(())
}
/// Anota en el registro de actividad lo que se ha hecho con un lote, en su misma escritura. No lleva el
/// nombre del archivo, que puede contener datos personales.
fn log(tx: &redb::WriteTransaction, who: &str, kind: Kind, what: String) -> Res<()> {
    let draft = org::Draft::new(org::Action::Import, kind.label()).change("", what);
    org::note(tx, who, org::Origin::Interface, draft)
}
fn marker(batch: u64) -> String {
    format!("Importación #{batch} ·")
}
fn stamp() -> String {
    Utc::now().format("%d/%m/%Y %H:%M").to_string()
}
/// Huella de una ficha sin lo que añadió el propio lote: sirve para saber si alguien más la tocó.
fn core(c: &Contact, batch: u64, deals: &HashSet<(u64, u64)>) -> Res<String> {
    let mut c = c.clone();
    let mark = marker(batch);
    c.history.retain(|h| !h.contains(&mark));
    c.deals.retain(|d| !deals.contains(&(c.id, d.id)));
    Ok(records::hash(&records::json(&c)?))
}

/// Campo, valor anterior y valor importado, como en el diario del lote.
type Diff = (String, String, String);
/// Cómo se leen y se cambian, por su clave, los campos de un tipo de registro.
struct Access<T> {
    kind: Kind,
    get: fn(&T, &str) -> String,
    set: fn(&mut T, &str, &str),
}
const CONTACTS: Access<Contact> = Access {
    kind: Kind::Clients,
    get: records::contact_get,
    set: records::contact_set,
};
const PRODUCTS: Access<sales::Product> = Access {
    kind: Kind::Products,
    get: records::product_get,
    set: records::product_set,
};
const DEALS: Access<Deal> = Access {
    kind: Kind::Deals,
    get: records::deal_get,
    set: records::deal_set,
};
const INVOICES: Access<Past> = Access {
    kind: Kind::Invoices,
    get: records::past_get,
    set: records::past_set,
};
