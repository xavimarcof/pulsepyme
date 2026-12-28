//! Centro de mando: lo que pide atención, las cifras y la actividad de la empresa.
//!
//! Cada bloque sale solo si el perfil puede ver ese módulo en toda la empresa: así un total o
//! un contador nunca delata datos que no le corresponden.
use super::{attention::Agenda, *};
use bots::Activity;
use dashboard::panel::{Mails, See, Totals, recent};
use dashboard::work::may_see_balances;

pub fn render(db: &Database, panel: &directory::Panel, hub: &bots::Hub) -> Res<String> {
    use perms::{A, M};
    if !team::can(M::Mando, A::Ver) {
        return Err("Acceso denegado".into());
    }
    let (cs, today) = (&panel.cards[..], panel.today.as_str());
    let see = See::current();
    let settings = see.settings(db)?;
    let priced: Vec<&Contact> = cs
        .iter()
        .filter(|c| see.quotes && team::on(M::Presupuestos, A::Ver, c))
        .collect();
    let totals = Totals::of(&settings, &priced, &see, today);
    let mails = Mails::recent(db, &see)?;
    let lost = mail::bounce::mine(db);
    let agenda = Agenda::of(&settings, panel, &see, &mails, &lost);

    let mut s = mail::cut_off(db)
        + &news(&lost)
        + &hero(&agenda, panel, &mails)
        + &indicators(&totals, &see);
    s += "<div class=grid><section>";
    s += &agenda.attention();
    s += &agenda.next();
    s += &six_months(&settings);
    if see.bill {
        s += &billing(
            priced
                .into_iter()
                .flat_map(|c| work::accepted(std::slice::from_ref(c))),
            &settings,
            today,
            None,
        );
    }
    s += "</section><section>";
    s += &summary(&settings, cs, &see, &totals, today);
    s += &ask(db);
    s += &machines(&see, hub, &mails);
    s += &activity(cs);
    s += "</section></div></div>";
    Ok(s)
}

// ── Cifras ──

