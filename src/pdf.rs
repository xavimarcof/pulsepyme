//! Los PDF que salen de un presupuesto: el propio presupuesto, su contrato y el borrador de
//! prueba de la factura, que no tiene validez fiscal.
use super::*;
use dashboard::facturas::Draft;
use genpdf::{
    Document, Element,
    elements::{Break, Paragraph},
    style::{Color, Style},
};
use std::collections::BTreeSet;
use web::amount;

mod layout;
use layout::{Rows, Sheet, left, plain, right, soft, text};

// ── Presupuesto y contrato ──

/// Lo que recibe el cliente: quién se lo manda, para quién es, los conceptos y sus totales. Con
/// `contract`, además, las cláusulas y la firma. Nada de esto entra en la huella del contrato, que es la de
/// los datos guardados.
pub fn document(c: &Contact, q: &Quote, contract: bool) -> Res<Vec<u8>> {
    let kind = if contract { "Contrato" } else { "Presupuesto" };
    let company = control::current();
    let brand = control::brand();
    let mut doc = blank(&q.number)?;
    doc.set_page_decorator(Sheet::new(format!("{brand} · {kind} {}", q.number)));
    letterhead(&mut doc, &company, q, kind);
    addressee(&mut doc, c, q);
    concepts(&mut doc, q);
    sums(&mut doc, q);
    if !q.terms.is_empty() {
        section(&mut doc, "Condiciones", &q.terms)
    }
    if contract {
        let d = docs::checked(q)?;
        section(&mut doc, "Condiciones contractuales", &d.body);
        signature(&mut doc, d)
    }
    bytes(doc)
}
/// El presupuesto tal como lo recibe el cliente. Un borrador lo pone en el documento; este no, porque sale a la
/// vez que se marca como «Enviado».
pub fn offer(c: &Contact, q: &Quote) -> Res<Vec<u8>> {
    let mut q = q.clone();
    if q.status == QuoteStatus::Draft {
        q.status = QuoteStatus::Sent
    }
    document(c, &q, false)
}
fn day(iso: &str) -> String {
    iso.parse::<NaiveDate>()
        .map_or_else(|_| iso.to_owned(), dates::long)
}
/// Arriba, quien emite a la izquierda y el documento a la derecha.
fn letterhead(doc: &mut Document, company: &control::Company, q: &Quote, kind: &str) {
    let mut facts = vec![right(q.number.clone(), plain(11).bold())];
    facts.push(right(day(&q.date), soft(10)));
    if !q.expires.is_empty() {
        let until = format!("Válido hasta el {}", day(&q.expires));
        facts.push(right(until, soft(10)))
    }
    // Enviado es lo normal en un documento que llega: solo se dice lo demás.
    if q.status != QuoteStatus::Sent {
        facts.push(right(q.status.to_string(), plain(10).bold()))
    }
    let mut facts = facts.into_iter();
    let mut rows = vec![vec![
        left(control::brand(), plain(16).bold()),
        right(kind, plain(20).bold()),
    ]];
    let mut lines = company.letterhead().into_iter();
    loop {
        let (a, b) = (lines.next(), facts.next());
        if a.is_none() && b.is_none() {
            break;
        }
        rows.push(vec![
            left(a.unwrap_or_default(), soft(9)),
            b.unwrap_or_else(|| right("", soft(9))),
        ])
    }
    doc.push(Rows::new(&[0.0, 74.0], rows));
}
/// A quién va dirigido: la persona, su empresa y su correo.
fn addressee(doc: &mut Document, c: &Contact, q: &Quote) {
    let (name, email) = q.recipient(c);
    doc.push(Break::new(1.5));
    doc.push(text("Cliente", soft(9)));
    doc.push(text(name, plain(13).bold()));
    for line in [c.company.as_str(), email] {
        if !line.is_empty() && line != name {
            doc.push(text(line, plain(10)))
        }
    }
    doc.push(Break::new(1.5));
}
/// Milímetros de cada columna: el concepto ocupa lo que queda.
const COLUMNS: [f64; 5] = [0.0, 20.0, 31.0, 15.0, 35.0];
fn concepts(doc: &mut Document, q: &Quote) {
    let head = ["Concepto", "Cantidad", "Precio", "IVA", "Importe"];
    let head = head.iter().enumerate().map(|(i, label)| match i {
        0 => left(*label, soft(9)),
        _ => right(*label, soft(9)),
    });
    let rows = q.lines().into_iter().map(|l| {
        vec![
            left(l.item, plain(10)),
            right(l.qty.to_string(), plain(10)),
            right(amount(l.unit), plain(10)),
            right(format!("{} %", l.rate), plain(10)),
            right(amount(l.unit * l.qty), plain(10)),
        ]
    });
    doc.push(Rows::new(&COLUMNS, rows.collect()).table(head.collect()));
}
/// La base, el IVA de cada tipo y el total, a la derecha y siempre juntos.
fn sums(doc: &mut Document, q: &Quote) {
    let mut rates = std::collections::BTreeMap::<i64, (i64, i64)>::new();
    for l in q.lines() {
        let sum = rates.entry(l.rate).or_default();
        sum.0 += l.unit * l.qty;
        sum.1 += l.tax()
    }
    let row = |label: String, n: i64, style: Style| {
        vec![
            left("", style),
            right(label, style),
            right(amount(n), style),
        ]
    };
    let mut rows = vec![row("Base imponible".into(), q.total - q.tax, plain(10))];
    let several = rates.len() > 1;
    for (rate, (base, tax)) in rates.into_iter().rev() {
        let label = if several {
            format!("IVA {rate} % de {}", amount(base))
        } else {
            format!("IVA {rate} %")
        };
        rows.push(row(label, tax, plain(10)))
    }
    rows.push(row("Total".into(), q.total, plain(14).bold()));
    doc.push(Break::new(0.6));
    doc.push(Rows::new(&[0.0, 62.0, 48.0], rows).together());
}
fn section(doc: &mut Document, title: &str, body: &str) {
    doc.push(Break::new(1.5));
    doc.push(text(title, plain(12).bold()));
    doc.push(Break::new(0.3));
    doc.push(text(body, plain(10)));
}
/// Quién aceptó, cuándo y cómo, y la huella de lo que aceptó. Lo guardado no se toca.
fn signature(doc: &mut Document, d: &docs::Contract) {
    let mut rows = vec![vec![left("Firma", plain(12).bold())]];
    match d.signature.as_deref() {
        None => rows.push(vec![left("Pendiente de firma", plain(10))]),
        Some(sig) => match docs::accepted(sig) {
            Some(a) => {
                let at = format!(
                    "{} a las {}",
                    dates::long(a.at.date_naive()),
                    a.at.format("%H:%M")
                );
                rows.push(vec![left(a.who, plain(11).bold())]);
                rows.push(vec![left(format!("{at} · {}", a.how), plain(10))])
            }
            None => rows.push(vec![left(sig, plain(10))]),
        },
    }
    let mark = format!("Huella de esta versión (SHA-256): {}", d.hash);
    rows.push(vec![left(mark, soft(8))]);
    doc.push(Break::new(1.5));
    doc.push(Rows::new(&[0.0], rows).together());
}
/// Documento vacío. La letra va dentro del programa: así los PDF salen igual en cualquier equipo.
fn blank(number: &str) -> Res<Document> {
    use genpdf::fonts::{FontData, FontFamily};
    let font = |bytes: &[u8]| FontData::new(bytes.to_vec(), None).map_err(err);
    let regular = font(include_bytes!("pdf/LiberationSans-Regular.ttf"))?;
    let bold = font(include_bytes!("pdf/LiberationSans-Bold.ttf"))?;
    // Ningún documento usa cursiva.
    let font = FontFamily {
        italic: regular.clone(),
        bold_italic: bold.clone(),
        regular,
        bold,
    };
    let mut doc = Document::new(font);
    doc.set_title(format!("{} | {}", control::brand(), number));
    doc.set_minimal_conformance();
    doc.set_line_spacing(1.3);
    Ok(doc)
}
fn bytes(doc: Document) -> Res<Vec<u8>> {
    let mut bytes = Vec::new();
    doc.render(&mut bytes).map_err(err)?;
    lighter(&bytes)
}
/// El mismo documento sin las letras que no usa y comprimido: van enteras y sueltas, y pasaba de megabyte y medio.
fn lighter(bytes: &[u8]) -> Res<Vec<u8>> {
    let mut file = lopdf::Document::load_mem(bytes).map_err(err)?;
    let mut used = BTreeSet::new();
    for page in file.get_pages().into_values() {
        let content = file.get_and_decode_page_content(page).map_err(err)?;
        let fonts = content.operations.iter().filter(|o| o.operator == "Tf");
        used.extend(fonts.filter_map(|o| Some(o.operands.first()?.as_name().ok()?.to_vec())))
    }
    let listed = |o: &lopdf::Object| o.as_dict().ok()?.get(b"Font").ok()?.as_reference().ok();
    let lists: BTreeSet<_> = file.objects.values().filter_map(listed).collect();
    for list in lists {
        let Ok(fonts) = file.get_object_mut(list).and_then(|o| o.as_dict_mut()) else {
            continue;
        };
        let names: Vec<_> = fonts.iter().map(|(name, _)| name.clone()).collect();
        for name in names.iter().filter(|n| !used.contains(*n)) {
            fonts.remove(name);
        }
    }
    file.prune_objects();
    file.compress();
    let mut light = Vec::new();
    file.save_to(&mut light).map_err(err)?;
    Ok(light)
}

