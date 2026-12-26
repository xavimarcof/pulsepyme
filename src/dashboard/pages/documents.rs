//! Presupuestos y documentos: todos los PDF, contratos y facturas de un vistazo.
use super::*;
use perms::{A, M};

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Filter {
    q: String,
    stage: String,
}
pub async fn documents(
    State(db): State<Db>,
    Query(f): Query<Filter>,
) -> Result<Html<String>, StatusCode> {
    let mut cs = crate::directory::quotes(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    cs.retain(|c| team::on(M::Presupuestos, A::Ver, c));
    let see_bills = team::can(M::Facturacion, A::Ver);
    let s = read(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut html = ui::header(
        "Comercial",
        "Presupuestos",
        "Todos los presupuestos con sus PDF, contratos, proyectos y facturas asociadas.",
        &format!(
            "{}{}",
            import::links("", "presupuestos"),
            if ui::allowed("/crm/contratos") {
                format!(
                    "<a class=btn href='/crm/contratos'>{}Contratos por estado</a>",
                    ui::icon("file-pen-line")
                )
            } else {
                String::new()
            }
        ),
    ) + &filters(&f, see_bills);
    let find = search::Query::new(&f.q);
    let mut rows = String::new();
    for c in &cs {
        // La factura solo cuenta para quien alcanza la facturación de esa ficha.
        let bills = see_bills && team::reach(M::Facturacion, A::Ver, &c.assigned, &c.shared);
        for (i, q) in c.quotes.iter().enumerate().rev() {
            let inv = s.invoices.get(&q.number).filter(|_| bills);
            if f.picks(q, inv) && work::finds(&find, c, q, inv) {
                rows += &team::with_money_of(M::Presupuestos, c, || row(c, i, q, inv, bills))
            }
        }
    }
    if rows.is_empty() {
        html += &format!(
            "<article>{}</article>",
            if f.q.trim().is_empty() && f.stage.is_empty() {
                ui::empty(
                    "file-text",
                    "Todavía no hay presupuestos",
                    "Se preparan desde la ficha de cada contacto y aparecen aquí con sus documentos.",
                    "<a class=btn href='/crm/contactos'>Ir a contactos</a>",
                )
            } else {
                ui::empty(
                    "file-text",
                    "Sin documentos para esta búsqueda",
                    "Prueba con otro cliente, otra referencia o cambia el filtro.",
                    "<a class=btn href='/crm/documentos'>Ver todos</a>",
                )
            }
        )
    } else {
        html += &format!(
            "<div class=tblwrap><table><thead><tr><th>Presupuesto<th>Fecha<th>Estado<th class=n>Importe<th>Documentos</thead><tbody>{rows}</tbody></table></div>"
        )
    }
    Ok(Html(web::page(&html)))
}
fn filters(f: &Filter, see_bills: bool) -> String {
    let mut s = format!(
        "<div class=toolbar><form action='/crm/documentos'><input type=search name=q maxlength=120 aria-label='Cliente, referencia o concepto' placeholder='Cliente, referencia o concepto' value='{}'><select name=stage aria-label='Mostrar'>",
        esc(&f.q)
    );
    for (k, v) in [
        ("", "Todos"),
        ("open", "Enviados"),
        ("accepted", "Aceptados"),
        ("unsigned", "Sin firma"),
        ("signed", "Firmados"),
        ("balance", "Con saldo pendiente"),
    ] {
        if !see_bills && k == "balance" {
            continue;
        }
        s += &format!(
            "<option value='{k}' {}>{v}</option>",
            if f.stage == k { "selected" } else { "" }
        )
    }
    s + "</select><button>Filtrar</button></form></div>"
}
impl Filter {
    /// ¿Está el presupuesto en el grupo elegido?
    fn picks(&self, q: &Quote, inv: Option<&Invoice>) -> bool {
        let signed = signed(q);
        let accepted = q.status == QuoteStatus::Accepted;
        match self.stage.as_str() {
            "" => true,
            "open" => q.status == QuoteStatus::Sent,
            "accepted" => accepted,
            "unsigned" => accepted && !signed,
            "signed" => signed,
            "balance" => inv.is_some_and(|v| v.balance() > 0),
            _ => false,
        }
    }
}
fn signed(q: &Quote) -> bool {
    q.contract.as_ref().is_some_and(|d| d.signature.is_some())
}
fn row(c: &Contact, i: usize, q: &Quote, inv: Option<&Invoice>, bills: bool) -> String {
    let id = c.id;
    let frozen = team::preview();
    let mut s = format!(
        "<tr><td><a href='/crm/p/{id}/{i}'>{}</a><small>{} · {}</small><td data-l='Fecha'>{}<td data-l='Estado'>{}<td class=n data-l='Importe'>{}<td><div class=links>",
        esc(&q.number),
        esc(&c.name),
        esc(&q.item),
        ui::date(&q.date),
        ui::quote(q.status),
        money(q.total),
    );
    if team::on(M::Presupuestos, A::Descargar, c) && !frozen {
        s += &format!("<a class=link href='/crm/pdf/{id}/{i}'>Presupuesto PDF ↓</a>");
    }
    if let Some(d) = &q.contract {
        if docs::valid(q, d) && team::on(M::Contratos, A::Descargar, c) && !frozen {
            s += &format!(
                "<a class=link href='/crm/contrato/{id}/{i}'>Contrato {} · PDF ↓</a>",
                if signed(q) { "firmado" } else { "sin firmar" }
            )
        }
    }
    if q.status == QuoteStatus::Accepted {
        if team::can(M::Proyectos, A::Ver) {
            s += &format!(
                "<a class=link href='/crm/proyectos#{}'>Proyecto →</a>",
                esc(&q.number)
            );
        }
        if bills {
            s += &invoice_links(c, i, q, inv)
        }
    }
    s + "</div>"
}
/// El borrador de prueba y la factura, o el acceso para prepararla o registrarla.
fn invoice_links(c: &Contact, i: usize, q: &Quote, inv: Option<&Invoice>) -> String {
    fiscal::draft_link(c, i, "Borrador de prueba ↓")
        + &format!(
            "<a class=link href='/crm/cobros#{}'>{} →</a>",
            esc(&q.number),
            match inv {
                Some(v) if work::may_see_balance(c) => format!(
                    "<span>{} · {}</span>",
                    esc(&v.reference),
                    web::kept(format!("Saldo {}", web::amount(v.balance())))
                ),
                Some(v) => esc(&v.reference),
                None if [A::Crear, A::Editar, A::Aprobar].iter().any(|a| team::on(
                    M::Facturacion,
                    *a,
                    c
                )) =>
                    "Registrar factura".into(),
                None => "Por facturar".into(),
            }
        )
}
