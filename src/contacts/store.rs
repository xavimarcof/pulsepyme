//! Lectura de las fichas guardadas.
use super::*;

pub const TABLE: TableDefinition<u64, &str> = TableDefinition::new("contactos");

/// Las que alcanza la persona que pregunta, de la más reciente a la más antigua.
pub fn all(db: &Database) -> Res<Vec<Contact>> {
    if crate::store::DB
        .get()
        .is_some_and(|active| std::ptr::eq(active.as_ref(), db))
        && private_email_review()
    {
        return directory::selected(db, &Default::default(), false);
    }
    let mut contacts = stored_contacts(db)?;
    contacts.retain(team::sees);
    Ok(contacts)
}
/// Todas, sin mirar los permisos de nadie. Solo para la copia de seguridad, los trabajos internos y
/// las cuentas de toda la empresa. Una pantalla no debe usarla nunca: `tests/capas.rs` lo comprueba.
pub fn stored_contacts(db: &Database) -> Res<Vec<Contact>> {
    let r = db.begin_read().map_err(err)?;
    let t = r.open_table(TABLE).map_err(err)?;
    t.iter()
        .map_err(err)?
        .rev()
        .map(|x| serde_json::from_str::<Contact>(x.map_err(err)?.1.value()).map_err(err))
        .collect()
}
/// Una ficha por su número, sin mirar permisos.
pub(super) fn find(db: &Database, id: u64) -> Res<Option<Contact>> {
    let read = db.begin_read().map_err(err)?;
    let table = read.open_table(TABLE).map_err(err)?;
    let row = table.get(id).map_err(err)?;
    row.map(|v| serde_json::from_str(v.value()).map_err(err))
        .transpose()
}