fn indicator(link: &str, icon: &str, label: &str, value: &str, detail: &str) -> String {
    format!(
        "<a class=kpi href='{link}'><small>{}{label}</small>{}<span>{detail}</span></a>",
        ui::icon(icon),
        figure(value)
    )
}
/// La cifra grande de un indicador. Una larga se escribe más pequeña antes que en dos líneas.
fn figure(value: &str) -> String {
    let long = if value.chars().count() > 10 {
        " class=long"
    } else {
        ""
    };
    format!("<b{long}>{value}</b>")
}
fn quotes_count(n: usize, none: &str, what: &str) -> String {
    if n == 0 {
        return none.to_owned();
    }
    let (one, many) = (
        format!("presupuesto {what}"),
        format!("presupuestos {what}s"),
    );
    import::wizard::plural(n, &one, &many)
}
/// Lo facturado es de toda la empresa: además de los importes de esta pantalla, hay que ver los de
/// Facturación de toda ella.
fn shows_billed() -> bool {
    team::money_ok() && team::sums(perms::M::Facturacion)
}
/// Facturado este mes y su objetivo.
fn target(t: &Totals) -> String {
    let shown = shows_billed();
    let mut s = format!(
        "<div class='kpi lead' id=objetivo><small>Facturado en {} · IVA incluido {}</small>{}",
        web::month_name(),
        if team::can(perms::M::Mando, perms::A::Configurar) {
            "<a href='/crm/ajustes/objetivo'>Objetivo</a>"
        } else {
            ""
        },
        figure(&web::money_if(shown, t.billed))
    );
    if t.goal > 0 && !shown {
        // El avance diría lo facturado a quien sepa el objetivo.
        s += "<span>Objetivo · —</span>"
    } else if t.goal > 0 {
        let pct = (t.billed as i128) * 100 / (t.goal as i128);
        s += &format!(
            "<progress aria-label='Objetivo mensual' max='{}' value='{}'></progress><span>{} · {}</span>",
            t.goal,
            t.billed.clamp(0, t.goal),
            web::kept(format!("{pct} % de {}", money(t.goal))),
            web::kept(format!("faltan {}", money((t.goal - t.billed).max(0))))
        );
    } else {
        s += "<span>Aún no has fijado un objetivo para este mes.</span>"
    }
    s + "</div>"
}
fn indicators(t: &Totals, see: &See) -> String {
    let mut s = String::from("<div class=kpis>");
    if see.bill {
        s += &target(t)
    }
    if see.pay {
        let shown = may_see_balances();
        let detail = if t.open == 0 {
            "Sin facturas con saldo".to_owned()
        } else if t.late > 0 {
            format!(
                "{} · {}",
                import::wizard::plural(t.open, "factura", "facturas"),
                web::kept(format!("{} vencido", web::money_if(shown, t.late)))
            )
        } else {
            import::wizard::plural(t.open, "factura con saldo", "facturas con saldo")
        };
        s += &indicator(
            "/crm/cobros",
            "wallet",
            "Pendiente de cobro",
            &web::money_if(shown, t.receivable),
            &detail,
        );
    }
    if see.bill && see.quotes {
        s += &indicator(
            "#facturas",
            "receipt-euro",
            "Aceptado por facturar",
            &web::money_if(team::sums(perms::M::Facturacion), t.unbilled),
            &quotes_count(t.waiting, "Nada por facturar", "aceptado"),
        );
    }
    if see.quotes {
        s += &indicator(
            "/crm/documentos?stage=open",
            "hourglass",
            "En espera de aceptación",
            &web::money_if(team::sums(perms::M::Presupuestos), t.pipeline),
            &quotes_count(t.sent, "Sin presupuestos enviados", "enviado"),
        );
    }
    s + "</div>"
}
/// Facturación mensual: solo con dos o más meses con datos reales, y para quien puede ver lo facturado,
/// porque la altura de cada barra ya lo dice.
fn six_months(settings: &Settings) -> String {
    use chrono::Datelike;
    if !shows_billed() {
        return String::new();
    }
    let d = chrono::Local::now().date_naive();
    let this = d.year() * 12 + d.month0() as i32;
    let months: Vec<(&str, i64)> = (this - 5..=this)
        .map(|n| {
            let (year, month) = (n.div_euclid(12), n.rem_euclid(12));
            let key = format!("{year:04}-{:02}", month + 1);
            let total = settings.invoices.values().map(|i| i.month(&key)).sum();
            (&dates::MONTHS[month as usize][..3], total)
        })
        .collect();
    if months.iter().filter(|(_, v)| *v > 0).count() < 2 {
        return String::new();
    }
    let top = months.iter().map(|(_, v)| *v).max().unwrap_or(1).max(1);
    let mut s = String::from(
        "<article><div class=cardhead><h2>Facturación de los últimos 6 meses</h2><a href='/crm/cobros'>Detalle</a></div><div class=bars role=img aria-label='Facturación mensual con IVA'>",
    );
    for (label, v) in &months {
        s += &format!(
            "<div title='{}'><i style='height:{}%'></i><small>{label}</small></div>",
            money((*v).max(0)),
            ((*v).max(0) as i128 * 100 / top as i128).max(1)
        )
    }
    s + "</div></article>"
}

// ── Cabecera ──

