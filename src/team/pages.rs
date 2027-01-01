//! Responsable y compartir en la ficha, el tablero de fases y el informe comercial.
use super::*;
use web::{esc, page, start};

/// Como `can`, para manejadores: responde 403 si falta el permiso.
pub fn need(m: M, a: A) -> Result<(), StatusCode> {
    if can(m, a) {
        Ok(())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}
pub fn assign(c: &Contact) -> String {
    if !card(A::Asignar, c) {
        return String::new();
    }
    let mut opts = String::from("<option value=''>Sin asignar</option>");
    for (login, name) in org::assignable() {
        opts += &format!(
            "<option value='{}' {}>{}</option>",
            esc(&login),
            if login == c.assigned { "selected" } else { "" },
            esc(&name)
        )
    }
    format!(
        "{}<label>Responsable<select name=name>{opts}</select></label><button>Asignar</button></form>",
        start(c.id, Op::Assign)
    )
}
/// Compartir una ficha con personas concretas, además de su responsable.
pub fn share(c: &Contact) -> String {
    if !card(A::Asignar, c) {
        return String::new();
    }
    let mut s = String::from("<details><summary>Compartir con otras personas");
    if !c.shared.is_empty() {
        s += &format!(" · {}", c.shared.len())
    }
    s += "</summary>";
    for login in &c.shared {
        s += &format!(
            "<div class=row><span>{}</span>{}<input type=hidden name=name value='{}'><button class='sm ghost' name=status value=quitar>Dejar de compartir</button></form></div>",
            esc(&org::name_of(login)),
            start(c.id, Op::Share),
            esc(login)
        );
    }
    let mut opts = String::new();
    let mut grey = false;
    for (login, name, effect) in org::shareable() {
        if login == c.assigned || c.shared.contains(&login) || effect == org::Share::Already {
            continue;
        }
        if effect == org::Share::Own {
            grey = true;
            opts += &format!(
                "<option disabled>{} · su perfil solo ve sus propios registros</option>",
                esc(&name)
            )
        } else {
            opts += &format!("<option value='{}'>{}</option>", esc(&login), esc(&name))
        }
    }
    if !opts.is_empty() {
        s += &format!(
            "{}<label>Persona<select name=name required><option value=''>Elige…</option>{opts}</select></label><button>Compartir</button></form><small>La verá aunque no sea suya. No cambia el responsable ni lo que su perfil le permite hacer.{}</small>",
            start(c.id, Op::Share),
            if grey {
                " Para compartir con alguien que aparece en gris, su rol necesita el alcance «Suyos y compartidos» (Ajustes → Equipo y permisos → Roles)."
            } else {
                ""
            }
        );
    }
    s + "</details>"
}
pub async fn board(
    State(db): State<Db>,
    axum::extract::Query(view): axum::extract::Query<web::Sections>,
) -> Result<Html<String>, StatusCode> {
    let cs = directory::visible(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut s = ui::header(
        "Comercial",
        "Oportunidades",
        "Tablero comercial · Mueve cada contacto por las fases del embudo.",
        &format!(
            "{}{}",
            import::links("oportunidades", "oportunidades"),
            if can(M::Leads, A::Crear) && !preview() {
                format!(
                    "<a class='btn primary' href='/crm?new=1'>{}{}</a>",
                    ui::icon("plus"),
                    nivel::say("Nuevo lead")
                )
            } else {
                String::new()
            }
        ),
    ) + "<div class=board>";
    let amounts = money_some();
    for (group, stage) in Stage::ALL.iter().copied().enumerate() {
        let cards: Vec<_> = cs.iter().filter(|c| c.stage == stage).collect();
        s += &format!(
            "<section id=grupo-{group}><h2>{} · {}</h2>",
            nivel::say(stage.text()),
            cards.len()
        );
        if cards.is_empty() {
            s += "<p class=lane-empty>Sin contactos</p>"
        }
        let (skip, take, nav) = view.window(group, cards.len(), "tablero");
        s += &nav;
        for c in cards.into_iter().skip(skip).take(take) {
            let pending = if reach(M::Seguimientos, A::Ver, &c.assigned, &c.shared) {
                c.dates.len()
            } else {
                0
            };
            let pending = import::wizard::plural(pending, "pendiente", "pendientes");
            let open = if amounts && c.priced() { c.sent } else { 0 };
            let stages = cards::stages(stage, &c.assigned, &c.shared);
            if stages.is_empty() || preview() {
                s += &format!(
                    "<article><a href='/crm/f/{}'><b>{}</b></a><small>{}{}</small></article>",
                    c.id,
                    esc(&c.name),
                    if c.company.is_empty() {
                        String::new()
                    } else {
                        format!("{} · ", esc(&c.company))
                    },
                    pending
                );
                continue;
            }
            s += &format!(
                "<article><a href='/crm/f/{}'><b>{}</b></a><small>{}{}{}</small>{}<input type=hidden name=status value=board><select name=stage aria-label='Mover a'>",
                c.id,
                esc(&c.name),
                if c.company.is_empty() {
                    String::new()
                } else {
                    format!("{} · ", esc(&c.company))
                },
                pending,
                if open > 0 {
                    format!(" · {} en espera", web::kept(web::amount(open)))
                } else {
                    String::new()
                },
                start(c.id, Op::Stage)
            );
            s += &ui::choices(&stages, stage);
            s += "</select><button class=sm>Mover</button></form></article>";
        }
        s += "</section>";
    }
    Ok(Html(page(&(s + "</div>"))))
}
pub async fn report(
    State(db): State<Db>,
    axum::extract::Query(view): axum::extract::Query<web::Sections>,
) -> Result<Html<String>, StatusCode> {
    let people = directory::visible(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut cs = directory::quotes(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let quotes = can(M::Presupuestos, A::Ver);
    cs.retain(|c| on(M::Presupuestos, A::Ver, c));
    let mut m = metrics(&cs);
    for (key, stage) in [
        ("leads", Stage::Lead),
        ("oportunidades", Stage::Deal),
        ("clientes", Stage::Client),
    ] {
        m[key] = serde_json::json!(people.iter().filter(|c| c.stage == stage).count());
    }
    let today = chrono::Local::now().date_naive().to_string();
    m["tareas_hasta_hoy"] = serde_json::json!(
        people
            .iter()
            // Lo de un archivado no está en la agenda ni en el inicio.
            .filter(|c| c.stage != Stage::Archived)
            .filter(|c| reach(M::Seguimientos, A::Ver, &c.assigned, &c.shared))
            .map(|c| c.dates.partition_point(|d| d.0 <= today))
            .sum::<usize>()
    );
    let sum = |key: &str| web::money_if(sums(M::Presupuestos), m[key].as_i64().unwrap_or_default());
    let mut s = ui::header(
        "Finanzas",
        "Informe",
        &format!(
            "Acumulado al {} · IVA incluido",
            ui::date(m["fecha"].as_str().unwrap_or("—"))
        ),
        "",
    ) + &format!(
        "<div class=stats><div>Aceptado<strong>{}</strong></div><div>En espera<strong>{}</strong></div><div>Borradores<strong>{}</strong></div><div>Por atender hoy o antes<strong>{}</strong></div></div>",
        sum("aceptado_centimos"),
        sum("pendiente_centimos"),
        m["borradores"],
        m["tareas_hasta_hoy"]
    );
    if can(M::Informes, A::Informes) && scope(M::Facturacion, A::Ver) == perms::ALL {
        s += &with_money(M::Facturacion, || {
            work::summary(&dashboard::read(&db).unwrap_or_default(), &cs)
        });
    }
    if !quotes {
        return Ok(Html(page(&s)));
    }
    s += "<article><h2>Presupuestos por revisar</h2>";
    let open: Vec<_> = cs
        .iter()
        .flat_map(|c| c.quotes.iter().enumerate().map(move |(i, q)| (c, i, q)))
        .filter(|(_, _, q)| matches!(q.status, QuoteStatus::Draft | QuoteStatus::Sent))
        .collect();
    let at = ui::paged(view.p, open.len());
    let mut rows = String::new();
    for (c, i, q) in open
        .iter()
        .skip((at.0 - 1) * ui::PER_PAGE)
        .take(ui::PER_PAGE)
    {
        rows += &format!(
            "<a class=row href='/crm/p/{}/{i}'><div><span>{} · {}</span><small>{} · {}</small></div>{}<b class=num>{}</b></a>",
            c.id,
            esc(&c.name),
            q.number,
            ui::date(&q.date),
            esc(&q.item),
            ui::quote(q.status),
            web::money_if(on(M::Presupuestos, A::Importes, c), q.total)
        )
    }
    if rows.is_empty() {
        rows = ui::empty(
            "file-check-2",
            "Nada pendiente de revisar",
            "Los borradores y presupuestos enviados aparecerán aquí.",
            "",
        )
    }
    s += &rows;
    s += &ui::pager(
        "/crm/informe",
        "",
        at,
        &format!("{} presupuestos", import::wizard::thousands(open.len())),
    );
    Ok(Html(page(&(s + "</article>"))))
}
