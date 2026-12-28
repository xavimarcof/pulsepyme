//! Lo que ya se ha avisado, lo que falta y cómo fue la última vez. No va en las copias de seguridad: al
//! restaurar una se empieza a contar de nuevo, para no repetir avisos.
use super::*;

pub const STATE: TableDefinition<&str, &str> = TableDefinition::new("avisar");
const SEEN: &str = "visto";
const QUEUE: &str = "cola";
const LAST: &str = "ultimo";

fn read<T: serde::de::DeserializeOwned>(db: &Database, key: &str) -> Res<Option<T>> {
    let tx = db.begin_read().map_err(err)?;
    let table = tx.open_table(STATE).map_err(err)?;
    match table.get(key).map_err(err)? {
        Some(v) => serde_json::from_str(v.value()).map(Some).map_err(err),
        None => Ok(None),
    }
}
fn write(tx: &redb::WriteTransaction, key: &str, value: &impl Serialize) -> Res<()> {
    let text = serde_json::to_string(value).map_err(err)?;
    tx.open_table(STATE)
        .map_err(err)?
        .insert(key, text.as_str())
        .map_err(err)?;
    Ok(())
}
/// Escribe todo o nada.
pub(super) fn save(
    db: &Database,
    work: impl FnOnce(&redb::WriteTransaction) -> Res<()>,
) -> Res<()> {
    let tx = db.begin_write().map_err(err)?;
    work(&tx)?;
    tx.commit().map_err(err)
}
pub(super) fn seen(db: &Database) -> Res<Option<BTreeSet<String>>> {
    read(db, SEEN)
}
pub(super) fn queue(db: &Database) -> Res<Vec<Item>> {
    Ok(read(db, QUEUE)?.unwrap_or_default())
}
pub(super) fn last(db: &Database) -> Res<BTreeMap<u64, Last>> {
    Ok(read(db, LAST)?.unwrap_or_default())
}
pub(super) fn see(db: &Database, seen: &BTreeSet<String>, queue: &[Item]) -> Res<()> {
    save(db, |tx| {
        write(tx, SEEN, seen)?;
        write(tx, QUEUE, &queue)
    })
}
pub(super) fn line_up(db: &Database, queue: &[Item]) -> Res<()> {
    save(db, |tx| write(tx, QUEUE, &queue))
}
pub(super) fn settle(db: &Database, queue: &[Item], last: &BTreeMap<u64, Last>) -> Res<()> {
    save(db, |tx| {
        write(tx, QUEUE, &queue)?;
        write(tx, LAST, last)
    })
}
/// Olvida a un programa. Si era el último, también lo visto.
pub(super) fn forget(db: &Database, id: u64, all: bool) -> Res<()> {
    let (mut queue, mut last) = (queue(db)?, last(db)?);
    queue.retain(|i| i.target != id);
    last.remove(&id);
    save(db, |tx| {
        write(tx, QUEUE, &queue)?;
        write(tx, LAST, &last)?;
        if all {
            let mut table = tx.open_table(STATE).map_err(err)?;
            table.remove(SEEN).map_err(err)?;
        }
        Ok(())
    })
}
