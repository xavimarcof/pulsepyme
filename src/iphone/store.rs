//! Los dispositivos que reciben avisos, en la base principal: una sola lista para todas las
//! personas.
use super::*;

pub const DEVICES: TableDefinition<u8, &str> = TableDefinition::new("iphone_push");
pub(super) fn devices(db: &Database) -> Res<Vec<Device>> {
    let tx = db.begin_read().map_err(err)?;
    let table = tx.open_table(DEVICES).map_err(err)?;
    let Some(v) = table.get(0).map_err(err)? else {
        return Ok(vec![]);
    };
    serde_json::from_str(v.value()).map_err(err)
}
pub(super) fn save(db: &Database, items: &[Device]) -> Res<()> {
    let tx = db.begin_write().map_err(err)?;
    tx.open_table(DEVICES)
        .map_err(err)?
        .insert(0, serde_json::to_string(items).map_err(err)?.as_str())
        .map_err(err)?;
    tx.commit().map_err(err)
}
