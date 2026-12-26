//! Los cambios que el equipo hace en las fichas: cambiar de manos.
use super::*;

/// Pasa todas las fichas por `edit` y guarda las que haya cambiado, en una sola escritura.
pub(super) fn edit_contacts(db: &Database, mut edit: impl FnMut(&mut Contact) -> bool) -> Res<()> {
    let tx = db.begin_write().map_err(err)?;
    {
        crate::directory::mark(&tx, 0)?;
        let mut t = tx.open_table(TABLE).map_err(err)?;
        let mut changed = vec![];
        for row in t.iter().map_err(err)? {
            let (_, v) = row.map_err(err)?;
            let mut c: Contact = serde_json::from_str(v.value()).map_err(err)?;
            if edit(&mut c) {
                changed.push(c)
            }
        }
        for c in changed {
            t.insert(c.id, serde_json::to_string(&c).map_err(err)?.as_str())
                .map_err(err)?;
        }
    }
    tx.commit().map_err(err)
}
