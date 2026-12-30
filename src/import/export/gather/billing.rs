//! La facturación que se exporta: facturas del CRM, cobros y facturas externas importadas.
use super::*;
use crate::import::history;

pub(super) fn invoices(db: &Database) -> Res<Data> {
    let cols = plain(&[
        ("presupuesto", "Presupuesto", 14.0),
        ("referencia", "Referencia", 16.0),
        ("emision", "Fecha de emisión", 14.0),
        ("vencimiento", "Fecha de vencimiento", 14.0),
        ("cliente", "Cliente", 30.0),
        ("nif", "NIF", 14.0),
        ("base", "Base imponible", 16.0),
        ("iva", "IVA", 14.0),
        ("total", "Total", 16.0),
        ("retencion", "Retención IRPF", 14.0),
        ("neto", "Neto a cobrar", 16.0),
        ("estado", "Estado", 14.0),
        ("cobrado", "Importe cobrado", 16.0),
        ("saldo", "Saldo pendiente", 16.0),
        ("rectificativa", "Rectificativa", 16.0),
        ("fecha_rect", "Fecha de la rectificativa", 14.0),
        ("motivo", "Motivo", 30.0),
    ]);
    let s = dashboard::read(db)?;
    let mut loose = dashboard::facturas::loose(db, &s)?;
    let recs = s
        .billed()
        .into_iter()
        .map(|mut b| {
            if let Some(l) = loose.remove(&b.quote) {
                (b.name, b.tax) = (l.name, l.tax);
                (b.base, b.vat) = (Some(l.base), Some(l.vat))
            }
            b
        })
        .map(|b| Rec {
            id: b.quote.clone(),
            label: format!("{} · {}", b.reference, b.name),
            date: b.date.clone(),
            cells: vec![
                V::text(&b.quote),
                V::text(&b.reference),
                date(&b.date),
                date(&b.due),
                V::text(&b.name),
                V::text(&b.tax),
                b.base.map_or(V::Empty, V::Money),
                b.vat.map_or(V::Empty, V::Money),
                V::Money(b.total),
                V::Money(b.withheld),
                V::Money(b.total - b.withheld),
                V::text(b.state.text()),
                V::Money(b.paid),
                V::Money(b.balance),
                V::text(&b.credit),
                date(&b.credit_date),
                V::text(&b.reason),
            ],
        })
        .collect();
    Ok(Data { cols, recs })
}
pub(super) fn receipts(db: &Database) -> Res<Data> {
    let cols = plain(&[
        ("factura", "Factura", 16.0),
        ("presupuesto", "Presupuesto", 14.0),
        ("fecha", "Fecha del cobro", 14.0),
        ("importe", "Importe", 16.0),
        ("por", "Registrado por", 26.0),
        ("concepto", "Concepto", 40.0),
    ]);
    let s = dashboard::read(db)?;
    let shown = dashboard::work::may_see_balances();
    let amount = |n| {
        if shown { web::money(n) } else { "—".into() }
    };
    let recs = s
        .cashed()
        .into_iter()
        .enumerate()
        .map(|(i, r)| Rec {
            id: format!("{}-{i}", r.quote),
            label: format!("{} · {}", r.reference, amount(r.amount)),
            date: r.at.get(..10).unwrap_or_default().to_owned(),
            cells: vec![
                V::text(&r.reference),
                V::text(&r.quote),
                date(&r.at),
                V::Money(r.amount),
                V::text(&r.by),
                V::text(&r.note),
            ],
        })
        .collect();
    Ok(Data { cols, recs })
}
pub(super) fn past(db: &Database) -> Res<Data> {
    let mut cols = cols(
        Kind::Invoices,
        &[
            ("id_crm", 12.0),
            ("numero", 16.0),
            ("serie", 8.0),
            ("cliente", 30.0),
            ("cliente_nif", 14.0),
            ("emision", 14.0),
            ("vencimiento", 14.0),
            ("base", 16.0),
            ("iva", 14.0),
            ("irpf", 14.0),
            ("total", 16.0),
            ("estado", 14.0),
            ("cobrado", 16.0),
            ("saldo", 16.0),
            ("observaciones", 40.0),
            ("id_externo", 14.0),
        ],
    );
    cols.push(("lote", "Importación n.º".into(), 12.0));
    let recs = history::past(db)
        .into_iter()
        .map(|p| Rec {
            id: p.id.to_string(),
            label: format!("{} · {}", p.reference(), p.name),
            date: p.date.clone(),
            cells: vec![
                V::Text(p.id.to_string()),
                V::text(&p.number),
                V::text(&p.series),
                V::text(&p.name),
                V::text(&p.tax),
                date(&p.date),
                date(&p.due),
                known(p.broken_down(), V::Money(p.base)),
                known(p.broken_down(), V::Money(p.vat)),
                known(p.broken_down(), V::Money(p.withheld)),
                V::Money(p.total),
                V::text(p.state.text()),
                V::Money(p.paid),
                V::Money(p.balance()),
                V::text(&p.notes),
                V::text(&p.ext),
                V::Int(p.batch as i64),
            ],
        })
        .collect();
    Ok(Data { cols, recs })
}
