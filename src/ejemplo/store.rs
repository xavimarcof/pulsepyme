//! Escribir y borrar los datos de ejemplo, de una vez.
use super::*;
use contacts::store::TABLE;

type Rows<'a> = redb::Table<'a, u64, &'static str>;

fn next(t: &Rows) -> Res<u64> {
    Ok(t.last().map_err(err)?.map_or(1, |row| row.0.value() + 1))
}
/// Guarda una fila y da su huella.
fn put<T: Serialize>(t: &mut Rows, id: u64, v: &T) -> Res<String> {
    let text = serde_json::to_string(v).map_err(err)?;
    t.insert(id, text.as_str()).map_err(err)?;
    Ok(records::hash(&text))
}
pub(super) fn card(db: &Database, id: u64) -> Res<Option<Contact>> {
    let tx = db.begin_read().map_err(err)?;
    let t = tx.open_table(TABLE).map_err(err)?;
    let row = t.get(id).map_err(err)?;
    row.map(|v| serde_json::from_str(v.value()).map_err(err))
        .transpose()
}
/// `make` prepara los datos a partir del primer número libre de ficha y de producto.
pub(super) fn add(db: &Database, make: impl FnOnce(u64, u64) -> Res<datos::Set>) -> Res<()> {
    let mut s = dashboard::read(db)?;
    let mut sample = Sample::default();
    let tx = db.begin_write().map_err(err)?;
    {
        let mut cards = tx.open_table(TABLE).map_err(err)?;
        let mut products = tx.open_table(sales::PRODUCTS).map_err(err)?;
        let set = make(next(&cards)?, next(&products)?)?;
        for p in &set.products {
            sample.products.insert(p.id, put(&mut products, p.id, p)?);
        }
        for c in &set.cards {
            sample.cards.insert(c.id, put(&mut cards, c.id, c)?);
            directory::mark(&tx, c.id)?;
        }
        for (key, project) in set.projects {
            sample.projects.insert(key.clone(), print(&project)?);
            s.projects_mut().insert(key, project);
        }
        for bill in set.bills {
            let key = bill.quote.clone();
            s.bill(bill);
            let hash = s.printed(&key)?.unwrap_or_default();
            sample.invoices.insert(key, hash);
        }
    }
    s.start.sample = Some(sample);
    dashboard::keep(&tx, &s)?;
    tx.commit().map_err(err)?;
    nivel::learn(&s);
    Ok(())
}
/// Borra lo que se apuntó, menos esas fichas con lo que cuelga de ellas y esos productos.
pub(super) fn take(
    db: &Database,
    keep: &BTreeMap<u64, String>,
    spare: &BTreeMap<u64, String>,
) -> Res<()> {
    let mut s = dashboard::read(db)?;
    let sample = s.start.sample.take().unwrap_or_default();
    let tx = db.begin_write().map_err(err)?;
    {
        let mut cards = tx.open_table(TABLE).map_err(err)?;
        let mut files = (tx.open_table(dashboard::facturas::archive::FILES)).map_err(err)?;
        for id in sample.cards.keys().filter(|id| !keep.contains_key(id)) {
            let gone = cards.remove(*id).map_err(err)?;
            let Some(gone) = gone.map(|v| v.value().to_owned()) else {
                continue;
            };
            directory::mark(&tx, *id)?;
            let c: Contact = serde_json::from_str(&gone).map_err(err)?;
            for q in &c.quotes {
                for paper in s.unbill(&q.number) {
                    files.remove(paper.as_str()).map_err(err)?;
                }
                s.projects_mut().remove(&q.number);
            }
            for p in s.projects_mut().values_mut().filter(|p| p.client == *id) {
                p.client = 0
            }
        }
        let mut products = tx.open_table(sales::PRODUCTS).map_err(err)?;
        for id in sample.products.keys().filter(|id| !spare.contains_key(id)) {
            products.remove(*id).map_err(err)?;
        }
    }
    dashboard::keep(&tx, &s)?;
    tx.commit().map_err(err)?;
    nivel::learn(&s);
    Ok(())
}
