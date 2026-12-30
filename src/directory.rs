//! Proyección para el directorio y los contadores. Nunca se guarda una decisión de permisos.
use super::*;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

pub(super) struct Row {
    pub id: u64,
    pub name: String,
    pub company: String,
    pub phone: String,
    pub email: String,
    pub stage: Stage,
    pub pending: bool,
    /// Seguimientos pendientes: fecha, hora, posición en la ficha y texto preparado para buscar.
    pub dates: Vec<(String, String, usize, Box<str>)>,
    /// El día del último seguimiento, hecho o por hacer. Vacío, si no tiene.
    pub until: Box<str>,
    /// Los avisos de esos seguimientos en el móvil.
    pub bells: Box<[activities::Bell]>,
    pub sent: i64,
    latest: Option<chrono::NaiveDateTime>,
    quoted: bool,
    pub open: i64,
    pub review: usize,
    project: bool,
    /// Tiene alguna oportunidad, o lo es.
    dealt: bool,
    /// Tiene algún contrato.
    signed: bool,
    pub assigned: String,
    pub shared: Vec<String>,
    /// Los números de sus presupuestos, que son también la clave de su factura y de su proyecto.
    numbers: Box<[Box<str>]>,
    /// Los de los aceptados.
    pub accepted: Box<[Box<str>]>,
    /// De un contacto borrado: solo cuenta para sus facturas.
    erased: bool,
    /// Lo que se busca, preparado con `search`: nombre, empresa y correo; los teléfonos y el NIF. Vive
    /// solo en memoria y se rehace con la ficha: ni cambia lo guardado ni hay nada que convertir.
    hay: Box<str>,
    phones: Box<str>,
    tax: Box<str>,
}
impl Row {
    fn from_contact(c: Contact) -> Self {
        let mut dates: Vec<_> = c
            .tasks
            .iter()
            .enumerate()
            .filter(|(_, t)| t.pending())
            .map(|(i, t)| {
                let text = search::fold(&t.text).into();
                (t.date.clone(), t.order().1.to_string(), i, text)
            })
            .collect();
        dates.sort_unstable();
        let until = c.tasks.iter().filter(|t| !t.cancelled);
        let until = until.map(|t| t.date.as_str()).max();
        let until = until.unwrap_or_default().into();
        let bells = c.tasks.iter().filter_map(Task::bell).collect();
        let open = c
            .quotes
            .iter()
            .filter(|q| matches!(q.status, QuoteStatus::Draft | QuoteStatus::Sent))
            .fold(0i64, |sum, q| sum.saturating_add(q.total));
        Self {
            review: approvals::count(&c),
            latest: c
                .history
                .iter()
                .rev()
                .take(6)
                .filter_map(|line| {
                    let (when, rest) = line.split_once(" UTC · ")?;
                    rest.split_once(" · ")?;
                    chrono::NaiveDateTime::parse_from_str(when, "%d/%m/%Y %H:%M").ok()
                })
                .max(),
            quoted: !c.quotes.is_empty(),
            numbers: c.quotes.iter().map(|q| q.number.as_str().into()).collect(),
            accepted: (c.quotes.iter())
                .filter(|q| q.status == QuoteStatus::Accepted)
                .map(|q| q.number.as_str().into())
                .collect(),
            sent: c
                .quotes
                .iter()
                .filter(|q| q.status == QuoteStatus::Sent)
                .fold(0i64, |sum, q| sum.saturating_add(q.total)),
            project: !c.erased && c.quotes.iter().any(|q| q.status == QuoteStatus::Accepted),
            dealt: c.stage == Stage::Deal || !c.deals.is_empty(),
            signed: c.quotes.iter().any(|q| q.contract.is_some()),
            pending: !c.pending_email.is_empty(),
            hay: search::fold(&format!("{}\x01{}\x01{}", c.name, c.company, c.email)).into(),
            phones: search::phones(&[&c.phone, &c.profile.phone2]).into(),
            tax: search::codes(&[&c.profile.tax]).into(),
            id: c.id,
            name: c.name,
            company: c.company,
            phone: c.phone,
            email: c.email,
            stage: c.stage,
            assigned: c.assigned,
            shared: c.shared,
            erased: c.erased,
            dates,
            until,
            bells,
            open,
        }
    }
    fn visible(&self) -> bool {
        let m = team::module(self.stage);
        !self.erased && team::reach(m, perms::A::Ver, &self.assigned, &self.shared)
    }
    /// ¿Es de quien se busca? Por el nombre, la empresa, el correo, un teléfono o el NIF.
    pub fn found(&self, q: &search::Query) -> bool {
        self.found_with(q, "")
    }
    /// Lo mismo, contando también un texto ya preparado de algo suyo.
    pub fn found_with(&self, q: &search::Query, own: &str) -> bool {
        // Encontrar una ficha por un dato que no se ve sería confirmarlo.
        let tax = if by_tax() { &*self.tax } else { "" };
        q.picks(&[&self.hay, own], &self.phones, tax)
    }
    /// ¿Ve la persona los presupuestos de esta ficha, con sus importes?
    pub fn priced(&self) -> bool {
        [perms::A::Ver, perms::A::Importes]
            .into_iter()
            .all(|a| team::reach(perms::M::Presupuestos, a, &self.assigned, &self.shared))
    }
}
/// ¿Se busca por el NIF? Solo para quien ve los datos fiscales. A un conector no se le da nunca el NIF de
/// una ficha, así que tampoco se le confirma.
pub(super) fn by_tax() -> bool {
    team::shows(perms::Field::Fiscal) && (!team::agent() || team::grant().is_none())
}
pub(super) type Rows = Vec<Arc<Row>>;
// Este registro solo contiene versiones e identificadores. Se escribe dentro
// de la misma transacción que el contacto. Una importación invalida el conjunto.
pub(super) const CHANGES: TableDefinition<u64, u64> = TableDefinition::new("contact_versions");
const LIMIT: u64 = 128;
pub(super) fn mark(tx: &redb::WriteTransaction, id: u64) -> Res<()> {
    let mut t = tx.open_table(CHANGES).map_err(err)?;
    let v = t.last().map_err(err)?.map_or(1, |x| x.0.value() + 1);
    t.insert(v, id).map_err(err)?;
    if v > LIMIT {
        t.remove(v - LIMIT).map_err(err)?;
    }
    Ok(())
}
#[derive(Default)]
struct Cache {
    version: Option<u64>,
    entries: BTreeMap<u64, Arc<Row>>,
}
thread_local! { static CACHE:RefCell<Cache>=RefCell::new(Cache::default()); }
fn raw(db: &Database, read: &redb::ReadTransaction, select: impl Fn(&Row) -> bool) -> Res<Rows> {
    CACHE.with_borrow_mut(|cache| {
        let live = store::DB
            .get()
            .is_some_and(|active| std::ptr::eq(active.as_ref(), db));
        let changes = if live {
            Some(read.open_table(CHANGES).map_err(err)?)
        } else {
            None
        };
        let version = match &changes {
            Some(t) => t.last().map_err(err)?.map_or(0, |x| x.0.value()),
            None => 0,
        };
        if !live || cache.version != Some(version) {
            let table = read.open_table(TABLE).map_err(err)?;
            let mut ids = BTreeSet::new();
            if let (Some(t), Some(old)) = (&changes, cache.version)
                && old < version
                && version - old <= LIMIT
            {
                for seq in old + 1..=version {
                    let id = t.get(seq).map_err(err)?.map_or(0, |x| x.value());
                    if id == 0 {
                        ids.clear();
                        break;
                    }
                    ids.insert(id);
                }
            }
            // Tras un error de lectura, el siguiente intento siempre reconstruye.
            cache.version = None;
            if ids.is_empty() {
                cache.entries.clear();
                for pair in table.iter().map_err(err)? {
                    let (id, raw) = pair.map_err(err)?;
                    cache.entries.insert(
                        id.value(),
                        Arc::new(Row::from_contact(
                            serde_json::from_str(raw.value()).map_err(err)?,
                        )),
                    );
                }
            } else {
                for id in ids {
                    if let Some(raw) = table.get(id).map_err(err)? {
                        cache.entries.insert(
                            id,
                            Arc::new(Row::from_contact(
                                serde_json::from_str(raw.value()).map_err(err)?,
                            )),
                        );
                    } else {
                        cache.entries.remove(&id);
                    }
                }
            }
            cache.version = live.then_some(version);
        }
        Ok(cache
            .entries
            .values()
            .rev()
            .filter(|row| select(row))
            .cloned()
            .collect())
    })
}
pub(super) fn visible(db: &Database) -> Res<Rows> {
    let read = db.begin_read().map_err(err)?;
    raw(db, &read, Row::visible)
}
/// ¿Hay oportunidades y contratos entre lo que ve la persona, sin contar esas fichas?
pub(super) fn uses(db: &Database, but: &BTreeSet<u64>) -> Res<(bool, bool)> {
    let rows = visible(db)?;
    let own = || rows.iter().filter(|r| !but.contains(&r.id));
    Ok((own().any(|r| r.dealt), own().any(|r| r.signed)))
}
/// ¿Hay fichas y presupuestos entre lo que ve la persona, sin contar esas fichas?
pub(super) fn own(db: &Database, but: &BTreeSet<u64>) -> Res<(bool, bool)> {
    let rows = visible(db)?;
    let own = || rows.iter().filter(|r| !but.contains(&r.id));
    Ok((own().next().is_some(), own().any(|r| r.quoted)))
}
/// La vista de proyectos necesita también las fichas vinculadas a trabajos
/// asignados por separado. El panel aplica los permisos de cada módulo.
pub(super) fn selected(
    db: &Database,
    projects: &BTreeSet<u64>,
    include_accepted: bool,
) -> Res<Vec<Contact>> {
    let read = db.begin_read().map_err(err)?;
    let rows = raw(db, &read, |row| {
        row.visible() || (include_accepted && (row.project || projects.contains(&row.id)))
    })?;
    let table = read.open_table(TABLE).map_err(err)?;
    let mut result = Vec::with_capacity(rows.len());
    for row in rows {
        let v = table.get(row.id).map_err(err)?.ok_or("Ficha ausente")?;
        let c: Contact = serde_json::from_str(v.value()).map_err(err)?;
        if team::sees(&c) || (include_accepted && (row.project || projects.contains(&row.id))) {
            result.push(c);
        }
    }
    Ok(result)
}
pub(super) fn counts(rows: &Rows) -> (usize, usize) {
    use perms::{A, M};
    let today = chrono::Local::now().date_naive().to_string();
    let review = team::can(M::Revision, A::Ver);
    let mut result = (0, 0);
    for row in rows {
        if row.stage != Stage::Archived
            && !row.dates.is_empty()
            && team::reach(M::Seguimientos, A::Ver, &row.assigned, &row.shared)
        {
            result.0 += row.dates.partition_point(|date| date.0 <= today);
        }
        if review {
            result.1 += row.review;
        }
    }
    result
}
tokio::task_local! {pub(super) static COUNTS:(usize,usize);}

