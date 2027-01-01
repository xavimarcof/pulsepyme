//! La ficha fiscal de un presupuesto aceptado, el borrador en PDF y la exportación de facturas.
use super::*;
use facturas::{
    Draft, Edit, FiscalOp, action_scope, apply, archive, complete, decimal, may, required,
    revision, spreadsheet,
};
use work::billable;

pub async fn update(
    State(db): State<Db>,
    Path(key): Path<String>,
    Form(a): Form<Edit>,
) -> Response {
    if team::preview() || team::agent() {
        return StatusCode::FORBIDDEN.into_response();
    }
    // La factura que no se ve no existe: que falte además un permiso no dice si ya está preparada.
    let reaches = |a| work::reaches(&db, &key, perms::M::Facturacion, a);
    if !reaches(perms::A::Ver) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let drafted = read(&db).is_ok_and(|s| s.drafts.contains_key(&key));
    let (m, action) = required(a.op, drafted);
    if !team::can(m, action) {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !reaches(action_scope(action)) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match apply(&db, &key, a) {
        Ok(()) => Redirect::to(&format!("/crm/facturas/{key}")).into_response(),
        Err(e) => web::wrong("", &e).into_response(),
    }
}
const AEAT: &str = "<p class=links><a class=link href='https://www1.agenciatributaria.gob.es/wlpl/TIKE-CONT/MenuAplicacionFacturacion' target=_blank rel='noopener noreferrer'>Abrir facturación de la AEAT ↗</a><a class=link href='https://sede.agenciatributaria.gob.es/Sede/ayuda/consultas-informaticas/presentacion-declaraciones-ayuda-tecnica/aplicacion-gratuita-verifactu-aeat.html' target=_blank rel='noopener noreferrer'>Guía de la aplicación</a></p>";
pub async fn page(
    State(db): State<Db>,
    Path(key): Path<String>,
) -> Result<Html<String>, StatusCode> {
    if !team::can(perms::M::Facturacion, perms::A::Ver) {
        return Err(StatusCode::FORBIDDEN);
    }
    let error = StatusCode::INTERNAL_SERVER_ERROR;
    let s = read(&db).map_err(|_| error)?;
    let mut cs = work::bill(&db, &key, perms::M::Facturacion, perms::A::Ver).map_err(|_| error)?;
    cs.retain(|c| team::bills(perms::M::Facturacion, perms::A::Ver, c));
    let found = work::accepted(&cs)
        .find(|(_, _, q)| q.number == key)
        .ok_or(StatusCode::NOT_FOUND)?;
    let rev = revision(&s, found.2).map_err(|_| error)?;
    let html = team::with_money_of(perms::M::Facturacion, found.0, || sheet(&s, found, &rev));
    Ok(Html(web::page(&html)))
}
/// La ficha: conceptos, datos fiscales y el paso que toque, preparar, registrar o abonar, para quien puede
/// darlo.
fn sheet(s: &Settings, (c, idx, q): (&Contact, usize, &Quote), rev: &str) -> String {
    let key = &q.number;
    let k = esc(key);
    let today = chrono::Local::now().format("%F").to_string();
    let form = format!(
        "<form method=post action='/crm/facturas/{k}'><input type=hidden name=rev value='{rev}'>"
    );
    let inv = s.invoices.get(key);
    let draft = inv
        .and_then(|i| i.fiscal.as_ref())
        .or_else(|| s.drafts.get(key));
    let defaults = Draft {
        name: q.recipient(c).0.into(),
        lines: q.lines(),
        operation: today.clone(),
        issuer: s.company.issuer(),
        ..Default::default()
    };
    let d = draft.unwrap_or(&defaults);
    let may = |op| may(op, s.drafts.contains_key(key), c);
    let prepares = inv.is_none() && may(FiscalOp::Draft);
    let mut h = format!(
        "{}<div class=ph><div><small class=eyebrow>Ficha fiscal</small><h1>{}</h1><p>{}</p></div></div>",
        ui::back(&work::card_url(key), "Facturación y cobros"),
        match inv {
            Some(_) => "Factura registrada",
            None if prepares => "Preparar factura",
            None => "Por facturar",
        },
        quote_link(
            c,
            idx,
            " class=link",
            &format!("Presupuesto {k} · {}", esc(&c.name))
        )
    );
    let mut rates = BTreeMap::<i64, (i64, i64)>::new();
    h += "<article><h2>Conceptos</h2>";
    for l in &d.lines {
        let t = rates.entry(l.rate).or_default();
        t.0 += l.unit * l.qty;
        t.1 += l.tax();
        h += &format!(
            "<div class=row><div><b>{}</b><small>{} · {}</small></div><b class=num>{}</b></div>",
            esc(&l.item),
            web::kept(format!("{} × {}", l.qty, money(l.unit))),
            web::kept(format!("IVA {} %", l.rate)),
            money(l.total())
        );
    }
    for (rate, (base, vat)) in rates {
        h += &format!(
            "<div class=row><span>{} · {}</span><b class=num>{}</b></div>",
            web::kept(format!("Base {}", money(base))),
            web::kept(format!("IVA {rate} %")),
            money(vat)
        );
    }
    let gross = inv.map_or(q.total, |i| i.total);
    let sum = d.lines.iter().map(|l| l.total()).sum::<i64>();
    if gross != sum {
        h += &format!(
            "<div class=row><span>Redondeo del IVA en la factura emitida</span><b class=num>{}</b></div>",
            money(gross - sum)
        )
    }
    h += &format!(
        "<div class=stats><div>Total con IVA<strong>{}</strong></div><div>Retención<strong>{}</strong></div><div>Neto del documento<strong>{}</strong></div></div></article>",
        money(gross),
        money(d.withheld),
        money(gross - d.withheld)
    );
    if draft.is_some() {
        h += &format!(
            "<article><h2>Datos fiscales</h2><dl class=kv><dt>Emisor<dd>{}<dt>Cliente<dd>{} · {} · {}<dt>Operación<dd>{}</dl></article>",
            esc(&d.issuer),
            esc(&d.name),
            esc(&d.tax),
            esc(&d.address),
            ui::date(&d.operation)
        );
    }
    let link = draft_link(c, idx, "Descargar borrador PDF sin validez fiscal ↓");
    if inv.is_none() && !link.is_empty() {
        h += &format!("<p>{link}</p>");
    }
    let fields = format!(
        "<label>Serie y número del documento<input name=reference required maxlength=80></label><label>Fecha de emisión<input type=date name=date min='{}' max='{today}' required></label><label class=wide><input type=checkbox name=confirm value=yes required> He comprobado los datos del documento ya emitido.</label>",
        esc(inv.map_or(&q.date, |i| &i.date))
    );
    if let Some(i) = inv {
        h += &format!(
            "<article><div class=cardhead><h2>{}</h2>{}</div><p>Emisión {} · Vencimiento {} · {}</p><a class=link href='{}'>Ver cobros y movimientos →</a></article>",
            esc(&i.reference),
            ui::payment(i.state()),
            ui::date(&i.date),
            ui::date(&i.due),
            web::kept(format!("Saldo {}", money(i.balance()))),
            work::card_url(key)
        );
        if let Some(cr) = &i.credit {
            h += &format!(
                "<article><h2>Abono total · {}</h2><p>{} · {} · {}</p></article>",
                esc(&cr.reference),
                ui::date(&cr.date),
                web::kept(money(-i.total)),
                esc(&cr.reason)
            );
        } else if may(FiscalOp::Credit) && i.settled() && i.receipts.is_empty() {
            h += "<p>Consta como cobrada, sin movimientos. Para anotar un abono total, cambia antes su estado de cobro a «Pendiente» en «Facturación», al final de Facturación y cobros.</p>";
        } else if may(FiscalOp::Credit) && i.paid() != 0 {
            h += "<p>Hay cobros registrados. Para anotar un abono total, registra antes la devolución efectiva en movimientos.</p>";
        } else if may(FiscalOp::Credit) {
            h += &format!(
                "<article><details><summary>Registrar una rectificativa de abono total</summary><p>Solo para abonos completos ya emitidos contra esta factura. El original se conserva y el saldo quedará a cero.</p>{AEAT}{form}<label>Motivo<input required name=reason maxlength=200></label><label>Importe neto abonado en positivo (€)<input required inputmode=decimal name=amount></label>{fields}<label class=wide><input type=checkbox required> Confirmo que el abono es por el total y que el saldo quedará a cero</label><button class=danger name=op value={}>Registrar abono total</button></form></details></article>",
                FiscalOp::Credit
            );
        }
    }
    if prepares {
        h += &format!(
            "<article><h2><span class=step>1</span>Preparar datos</h2><p>Emisor · {}{}</p>",
            esc(&s.company.issuer()),
            if ui::allowed("/crm/ajustes/empresa") {
                " · <a href='/crm/ajustes/empresa'>Revisar empresa</a>"
            } else {
                ""
            }
        );
        if !complete(&s.company) {
            h += "<p>Completa tu nombre fiscal, NIF y domicilio en los ajustes de empresa.</p>";
        } else {
            h += &format!(
                "{form}<label>Nombre o razón social del cliente<input name=name required maxlength=160 value='{}'></label><label>NIF español del cliente<input name=tax required minlength=9 maxlength=9 value='{}'></label><label class=wide>Domicilio fiscal completo del cliente<input name=address required maxlength=200 value='{}'></label><label>Fecha de operación<input type=date name=operation required max='{today}' value='{}'></label><label>Retención de IRPF (€), si procede<input name=withheld inputmode=decimal required value='{}'></label><button name=op value={}>Guardar preparación</button></form><small>Comprueba el NIF y la retención antes de emitir. El CRM solo verifica el formato básico del NIF. Guardar aquí no asigna número ni envía datos.</small>",
                esc(&d.name),
                esc(&d.tax),
                esc(&d.address),
                esc(&d.operation),
                if team::money_ok() {
                    decimal(d.withheld)
                } else {
                    String::new()
                },
                FiscalOp::Draft
            );
        }
        h += "</article>";
    }
    if inv.is_none() && draft.is_some() && d.issuer == s.company.issuer() && may(FiscalOp::Register)
    {
        h += &format!(
            "<article><h2><span class=step>2</span>Emitir en la AEAT</h2><p>Identifícate con Cl@ve, certificado o DNIe. Introduce los datos en la aplicación y revisa la vista previa. Pulsa «Firmar y enviar» solo si quieres emitir la factura real. Descarga el PDF del recibo de presentación y vuelve aquí. Si ya la has emitido, consulta la factura antes de repetir el proceso.</p>{AEAT}</article><article><h2><span class=step>3</span>Registrar factura emitida</h2>{form}<label>Vencimiento<input name=due type=date required></label><label>Importe a cobrar según factura (€)<input name=amount inputmode=decimal required></label>{fields}<button name=op value={}>Confirmar registro</button></form></article>",
            FiscalOp::Register
        );
    }
    for paper in archive::Paper::ALL {
        h += &archive::card(s, c, key, *paper, rev);
    }
    h
}
/// El enlace al borrador en PDF, para quien puede descargar el de esta ficha.
pub(super) fn draft_link(c: &Contact, i: usize, text: &str) -> String {
    use perms::{A, M};
    if !team::reach(M::Facturacion, A::Descargar, &c.assigned, &c.shared) || team::preview() {
        return String::new();
    }
    format!("<a class=link href='/crm/borrador/{}/{i}'>{text}</a>", c.id)
}
pub async fn draft(
    State(db): State<Db>,
    Path((id, i)): Path<(u64, usize)>,
) -> Result<Response, StatusCode> {
    if !team::can(perms::M::Facturacion, perms::A::Descargar) || team::preview() {
        return Err(StatusCode::FORBIDDEN);
    }
    // La ficha se busca por el alcance de facturación, no por el comercial.
    let c = billable(&db, perms::M::Facturacion, perms::A::Descargar)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .into_iter()
        .find(|c| c.id == id)
        .ok_or(StatusCode::NOT_FOUND)?;
    let q = c
        .quotes
        .get(i)
        .filter(|q| q.status == QuoteStatus::Accepted)
        .ok_or(StatusCode::NOT_FOUND)?;
    let s = read(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let fiscal = s
        .drafts
        .get(&q.number)
        .or_else(|| s.invoices.get(&q.number)?.fiscal.as_ref());
    let bytes = pdf::draft(&c, q, fiscal).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok((
        [
            ("content-type", "application/pdf"),
            (
                "content-disposition",
                "attachment; filename=borrador-prueba.pdf",
            ),
        ],
        bytes,
    )
        .into_response())
}
pub async fn export(State(db): State<Db>) -> Response {
    if !team::can(perms::M::Facturacion, perms::A::Exportar) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Ok(out) = spreadsheet(&db) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    (
        [
            ("content-type", "text/csv; charset=utf-8"),
            ("content-disposition", "attachment; filename=facturas.csv"),
        ],
        out,
    )
        .into_response()
}
