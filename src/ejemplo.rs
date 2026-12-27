//! Datos de ejemplo: una empresa de reformas inventada, para probar el programa con algo dentro.
//!
//! Las fechas se cuentan desde hoy y las direcciones acaban en `.example`, que no existe: nada de esto
//! puede acabar en el correo de nadie. Se apunta qué se ha creado y cómo estaba, para borrarlo de una vez
//! sin llevarse lo que haya añadido la persona.
use super::*;
use import::records;
use std::collections::{BTreeMap, BTreeSet};

mod datos;
mod pages;
mod store;
pub use pages::{act, bar, page, tile};

/// Lo que se ha creado de ejemplo, con la huella de cómo estaba.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Sample {
    pub cards: BTreeMap<u64, String>,
    pub products: BTreeMap<u64, String>,
    pub projects: BTreeMap<String, String>,
    pub invoices: BTreeMap<String, String>,
}
impl Sample {
    pub fn people(&self) -> BTreeSet<u64> {
        self.cards.keys().copied().collect()
    }
}
impl Sample {
    /// Se ha borrado esa ficha, que quizá era de ejemplo. `kept`: la huella de lo que ha quedado de ella por
    /// sus facturas; se irá, con ellas, al borrar los ejemplos.
    pub fn drop_card(&mut self, c: &Contact, projects: &BTreeSet<String>, kept: Option<String>) {
        if !self.cards.contains_key(&c.id) {
            return;
        }
        self.projects.retain(|k, _| !projects.contains(k));
        match kept {
            Some(print) => {
                self.cards.insert(c.id, print);
            }
            None => {
                self.cards.remove(&c.id);
                self.invoices
                    .retain(|k, _| c.quotes.iter().all(|q| q.number != *k));
            }
        }
    }
}
fn print<T: Serialize>(v: &T) -> Res<String> {
    Ok(records::hash(&serde_json::to_string(v).map_err(err)?))
}
pub fn loaded() -> bool {
    estreno::current().sample.is_some()
}
/// Quién puede cargarlos y borrarlos: tocan fichas, catálogo, proyectos y facturas de toda la empresa.
pub fn may() -> bool {
    use perms::{A, M};
    !team::preview() && team::can(M::Empresa, A::Configurar) && team::can(M::Datos, A::Importar)
}
/// Crea la empresa de ejemplo. Lo que ya hubiera se queda como estaba.
pub fn load(db: &Database) -> Res<()> {
    if loaded() {
        return Err("Los datos de ejemplo ya están cargados".into());
    }
    let today = chrono::Local::now().date_naive();
    store::add(db, |card, product| datos::company(today, card, product))?;
    note(db, "Datos de ejemplo cargados");
    Ok(())
}
fn note(db: &Database, what: &str) {
    let draft =
        org::Draft::new(org::Action::Import, "Datos de ejemplo".to_owned()).change("", what);
    org::record(db, &team::login(), org::Origin::Interface, draft)
}