/// Selección desde la misma instantánea que el índice. La autorización se
/// repite sobre la ficha para evitar que un filtro de listado conceda permisos.
fn subset(
    db: &Database,
    select: impl Fn(&Row) -> bool,
    permit: impl Fn(&Contact) -> bool,
) -> Res<Vec<Contact>> {
    let read = db.begin_read().map_err(err)?;
    let rows = raw(db, &read, select)?;
    if rows.is_empty() {
        return Ok(vec![]);
    }
    let table = read.open_table(TABLE).map_err(err)?;
    let mut list = Vec::with_capacity(rows.len());
    for r in rows {
        let v = table.get(r.id).map_err(err)?.ok_or("Ficha ausente")?;
        let c: Contact = serde_json::from_str(v.value()).map_err(err)?;
        if permit(&c) {
            list.push(c)
        }
    }
    Ok(list)
}
pub(super) fn quotes(db: &Database) -> Res<Vec<Contact>> {
    subset(db, |r| r.quoted && r.visible(), team::sees)
}
/// La ficha que lleva el presupuesto con esa clave, sin mirar los permisos de nadie: los mira quien la pide.
/// Leerlas todas para esto tarda más cuanto más grande es la empresa.
pub(super) fn holding(db: &Database, key: &str) -> Res<Vec<Contact>> {
    cards_near(db, key, &[])
}
/// Lo mismo, con las fichas que se digan además. También sin mirar permisos.
pub(super) fn cards_near(db: &Database, key: &str, also: &[u64]) -> Res<Vec<Contact>> {
    subset(
        db,
        |r| also.contains(&r.id) || r.numbers.iter().any(|n| **n == *key),
        |_| true,
    )
}
/// La única ficha con ese teléfono, sin mirar los permisos de nadie. Si hay varias no se elige; las archivadas
/// solo cuentan cuando no hay otra. `wa`: las cifras con su prefijo, sin nada más.
pub(super) fn ringing(db: &Database, wa: &str) -> Res<Option<u64>> {
    let key = search::phones(&[&format!("+{wa}")]);
    let read = db.begin_read().map_err(err)?;
    let rows = raw(db, &read, |r| {
        !wa.is_empty() && !r.erased && r.phones.split(' ').any(|p| p == key)
    })?;
    let (old, live): (Rows, Rows) = rows.into_iter().partition(|r| r.stage == Stage::Archived);
    let pick = if live.is_empty() { old } else { live };
    Ok(match &pick[..] {
        [one] => Some(one.id),
        _ => None,
    })
}
/// ¿Sigue esa ficha en el CRM? Sin mirar los permisos de nadie: es para lo que llega de fuera.
pub(super) fn exists(db: &Database, id: u64) -> Res<bool> {
    let read = db.begin_read().map_err(err)?;
    Ok(!raw(db, &read, |r| r.id == id && !r.erased)?.is_empty())
}
/// Las que tienen propuestas de la IA por revisar.
pub(super) fn proposed(db: &Database) -> Res<Vec<Contact>> {
    subset(db, |r| r.review > 0 && r.visible(), team::sees)
}
pub(super) fn invoices(db: &Database, m: perms::M) -> Res<Vec<Contact>> {
    subset(
        db,
        |r| r.quoted && team::reach(m, perms::A::Ver, &r.assigned, &r.shared),
        |c| team::reach(m, perms::A::Ver, &c.assigned, &c.shared),
    )
}
/// La vista de proyectos aplica su propio alcance en kanban::items.
pub(super) fn project_pool(db: &Database, linked: &BTreeSet<u64>) -> Res<Vec<Contact>> {
    subset(db, |r| r.project || linked.contains(&r.id), |_| true)
}

