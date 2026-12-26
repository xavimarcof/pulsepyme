//! Inicio de quien no tiene el centro de mando.
use super::*;
use perms::{A, M};

/// Inicio de quien no tiene el centro de mando: cada bloque aparece solo si su
/// perfil llega a ese módulo, y cada cifra cuenta solo lo que puede ver.
/// `pool` son todas las fichas guardadas: los proyectos se filtran con sus propias reglas y
/// todo lo demás con las fichas que la persona puede ver.
pub(super) fn panel(db: &Database, pool: Vec<Contact>) -> String {
    let see_projects = team::can(M::Proyectos, A::Ver);
    let (pool, cs) = if see_projects {
        let seen: Vec<Contact> = pool.iter().filter(|c| team::sees(c)).cloned().collect();
        (pool, seen)
    } else {
        let mut seen = pool;
        seen.retain(team::sees);
        (vec![], seen)
    };
    let cs = &cs[..];
    let today = chrono::Local::now().date_naive().to_string();
    let settings = dashboard::read(db).unwrap_or_default();
    let mut s = hello() + &mail::cut_off(db) + &lost(db) + &to_review(cs);
    let mut stats = by_stage(cs) + &awaiting(cs);
    if see_projects {
        let (open, late) = kanban::overview(&settings, &pool, &today);
        stats += &format!(
            "<a href='/crm/proyectos'>Proyectos en curso<strong>{open}</strong></a><a href='/crm/proyectos?filter=late'>Proyectos con retraso<strong>{late}</strong></a>"
        );
    }
    if team::scope(M::Facturacion, A::Ver) == perms::ALL {
        let waiting = dashboard::unpaid(&settings);
        stats += &format!(
            "<a href='/crm/cobros'>Facturas pendientes de cobro<strong>{waiting}</strong></a>"
        );
    }
    if !stats.is_empty() {
        s += &format!("<div class=stats>{stats}</div>");
    }
    let mut blocks = agenda(cs, &today) + &recent(cs);
    if see_projects {
        blocks += &format!(
            "<article><div class=cardhead><h2>Proyectos</h2><a href='/crm/proyectos'>Abrir</a></div>{}</article>",
            kanban::brief(&settings, &pool, &today)
        );
    }
    blocks += &shortcuts();
    if blocks.is_empty() {
        blocks = format!(
            "<article>{}</article>",
            ui::empty(
                "lock",
                "Tu perfil aún no tiene módulos",
                "Pide a quien administra el CRM que te asigne un rol con acceso a tu trabajo.",
                "<a class=btn href='/crm/cuenta'>Ver mi cuenta</a>"
            )
        );
    }
    s + "<div class=grid>" + &blocks + "</div>"
}
fn hello() -> String {
    let (hello, date) = greeting();
    let g = team::grant().unwrap_or_default();
    format!(
        "<div class=hero><div><small class=eyebrow>{} · {date}</small><h1>{hello}</h1></div><div class=acts>{}</div></div>",
        esc(&g.role_name),
        if team::can(M::Leads, A::Crear) && !team::preview() {
            format!(
                "<a class='btn primary' href='/crm?new=1'>{}{}</a>",
                ui::icon("plus"),
                nivel::say("Nuevo lead")
            )
        } else {
            String::new()
        }
    )
}

/// Correos de la persona que han rebotado o no han salido. Va lo primero: cree que sí.
fn lost(db: &Database) -> String {
    let list = mail::bounce::mine(db);
    if list.is_empty() {
        return String::new();
    }
    let rows: String = list
        .iter()
        .take(5)
        .map(|n| {
            format!(
                "<a class='row hot' href='{}'>{}<div><span>{}</span><small>{}</small></div>{}</a>",
                esc(&n.url),
                ui::icon("mail-warning"),
                esc(&n.text),
                esc(&n.context()),
                ui::icon("chevron-right")
            )
        })
        .collect();
    format!(
        "<article class=attn><header><h2>Correos con problemas {}</h2>{}</header>{rows}</article>",
        ui::badge("danger", &list.len().to_string()),
        if ui::allowed("/crm/buzon/salida") {
            "<a href='/crm/buzon/salida?e=problemas'>Ver todos</a>"
        } else {
            ""
        }
    )
}

// ── Cifras ──

