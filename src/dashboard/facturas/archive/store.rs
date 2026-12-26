//! Los PDF archivados, por la huella de su contenido.
use super::*;

pub const FILES: TableDefinition<&str, &[u8]> = TableDefinition::new("invoice_pdf");
/// Guarda el PDF y, en la misma escritura, los ajustes que lo anotan.
pub(super) fn save(db: &Database, hash: &str, bytes: &[u8], s: &Settings) -> Res<()> {
    let tx = db.begin_write().map_err(err)?;
    tx.open_table(FILES)
        .map_err(err)?
        .insert(hash, bytes)
        .map_err(err)?;
    dashboard::store::put(&tx, s)?;
    tx.commit().map_err(err)
}
/// El PDF archivado con esa huella.
pub(super) fn load(db: &Database, hash: &str) -> Res<Option<Vec<u8>>> {
    let table = db
        .begin_read()
        .map_err(err)?
        .open_table(FILES)
        .map_err(err)?;
    let bytes = table.get(hash).map_err(err)?;
    Ok(bytes.map(|b| b.value().to_vec()))
}
