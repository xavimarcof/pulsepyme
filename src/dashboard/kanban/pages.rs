//! Las pantallas de los proyectos. Aquí, las entregas para el inicio de cada persona, los cambios
//! que llegan de los formularios y las piezas comunes.
use super::*;

mod board;
mod calendar;
pub(super) mod detail;
mod files;
pub use board::projects;
pub use files::{download, upload};

const BAD: StatusCode = StatusCode::BAD_REQUEST;
const DENY: StatusCode = StatusCode::FORBIDDEN;
const FAIL: StatusCode = StatusCode::INTERNAL_SERVER_ERROR;
type Answer<T> = Result<T, StatusCode>;
pub async fn change_project(State(db): State<Db>, Form(f): Form<ops::Edit>) -> Response {
    let (field, text) = f.doubt();
    match ops::apply(&db, f) {
        Ok(to) => Redirect::to(&to).into_response(),
        Err(Refusal::Invalid) => web::wrong(field, text).into_response(),
        Err(e) => StatusCode::from(e).into_response(),
    }
}
impl ops::Edit {
    /// Qué mirar si el cambio no vale, cuando el propio campo no lo dice.
    fn doubt(&self) -> (&'static str, &'static str) {
        match self.op {
            ops::ProjectOp::Columns => (
                "labels",
                "Escribe de cuatro a siete nombres distintos, uno por línea y de 28 letras como mucho. Una etapa con proyectos no se puede quitar",
            ),
            ops::ProjectOp::Link => (
                "url",
                "Escribe el enlace entero, empezando por https:// y sin usuario ni contraseña. Caben 30 por proyecto",
            ),
            _ if !self.due.is_empty() && self.start > self.due => {
                ("due", "La entrega no puede ser anterior al inicio")
            }
            _ => ("", "Falta algún dato o no se entiende. Repasa los campos"),
        }
    }
}
/// Próximas entregas de los proyectos que la persona puede ver, para su inicio.
pub fn brief(s: &Settings, cs: &[Contact], today: &str) -> String {
    let empty = Project::default();
    let mut rows: Vec<_> = items(s, cs, &empty)
        .into_iter()
        .filter(|r| r.p.phase != 3 && !r.p.archived)
        .collect();
    if rows.is_empty() {
        return ui::empty(
            "folder-kanban",
            "Sin proyectos en curso",
            "Aquí verás los proyectos que tengas asignados.",
            "",
        );
    }
    rows.sort_by_key(|r| (r.p.due.is_empty(), r.p.due.clone()));
    let cols = columns(s);
    rows.iter()
        .take(6)
        .map(|r| {
            let todo = r.p.tasks.iter().filter(|(_, done)| !done).count();
            format!(
                "<a class='row{}' href='/crm/proyectos?open={}'><div><b>{}</b><small>{} · {} · {}</small></div>{}</a>",
                if r.late(today) { " hot" } else { "" },
                esc(r.key),
                esc(r.title),
                esc(r.customer()),
                esc(cols.get(r.p.phase).map_or("", String::as_str)),
                import::wizard::plural(todo, "tarea pendiente", "tareas pendientes"),
                if r.p.due.is_empty() {
                    String::new()
                } else {
                    ui::badge(
                        if r.late(today) { "danger" } else { "" },
                        &ui::relative(&r.p.due, today),
                    )
                }
            )
        })
        .collect()
}
/// Barra con las tareas terminadas.
fn progress(p: &Project) -> String {
    let n = p.tasks.len();
    let done = p.tasks.iter().filter(|t| t.1).count();
    if n == 0 {
        return "<small>Sin tareas</small>".into();
    }
    format!(
        "<div class=kprogress><progress max={n} value={done} aria-label='Tareas terminadas'></progress><small>{done}/{n}</small></div>"
    )
}
/// Nombre de quien lleva el proyecto.
fn person(r: &Item) -> String {
    if r.person().is_empty() {
        "Sin asignar".into()
    } else {
        org::name_of(r.person())
    }
}
fn option(k: impl std::fmt::Display, v: &str, on: bool) -> String {
    format!(
        "<option value='{k}' {}>{}</option>",
        if on { "selected" } else { "" },
        esc(v)
    )
}