/// Arriba del todo, los correos propios con problemas que la persona aún no ha abierto. Después siguen en
/// «Requiere atención».
fn news(lost: &[mail::bounce::News]) -> String {
    let fresh: Vec<_> = lost.iter().filter(|n| n.fresh).collect();
    let (url, text) = match fresh.as_slice() {
        [] => return String::new(),
        [one] => (one.url.as_str(), one.text.clone()),
        many => (
            "/crm/buzon/salida?e=problemas",
            format!("{} correos tuyos con problemas", many.len()),
        ),
    };
    format!(
        "<a class='reviewlink bad' href='{}'>{}<span>{}</span> →</a>",
        esc(url),
        ui::icon("mail-warning"),
        esc(&text)
    )
}
fn hero(agenda: &Agenda, panel: &directory::Panel, mails: &Mails) -> String {
    use perms::{A, M};
    let (hello, date) = web::greeting();
    let mut facts = vec![];
    if !agenda.urgent.is_empty() {
        let n = agenda.count();
        facts.push(format!(
            "<b>{n}</b> {}",
            if n == 1 {
                "asunto requiere atención"
            } else {
                "asuntos requieren atención"
            }
        ))
    }
    for (n, one, many) in [
        (panel.due, "seguimiento para hoy", "seguimientos para hoy"),
        (panel.overdue, "vencido", "vencidos"),
        (mails.today, "correo en 24 h", "correos en 24 h"),
    ] {
        if n > 0 {
            let what = import::wizard::noun(n, one, many);
            facts.push(format!("<b>{n}</b> {what}"))
        }
    }
    let button = |allowed: bool, class: &str, link: &str, icon: &str, label: &str| {
        if allowed {
            format!(
                "<a class={class} href='{link}'>{}{label}</a>",
                ui::icon(icon)
            )
        } else {
            String::new()
        }
    };
    format!(
        "<div class=command><div class=hero><div><small class=eyebrow>Centro de mando · {date}</small><h1>{hello}</h1><p>{}</p></div><div class=acts>{}{}{}</div></div>",
        if facts.is_empty() {
            "Todo al día. No hay asuntos pendientes.".to_owned()
        } else {
            facts.join(" · ")
        },
        button(
            team::can(M::Proyectos, A::Crear),
            "btn",
            "/crm/proyectos?open=new",
            "folder-kanban",
            "Nuevo proyecto"
        ),
        button(
            team::can(M::Asistente, A::Ver),
            "btn",
            "/crm/chat",
            "sparkles",
            "Asistente"
        ),
        button(
            team::can(M::Leads, A::Crear),
            "'btn primary'",
            "/crm?new=1",
            "plus",
            &nivel::say("Nuevo lead")
        ),
    )
}

// ── Columna lateral ──

