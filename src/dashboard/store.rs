//! Los datos del centro de mando: un solo registro con facturas, borradores, proyectos, objetivos
//! y ajustes de la empresa.
use super::*;

pub const SETTINGS: TableDefinition<u8, &str> = TableDefinition::new("dashboard");
pub fn read(db: &Database) -> Res<Settings> {
    let tx = db.begin_read().map_err(err)?;
    let table = tx.open_table(SETTINGS).map_err(err)?;
    match table.get(0).map_err(err)? {
        Some(data) => serde_json::from_str(data.value()).map_err(err),
        None => Ok(Settings::default()),
    }
}
pub(super) fn save(db: &Database, settings: &Settings) -> Res<()> {
    let tx = db.begin_write().map_err(err)?;
    put(&tx, settings)?;
    tx.commit().map_err(err)?;
    nivel::learn(settings);
    Ok(())
}
/// Guarda los ajustes dentro de una escritura ya abierta.
pub(crate) fn put(tx: &redb::WriteTransaction, settings: &Settings) -> Res<()> {
    tx.open_table(SETTINGS)
        .map_err(err)?
        .insert(0, serde_json::to_string(&settings).map_err(err)?.as_str())
        .map_err(err)?;
    Ok(())
}
