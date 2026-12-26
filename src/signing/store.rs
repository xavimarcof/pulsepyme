//! La ficha del contrato que se firma: leerla y guardarla. Las invitaciones no se guardan.
use super::*;
use redb::WriteTransaction;

pub(super) fn begin(db: &Database) -> Result<WriteTransaction, Refusal> {
    db.begin_write().map_err(|_| Refusal::Broken)
}
pub(super) fn commit(tx: WriteTransaction) -> Result<(), Refusal> {
    tx.commit().map_err(|_| Refusal::Broken)
}
/// Cambia una ficha dentro de la escritura que ya está abierta. Si `rule` se niega, no se guarda.
pub(super) fn edit(
    tx: &WriteTransaction,
    id: u64,
    rule: impl FnOnce(&mut Contact) -> Result<(), Refusal>,
) -> Result<(), Refusal> {
    crate::directory::mark(tx, 0).map_err(|_| Refusal::Broken)?;
    let mut t = tx.open_table(TABLE).map_err(|_| Refusal::Broken)?;
    let mut c: Contact = serde_json::from_str(
        t.get(id)
            .map_err(|_| Refusal::Broken)?
            .ok_or(Refusal::Missing)?
            .value(),
    )
    .map_err(|_| Refusal::Broken)?;
    rule(&mut c)?;
    t.insert(
        id,
        serde_json::to_string(&c)
            .map_err(|_| Refusal::Broken)?
            .as_str(),
    )
    .map_err(|_| Refusal::Broken)?;
    Ok(())
}
pub(super) fn contact(db: &Database, id: u64) -> Result<Option<Contact>, Refusal> {
    let tx = db.begin_read().map_err(|_| Refusal::Broken)?;
    let t = tx.open_table(TABLE).map_err(|_| Refusal::Broken)?;
    let Some(row) = t.get(id).map_err(|_| Refusal::Broken)? else {
        return Ok(None);
    };
    serde_json::from_str(row.value()).map_err(|_| Refusal::Broken)
}
pub(super) fn save(db: &Database, id: u64, c: &Contact) -> Result<(), Refusal> {
    let tx = begin(db)?;
    crate::directory::mark(&tx, 0).map_err(|_| Refusal::Broken)?;
    tx.open_table(TABLE)
        .map_err(|_| Refusal::Broken)?
        .insert(
            id,
            serde_json::to_string(c)
                .map_err(|_| Refusal::Broken)?
                .as_str(),
        )
        .map_err(|_| Refusal::Broken)?;
    commit(tx)
}