// ── Borrador de la factura ──

pub fn draft(c: &Contact, q: &Quote, fiscal: Option<&Draft>) -> Res<Vec<u8>> {
    let mut doc = blank(&q.number)?;
    let mut pages = genpdf::SimplePageDecorator::new();
    pages.set_margins(18);
    let brand = control::brand();
    pages.set_header(move |i| {
        Paragraph::new(format!(
            "{brand} / BORRADOR DE FACTURA · SIN VALIDEZ FISCAL · pág. {i}"
        ))
        .styled(Style::new().bold().with_color(Color::Rgb(187, 66, 21)))
    });
    doc.set_page_decorator(pages);
    draft_heading(&mut doc, q, fiscal);
    recipient(&mut doc, c, q, fiscal);
    lines(&mut doc, q);
    totals(&mut doc, q, fiscal);
    terms(&mut doc, q);
    bytes(doc)
}
fn title() -> Style {
    Style::new()
        .bold()
        .with_font_size(22)
        .with_color(Color::Rgb(15, 43, 36))
}
fn draft_heading(doc: &mut Document, q: &Quote, fiscal: Option<&Draft>) {
    doc.push(Break::new(1));
    doc.push(layout::text("PRUEBA · NO EMITIDA", title()));
    doc.push(layout::text(
        fiscal.map_or_else(|| control::current().issuer(), |f| f.issuer.clone()),
        Style::new(),
    ));
    doc.push(layout::text(
        format!("Presupuesto de origen {} · {}", q.number, q.date),
        Style::new(),
    ));
}
/// A quién va dirigido.
fn recipient(doc: &mut Document, c: &Contact, q: &Quote, fiscal: Option<&Draft>) {
    let (n, e) = q.recipient(c);
    doc.push(Break::new(1));
    doc.push(layout::text(
        fiscal.map_or(n, |f| &f.name),
        Style::new().bold().with_font_size(15),
    ));
    doc.push(layout::text(e.to_owned(), Style::new()));
    if let Some(f) = fiscal {
        doc.push(layout::text(
            format!("NIF {} · {}", f.tax, f.address),
            Style::new(),
        ));
        doc.push(layout::text(
            format!("Fecha de operación · {}", f.operation),
            Style::new(),
        ));
    }
}
fn lines(doc: &mut Document, q: &Quote) {
    for (i, l) in q.lines().iter().enumerate() {
        doc.push(Break::new(1));
        doc.push(layout::text(
            format!("{:02}    {}", i + 1, l.item),
            Style::new().bold(),
        ));
        doc.push(layout::text(
            format!(
                "{} × {}     +     IVA {} % ({})     =     {}",
                l.qty,
                amount(l.unit),
                l.rate,
                amount(l.tax()),
                amount(l.total())
            ),
            Style::new(),
        ));
    }
}
fn totals(doc: &mut Document, q: &Quote, fiscal: Option<&Draft>) {
    doc.push(Break::new(1));
    doc.push(layout::text(
        format!(
            "Base imponible {}     /     IVA {}",
            amount(q.total - q.tax),
            amount(q.tax)
        ),
        Style::new(),
    ));
    doc.push(layout::text(
        format!("Total   {}", amount(q.total)),
        title(),
    ));
    if let Some(f) = fiscal {
        doc.push(layout::text(
            format!(
                "Retención IRPF {} · Neto a cobrar {}",
                amount(f.withheld),
                amount(q.total - f.withheld)
            ),
            Style::new().bold(),
        ));
    }
}
fn terms(doc: &mut Document, q: &Quote) {
    if q.terms.is_empty() {
        return;
    }
    doc.push(Break::new(1));
    doc.push(layout::text("Condiciones", Style::new().bold()));
    doc.push(layout::text(q.terms.clone(), Style::new()));
}
#[cfg(test)]
mod tests {
    use super::*;
    fn quote(lines: usize, item: &str) -> Quote {
        let line = |i: usize| serde_json::json!({"item": format!("{i} {item}"), "unit": 987_654_321, "rate": ([21, 10, 4][i % 3]), "qty": 99});
        let mut q: Quote = serde_json::from_value(serde_json::json!({
            "number": "P-0001-001", "date": "2026-12-24", "item": "Primero", "qty": 1, "unit": 100, "rate": 21,
            "tax": 21, "total": 121, "status": "Aceptado", "extra": (1..lines).map(line).collect::<Vec<_>>()
        }))
        .unwrap();
        q.total = q.lines().iter().map(sales::Line::total).sum();
        q
    }
    fn pages(bytes: &[u8]) -> usize {
        let text = String::from_utf8_lossy(bytes);
        text.matches("/Type/Page").count() - text.matches("/Type/Pages").count()
    }
    #[test]
    fn un_presupuesto_largo_ocupa_varias_paginas() {
        let c = Contact {
            name: "Marta".into(),
            company: "Clínica".into(),
            ..Default::default()
        };
        assert_eq!(pages(&document(&c, &quote(2, "corto"), false).unwrap()), 1);
        // Cincuenta conceptos de los más largos, con una palabra que no cabe en su columna.
        let item = format!("{} {}", "Consultoría ".repeat(60), "Ñ".repeat(200));
        let mut q = quote(50, &item);
        q.terms = "Una condición larga. ".repeat(400);
        assert!(pages(&document(&c, &q, false).unwrap()) > 10);
    }
    #[test]
    fn un_concepto_mas_alto_que_la_pagina_sigue_en_la_siguiente() {
        let c = Contact {
            name: "Marta".into(),
            ..Default::default()
        };
        let mut q = quote(2, "corto");
        q.item = vec!["Pieza"; 199].join("\n");
        let of = |q: &Quote| pages(&document(&c, q, false).unwrap());
        assert_eq!(of(&q), 5);
        q.item = vec!["Pieza"; 20].join("\n");
        assert_eq!(of(&q), 1);
    }
    #[test]
    fn el_pdf_va_comprimido_y_solo_con_las_letras_que_usa() {
        let c = Contact {
            name: "Marta".into(),
            ..Default::default()
        };
        let bytes = document(&c, &quote(2, "corto"), false).unwrap();
        assert!(bytes.len() < 600_000, "{} bytes", bytes.len());
        let file = lopdf::Document::load_mem(&bytes).unwrap();
        let has = |o: &lopdf::Object| o.as_dict().is_ok_and(|d| d.has(b"FontFile2"));
        assert_eq!(file.objects.values().filter(|o| has(o)).count(), 2);
    }
    #[test]
    fn el_que_recibe_el_cliente_no_dice_que_es_un_borrador() {
        let c = Contact {
            name: "Marta".into(),
            ..Default::default()
        };
        let read = |bytes: Vec<u8>| {
            let file = lopdf::Document::load_mem(&bytes).unwrap();
            let pages = file.get_pages().into_values();
            let all = pages.map(|p| file.get_page_content(p).unwrap());
            all.collect::<Vec<_>>()
        };
        let as_is = |status| {
            let mut q = quote(2, "corto");
            q.status = status;
            let plain = read(document(&c, &q, false).unwrap());
            (plain, read(offer(&c, &q).unwrap()), q.status)
        };
        let (draft, offered, kept) = as_is(QuoteStatus::Draft);
        let (sent, again, _) = as_is(QuoteStatus::Sent);
        assert_ne!(draft, sent);
        assert_eq!(offered, sent);
        assert_eq!(again, sent);
        assert_eq!(kept, QuoteStatus::Draft);
        // Uno rechazado sigue diciendo que lo está.
        let (rejected, offered, _) = as_is(QuoteStatus::Rejected);
        assert_ne!(rejected, sent);
        assert_eq!(offered, rejected);
    }
    #[test]
    fn el_pdf_de_un_contrato_no_cambia_su_huella_y_exige_que_cuadre() {
        let mut c = Contact {
            name: "Marta".into(),
            quotes: vec![quote(3, "concepto")],
            ..Default::default()
        };
        let action = Action {
            op: Op::Contract,
            text: "PRIMERA. Objeto.\n\nSEGUNDA. Plazo.".into(),
            ..Default::default()
        };
        docs::update(&mut c, &action).unwrap();
        let before = serde_json::to_string(&c.quotes[0]).unwrap();
        assert_eq!(pages(&document(&c, &c.quotes[0], true).unwrap()), 1);
        assert_eq!(serde_json::to_string(&c.quotes[0]).unwrap(), before);
        assert!(docs::checked(&c.quotes[0]).is_ok());
        c.quotes[0].total += 1;
        assert!(document(&c, &c.quotes[0], true).is_err());
    }
}
