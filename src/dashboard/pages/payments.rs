//! Facturación y cobros: cada presupuesto aceptado con su factura y sus movimientos.
use super::*;
use perms::{A, M};
use work::{Ledger, MoveOp, Record, accepted, reaches, record_move};

pub fn summary(s: &Settings, cs: &[Contact]) -> String {
    let Ledger {
        total,
        paid,
        late,
        won,
        closed,
        signed,
    } = Ledger::of(s, cs);
    let shown = work::may_see_balances();
    let cash = |n| web::money_if(shown, n);
    format!(
        "<div class=stats><div>Neto a cobrar<strong>{}</strong></div><div>Cobrado<strong>{}</strong></div><div>Saldo sin confirmar o pendiente<strong>{}</strong></div><div{}>Vencido<strong>{}</strong></div></div><p>Resultados acumulados · {won} aceptados de {closed} resueltos · {} · {}</p>",
        money(total),
        cash(paid),
        cash(total - paid),
        if shown && late > 0 {
            " class=alert"
        } else {
            ""
        },
        cash(late),
        if closed == 0 {
            "Sin datos".into()
        } else {
            format!("{} %", 100 * won / closed)
        },
        import::wizard::plural(signed, "contrato firmado", "contratos firmados"),
    )
}
/// Lo que puede ver y hacer la persona en esta pantalla.
struct See {
    bills: bool,
    pay: bool,
    /// ¿Ve la facturación de toda la empresa?
    whole: bool,
    frozen: bool,
}
pub async fn billing_page(
    State(db): State<Db>,
    Query(f): Query<web::Sections>,
) -> Result<Html<String>, StatusCode> {
    let see = See {
        bills: team::can(M::Facturacion, A::Ver),
        pay: team::can(M::Cobros, A::Ver),
        whole: team::scope(M::Facturacion, A::Ver) == perms::ALL,
        frozen: team::preview(),
    };
    if !see.bills && !see.pay {
        return Err(StatusCode::FORBIDDEN);
    }
    let module = if see.bills { M::Facturacion } else { M::Cobros };
    let cs =
        crate::directory::invoices(&db, module).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let s = read(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let today = chrono::Local::now().format("%F").to_string();
    let mut html = heading(&see) + &notes(&see, &s, &cs);
    // Tres bloques separados: en preparación, facturas registradas y rectificativas.
    let mut groups = [vec![], vec![], vec![]];
    let find = search::Query::new(&f.q);
    let mut none = true;
    for (c, i, q) in accepted(&cs) {
        let inv = s.invoices.get(&q.number);
        if !see.bills && inv.is_none() {
            continue;
        }
        none = false;
        if !work::finds(&find, c, q, inv) {
            continue;
        }
        let (slot, state) = state(&s, q, inv, &today);
        groups[slot].push((c, i, q, inv, state));
    }
    groups[1].sort_by_key(|(_, _, _, inv, _)| work::turn(*inv));
    if !none {
        html += &ui::finder(
            "/crm/cobros",
            ("", ""),
            "Buscar presupuesto o factura",
            "Cliente, presupuesto o factura",
            &f.q,
        )
    }
    if groups.iter().all(Vec::is_empty) {
        html += &format!(
            "<article>{}</article>",
            if none {
                ui::empty(
                    "receipt-euro",
                    "Aún no hay nada que facturar",
                    "Cuando un cliente acepte un presupuesto, aparecerá aquí para preparar su factura.",
                    "<a class=btn href='/crm/documentos'>Ver presupuestos</a>",
                )
            } else {
                ui::empty(
                    "search",
                    "Sin coincidencias",
                    "Ningún presupuesto aceptado ni factura coincide con la búsqueda.",
                    "<a class=btn href='/crm/cobros'>Ver todos</a>",
                )
            }
        )
    }
    for (n, (title, hint)) in [
        (
            "Por facturar y en preparación",
            "Presupuestos aceptados sin factura registrada.",
        ),
        (
            "Facturas registradas",
            "Emitidas fuera del CRM y anotadas aquí con sus cobros. Primero, las que faltan por cobrar.",
        ),
        ("Rectificativas", "Facturas con abono total registrado."),
    ]
    .into_iter()
    .enumerate()
    {
        let group = &groups[n];
        if group.is_empty() {
            continue;
        }
        let at = group.iter().position(|(_, _, q, _, _)| q.number == f.ver);
        let (skip, take, nav) = f.window_at(n, group.len(), "cobros", "", at);
        let cards: String = group
            .iter()
            .skip(skip)
            .take(take)
            .map(|(c, i, q, inv, state)| {
                team::with_money_of(M::Facturacion, c, || {
                    let registers = registers(&s, c, q) && !see.frozen;
                    card(&see, c, *i, q, *inv, state, registers)
                })
            })
            .collect();
        html += &format!("<h2 id=grupo-{n}>{title}</h2><p>{hint}</p>{nav}<div class=cols>{cards}</div>")
    }
    if !see.frozen {
        html += &billing(accepted(&cs), &s, &today, Some((&find, &f)));
    }
    Ok(Html(web::page(&html)))
}
pub async fn collect(State(db): State<Db>, Form(f): Form<Record>) -> Response {
    if !team::can(M::Cobros, A::Crear) || team::preview() || team::agent() {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !reaches(&db, &f.key, M::Cobros, A::Crear) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match record_move(&db, &f) {
        Ok(()) => Redirect::to(&work::card_url(&f.key)).into_response(),
        Err(Refusal::Invalid) => {
            let text = if f.op == MoveOp::Correct {
                "Tiene que ser mayor que cero y no superar lo cobrado"
            } else {
                "Tiene que ser mayor que cero y no superar el saldo"
            };
            web::wrong("amount", text).into_response()
        }
        Err(e) => StatusCode::from(e).into_response(),
    }
}
fn heading(see: &See) -> String {
    ui::header(
        "Finanzas",
        "Facturación y cobros",
        "Abre la ficha fiscal de un presupuesto aceptado, revisa el borrador y registra la factura después de emitirla fuera del CRM. Los borradores PDF carecen de validez fiscal.",
        &format!(
            "{}{}{}",
            if ui::allowed("/crm/historico") {
                format!(
                    "<a class=btn href='/crm/historico'>{}Facturación histórica</a>",
                    ui::icon("history")
                )
            } else {
                String::new()
            },
            import::links("", "facturas"),
            if ui::allowed("/crm/facturas.csv") && see.whole && !see.frozen {
                format!(
                    "<a class=btn href='/crm/facturas.csv'>{}Descargar facturas en CSV</a>",
                    ui::icon("download")
                )
            } else {
                String::new()
            }
        ),
    )
}
/// Avisos bajo la cabecera y, para quien ve toda la facturación, los totales de la empresa.
fn notes(see: &See, s: &Settings, cs: &[Contact]) -> String {
    format!(
        "<p class=links>{}<a class=link target=_blank rel='noopener noreferrer' href='https://sede.agenciatributaria.gob.es/Sede/iva/sistemas-informaticos-facturacion-verifactu.html'>Sede de la AEAT ↗</a></p>{}",
        if ui::allowed("/crm/ajustes/empresa") {
            "<a class=link href='/crm/ajustes/empresa'>Datos fiscales del emisor</a>"
        } else {
            ""
        },
        if see.whole && see.bills && see.pay {
            summary(s, cs)
        } else {
            String::new()
        }
    )
}
/// En qué bloque va el presupuesto y la etiqueta con su estado.
fn state(s: &Settings, q: &Quote, inv: Option<&Invoice>, today: &str) -> (usize, String) {
    match inv {
        None if s.drafts.contains_key(&q.number) => (0, ui::badge("info", "En preparación")),
        None => (0, ui::badge("", "Por facturar")),
        Some(v) if v.credit.is_some() => (2, ui::payment(v.state())),
        Some(v) => (
            1,
            if v.state() == Payment::Pending && !v.due.is_empty() && v.due.as_str() < today {
                ui::badge("danger", "Vencida")
            } else {
                ui::payment(v.state())
            },
        ),
    }
}
/// `registers`: si la persona puede anotar la factura de este presupuesto en el bloque de abajo.
fn card(
    see: &See,
    c: &Contact,
    i: usize,
    q: &Quote,
    inv: Option<&Invoice>,
    state: &str,
    registers: bool,
) -> String {
    let k = esc(&q.number);
    let mut card = format!(
        "<article class=inv id='{k}'><div class=cardhead><h2>{}</h2>{state}</div><p>{} · {}</p>",
        inv.map_or_else(|| money(q.total), |v| esc(&v.reference)),
        quote_link(c, i, "", &format!("{} · {k}", esc(&c.name))),
        esc(&q.item),
    );
    if let Some(v) = inv.filter(|_| team::reach(M::Cobros, A::Ver, &c.assigned, &c.shared)) {
        card += &movements(v, work::may_see_balance(c))
    }
    card += "<div class=links>";
    if team::bills(M::Facturacion, A::Ver, c) {
        card += &format!("<a class=link href='/crm/facturas/{k}'>Ficha fiscal y facturación →</a>");
    }
    card += &fiscal::draft_link(
        c,
        i,
        &format!(
            "<span>Borrador de factura · {} · PDF</span> ↓",
            web::kept(money(q.total))
        ),
    );
    card += "</div>";
    let may_collect = team::reach(M::Cobros, A::Crear, &c.assigned, &c.shared) && !see.frozen;
    if let Some(v) = inv {
        if may_collect && v.credit.is_none() && (v.balance() > 0 || !v.receipts.is_empty()) {
            card += &collect_form(&k, v)
        }
    } else if registers {
        card += &format!(
            "<p><a class=link href='/crm/cobros?ver={}#facturas'>Registrar factura externa →</a></p>",
            web::urlencode(&q.number)
        )
    }
    card + "</article>"
}
/// Cobrado, saldo, vencimiento y cada movimiento, con sus importes o sin ellos.
fn movements(v: &Invoice, shown: bool) -> String {
    let money = |n| web::money_if(shown, n);
    let mut s = format!(
        "<dl class=figures><div><dt>Cobrado<dd>{}</div><div><dt>Saldo<dd>{}</div><div><dt>Vencimiento<dd>{}</div></dl>",
        money(v.paid()),
        money(v.balance()),
        if v.due.is_empty() {
            "Sin fijar".to_owned()
        } else {
            ui::date(&v.due)
        }
    );
    s += &marked(v);
    for r in &v.receipts {
        s += &format!(
            "<div class=row><div><span>{}</span><small>{} · {}</small></div><b class=num>{}</b></div>",
            esc(&r.note),
            ui::moment(&r.at),
            esc(&r.by),
            money(r.amount)
        )
    }
    s
}
/// Formulario para registrar un ingreso o corregir uno anterior.
fn collect_form(key: &str, v: &Invoice) -> String {
    let mut s = format!(
        "<details><summary>Registrar un cobro o una corrección</summary><form method=post action='/crm/cobros'><input type=hidden name=key value='{key}'><input type=hidden name=reference value='{}'><input type=hidden name=rev value={}><label>Importe (€)<input name=amount inputmode=decimal required></label><label>Concepto o referencia<input name=note required maxlength=100></label><label>Movimiento<select name=op>",
        esc(&v.reference),
        v.receipts.len()
    );
    if v.balance() > 0 {
        s += &format!("<option value={}>Registrar ingreso</option>", MoveOp::Pay)
    }
    if v.paid() > 0 {
        s += &format!(
            "<option value={}>Registrar devolución o corregir cobro</option>",
            MoveOp::Correct
        )
    }
    s + "</select></label><button>Registrar movimiento</button></form></details>"
}
