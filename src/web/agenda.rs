//! La agenda: los seguimientos pendientes de las fichas que alcanza la persona, por fecha y por
//! páginas.
use super::*;
use perms::{A, M};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Sections {
    g: usize,
    p: usize,
    /// Lo que se busca en la agenda.
    q: String,
}
impl Sections {
    pub fn window(&self, group: usize, total: usize, base: &str) -> (usize, usize, String) {
        const N: usize = 60;
        let pages = total.div_ceil(N).max(1);
        let current = if self.g == group {
            self.p.clamp(1, pages)
        } else {
            1
        };
        let mut nav = String::new();
        let q = ui::asked(&self.q);
        if pages > 1 {
            nav.push_str("<div class=toolbar>");
            if current > 1 {
                nav += &format!(
                    "<a class=btn href='/crm/{base}?g={group}&amp;p={}{q}#grupo-{group}'>Anterior</a>",
                    current - 1
                );
            }
            nav += &format!("<small>Página {current} de {pages}</small>");
            if current < pages {
                nav += &format!(
                    "<a class=btn href='/crm/{base}?g={group}&amp;p={}{q}#grupo-{group}'>Siguiente</a>",
                    current + 1
                );
            }
            nav += "</div>";
        }
        ((current - 1) * N, N, nav)
    }
}
/// Agrupar referencias ligeras. Cargar solo las fichas visibles de cada página.
pub async fn agenda(
    State(db): State<Db>,
    Query(view): Query<Sections>,
) -> Result<Html<String>, StatusCode> {
    let cs = directory::visible(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let today = chrono::Local::now().date_naive().to_string();
    let week = (chrono::Local::now().date_naive() + chrono::Duration::days(7)).to_string();
    let mut tasks: Vec<_> = cs
        .iter()
        .filter(|r| {
            r.stage != Stage::Archived
                && team::reach(M::Seguimientos, A::Ver, &r.assigned, &r.shared)
        })
        .flat_map(|r| r.dates.iter().map(move |d| (r, d)))
        .collect();
    let none = tasks.is_empty();
    let q = search::Query::new(&view.q);
    if !q.is_empty() {
        // Por el texto del seguimiento o por su ficha: «llamar garcía».
        tasks.retain(|(r, d)| r.found_with(&q, &d.3))
    }
    tasks.sort_by(|a, b| (&a.1.0, &a.1.1).cmp(&(&b.1.0, &b.1.1)));
    let mut s = ui::header(
        "Principal",
        "Agenda",
        "Seguimientos pendientes de tus fichas, ordenados por fecha.",
        &import::links("", "tareas"),
    );
    if !none {
        s += &ui::finder(
            "/crm/agenda",
            ("", ""),
            "Buscar en la agenda",
            "Contacto o seguimiento",
            &view.q,
        )
    }
    if tasks.is_empty() {
        s += &format!(
            "<article>{}</article>",
            if none {
                ui::empty(
                    "calendar-check",
                    "Sin seguimientos pendientes",
                    "Programa una acción desde la ficha de un contacto para verla aquí.",
                    "<a class=btn href='/crm/contactos'>Ir a contactos</a>",
                )
            } else {
                ui::empty(
                    "search",
                    "Sin coincidencias",
                    "Ningún seguimiento pendiente coincide con la búsqueda.",
                    "<a class=btn href='/crm/agenda'>Ver todos</a>",
                )
            }
        );
        return Ok(Html(page(&s)));
    }
    for (title, tone, pick) in [
        ("Vencidos", "danger", 0),
        ("Hoy", "warn", 1),
        ("Próximos 7 días", "", 2),
        ("Más adelante", "", 3),
    ] {
        let group: Vec<_> = tasks
            .iter()
            .filter(|(_, t)| pick == when(&t.0, &today, &week))
            .collect();
        if group.is_empty() {
            continue;
        }
        s += &format!(
            "<article class=attn id=grupo-{pick}><header><h2>{title} {}</h2></header>",
            ui::badge(tone, &group.len().to_string())
        );
        let (skip, take, nav) = view.window(pick, group.len(), "agenda");
        s += &nav;
        for (r, entry) in group.into_iter().skip(skip).take(take) {
            s += &row(&db, r.id, entry.2, &today)?
        }
        s += "</article>";
    }
    Ok(Html(page(&s)))
}
/// Bloque de la agenda en el que cae una fecha: vencida, hoy, en siete días o después.
fn when(date: &str, today: &str, week: &str) -> usize {
    if date < today {
        0
    } else if date == today {
        1
    } else if date <= week {
        2
    } else {
        3
    }
}
/// Un seguimiento. Si la ficha ha cambiado mientras se pintaba la página, no se enseña a medias.
fn row(db: &Database, id: u64, i: usize, today: &str) -> Result<String, StatusCode> {
    let c = find_on(db, id, M::Seguimientos, A::Ver)?;
    let t = c
        .tasks
        .get(i)
        .filter(|t| t.pending())
        .ok_or(StatusCode::CONFLICT)?;
    let may = |a| team::on(M::Seguimientos, a, &c);
    let complete = if may(A::Editar) {
        format!(
            "{}<button class=sm name=index value={i}>{}Completar</button></form>",
            start(c.id, Op::Done),
            ui::icon("check")
        )
    } else {
        String::new()
    };
    Ok(format!(
        "<div class=row><div><span>{}</span><small><a href='/crm/f/{}'>{}</a> · {} · {}</small></div>{complete}</div>{}",
        esc(&t.text),
        c.id,
        esc(&c.name),
        esc(&t.when()),
        ui::relative(&t.date, today),
        activities::actions(c.id, i, t, may(A::Editar), may(A::Eliminar))
    ))
}
