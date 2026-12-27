//! La lista de contactos, con búsqueda, fases y páginas, y el alta de un lead.
use super::*;
use perms::{A, M};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Filter {
    pub(super) q: String,
    pub(super) new: u8,
    pub(super) stage: String,
    /// Página del listado de contactos (desde 1).
    pub(super) p: usize,
    /// Se viene de borrar uno.
    pub(super) borrado: u8,
}
/// Contactos por página en el listado.
const PER_PAGE: usize = 100;
pub(super) fn new_lead() -> String {
    format!(
        "{}{}<article>{}</article>",
        ui::back("/crm/contactos", "Contactos"),
        ui::header(
            "",
            &nivel::say("Nuevo lead"),
            "Registra los datos básicos. Después podrás preparar un presupuesto o programar un seguimiento.",
            ""
        ),
        card::contact(&Contact::default())
    )
}
pub async fn contacts(
    State(db): State<Db>,
    Query(f): Query<Filter>,
) -> Result<Html<String>, StatusCode> {
    let cs = directory::visible(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(directory::COUNTS.sync_scope(directory::counts(&cs), || Html(page(&directory(&cs, &f)))))
}
/// Lista de contactos con búsqueda y filtro por fase.
fn directory(cs: &directory::Rows, f: &Filter) -> String {
    let today = chrono::Local::now().date_naive().to_string();
    let mut s = ui::header(
        "Comercial",
        "Contactos",
        "",
        &format!(
            "{}{}",
            import::links("clientes", "clientes"),
            if creates() {
                format!(
                    "<a class='btn primary' href='/crm?new=1'>{}{}</a>",
                    ui::icon("plus"),
                    nivel::say("Nuevo lead")
                )
            } else {
                String::new()
            }
        ),
    );
    if f.borrado == 1 {
        s += &format!(
            "<div class='note ok' role=status>{}<div><p>Contacto borrado.</p></div></div>",
            ui::icon("check")
        )
    }
    s += &pending_emails(cs);
    s += &stages(cs, f);
    s += &toolbar(f);
    let (rows, put_away) = matching(cs, f);
    s += &archived(put_away, f);
    if rows.is_empty() {
        return s + &nobody(cs.is_empty());
    }
    s += "<div class=tblwrap><table><thead><tr><th>Contacto<th class=c-data>Datos<th>Fase<th>Próximo seguimiento<th class=n>Presupuestos abiertos</thead><tbody>";
    let total = rows.len();
    let pages = total.div_ceil(PER_PAGE).max(1);
    let current = f.p.clamp(1, pages);
    let shown = rows.into_iter().skip((current - 1) * PER_PAGE);
    for c in shown.take(PER_PAGE) {
        s += &row(c, &today)
    }
    s += "</tbody></table></div>";
    if pages > 1 {
        s += &pager(f, current, pages, total)
    }
    s
}
/// ¿Se le ofrece a la persona dar de alta un lead?
fn creates() -> bool {
    team::can(M::Leads, A::Crear) && !team::preview()
}
/// Correos propuestos que esperan al propietario.
fn pending_emails(cs: &directory::Rows) -> String {
    if !team::owner() || team::preview() {
        return String::new();
    }
    let pending: Vec<_> = cs.iter().filter(|c| c.pending).collect();
    if pending.is_empty() {
        return String::new();
    }
    let mut s = format!(
        "<article><details><summary>Correos por revisar ({})</summary><ul>",
        pending.len()
    );
    for c in pending.into_iter().rev().take(20) {
        s += &format!("<li><a href='/crm/f/{}'>{}</a></li>", c.id, esc(&c.name));
    }
    s + "</ul><small>Se muestran hasta 20 solicitudes, por orden de ficha.</small></details></article>"
}
/// Filtro de la dirección que deja solo una fase, si se ha elegido.
fn by_stage(stage: &str) -> String {
    if stage.is_empty() {
        String::new()
    } else {
        format!("?stage={}", esc(stage))
    }
}
/// Pestañas de las fases, con cuántas fichas hay en cada una.
fn stages(cs: &directory::Rows, f: &Filter) -> String {
    let mut s = String::from("<nav class=tabs aria-label='Fases'>");
    for (stage, label) in [
        ("", "Todos"),
        (Stage::Lead.text(), "Leads"),
        (Stage::Deal.text(), "Oportunidades"),
        (Stage::Client.text(), "Clientes"),
        (Stage::Archived.text(), "Archivados"),
    ] {
        s += &format!(
            "<a href='/crm/contactos{}'{}>{} <b>{}</b></a>",
            by_stage(stage),
            if f.stage == stage {
                " aria-current=page"
            } else {
                ""
            },
            nivel::say(label),
            cs.iter()
                .filter(|c| stage.is_empty() || c.stage.text() == stage)
                .count()
        );
    }
    s + "</nav>"
}
fn toolbar(f: &Filter) -> String {
    let hint = if directory::by_tax() {
        "Nombre, empresa, teléfono, correo o NIF"
    } else {
        "Nombre, empresa, teléfono o correo"
    };
    let stage = ("stage", f.stage.as_str());
    ui::finder("/crm/contactos", stage, "Buscar contacto", hint, &f.q)
}
/// Fichas de la fase elegida que casan con lo buscado y, si se busca en todas, cuántas archivadas se dejan
/// fuera: con quien ya no se trabaja no estorba, pero se dice que está.
fn matching<'a>(cs: &'a directory::Rows, f: &Filter) -> (Vec<&'a Arc<directory::Row>>, usize) {
    let q = search::Query::new(&f.q);
    let mut rows: Vec<_> = cs
        .iter()
        .filter(|c| (f.stage.is_empty() || c.stage.text() == f.stage) && c.found(&q))
        .collect();
    let all = rows.len();
    if f.stage.is_empty() && !q.is_empty() {
        rows.retain(|c| c.stage != Stage::Archived)
    }
    let put_away = all - rows.len();
    (rows, put_away)
}
/// El camino a las archivadas que también casan con lo buscado.
fn archived(n: usize, f: &Filter) -> String {
    if n == 0 {
        return String::new();
    }
    format!(
        "<p><a class=link href='/crm/contactos?stage={}{}'>{} →</a></p>",
        Stage::Archived,
        ui::asked(&f.q),
        if n == 1 {
            "Hay también un contacto archivado que coincide".to_owned()
        } else {
            format!("Hay también {n} contactos archivados que coinciden")
        }
    )
}
/// `none`: todavía no hay ninguna ficha, ni siquiera sin filtros.
fn nobody(none: bool) -> String {
    format!(
        "<article>{}</article>",
        if none {
            ui::empty(
                "users",
                "Aún no hay contactos",
                &nivel::say(
                    "Registra tu primer lead para preparar un presupuesto o programar una llamada.",
                ),
                if creates() {
                    "<a class='btn primary' href='/crm?new=1'>Crear ficha</a>"
                } else {
                    ""
                },
            )
        } else {
            ui::empty(
                "search",
                "Sin coincidencias",
                "Ningún contacto coincide con la búsqueda o la fase elegida.",
                "<a class=btn href='/crm/contactos'>Ver todos</a>",
            )
        }
    )
}
fn row(c: &directory::Row, today: &str) -> String {
    let next = team::reach(M::Seguimientos, A::Ver, &c.assigned, &c.shared)
        .then(|| c.dates.first().map(|d| d.0.as_str()))
        .flatten();
    let open = if c.priced() { c.open } else { 0 };
    let reach = |class: &str| {
        let line = |v: &str| format!("<small{class}>{}</small>", esc(v));
        line(&c.email) + &line(&c.phone)
    };
    format!(
        "<tr><td><a class=person href='/crm/f/{}'><span class=avatar aria-hidden=true>{}</span><span><b>{}</b><small>{}</small>{}</span></a><td class=c-data>{}<td data-l='Fase'>{}<td data-l='Seguimiento'>{}<td class=n data-l='Presupuestos abiertos'>{}",
        c.id,
        initial(&c.name),
        esc(&c.name),
        esc(&c.company),
        // Con poco ancho, el correo y el teléfono pasan debajo del nombre.
        reach(" class=fold-in"),
        reach(""),
        ui::stage(c.stage),
        next.map_or_else(
            || "<span class=muted>Sin programar</span>".to_owned(),
            |t| ui::badge(
                if t < today {
                    "danger"
                } else if t == today {
                    "warn"
                } else {
                    ""
                },
                &ui::relative(t, today)
            )
        ),
        if open > 0 {
            team::with_money_if(team::money_some(), || money(open))
        } else {
            "<span class=muted>—</span>".into()
        }
    )
}
fn pager(f: &Filter, current: usize, pages: usize, total: usize) -> String {
    let link = |page: usize, label: &str, on: bool| {
        if !on {
            return format!("<span class='btn ghost' aria-disabled=true>{label}</span>");
        }
        let mut query = format!("p={page}");
        if !f.stage.is_empty() {
            query += &format!("&amp;stage={}", esc(&f.stage))
        }
        query += &ui::asked(&f.q);
        format!("<a class=btn href='/crm/contactos?{query}'>{label}</a>")
    };
    format!(
        "<nav class=pager aria-label='Páginas'>{}<span>Página {current} de {pages} · {} contactos</span>{}</nav>",
        link(current - 1, "Anteriores", current > 1),
        import::wizard::thousands(total),
        link(current + 1, "Siguientes", current < pages),
    )
}
/// Codifica un texto para usarlo en un parámetro de URL.
pub fn urlencode(v: &str) -> String {
    v.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