/// Datos por aprobar que han propuesto los agentes.
fn to_review(cs: &[Contact]) -> String {
    if !team::can(M::Revision, A::Ver) {
        return String::new();
    }
    let n: usize = cs.iter().map(approvals::count).sum();
    if n == 0 {
        return String::new();
    }
    format!(
        "<a class=reviewlink href='/crm/revisar'>{}Por revisar · {n}</a>",
        ui::icon("clipboard-check")
    )
}
fn by_stage(cs: &[Contact]) -> String {
    let mut s = String::new();
    for (stage, label, m) in [
        (Stage::Lead, "Leads", M::Leads),
        (Stage::Deal, "Oportunidades", M::Contactos),
        (Stage::Client, "Clientes", M::Contactos),
    ] {
        if team::can(m, A::Ver) {
            s += &format!(
                "<a href='/crm/contactos?stage={stage}'>{}<strong>{}</strong></a>",
                nivel::say(label),
                cs.iter().filter(|c| c.stage == stage).count()
            )
        }
    }
    s
}
/// Cuántos presupuestos esperan respuesta. Sin importes: en esta dirección mandan los del centro de
/// mando, y quien llega aquí no lo tiene.
fn awaiting(cs: &[Contact]) -> String {
    if !team::can(M::Presupuestos, A::Ver) {
        return String::new();
    }
    let open = cs
        .iter()
        .filter(|c| team::on(M::Presupuestos, A::Ver, c))
        .flat_map(|c| &c.quotes)
        .filter(|q| q.status == QuoteStatus::Sent);
    format!(
        "<a href='/crm/documentos?stage=open'>Presupuestos enviados<strong>{}</strong></a>",
        open.count()
    )
}

// ── Bloques ──

fn agenda(cs: &[Contact], today: &str) -> String {
    if !team::can(M::Agenda, A::Ver) || !team::can(M::Seguimientos, A::Ver) {
        return String::new();
    }
    let mut s = String::from(
        "<article class=attn id=agenda><header><h2>Agenda</h2><a href='/crm/agenda'>Ver todo</a></header>",
    );
    let tasks = activities::open_tasks(cs);
    if tasks.is_empty() {
        s += &ui::empty(
            "calendar-check",
            "Sin seguimientos pendientes",
            "Programa una acción desde la ficha de un contacto.",
            "",
        )
    }
    for (c, _, t) in tasks.iter().take(8) {
        s += &task_row(c, t, today)
    }
    s + "</article>"
}
fn task_row(c: &Contact, t: &Task, today: &str) -> String {
    let (tone, glyph) = if t.date.as_str() < today {
        ("hot", "circle-alert")
    } else if t.date == today {
        ("soon", "clock")
    } else {
        ("", "calendar")
    };
    format!(
        "<a class='row {tone}' href='/crm/f/{}'>{}<div><span>{}</span><small>{} · {}</small></div>{}</a>",
        c.id,
        ui::icon(glyph),
        esc(&t.text),
        esc(&c.name),
        esc(&t.when()),
        ui::badge(
            match tone {
                "hot" => "danger",
                "soon" => "warn",
                _ => "",
            },
            &ui::relative(&t.date, today)
        )
    )
}
/// Últimas fichas de la persona.
fn recent(cs: &[Contact]) -> String {
    if !ui::allowed("/crm/contactos") {
        return String::new();
    }
    let mut s = String::from(
        "<article><div class=cardhead><h2>Contactos recientes</h2><a href='/crm/contactos'>Ver todos</a></div>",
    );
    if cs.is_empty() {
        s += &ui::empty(
            "users",
            "Aún no hay contactos",
            "Aquí aparecerán las fichas que tengas asignadas o compartidas.",
            "",
        )
    }
    for c in cs.iter().take(8) {
        s += &format!(
            "<a class=row href='/crm/f/{}'><div><b>{}</b><small>{}</small></div>{}</a>",
            c.id,
            esc(&c.name),
            esc(if c.company.is_empty() {
                &c.email
            } else {
                &c.company
            }),
            ui::stage(c.stage)
        );
    }
    s + "</article>"
}
/// Accesos al resto de módulos del perfil.
fn shortcuts() -> String {
    let mut links = String::new();
    for (href, label, glyph) in [
        ("/crm/cobros", "Facturación y cobros", "receipt-euro"),
        ("/crm/documentos", "Presupuestos", "file-text"),
        ("/crm/contratos", "Contratos", "file-pen-line"),
        (
            "/crm/catalogo",
            if team::can(M::Catalogo, A::Ver) {
                "Catálogo"
            } else {
                "Tarifas"
            },
            "tag",
        ),
        ("/crm/informe", "Informe", "chart-column"),
        ("/crm/buzon", "Bandeja", "inbox"),
        ("/crm/chat", "Asistente", "sparkles"),
        ("/crm/datos", "Importar y exportar", "database"),
        ("/crm/ajustes/equipo", "Equipo y permisos", "users-round"),
    ] {
        if ui::allowed(href) {
            links += &format!(
                "<a class=row href='{href}'><span>{}{label}</span>{}</a>",
                ui::icon(glyph),
                ui::icon("chevron-right")
            );
        }
    }
    if links.is_empty() {
        return links;
    }
    format!("<article><h2>Tu trabajo</h2>{links}</article>")
}
