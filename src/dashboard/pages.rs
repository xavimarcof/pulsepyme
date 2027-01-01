//! Entrada al centro de mando y su apartado de facturación: presupuestos aceptados y sus facturas.
//! El resto de las pantallas, una por archivo.
use super::*;
use ops::PanelOp;

pub(super) mod alerts;
mod attention;
pub(super) mod company;
pub(super) mod contracts;
pub(super) mod documents;
pub(super) mod fiscal;
mod panel;
pub(super) mod payments;
mod settings;
pub use panel::render;
pub use settings::{section, settings};

impl From<Refusal> for StatusCode {
    fn from(r: Refusal) -> Self {
        match r {
            Refusal::Denied => StatusCode::FORBIDDEN,
            Refusal::Missing => StatusCode::NOT_FOUND,
            Refusal::Invalid => StatusCode::BAD_REQUEST,
            Refusal::Conflict => StatusCode::CONFLICT,
            Refusal::Failed => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}
pub async fn page() -> Result<Redirect, StatusCode> {
    if !team::can(perms::M::Mando, perms::A::Ver) {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(Redirect::to("/crm"))
}
pub async fn update(State(db): State<Db>, Form(a): Form<ops::Edit>) -> Response {
    match ops::apply(&db, a) {
        Ok(anchor) if anchor != "facturas" => {
            Redirect::to(&format!("/crm/ajustes/{anchor}")).into_response()
        }
        Ok(anchor) => Redirect::to(&format!("/crm#{anchor}")).into_response(),
        // La falta de permiso responde 403; el resto, 400.
        Err(e) if e == DENIED => StatusCode::FORBIDDEN.into_response(),
        Err(e) => {
            let field = if e.contains("vencimiento") {
                "due"
            } else if e.contains("fecha") {
                "date"
            } else {
                "value"
            };
            web::wrong(field, &e).into_response()
        }
    }
}
const FORM: &str = "<form method=post action='/crm/mando'>";
/// Los que se enseñan en Inicio. Los demás están en Facturación y cobros.
const SOME: usize = 20;
/// Presupuestos aceptados, cada uno con su factura o por facturar y con los formularios que puede usar la
/// persona, empezando por los que piden algo. Con `todo`, por páginas y solo aquellos en los que tiene algo
/// que hacer y que casan con lo buscado; vacío si no hay ninguno.
fn billing<'a>(
    accepted: impl Iterator<Item = (&'a Contact, usize, &'a Quote)>,
    settings: &Settings,
    today: &str,
    todo: Option<(&search::Query, &web::Sections)>,
) -> String {
    let mut html="<article id=facturas><h2>Facturación</h2><p>Prepara los datos fiscales de cada presupuesto aceptado y registra la factura tras emitirla.</p><p><a class=link href='/crm/cobros'>Borradores PDF y movimientos →</a></p>".to_owned();
    let invoice = |q: &Quote| settings.invoices.get(&q.number);
    let mut rows: Vec<_> = accepted
        .filter(|(c, _, q)| {
            todo.is_none_or(|(find, _)| {
                work::finds(find, c, q, invoice(q)) && actionable(settings, c, q)
            })
        })
        .collect();
    rows.sort_by_key(|(_, _, q)| work::turn(invoice(q)));
    let total = rows.len();
    let (skip, take) = match todo {
        Some(_) if total == 0 => return String::new(),
        Some((_, view)) => {
            let at = rows.iter().position(|(_, _, q)| q.number == view.ver);
            let (skip, take, nav) = view.window_at(3, total, "cobros", "", at);
            if !nav.is_empty() {
                html += &format!("<div id=grupo-3>{nav}</div>")
            }
            (skip, take)
        }
        None => (0, SOME),
    };
    for (c, i, q) in rows.into_iter().skip(skip).take(take) {
        let name = format!("{} · {}", esc(&q.number), esc(&c.name));
        let title = quote_link(c, i, " class=link", &name) + &sheet_link(c, q);
        html += &team::with_money_of(perms::M::Facturacion, c, || match invoice(q) {
            Some(inv) => billed(settings, c, q, inv, &title, today),
            None => unbilled(settings, c, q, &title, today),
        })
    }
    if total == 0 {
        html +=
            "<small>Cuando acepten tu primer presupuesto, podrás registrar aquí la factura.</small>"
    }
    if todo.is_none() && total > SOME {
        html += &format!(
            "<p><a class=btn href='/crm/cobros'>Ver los {} en Facturación y cobros</a></p>",
            import::wizard::thousands(total)
        )
    }
    html + "</article>"
}
/// ¿Hay algo que hacer desde aquí con este presupuesto aceptado?
fn actionable(settings: &Settings, c: &Contact, q: &Quote) -> bool {
    match settings.invoices.get(&q.number) {
        Some(inv) => {
            !payment_form(c, q, inv).is_empty() || !undo_form(settings, c, q, inv).is_empty()
        }
        None => registers(settings, c, q),
    }
}
/// El presupuesto, con su enlace para quien puede abrirlo. `text` va ya preparado.
fn quote_link(c: &Contact, i: usize, class: &str, text: &str) -> String {
    if team::on(perms::M::Presupuestos, perms::A::Ver, c) {
        format!("<a{class} href='/crm/p/{}/{i}'>{text}</a>", c.id)
    } else {
        text.to_owned()
    }
}
/// El enlace a la ficha fiscal, que se abre a quien ve también al cliente.
fn sheet_link(c: &Contact, q: &Quote) -> String {
    if !team::on(perms::M::Facturacion, perms::A::Ver, c) {
        return String::new();
    }
    format!(
        "<p><a class=link href='/crm/facturas/{}'>Ficha fiscal y facturación →</a></p>",
        esc(&q.number)
    )
}
/// Una factura registrada, con su cobro. Si está emitida, rectificada o ya tiene movimientos,
/// se lleva desde la pantalla de cobros.
fn billed(
    settings: &Settings,
    c: &Contact,
    q: &Quote,
    inv: &Invoice,
    title: &str,
    today: &str,
) -> String {
    let amount = web::kept(money(q.total));
    let reference = esc(&inv.reference);
    let state = inv.state();
    let overdue = if state == Payment::Pending && !inv.due.is_empty() && inv.due.as_str() < today {
        " · Vencida"
    } else {
        ""
    };
    let balance = if work::may_see_balance(c) {
        format!(
            " · {}",
            web::kept(format!("Saldo {}", money(inv.balance())))
        )
    } else {
        String::new()
    };
    let moves = format!(
        "<a class=link href='{}'>Ver movimientos</a></details>",
        work::card_url(&q.number)
    );
    if inv.credit.is_some() || inv.fiscal.is_some() {
        return format!(
            "<details><summary><span>{reference} · {state}{overdue}{balance}</span></summary>{title}{moves}"
        );
    }
    let payment = payment_form(c, q, inv);
    if !removable(settings, q, inv) {
        return format!(
            "<details><summary><span>{reference}{balance} · {state}{overdue}</span></summary>{title}{payment}{moves}"
        );
    }
    format!(
        "<details><summary><span>{reference} · {amount} · {} · {state}{overdue}</span></summary>{title}{}{payment}{}</details>",
        ui::date(&inv.date),
        marked(inv),
        undo_form(settings, c, q, inv)
    )
}
/// Estado de cobro y vencimiento de una factura sin ficha fiscal ni abono, cada uno para quien puede
/// cambiarlo.
fn payment_form(c: &Contact, q: &Quote, inv: &Invoice) -> String {
    let state = inv.state();
    let (pays, dates) = (
        work::sets_payment(c) && inv.receipts.is_empty(),
        work::sets_due(c),
    );
    if inv.credit.is_some() || inv.fiscal.is_some() || !(pays || dates) {
        return String::new();
    }
    let options = [Payment::Unverified, Payment::Pending, Payment::Paid];
    format!(
        "{FORM}<input type=hidden name=key value='{}'><input type=hidden name=value value='{}'>{}{}<button name=op value={}>{}</button></form>",
        esc(&q.number),
        esc(&inv.reference),
        if pays {
            format!(
                "<label>Estado de cobro<select name=payment>{}</select></label>",
                ui::choices(&options, state)
            )
        } else {
            format!("<input type=hidden name=payment value='{state}'>")
        },
        if dates {
            format!(
                "<label>Vencimiento<input name=due type=date min='{}' value='{}'></label>",
                esc(&inv.date),
                esc(&inv.due)
            )
        } else {
            format!("<input type=hidden name=due value='{}'>", esc(&inv.due))
        },
        PanelOp::Payment,
        match (pays, dates) {
            (true, true) => "Guardar estado y vencimiento",
            (true, false) => "Guardar estado de cobro",
            _ => "Guardar vencimiento",
        }
    )
}
/// Cuándo se marcó como cobrada, si se hizo a mano. Las marcadas antes de apuntarlo no lo dicen.
fn marked(inv: &Invoice) -> String {
    if !inv.settled() || inv.paid_on.is_empty() {
        return String::new();
    }
    format!(
        "<p class=muted>Marcada como cobrada el {}</p>",
        ui::date(&inv.paid_on)
    )
}
/// ¿Se puede retirar todavía el registro de esta factura? No, si ya tiene algo detrás.
fn removable(settings: &Settings, q: &Quote, inv: &Invoice) -> bool {
    inv.credit.is_none()
        && inv.fiscal.is_none()
        && inv.receipts.is_empty()
        && !settings
            .originals
            .contains_key(&Paper::Invoice.slot(&q.number))
}
fn undo_form(settings: &Settings, c: &Contact, q: &Quote, inv: &Invoice) -> String {
    if !removable(settings, q, inv) || !ops::may(PanelOp::Undo, c) {
        return String::new();
    }
    if inv.settled() {
        return "<p class=muted>Para retirar el registro, cambia antes el estado de cobro.</p>"
            .into();
    }
    format!(
        "{FORM}<input type=hidden name=key value='{}'><input type=hidden name=value value='{}'><label class=wide><input type=checkbox name=confirm value=yes required> Confirmo que esta factura se registró por error y la quito del CRM</label><button class=danger name=op value={}>Retirar registro</button></form>",
        esc(&q.number),
        esc(&inv.reference),
        PanelOp::Undo
    )
}
/// ¿Puede la persona registrar aquí la factura de este presupuesto? Con la ficha fiscal ya preparada se
/// registra desde ella.
fn registers(settings: &Settings, c: &Contact, q: &Quote) -> bool {
    !settings.drafts.contains_key(&q.number)
        && !settings.invoices.contains_key(&q.number)
        && ops::may(PanelOp::Invoice, c)
}
/// Un presupuesto aceptado sin factura registrada.
fn unbilled(settings: &Settings, c: &Contact, q: &Quote, title: &str, today: &str) -> String {
    let (number, name) = (esc(&q.number), esc(&c.name));
    let amount = web::kept(money(q.total));
    if settings.drafts.contains_key(&q.number) {
        return format!(
            "<details><summary><span>{name} · {amount} · En preparación</span></summary>{title}</details>"
        );
    }
    if !registers(settings, c, q) {
        return format!(
            "<details><summary><span>{name} · {amount} por facturar</span></summary>{title}</details>"
        );
    }
    format!(
        "<details><summary><span>{name} · {amount} por facturar</span></summary>{title}{FORM}<input type=hidden name=key value='{number}'><label>Referencia de factura<input name=value required maxlength=80></label><label>Fecha de emisión<input type=date required name=date min='{}' max='{today}' value='{today}'></label><button name=op value={}>Registrar factura</button></form></details>",
        esc(&q.date),
        PanelOp::Invoice
    )
}
