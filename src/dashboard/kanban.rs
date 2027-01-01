//! Proyectos: los que nacen de un presupuesto aceptado y los creados a mano.
//!
//! Aquí están los datos y a quién alcanza cada proyecto. Los cambios van en `ops`, los archivos
//! adjuntos en `files` y las pantallas en `pages`.
use super::*;

mod files;
mod ops;
mod pages;
mod rpc;
pub use files::{add_file, client_files, discard, editable, file_bytes};
pub use pages::{brief, change_project, download, projects, upload};
pub use rpc::rpc;

pub const SCRIPT: &str = include_str!("kanban.js");
const BASE: &str = "/crm/proyectos";
type ResultK<T> = Result<T, Refusal>;
const PRIORITY: [&str; 4] = ["Normal", "Baja", "Alta", "Urgente"];
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Project {
    pub(super) phase: usize,
    pub(super) due: String,
    pub(super) title: String,
    pub(super) archived: bool,
    tasks: Vec<(String, bool)>,
    log: Vec<String>,
    parent: BTreeMap<usize, usize>,
    pub(crate) client: u64,
    assigned: String,
    tag: String,
    priority: usize,
    start: String,
    brief: String,
    minutes: u32,
    budget: i64,
    rate: i64,
    links: Vec<(String, String)>,
    files: Vec<files::FileRef>,
    /// Identificador en el programa de origen, si el proyecto se importó.
    #[serde(skip_serializing_if = "String::is_empty")]
    ext: String,
}
/// Datos de un proyecto para importarlo o exportarlo, sin el estado interno del tablero.
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Sheet {
    pub key: String,
    pub title: String,
    pub client: u64,
    pub assigned: String,
    pub tag: String,
    pub priority: usize,
    pub phase: usize,
    pub start: String,
    pub due: String,
    pub brief: String,
    pub tasks: Vec<(String, bool)>,
    pub minutes: u32,
    pub rate: i64,
    pub budget: i64,
    pub ext: String,
    pub archived: bool,
}
pub const PRIORITIES: [&str; 4] = PRIORITY;
impl Project {
    /// Proyecto independiente creado por una importación, con su primera línea de historial.
    pub fn imported(d: Sheet, line: String) -> Self {
        Project {
            phase: d.phase,
            due: d.due,
            title: d.title,
            tasks: d.tasks,
            log: vec![line],
            client: d.client,
            assigned: d.assigned,
            tag: d.tag,
            priority: d.priority,
            start: d.start,
            brief: d.brief,
            minutes: d.minutes,
            rate: d.rate,
            budget: d.budget,
            ext: d.ext,
            archived: d.archived,
            ..Default::default()
        }
    }
    pub fn sheet(&self, key: &str) -> Sheet {
        Sheet {
            key: key.into(),
            title: self.title.clone(),
            client: self.client,
            assigned: self.assigned.clone(),
            tag: self.tag.clone(),
            priority: self.priority,
            phase: self.phase,
            start: self.start.clone(),
            due: self.due.clone(),
            brief: self.brief.clone(),
            tasks: self.tasks.clone(),
            minutes: self.minutes,
            rate: self.rate,
            budget: self.budget,
            ext: self.ext.clone(),
            archived: self.archived,
        }
    }
}
/// Proyectos que puede ver quien hace la petición, con el título y el cliente resueltos.
pub fn visible(s: &Settings, cs: &[Contact]) -> Vec<(Sheet, String, Option<String>)> {
    let empty = Project::default();
    items(s, cs, &empty)
        .into_iter()
        .map(|r| {
            let mut sheet = r.p.sheet(r.key);
            sheet.title = r.title.to_owned();
            if let Some(c) = r.client {
                sheet.client = c.id;
                sheet.assigned = c.assigned.clone();
            }
            (
                sheet,
                r.customer().to_owned(),
                r.quote.map(|(_, q)| q.number.clone()),
            )
        })
        .collect()
}
/// Proyectos que la persona puede exportar. Aquellos cuyos importes no ve van sin horas ni costes.
pub fn exportable(s: &Settings, cs: &[Contact]) -> Vec<(Sheet, String, Option<String>)> {
    let empty = Project::default();
    let keys: BTreeMap<String, bool> = items(s, cs, &empty)
        .iter()
        .filter(|r| r.reach(perms::A::Exportar))
        .map(|r| (r.key.to_owned(), r.reach(perms::A::Importes)))
        .collect();
    let mut list = visible(s, cs);
    list.retain_mut(|(sheet, _, _)| {
        let priced = keys.get(&sheet.key);
        if priced == Some(&false) {
            (sheet.minutes, sheet.rate, sheet.budget) = (0, 0, 0)
        }
        priced.is_some()
    });
    list
}
pub fn column_names(s: &Settings) -> Vec<String> {
    columns(s)
}
struct Item<'a> {
    key: &'a str,
    title: &'a str,
    client: Option<&'a Contact>,
    quote: Option<(usize, &'a Quote)>,
    p: &'a Project,
}
impl Item<'_> {
    /// Responsable: quien tenga asignado el proyecto o, si nadie, quien lleve al cliente.
    fn person(&self) -> &str {
        if self.p.assigned.is_empty() {
            self.client.map_or("", |c| &c.assigned)
        } else {
            &self.p.assigned
        }
    }
    /// ¿Alcanza el permiso de proyectos a este? Vale por su responsable o por el del cliente.
    fn reach(&self, a: perms::A) -> bool {
        reaches(a, self.p, self.client)
    }
    fn customer(&self) -> &str {
        self.client.map_or("Interno", |c| {
            if c.company.is_empty() {
                &c.name
            } else {
                &c.company
            }
        })
    }
    fn late(&self, today: &str) -> bool {
        self.p.phase != 3 && !self.p.due.is_empty() && self.p.due.as_str() < today
    }
}
pub fn reaches(a: perms::A, p: &Project, client: Option<&Contact>) -> bool {
    let m = perms::M::Proyectos;
    (!p.assigned.is_empty() && team::reach(m, a, &p.assigned, &[]))
        || match client {
            Some(c) => team::reach(m, a, &c.assigned, &c.shared),
            None => p.assigned.is_empty() && team::reach(m, a, "", &[]),
        }
}
/// ¿Puede la persona abrir el proyecto de este presupuesto aceptado?
pub fn opens(s: &Settings, c: &Contact, q: &Quote) -> bool {
    let empty = Project::default();
    reaches(
        perms::A::Ver,
        s.projects.get(&q.number).unwrap_or(&empty),
        Some(c),
    )
}
/// Pasa a otra persona los proyectos asignados directamente a alguien.
pub fn reassign(db: &Database, from: &str, to: &str) -> Res<usize> {
    if from.is_empty() {
        return Ok(0);
    }
    let mut s = read(db)?;
    let dest = if to.is_empty() {
        "Sin asignar".to_owned()
    } else {
        org::name_of(to)
    };
    let line = format!("{} · {} · Responsable · {dest}", stamp(), team::actor());
    let mut n = 0;
    for p in s.projects.values_mut().filter(|p| p.assigned == from) {
        p.assigned = to.to_owned();
        p.log.push(line.clone());
        n += 1;
    }
    if n > 0 {
        save(db, &s)?
    }
    Ok(n)
}
/// Proyectos asignados directamente a cada persona.
pub fn assigned(db: &Database) -> Vec<(String, usize)> {
    let mut out: BTreeMap<String, usize> = BTreeMap::new();
    for p in read(db).map(|s| s.projects).unwrap_or_default().values() {
        if !p.assigned.is_empty() && !p.archived {
            *out.entry(p.assigned.clone()).or_default() += 1
        }
    }
    out.into_iter().collect()
}
/// Las fichas que hacen falta para un solo proyecto: la de su presupuesto y la de su cliente. Como en
/// `pool`, la visibilidad la decide el permiso del proyecto.
fn cards_near(db: &Database, s: &Settings, key: &str, client: u64) -> Res<Vec<Contact>> {
    let own = s.projects.get(key).map_or(0, |p| p.client);
    crate::directory::cards_near(db, key, &[own, client])
}
/// Todas las fichas, para resolver el cliente de cada proyecto. La visibilidad de
/// un proyecto la decide su propio permiso, no el de contactos.
pub fn pool(db: &Database) -> Res<Vec<Contact>> {
    stored_contacts(db)
}
fn items<'a>(s: &'a Settings, cs: &'a [Contact], empty: &'a Project) -> Vec<Item<'a>> {
    let mut list = vec![];
    for c in cs.iter().filter(|c| !c.erased) {
        for (i, q) in c
            .quotes
            .iter()
            .enumerate()
            .filter(|(_, q)| q.status == QuoteStatus::Accepted)
        {
            let p = s.projects.get(&q.number).unwrap_or(empty);
            if !reaches(perms::A::Ver, p, Some(c)) {
                continue;
            }
            list.push(Item {
                key: &q.number,
                title: if p.title.is_empty() {
                    &q.item
                } else {
                    &p.title
                },
                client: Some(c),
                quote: Some((i, q)),
                p,
            })
        }
    }
    for (k, p) in &s.projects {
        if !k.starts_with("K-") {
            continue;
        }
        let client = cs.iter().find(|c| c.id == p.client);
        if p.client != 0 && client.is_none() {
            continue;
        }
        if !reaches(perms::A::Ver, p, client) {
            continue;
        }
        list.push(Item {
            key: k,
            title: &p.title,
            client,
            quote: None,
            p,
        });
    }
    list.sort_by_key(|r| {
        (
            r.p.phase == 3,
            std::cmp::Reverse([1, 0, 2, 3].get(r.p.priority).copied()),
            r.p.due.is_empty(),
            &r.p.due,
            r.key,
        )
    });
    list
}
/// Proyectos sin terminar y, de ellos, los que han superado su fecha de entrega.
pub fn overview(s: &Settings, cs: &[Contact], today: &str) -> (usize, usize) {
    let empty = Project::default();
    let rows = items(s, cs, &empty);
    let open = rows.iter().filter(|r| r.p.phase != 3 && !r.p.archived);
    (open.clone().count(), open.filter(|r| r.late(today)).count())
}
fn columns(s: &Settings) -> Vec<String> {
    if s.columns.is_empty() {
        ["Pendiente", "En curso", "Revisión", "Hecho"]
            .map(String::from)
            .to_vec()
    } else {
        s.columns.clone()
    }
}
fn order(n: usize) -> impl Iterator<Item = usize> {
    (0..3).chain(4..n).chain(std::iter::once(3))
}
fn stamp() -> String {
    chrono::Local::now().format("%d/%m/%Y %H:%M").to_string()
}
#[cfg(test)]
mod tests;
