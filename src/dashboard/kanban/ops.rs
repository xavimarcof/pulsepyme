//! Cambios en los proyectos. Todos pasan por `apply`: comprueba el permiso sobre el proyecto
//! concreto y su revisión, aplica la operación, la anota en su historial y lo guarda junto.
use super::*;
use crate::states::choices;
use perms::{A, M};

choices! {
    /// Lo que se puede hacer con un proyecto y con su tablero.
    pub enum ProjectOp {
        /// Sin operación: cambia la columna y la entrega y, si la trae, añade o marca una tarea.
        Plan = "",
        Create = "create",
        Edit = "edit",
        Archive = "archive",
        Restore = "restore",
        Move = "move",
        /// Añadir una tarea, completarla o reabrirla.
        Task = "task",
        Comment = "comment",
        Time = "time",
        Cost = "cost",
        Link = "link",
        Unlink = "unlink",
        /// Cambiar los nombres de las columnas del tablero.
        Columns = "columns",
    }
}
impl ProjectOp {
    /// Lo que se entiende si el formulario no dice la operación.
    fn missing() -> Self {
        ProjectOp::Plan
    }
    /// Las tareas tienen su propio permiso. El plan también puede traer una.
    fn on_tasks(self) -> bool {
        matches!(self, ProjectOp::Plan | ProjectOp::Task)
    }
    /// Permiso de proyectos que exige la operación, sea cual sea el proyecto.
    fn need(self) -> A {
        match self {
            ProjectOp::Create => A::Crear,
            ProjectOp::Archive => A::Archivar,
            ProjectOp::Restore => A::Restaurar,
            _ => A::Editar,
        }
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Edit {
    #[serde(default = "ProjectOp::missing")]
    pub(super) op: ProjectOp,
    pub(super) key: String,
    pub(super) rev: usize,
    pub(super) phase: usize,
    pub(super) due: String,
    pub(super) start: String,
    pub(super) task: String,
    pub(super) toggle: Option<usize>,
    pub(super) parent: String,
    pub(super) title: String,
    pub(super) client: u64,
    pub(super) assigned: String,
    pub(super) priority: usize,
    pub(super) tag: String,
    pub(super) brief: String,
    pub(super) text: String,
    pub(super) minutes: u32,
    pub(super) rate: String,
    pub(super) budget: String,
    pub(super) url: String,
    pub(super) remove: usize,
    pub(super) labels: String,
    pub(super) back: String,
}
pub(super) fn valid(text: &str, max: usize) -> bool {
    text.chars().count() <= max && !text.chars().any(char::is_control)
}
fn date(v: &str) -> bool {
    v.is_empty() || NaiveDate::parse_from_str(v, "%Y-%m-%d").is_ok_and(|d| d.to_string() == v)
}
pub(super) fn apply(db: &Database, f: Edit) -> ResultK<String> {
    if team::preview() {
        return Err(Refusal::Denied);
    }
    let mut s = read(db).map_err(|_| Refusal::Failed)?;
    if f.op == ProjectOp::Columns {
        return rename_columns(db, s, &f);
    }
    authorize(&f)?;
    let cs = cards_near(db, &s, &f.key, f.client).map_err(|_| Refusal::Failed)?;
    let key = target(&s, &cs, &f)?;
    let cols = columns(&s);
    let p = s.projects.entry(key.clone()).or_default();
    if f.op == ProjectOp::Create {
        p.client = f.client;
        // Quien no puede crear proyectos para toda la empresa se queda como responsable del que crea.
        if team::scope(M::Proyectos, A::Crear) != perms::ALL {
            p.assigned = team::login()
        }
    }
    // El de un presupuesto aceptado es del cliente que lo lleva dentro.
    let client = cs
        .iter()
        .find(|c| c.id == p.client || c.quotes.iter().any(|q| q.number == key));
    let assigns = !team::agent() && reaches(A::Asignar, p, client);
    if p.log.len() != f.rev || p.archived && f.op != ProjectOp::Restore {
        return Err(Refusal::Conflict);
    }
    let msg = run(p, &f, &cols, assigns)?;
    // Un proyecto no se da por terminado con tareas pendientes.
    if p.phase == 3 && p.tasks.iter().any(|t| !t.1) {
        return Err(Refusal::Conflict);
    }
    p.log
        .push(format!("{} · {} · {msg}", stamp(), team::actor()));
    save(db, &s).map_err(|_| Refusal::Failed)?;
    Ok(if f.op == ProjectOp::Archive {
        BASE.into()
    } else if f.back == "card" || f.op == ProjectOp::Create {
        format!("{BASE}?open={key}")
    } else {
        {
            let key = web::urlencode(&key);
            format!("{BASE}?ver={key}#{key}")
        }
    })
}
fn rename_columns(db: &Database, mut s: Settings, f: &Edit) -> ResultK<String> {
    if !team::can(M::Tablero, A::Configurar) || team::agent() {
        return Err(Refusal::Denied);
    }
    let names: Vec<_> = f
        .labels
        .lines()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(String::from)
        .collect();
    if !(4..=7).contains(&names.len())
        || names
            .iter()
            .enumerate()
            .any(|(i, n)| !valid(n, 28) || names[..i].iter().any(|t| t.eq_ignore_ascii_case(n)))
        || s.projects.values().any(|p| p.phase >= names.len())
    {
        return Err(Refusal::Invalid);
    }
    s.columns = names;
    s.record("Columnas del tablero actualizadas".into());
    save(db, &s).map_err(|_| Refusal::Failed)?;
    Ok(BASE.into())
}
impl Edit {
    /// Sin operación y sin marcar una tarea, cambia también la columna y la entrega del proyecto.
    fn plans(&self) -> bool {
        self.op == ProjectOp::Plan && self.toggle.is_none()
    }
}
fn authorize(f: &Edit) -> ResultK<()> {
    let allowed = if !f.op.on_tasks() {
        team::can(M::Proyectos, f.op.need())
            && (f.op != ProjectOp::Cost || team::can(M::Proyectos, A::Importes))
    } else if f.toggle.is_some() {
        team::can(M::Tareas, A::Editar)
    } else {
        let adds = !f.plans() || !f.task.trim().is_empty();
        (!f.plans() || team::can(M::Proyectos, A::Editar))
            && (!adds || team::can(M::Tareas, A::Crear))
    };
    if allowed {
        Ok(())
    } else {
        Err(Refusal::Denied)
    }
}
/// Clave del proyecto que se cambia, si la persona llega a él, o la de uno nuevo.
fn target(s: &Settings, cs: &[Contact], f: &Edit) -> ResultK<String> {
    if f.op == ProjectOp::Create {
        if f.client != 0 && !cs.iter().any(|c| c.id == f.client && team::sees(c)) {
            return Err(Refusal::Denied);
        }
        let mut buf = [0; 8];
        getrandom::getrandom(&mut buf).map_err(|_| Refusal::Failed)?;
        return Ok(format!("K-{:016x}", u64::from_be_bytes(buf)));
    }
    // Las tareas tienen su propio permiso, sin alcance: llega hasta donde llega a editar proyectos.
    let reach = if f.op.on_tasks() && !f.plans() {
        team::measure(M::Proyectos)
    } else {
        f.op.need()
    };
    if items(s, cs, &Project::default()).iter().any(|r| {
        r.key == f.key && r.reach(reach) && (f.op != ProjectOp::Cost || r.reach(A::Importes))
    }) {
        Ok(f.key.clone())
    } else {
        Err(Refusal::Denied)
    }
}
/// Aplica la operación y devuelve lo que se anota en el historial.
fn run(p: &mut Project, f: &Edit, cols: &[String], assigns: bool) -> ResultK<String> {
    let text = f.text.trim();
    Ok(match f.op {
        ProjectOp::Archive | ProjectOp::Restore => {
            p.archived = f.op == ProjectOp::Archive;
            if p.archived {
                "Archivado"
            } else {
                "Reactivado"
            }
            .into()
        }
        ProjectOp::Comment if valid(&f.text, 1000) && !text.is_empty() => {
            format!("Comentario · {text}")
        }
        ProjectOp::Time if (1..=1440).contains(&f.minutes) && valid(&f.text, 160) => {
            p.minutes = p.minutes.checked_add(f.minutes).ok_or(Refusal::Invalid)?;
            format!("+{} min · {}", f.minutes, f.text)
        }
        ProjectOp::Cost => {
            p.rate = cents(&f.rate).map_err(|_| Refusal::Invalid)?;
            p.budget = cents(&f.budget).map_err(|_| Refusal::Invalid)?;
            "Costes actualizados".into()
        }
        ProjectOp::Link
            if p.links.len() < 30
                && valid(&f.text, 100)
                && !text.is_empty()
                && web_link(&f.url) =>
        {
            p.links.push((f.text.clone(), f.url.clone()));
            format!("Enlace añadido · {}", f.text)
        }
        ProjectOp::Unlink if f.remove < p.links.len() => {
            format!("Enlace retirado · {}", p.links.remove(f.remove).0)
        }
        ProjectOp::Move => {
            if f.phase >= cols.len() {
                return Err(Refusal::Invalid);
            }
            p.phase = f.phase;
            format!("Movido a {}", cols[p.phase])
        }
        ProjectOp::Create | ProjectOp::Edit => sheet(p, f, cols, assigns)?,
        ProjectOp::Plan | ProjectOp::Task => match f.toggle {
            Some(i) => toggle(p, i)?,
            None => add_task(p, f, cols)?,
        },
        _ => return Err(Refusal::Invalid),
    })
}
/// Solo enlaces web cifrados, y sin credenciales a la vista.
fn web_link(url: &str) -> bool {
    valid(url, 1500)
        && url.starts_with("https://")
        && url.parse::<axum::http::Uri>().ok().is_some_and(|u| {
            u.host().is_some() && u.authority().is_some_and(|a| !a.as_str().contains('@'))
        })
}

// ── Datos del proyecto ──

/// Alta o edición: sustituye los datos de la ficha del proyecto.
fn sheet(p: &mut Project, f: &Edit, cols: &[String], assigns: bool) -> ResultK<String> {
    let create = f.op == ProjectOp::Create;
    // Uno que viene de un presupuesto no tiene nombre propio hasta que se le pone.
    let unnamed = !create && p.title.is_empty();
    if f.title.trim().is_empty() && !unnamed
        || !valid(&f.title, 140)
        || !valid(&f.tag, 32)
        || f.priority >= 4
        || contacts::letters(&f.brief) > 3000
        || f.phase >= cols.len()
        || !date(&f.start)
        || !date(&f.due)
        || !f.due.is_empty() && f.start > f.due
    {
        return Err(Refusal::Invalid);
    }
    owner(p, f, assigns)?;
    p.phase = f.phase;
    p.title = f.title.trim().into();
    p.priority = f.priority;
    p.tag = f.tag.trim().into();
    p.start = f.start.clone();
    p.due = f.due.clone();
    p.brief = f.brief.trim().into();
    Ok(format!(
        "{} · {} · {} · {}",
        if create { "Creado" } else { "Actualizado" },
        cols[p.phase],
        PRIORITY[p.priority],
        p.due
    ))
}
/// Quién lleva el proyecto. Sin nadie elegido, uno nuevo se queda como estaba, y también el de quien no
/// puede asignarlo, que no tiene ese campo en su formulario.
fn owner(p: &mut Project, f: &Edit, assigns: bool) -> ResultK<()> {
    let none = f.assigned.is_empty();
    if f.assigned == p.assigned || none && (f.op == ProjectOp::Create || !assigns) {
        return Ok(());
    }
    if !assigns {
        return Err(Refusal::Denied);
    }
    if !none
        && !org::assignable()
            .iter()
            .any(|(login, _)| *login == f.assigned)
    {
        return Err(Refusal::Invalid);
    }
    p.assigned = f.assigned.clone();
    Ok(())
}

// ── Tareas ──

/// Completa o reabre una tarea. La principal no se completa con subtareas pendientes, y
/// reabrir una subtarea reabre la principal.
fn toggle(p: &mut Project, i: usize) -> ResultK<String> {
    if p.parent
        .iter()
        .any(|(child, parent)| *parent == i && !p.tasks[*child].1)
    {
        return Err(Refusal::Conflict);
    }
    let t = p.tasks.get_mut(i).ok_or(Refusal::Invalid)?;
    t.1 = !t.1;
    let msg = format!("{} · {}", if t.1 { "Completada" } else { "Reabierta" }, t.0);
    if !t.1 {
        if p.phase == 3 {
            p.phase = 1
        }
        if let Some(parent) = p.parent.get(&i) {
            p.tasks[*parent].1 = false
        }
    }
    Ok(msg)
}
/// Añade una tarea y, con la operación vacía, cambia la columna y la entrega.
fn add_task(p: &mut Project, f: &Edit, cols: &[String]) -> ResultK<String> {
    if f.op == ProjectOp::Plan {
        if f.phase >= cols.len() || !date(&f.due) || !f.due.is_empty() && f.due < p.start {
            return Err(Refusal::Invalid);
        }
        p.phase = f.phase;
        p.due = f.due.clone();
    }
    if !valid(&f.task, 160) || f.op == ProjectOp::Task && f.task.trim().is_empty() {
        return Err(Refusal::Invalid);
    }
    if !f.task.trim().is_empty() {
        if !f.parent.is_empty() {
            let parent = f.parent.parse::<usize>().map_err(|_| Refusal::Invalid)?;
            if parent >= p.tasks.len() || p.parent.contains_key(&parent) {
                return Err(Refusal::Invalid);
            }
            p.tasks[parent].1 = false;
            p.parent.insert(p.tasks.len(), parent);
        }
        p.tasks.push((f.task.trim().into(), false));
    }
    Ok(format!("{} · {}", cols[p.phase], f.task))
}
