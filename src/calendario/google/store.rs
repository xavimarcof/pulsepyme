//! Lo que se sabe de lo que hay en el calendario de Google de cada persona. No va en las copias de
//! seguridad: sin ello se vuelve a leer entero de Google y se empareja otra vez.
use super::*;

pub const STATE: TableDefinition<u64, &str> = TableDefinition::new("calendario_google");

pub(super) fn read(db: &Database, user: u64) -> Res<Link> {
    let tx = db.begin_read().map_err(err)?;
    let table = tx.open_table(STATE).map_err(err)?;
    match table.get(user).map_err(err)? {
        Some(v) => serde_json::from_str(v.value()).map_err(err),
        None => Ok(Link::default()),
    }
}
/// Cambia lo guardado de una persona, partiendo de como esté en este momento.
pub(super) fn edit<T>(db: &Database, user: u64, work: impl FnOnce(&mut Link) -> T) -> Res<T> {
    let mut link = read(db, user)?;
    let out = work(&mut link);
    let text = serde_json::to_string(&link).map_err(err)?;
    let tx = db.begin_write().map_err(err)?;
    tx.open_table(STATE)
        .map_err(err)?
        .insert(user, text.as_str())
        .map_err(err)?;
    tx.commit().map_err(err)?;
    Ok(out)
}
pub(super) fn forget(db: &Database, user: u64) -> Res<()> {
    let tx = db.begin_write().map_err(err)?;
    tx.open_table(STATE)
        .map_err(err)?
        .remove(user)
        .map_err(err)?;
    tx.commit().map_err(err)
}
