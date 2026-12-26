//! Facturas emitidas fuera del CRM e importadas para consulta.
use super::*;
use crate::import::records::PastState;

impl PastState {
    /// Etiqueta con el tono de su estado.
    fn badge(self) -> String {
        let tone = match self {
            PastState::Paid => "ok",
            PastState::Pending => "warn",
            PastState::Void | PastState::Other(_) => "",
        };
        ui::badge(tone, &web::esc(self.text()))
    }
}
/// Facturas emitidas fuera del CRM e importadas como histórico. Solo consulta.
pub async fn past_page(State(db): State<Db>, Query(f): Query<PastFilter>) -> Response {
    if !team::can(perms::M::Facturacion, perms::A::Ver) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let all = reachable(&db);
    let mut s = format!(
        "{}{}",
        ui::back("/crm/cobros", "Facturación y cobros"),
        ui::header(
            "Finanzas",
            "Facturación histórica",
            "Facturas emitidas fuera del CRM e importadas para consulta. No son facturas fiscales del CRM: no intervienen en la numeración, en los borradores ni en los envíos a Hacienda.",
            &import::links("facturas", "historico"),
        )
    );
    if all.is_empty() {
        s += &format!(
            "<article>{}</article>",
            ui::empty(
                "receipt-euro",
                "Sin facturas históricas",
                if team::scope(perms::M::Facturacion, perms::A::Ver) == perms::ALL {
                    "Importa las facturas de tu programa anterior para tenerlas a mano junto a tus clientes."
                } else {
                    "Aquí salen las facturas históricas de los clientes a los que llega tu perfil."
                },
                ""
            )
        );
        return Html(page(&s)).into_response();
    }
    let list = f.apply(&all);
    const PER: usize = 50;
    let pages = list.len().div_ceil(PER).max(1);
    let page_no = f.p.clamp(1, pages);
    s += &past_figures(&list);
    let lot = records::one::<Batch>(&db, BATCHES, f.lote);
    s += &f.toolbar(lot.ok().flatten().is_some_and(|b| opens(&b)));
    s += "<div class=tblwrap tabindex=0 role=region aria-label='Facturas históricas'><table><thead><tr><th>Factura</th><th>Cliente</th><th>Emisión</th><th>Vencimiento</th><th class=n>Base</th><th class=n>IVA</th><th class=n>Total</th><th>Estado</th><th class=n>Saldo</th></tr></thead><tbody>";
    let tax = team::shows(perms::Field::Fiscal);
    let priced = clients(&db, perms::A::Importes);
    for p in list.iter().skip((page_no - 1) * PER).take(PER) {
        let shown = priced.as_ref().is_none_or(|own| own.contains(&p.client));
        let card = p.client > 0 && contacts::find(&db, p.client).is_ok();
        s += &team::with_money_if(shown, || past_row(p, tax, card))
    }
    s += "</tbody></table></div>";
    if pages > 1 {
        s += &f.pager(page_no, pages)
    }
    Html(page(&s)).into_response()
}
fn past_figures(list: &[&Past]) -> String {
    let total: i64 = list
        .iter()
        .filter(|p| p.state != PastState::Void)
        .map(|p| p.total)
        .sum();
    let due: i64 = list.iter().map(|p| p.balance()).sum();
    format!(
        "<div class=stats><div>Facturas<strong>{}</strong></div><div>Importe total<strong>{}</strong></div><div{}>Pendiente de cobro<strong>{}</strong></div></div>",
        thousands(list.len()),
        web::money(total),
        if due > 0 { " class=alert" } else { "" },
        web::money(due)
    )
}
/// `tax`: la persona ve la información fiscal. `card`: puede abrir la ficha del cliente.
fn past_row(p: &Past, tax: bool, card: bool) -> String {
    let split = |cents: i64| {
        if p.broken_down() {
            web::money(cents)
        } else {
            "—".into()
        }
    };
    format!(
        "<tr id=h{}><td><b>{}</b><small>{}</small></td><td data-l='Cliente'>{}<small>{}</small></td><td data-l='Emisión'>{}</td><td data-l='Vencimiento'>{}</td><td class=n data-l='Base'>{}</td><td class=n data-l='IVA'>{}</td><td class=n data-l='Total'><b>{}</b></td><td data-l='Estado'>{}</td><td class=n data-l='Saldo'>{}</td></tr>",
        p.id,
        esc(&p.reference()),
        ui::badge("", "Externa · importada"),
        if card {
            format!("<a href='/crm/f/{}'>{}</a>", p.client, esc(&p.name))
        } else {
            esc(&p.name)
        },
        if tax { esc(&p.tax) } else { String::new() },
        ui::date(&p.date),
        if p.due.is_empty() {
            "—".into()
        } else {
            ui::date(&p.due)
        },
        split(p.base),
        split(p.vat),
        web::money(p.total),
        p.state.badge(),
        web::money(p.balance()),
    )
}
impl PastFilter {
    /// Buscador y, si se ven las facturas de una sola importación, cómo volver a verlas todas. `opens`: esa
    /// importación se puede abrir.
    fn toolbar(&self, opens: bool) -> String {
        let state = |value: &str, label: &str| opt(value, label, self.estado == value);
        let mut s = format!(
            "<div class='toolbar multi'><form action='/crm/historico' role=search><input type=search name=q value='{}' placeholder='Buscar por {}' aria-label='Buscar factura' maxlength=80><select name=estado aria-label='Estado de cobro'>{}{}{}{}</select>{}<button>Filtrar</button></form></div>",
            esc(&self.q),
            if team::shows(perms::Field::Fiscal) {
                "número, cliente o NIF"
            } else {
                "número o cliente"
            },
            state("", "Todos los estados"),
            state(PastState::Paid.text(), "Cobradas"),
            state(PastState::Pending.text(), "Pendientes"),
            state(PastState::Void.text(), "Anuladas"),
            if self.lote > 0 {
                format!("<input type=hidden name=lote value={}>", self.lote)
            } else {
                String::new()
            },
        );
        if self.lote > 0 {
            let mut name = format!("importación n.º {}", self.lote);
            if opens {
                name = format!("<a href='{BASE}/lote/{}'>{name}</a>", self.lote)
            }
            s += &format!(
                "<p class=fine>Mostrando las facturas de la {name}. <a href='/crm/historico'>Ver todas</a></p>"
            )
        }
        s
    }
    fn pager(&self, page: usize, pages: usize) -> String {
        let link = |n: usize, label: &str, on: bool| {
            if on {
                format!(
                    "<a class=btn href='/crm/historico?q={}&estado={}&lote={}&p={n}'>{label}</a>",
                    esc(&self.q.replace(['&', '#', '%', ' '], "+")),
                    esc(&self.estado),
                    self.lote
                )
            } else {
                format!("<span class=btn aria-disabled=true>{label}</span>")
            }
        };
        format!(
            "<nav class=pager aria-label='Páginas'>{}<span>Página {page} de {pages}</span>{}</nav>",
            link(page.saturating_sub(1), "Anterior", page > 1),
            link(page + 1, "Siguiente", page < pages),
        )
    }
}
fn opt(value: &str, label: &str, selected: bool) -> String {
    format!(
        "<option value='{value}'{}>{label}</option>",
        if selected { " selected" } else { "" }
    )
}
