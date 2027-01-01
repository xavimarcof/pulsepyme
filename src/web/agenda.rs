//! La agenda: los seguimientos pendientes de las fichas que alcanza la persona, por fecha y por
//! páginas.
use super::*;
use perms::{A, M};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Sections {
    pub g: usize,
    pub p: usize,
    /// Lo que se busca.
    pub q: String,
    /// La clave de algo que se quiere ver, esté en la página que esté.
    pub ver: String,
}
impl Sections {
    /// Qué filas de un grupo se enseñan (desde cuál y cuántas) y los enlaces a las demás.
    pub fn window(&self, group: usize, total: usize, base: &str) -> (usize, usize, String) {
        self.window_at(group, total, base, "", None)
    }
    /// Lo mismo, con otros filtros que conservar en los enlaces (ya preparados y empezando por «&amp;») y
    /// el sitio de lo que se quiere ver, si está en este grupo.
    pub fn window_at(
        &self,
        group: usize,
        total: usize,
        base: &str,
        keep: &str,
        at: Option<usize>,
    ) -> (usize, usize, String) {
        const N: usize = 60;
        let pages = total.div_ceil(N).max(1);
        let current = match at {
            Some(at) => at / N + 1,
            None if self.g == group => self.p.clamp(1, pages),
            None => 1,
        };
        let mut nav = String::new();
        let q = ui::asked(&self.q);
        let link = |page: usize, label: &str| {
            format!(
                "<a class=btn href='/crm/{base}?g={group}&amp;p={page}{keep}{q}#grupo-{group}'>{label}</a>"
            )
        };
        if pages > 1 {
            nav.push_str("<div class=toolbar>");
            if current > 1 {
                nav += &link(current - 1, "Anterior")
            }
            nav += &format!("<small>Página {current} de {pages}</small>");
            if current < pages {
                nav += &link(current + 1, "Siguiente")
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
        &format!(
            "{}{}",
            import::links("", "tareas"),
            if creates() {
                format!(
                    "<a class='btn primary' href='/crm/agenda/nueva'>{}Nueva actividad</a>",
                    ui::icon("plus")
                )
            } else {
                String::new()
            }
        ),
    );
    s += &format!(
        "<p class=links><a class=link href='{}'>Verla en tu calendario</a></p>",
        calendario::HERE
    );
    s += &calendario::google::loose(&db, &cs);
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
                    "Apunta aquí una llamada, una reunión o cualquier cosa pendiente con un contacto.",
                    "",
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
/// ¿Puede la persona apuntar algo en la agenda de alguna ficha?
fn creates() -> bool {
    team::can(M::Seguimientos, A::Crear) && !team::preview()
}
/// Las fichas que caben en una lista para elegir a alguien. Si hay más, se busca antes.
pub const CHOICES: usize = 200;

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Whom {
    q: String,
}
/// Apuntar algo sin pasar por la ficha: con quién, qué y cuándo.
pub async fn appoint(
    State(db): State<Db>,
    Query(w): Query<Whom>,
) -> Result<Html<String>, StatusCode> {
    let cs = directory::visible(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut all: Vec<_> = cs
        .iter()
        .filter(|r| {
            r.stage != Stage::Archived
                && team::reach(M::Seguimientos, A::Crear, &r.assigned, &r.shared)
        })
        .collect();
    let crowd = all.len() > CHOICES;
    let q = search::Query::new(&w.q);
    if !q.is_empty() {
        all.retain(|r| r.found(&q))
    }
    all.sort_by_cached_key(|r| search::fold(&r.name));
    Ok(Html(page(&format!(
        "{}{}{}",
        ui::back("/crm/agenda", "Agenda"),
        ui::header(
            "",
            "Nueva actividad",
            "Una llamada, una reunión o algo que no quieres olvidar.",
            ""
        ),
        form(&all, crowd, &w.q)
    ))))
}
/// Las opciones para elegir a una persona de una lista y, si no caben todas, el aviso de que se busque.
pub fn people(rows: &[&Arc<directory::Row>]) -> (String, String) {
    let one = |r: &&Arc<directory::Row>| {
        let company = if r.company.is_empty() || r.company == r.name {
            String::new()
        } else {
            format!(" · {}", esc(&r.company))
        };
        format!("<option value={}>{}{company}</option>", r.id, esc(&r.name))
    };
    let options = rows.iter().take(CHOICES).map(one).collect();
    let rest = if rows.len() > CHOICES {
        format!(
            "<small class=wide>Salen {CHOICES} de {}. Si no está, búscalo arriba.</small>",
            import::wizard::thousands(rows.len())
        )
    } else {
        String::new()
    };
    (options, rest)
}
fn form(rows: &[&Arc<directory::Row>], crowd: bool, q: &str) -> String {
    let mut s = String::new();
    if crowd || !q.trim().is_empty() {
        s += &ui::finder(
            "/crm/agenda/nueva",
            ("", ""),
            "Buscar con quién",
            "Nombre, empresa o teléfono",
            q,
        )
    }
    if rows.is_empty() {
        return s
            + "<article>"
            + &if q.trim().is_empty() {
                ui::empty(
                    "users",
                    "Todavía no hay contactos",
                    "Las actividades se apuntan con alguien: da de alta el primero.",
                    "<a class=btn href='/crm/contactos'>Ir a contactos</a>",
                )
            } else {
                ui::empty(
                    "search",
                    "Sin coincidencias",
                    "Ningún contacto coincide con la búsqueda. Los archivados no salen aquí.",
                    "<a class=btn href='/crm/agenda/nueva'>Ver todos</a>",
                )
            }
            + "</article>";
    }
    let (options, rest) = people(rows);
    // Si la búsqueda deja a una sola persona, ya está elegida.
    let choose = if rows.len() == 1 {
        ""
    } else {
        "<option value=''>Elige con quién…</option>"
    };
    s + &format!(
        "<article><form method=post action=/crm/guardar><input type=hidden name=op value={}><label class=wide>Con quién<select name=id required>{choose}{options}</select></label>{rest}<label class=wide>Qué hay que hacer<input name=text required maxlength=1000></label>{}<button class=primary>Programar</button></form></article>",
        Op::Task,
        activities::fields(None)
    )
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
            "{}<input type=hidden name=reference value='{}'><button class=sm name=index value={i}>{}Completar</button></form>",
            start(c.id, Op::Done),
            esc(&t.uid),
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