fn summary(settings: &Settings, cs: &[Contact], see: &See, t: &Totals, today: &str) -> String {
    let count = |stage: Stage| cs.iter().filter(|c| c.stage == stage).count();
    let (leads, opps, clients) = (count(Stage::Lead), count(Stage::Deal), count(Stage::Client));
    let mut s = "<article id=resumen><div class=cardhead><h2>Resumen comercial</h2><a href='/crm/contactos'>Contactos</a></div>".to_owned();
    if leads + opps + clients > 0 {
        s += &format!(
            "<div class=funnel role=img aria-label='Contactos por fase'><i style='flex:{leads}'></i><i style='flex:{opps}'></i><i style='flex:{clients}'></i></div>"
        )
    }
    s += &format!(
        "<div class=legend><a href='/crm/contactos?stage=Lead'><b>{leads}</b> {}</a><a href='/crm/contactos?stage=Oportunidad'><b>{opps}</b> {}</a><a href='/crm/contactos?stage=Cliente'><b>{clients}</b> {}</a></div>",
        nivel::say(import::wizard::noun(leads, "lead", "leads")),
        import::wizard::noun(opps, "oportunidad", "oportunidades"),
        import::wizard::noun(clients, "cliente", "clientes")
    );
    if see.projects {
        let (active, behind) = kanban::overview(settings, cs, today);
        s += &format!(
            "<a class=row href='/crm/proyectos'><span>Proyectos activos</span><b>{active}{}</b></a>",
            if behind > 0 {
                format!(" · {behind} con retraso")
            } else {
                String::new()
            }
        )
    }
    if see.quotes {
        s += &format!(
            "<a class=row href='/crm/tablero'><span>Presupuestos enviados</span><b>{}</b></a>",
            t.sent
        )
    }
    if leads > 0 {
        s += &format!("<h3>{}</h3>", nivel::say("Últimos leads"))
    }
    for c in cs.iter().filter(|c| c.stage == Stage::Lead).take(3) {
        s += &format!(
            "<a class=row href='/crm/f/{}'><div><b>{}</b><small>{}</small></div>{}</a>",
            c.id,
            esc(&c.name),
            esc(if c.company.is_empty() {
                &c.email
            } else {
                &c.company
            }),
            ui::icon("chevron-right")
        )
    }
    s + "</article>"
}
fn ask(db: &Database) -> String {
    // Sin ninguna conectada no hay quien conteste: conectarla está en «Primeros pasos» y en el menú.
    if !team::can(perms::M::Asistente, perms::A::Ver) || !estreno::assisted() {
        return String::new();
    }
    let who = ia::answering(ia::Use::Assistant, dashboard::control::room(db));
    format!(
        "<article class='chat quick'><h2>{}Pregunta al asistente</h2><form class=ask method=post action='/crm/chat'><label class=wide><span class=sr>Mensaje</span><textarea name=q rows=2 required maxlength=2000 placeholder='¿Qué debería priorizar hoy?'></textarea></label><button aria-label='Preguntar'>{}</button></form><p role=status></p>{}</article><script>{}</script>",
        ui::icon("sparkles"),
        ui::icon("send"),
        who.map_or_else(crate::chat::no_provider, |k| format!(
            "<small>{} recibe la pregunta, el resumen comercial, el catálogo y el historial reciente del chat. <a href='/crm/chat'>Abrir conversación</a></small>",
            esc(ia::name_of(&k))
        )),
        chat::SCRIPT
    )
}
/// Agentes de IA y correo.
fn machines(see: &See, hub: &bots::Hub, mails: &Mails) -> String {
    // En sencillo no se enseña hasta que haya algo que contar.
    let idle = mails.list.is_empty() && (!see.bots || hub.pulse().is_empty());
    if (!see.bots && !see.mail) || (nivel::simple() && idle) {
        return String::new();
    }
    let mut s = format!(
        "<article class=attn><header><h2>Agentes y correo</h2>{}</header>",
        if team::can(perms::M::Agentes, perms::A::Informes) {
            "<a href='/crm/equipo-ia'>Informes de IA</a>"
        } else {
            ""
        }
    );
    if see.bots {
        s += &agents(hub);
    }
    if see.mail && mails.list.is_empty() {
        s += "<div class=row><div><span>Correo</span><small>Sin correos en los últimos 30 días.</small></div></div>"
    }
    for m in &mails.list {
        // Lo que ha dicho la IA o, sin ella, la categoría que tenga.
        let what = match &m.review {
            Some(r) => r.what.text(),
            None if m.cat.unset() => "Correo",
            None => m.cat.label(),
        };
        s += &format!(
            "<a class=row href='/crm/buzon?m={}'>{}<div><span>{}</span><small>{} · {}</small></div>{}</a>",
            m.id,
            ui::icon("mail"),
            esc(m.from.label()),
            esc(what),
            dates::at(m.date),
            ui::icon("chevron-right")
        );
    }
    s + "</article>"
}
fn agents(hub: &bots::Hub) -> String {
    let agents = hub.pulse();
    if agents.is_empty() {
        return String::new();
    }
    let on = agents.iter().filter(|a| a.2 != Activity::Paused).count();
    let mut s = format!(
        "<a class=row href='/crm/agentes'>{}<div><span>Agentes</span><small>{} · {} en pausa</small></div>{}</a>",
        ui::icon("bot"),
        import::wizard::plural(on, "activo", "activos"),
        agents.len() - on,
        ui::icon("chevron-right")
    );
    for (id, name, state, detail) in agents
        .into_iter()
        .filter(|a| a.2 == Activity::Running || a.3.starts_with("Última"))
        .take(3)
    {
        s += &format!(
            "<a class='row ai' href='/crm/agentes#bot-{id}'>{}<div><span>{}</span><small>{}</small></div>{}</a>",
            ui::icon("bot"),
            esc(&name),
            esc(&detail),
            ui::badge(
                match state {
                    Activity::Active | Activity::Running => "ok",
                    Activity::Paused => "",
                },
                state.label()
            )
        );
    }
    s
}
fn activity(cs: &[Contact]) -> String {
    if !team::shows(perms::Field::Notas) {
        return String::new();
    }
    let feed = recent(cs, 6);
    if feed.is_empty() {
        return String::new();
    }
    let mut s =
        String::from("<article><div class=cardhead><h2>Actividad reciente</h2></div><ol class=tl>");
    for (at, c, who, event) in feed {
        s += &format!(
            "<li><span><a href='/crm/f/{}'>{}</a> · {}</span><small>{} · {}</small></li>",
            c.id,
            esc(&c.name),
            ui::told(event).0,
            dates::moment(at),
            esc(who)
        )
    }
    s + "</ol></article>"
}
#[cfg(test)]
mod tests {
    use super::*;
    use perms::{A, M};
    #[test]
    fn sin_importes_ni_la_grafica_ni_el_avance_dicen_lo_facturado() {
        let mes = |atras| {
            let hoy = chrono::Local::now().date_naive();
            (hoy - chrono::Months::new(atras))
                .format("%Y-%m")
                .to_string()
        };
        let mut s = Settings::default();
        for (n, total) in [(0, 40000), (1, 80000)] {
            let factura = format!(
                r#"{{"date":"{}-01","reference":"F{n}","total":{total},"payment":"Pendiente"}}"#,
                mes(n)
            );
            s.invoices
                .insert(format!("P-{n}"), serde_json::from_str(&factura).unwrap());
        }
        s.goals.insert(mes(0), 50000);
        let pinta = |importes: &[(M, u8)]| {
            let mut cells = perms::Cells::default();
            for m in [M::Mando, M::Facturacion, M::Cobros] {
                cells.set(m, A::Ver, perms::ALL)
            }
            for (m, scope) in importes {
                cells.set(*m, A::Importes, *scope)
            }
            let quien = team::Principal::User(std::sync::Arc::new(perms::Grant {
                login: "carla".into(),
                cells,
                ..Default::default()
            }));
            team::USER.sync_scope(quien, || {
                team::with_money(M::Mando, || {
                    let t = Totals::of(&s, &[], &See::current(), &format!("{}-15", mes(0)));
                    (six_months(&s), target(&t), indicators(&t, &See::current()))
                })
            })
        };
        let todos = [(M::Mando, perms::ALL), (M::Facturacion, perms::ALL)];
        let (grafica, avance, _) = pinta(&todos);
        assert!(grafica.contains("height:50%") && grafica.contains("height:100%"));
        assert!(avance.contains("value='40000'") && avance.contains("80 % de 500,00 €"));
        // Hacen falta los de esta pantalla y los de Facturación, y de toda la empresa.
        let suyos = [(M::Mando, perms::ALL), (M::Facturacion, perms::OWN)];
        for faltan in [&[][..], &todos[..1], &todos[1..], &suyos] {
            let (grafica, avance, cifras) = pinta(faltan);
            assert_eq!(grafica, "");
            for dato in ["progress", "%", "€", "40000", "50000"] {
                assert!(!avance.contains(dato), "{dato}: {avance}");
                assert!(!cifras.contains(dato), "{dato}: {cifras}");
            }
        }
        // Y con ellos, el pendiente de cobro sigue siendo de Cobros.
        let (_, _, cifras) = pinta(&todos);
        assert!(
            cifras.contains("400,00 €") && !cifras.contains("1.200,00"),
            "{cifras}"
        );
        assert!(cifras.contains("2 facturas con saldo"));
    }
}