/// Modelo de lectura exclusivo de Inicio. Nunca se persiste ni se usa en formularios de edición.
pub(super) struct Panel {
    pub cards: Vec<Contact>,
    pub overdue: usize,
    pub due: usize,
    pub today: String,
}
pub(super) fn panel(db: &Database, projects: &BTreeSet<u64>, include_accepted: bool) -> Res<Panel> {
    use perms::{A, M};
    use std::collections::BinaryHeap;
    let read = db.begin_read().map_err(err)?;
    let rows = raw(db, &read, |r| {
        r.visible() || (include_accepted && (r.project || projects.contains(&r.id)))
    })?;
    let today = chrono::Local::now().date_naive().to_string();
    let mut overdue = 0;
    let mut due = 0;
    let mut late = BinaryHeap::new();
    let mut future = BinaryHeap::new();
    let mut recent = Vec::new();
    let agenda = team::can(M::Agenda, A::Ver);
    for (pos, r) in rows.iter().enumerate() {
        if include_accepted && !r.visible() {
            continue;
        }
        if let Some(at) = r.latest {
            recent.push((std::cmp::Reverse(at), pos));
        }
        if !agenda
            || r.stage == Stage::Archived
            || r.dates.is_empty()
            || !team::reach(M::Seguimientos, A::Ver, &r.assigned, &r.shared)
        {
            continue;
        }
        let n = r.dates.partition_point(|d| d.0 < today);
        let end = r.dates.partition_point(|d| d.0 <= today);
        overdue += n;
        due += end - n;
        // Mantener el orden estable de open_tasks, incluso con horas idénticas.
        for (slice, heap, k) in [
            (&r.dates[..end], &mut late, 30),
            (&r.dates[end..], &mut future, 8),
        ] {
            for (day, time, i, _) in slice.iter().take(k) {
                let item = (day, time, pos, *i);
                if heap.len() == k && heap.peek().is_some_and(|x| *x <= item) {
                    break;
                }
                heap.push(item);
                if heap.len() > k {
                    heap.pop();
                }
            }
        }
    }
    recent.sort_unstable();
    let mut full: BTreeSet<_> = recent.into_iter().take(6).map(|x| x.1).collect();
    full.extend(late.into_iter().chain(future).map(|x| x.2));
    let table = read.open_table(TABLE).map_err(err)?;
    let mut cards = Vec::with_capacity(rows.len());
    for (pos, r) in rows.iter().enumerate() {
        let c = if r.quoted || r.review > 0 || projects.contains(&r.id) || full.contains(&pos) {
            let v = table.get(r.id).map_err(err)?.ok_or("Ficha ausente")?;
            serde_json::from_str(v.value()).map_err(err)?
        } else {
            Contact {
                id: r.id,
                name: r.name.clone(),
                company: r.company.clone(),
                phone: r.phone.clone(),
                email: r.email.clone(),
                stage: r.stage,
                assigned: r.assigned.clone(),
                shared: r.shared.clone(),
                ..Default::default()
            }
        };
        if team::sees(&c) || (include_accepted && (r.project || projects.contains(&r.id))) {
            cards.push(c);
        }
    }
    Ok(Panel {
        cards,
        overdue,
        due,
        today,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use perms::Field;
    use team::Principal;

    fn card() -> Row {
        let mut c = Contact {
            name: "Íñigo Muñoz".into(),
            company: "Talleres García, S.L.".into(),
            email: "Inigo.Munoz@taller.example".into(),
            phone: "+34 612 34 56 78".into(),
            assigned: "ana".into(),
            ..Default::default()
        };
        c.profile.phone2 = "93/312 34 56".into();
        c.profile.tax = "77000211-Y".into();
        c.tasks.push(Task {
            date: "2026-12-26".into(),
            text: "Enviar catálogo".into(),
            ..blank_task()
        });
        Row::from_contact(c)
    }
    fn blank_task() -> Task {
        serde_json::from_str(r#"{"uid":"","date":"","text":"","done":false}"#).unwrap()
    }
    fn como<T>(who: Principal, f: impl FnOnce() -> T) -> T {
        team::USER.sync_scope(who, f)
    }
    fn ana(hidden: &[Field]) -> perms::Grant {
        perms::Grant {
            login: "ana".into(),
            hidden: hidden.iter().fold(0, |acc, f| acc | f.bit()),
            ..Default::default()
        }
    }
    fn finds(q: &str) -> bool {
        card().found(&search::Query::new(q))
    }

    #[test]
    fn una_ficha_se_encuentra_por_lo_que_se_ve_de_ella() {
        como(Principal::User(Arc::new(ana(&[]))), || {
            for q in [
                "munoz",
                "MUÑOZ inigo",
                "garcia talleres",
                "munoz garcia",
                "inigo.munoz@",
                "taller.example",
                "612345678",
                "0034 612 345 678",
                "933 12 34 56",
                "77000211y",
                "77.000.211-Y",
                "77000211 y garcia",
            ] {
                assert!(finds(q), "{q}");
            }
            // Dos datos de fichas distintas, un trozo demasiado corto y lo que no se busca aquí.
            for q in ["munoz lopez", "612", "770", "catalogo", "enviar"] {
                assert!(!finds(q), "{q}");
            }
        });
    }
    #[test]
    fn no_se_encuentra_por_un_nif_que_no_se_ve() {
        let hidden = || Arc::new(ana(&[Field::Fiscal]));
        let shown = || Arc::new(ana(&[]));
        let by_tax = |who| {
            como(who, || {
                finds("77000211Y") || finds("77000211") || finds("7000")
            })
        };
        assert!(by_tax(Principal::User(shown())));
        assert!(!by_tax(Principal::User(hidden())));
        // Un conector no recibe nunca el NIF; el agente del propio servidor, sí.
        assert!(!by_tax(Principal::Agent(Some(shown()))));
        assert!(by_tax(Principal::Agent(None)));
        // Lo demás se busca igual.
        assert!(como(Principal::User(hidden()), || finds("612345678 munoz")));
        assert!(como(Principal::Agent(Some(shown())), || finds("612345678")));
    }
    #[test]
    fn un_seguimiento_se_encuentra_por_su_texto_y_por_su_ficha() {
        let row = card();
        let finds = |q: &str| row.found_with(&search::Query::new(q), &row.dates[0].3);
        como(Principal::User(Arc::new(ana(&[]))), || {
            for q in ["catalogo", "munoz enviar", "612345678 catalogo"] {
                assert!(finds(q), "{q}");
            }
            assert!(!finds("munoz llamar"));
        });
    }
}