/// Lo que se borra y lo que la persona ha tocado.
#[derive(Default)]
pub struct Plan {
    pub cards: usize,
    pub products: usize,
    pub projects: usize,
    pub invoices: usize,
    /// Fichas de ejemplo en las que ha cambiado o añadido algo, por su nombre.
    pub touched: BTreeMap<u64, String>,
    /// Servicios del catálogo de ejemplo que ha cambiado.
    pub edited: BTreeMap<u64, String>,
}
/// Qué se borraría ahora.
pub fn plan(db: &Database) -> Res<Plan> {
    let s = dashboard::read(db)?;
    let sample = s.start.sample.clone().unwrap_or_default();
    let mut plan = Plan {
        cards: sample.cards.len(),
        products: sample.products.len(),
        projects: sample.projects.len(),
        invoices: sample.invoices.len(),
        ..Default::default()
    };
    for (id, hash) in &sample.cards {
        let Some(c) = store::card(db, *id)? else {
            continue;
        };
        if print(&c)? != *hash || used(&s, &sample, &c)? {
            plan.touched.insert(*id, c.name);
        }
    }
    for p in sales::catalog(db)? {
        if sample
            .products
            .get(&p.id)
            .is_some_and(|h| print(&p).is_ok_and(|now| now != *h))
        {
            plan.edited.insert(p.id, p.name);
        }
    }
    Ok(plan)
}
/// ¿Cuelga de esa ficha algo que no estaba en el ejemplo, o que ya no está igual?
fn used(s: &dashboard::Settings, sample: &Sample, c: &Contact) -> Res<bool> {
    for (key, p) in s.projects() {
        let ours = c.quotes.iter().any(|q| q.number == *key);
        if (ours || p.client == c.id) && sample.projects.get(key) != Some(&print(p)?) {
            return Ok(true);
        }
    }
    for q in &c.quotes {
        if s.printed(&q.number)?.as_ref() != sample.invoices.get(&q.number) || s.papered(&q.number)
        {
            return Ok(true);
        }
    }
    Ok(false)
}
/// Borra los datos de ejemplo. `all`: también las fichas y los servicios que la persona ha tocado; si no, se
/// quedan y dejan de ser de ejemplo.
pub fn remove(db: &Database, all: bool) -> Res<()> {
    let plan = plan(db)?;
    let (keep, spare) = if all {
        Default::default()
    } else {
        (plan.touched, plan.edited)
    };
    store::take(db, &keep, &spare)?;
    note(db, "Datos de ejemplo borrados");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> Database {
        let db = Database::builder()
            .create_with_backend(redb::backends::InMemoryBackend::new())
            .unwrap();
        let tx = db.begin_write().unwrap();
        tx.open_table(contacts::store::TABLE).unwrap();
        tx.open_table(directory::CHANGES).unwrap();
        tx.open_table(sales::PRODUCTS).unwrap();
        tx.open_table(dashboard::SETTINGS).unwrap();
        tx.open_table(dashboard::facturas::archive::FILES).unwrap();
        tx.commit().unwrap();
        db
    }
    fn filled(db: &Database) -> dashboard::Settings {
        let today = NaiveDate::from_ymd_opt(2027, 3, 10).unwrap();
        store::add(db, |c, p| datos::company(today, c, p)).unwrap();
        dashboard::read(db).unwrap()
    }
    fn cards(db: &Database) -> Vec<Contact> {
        contacts::store::stored_contacts(db).unwrap()
    }
    fn rewrite(db: &Database, id: u64, change: impl FnOnce(&mut Contact)) {
        let mut c = store::card(db, id).unwrap().unwrap();
        change(&mut c);
        let tx = db.begin_write().unwrap();
        let text = serde_json::to_string(&c).unwrap();
        (tx.open_table(contacts::store::TABLE).unwrap())
            .insert(id, text.as_str())
            .unwrap();
        tx.commit().unwrap();
    }
    #[test]
    fn la_empresa_inventada_es_creible_y_no_llega_a_nadie() {
        let db = db();
        let s = filled(&db);
        let list = cards(&db);
        assert_eq!(list.len(), 12);
        let sample = s.start.sample.as_ref().unwrap();
        assert_eq!(sample.cards.len(), 12);
        assert_eq!(sample.projects.len(), 3);
        assert!(!sample.invoices.is_empty() && !sample.products.is_empty());
        let some = |f: &dyn Fn(&Contact) -> bool| list.iter().any(f);
        for stage in [Stage::Lead, Stage::Deal, Stage::Client, Stage::Archived] {
            assert!(some(&|c| c.stage == stage), "{stage}");
        }
        for status in [
            QuoteStatus::Draft,
            QuoteStatus::Sent,
            QuoteStatus::Accepted,
            QuoteStatus::Rejected,
        ] {
            assert!(some(&|c| c.quotes.iter().any(|q| q.status == status)));
        }
        for c in &list {
            assert!(c.email.ends_with(".example"), "{}", c.email);
            for q in &c.quotes {
                let lines = q.lines();
                assert_eq!(q.total, lines.iter().map(sales::Line::total).sum::<i64>());
                assert_eq!(q.tax, lines.iter().map(sales::Line::tax).sum::<i64>());
                assert!(q.date.as_str() <= "2027-03-10");
            }
        }
        // Se cobra de menos o justo lo facturado, nunca de más.
        assert!(s.money_adds_up());
    }
    #[test]
    fn se_borran_de_una_vez_y_no_queda_nada() {
        let db = db();
        filled(&db);
        remove(&db, false).unwrap();
        assert!(cards(&db).is_empty());
        assert!(sales::catalog(&db).unwrap().is_empty());
        let s = dashboard::read(&db).unwrap();
        assert!(s.projects().is_empty() && s.invoiced().next().is_none());
        assert!(s.start.sample.is_none());
    }
    #[test]
    fn lo_que_ya_habia_y_lo_propio_se_queda() {
        let db = db();
        let tx = db.begin_write().unwrap();
        let own = Contact {
            id: 7,
            name: "Ana García".into(),
            ..Default::default()
        };
        (tx.open_table(contacts::store::TABLE).unwrap())
            .insert(7, serde_json::to_string(&own).unwrap().as_str())
            .unwrap();
        tx.commit().unwrap();
        let s = filled(&db);
        let ids: Vec<u64> = s.start.sample.unwrap().cards.into_keys().collect();
        assert!(!ids.contains(&7));
        // Una nota en una ficha de ejemplo es suya.
        rewrite(&db, ids[0], |c| {
            c.history.push("Nota · llamar el lunes".into())
        });
        let seen = plan(&db).unwrap();
        assert_eq!(seen.touched.keys().collect::<Vec<_>>(), [&ids[0]]);
        remove(&db, false).unwrap();
        let left: BTreeSet<u64> = cards(&db).iter().map(|c| c.id).collect();
        assert_eq!(left, BTreeSet::from([7, ids[0]]));
    }
    #[test]
    fn un_proyecto_propio_no_se_pierde_con_su_cliente_inventado() {
        let db = db();
        let mut s = filled(&db);
        let ids: Vec<u64> = s.start.sample.clone().unwrap().cards.into_keys().collect();
        let sheet = kanban::Sheet {
            title: "Mío".into(),
            client: ids[2],
            ..Default::default()
        };
        s.projects_mut().insert(
            "K-1".into(),
            kanban::Project::imported(sheet, String::new()),
        );
        dashboard::begin(&db, |_| ()).unwrap();
        let tx = db.begin_write().unwrap();
        dashboard::keep(&tx, &s).unwrap();
        tx.commit().unwrap();
        assert!(plan(&db).unwrap().touched.contains_key(&ids[2]));
        remove(&db, true).unwrap();
        assert!(cards(&db).is_empty());
        let s = dashboard::read(&db).unwrap();
        // El proyecto se queda, ya sin cliente: si no, no saldría en ningún sitio.
        assert_eq!(s.projects()["K-1"].client, 0);
        assert_eq!(s.projects().len(), 1);
    }
}
