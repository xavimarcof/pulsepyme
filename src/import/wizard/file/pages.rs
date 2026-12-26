//! Página del paso 3: resumen y vista previa del archivo, y el formulario para leerlo de otra forma.
use super::*;
use crate::import::wizard::pages::{frame, gone, letter, option, size};
use web::esc;

fn delimiter_name(d: &str) -> &'static str {
    match d {
        ";" => "punto y coma (;)",
        "," => "coma (,)",
        "\t" => "tabulador",
        "|" => "barra vertical (|)",
        _ => "—",
    }
}
/// Tabla con las primeras filas del archivo, tal como se han leído.
fn preview(d: &Draft, take: usize) -> String {
    let rows = lines(&d.dir.join("rows.jsonl"), d.header_row + 1, take);
    let cols = d.headers.len().min(30);
    let mut s = String::from(
        "<div class=sheetview tabindex=0 role=region aria-label='Vista previa del archivo'><table><thead><tr><th class=n>Fila</th>",
    );
    for (i, h) in d.headers.iter().take(cols).enumerate() {
        s += &format!(
            "<th><small>{}</small>{}</th>",
            letter(i),
            if h.is_empty() {
                "<i>sin título</i>".into()
            } else {
                esc(h)
            }
        )
    }
    s += "</tr></thead><tbody>";
    let mut shown = 0;
    for (i, row) in rows.iter().enumerate() {
        if row.iter().all(|c| Cell::raw(c).is_empty()) {
            continue;
        }
        shown += 1;
        s += &format!("<tr><td class=n>{}</td>", d.header_row + 2 + i);
        for c in 0..cols {
            let cell = row.get(c).map(|c| Cell::raw(c));
            let text = cell.map(|c| c.show()).unwrap_or_default();
            let short: String = text.chars().take(60).collect();
            s += &format!(
                "<td{}>{}{}</td>",
                if cell.is_some_and(|c| matches!(c.kind, CellKind::Number | CellKind::Date)) {
                    " class=n"
                } else {
                    ""
                },
                esc(&short),
                if text.chars().count() > 60 { "…" } else { "" }
            )
        }
        s += "</tr>";
    }
    if shown == 0 {
        s += &format!(
            "<tr><td colspan={}>No hay filas con datos debajo de los encabezados.</td></tr>",
            cols + 1
        )
    }
    s += "</tbody></table></div>";
    if d.headers.len() > cols {
        s += &format!(
            "<p class=fine>Se muestran las primeras {cols} columnas de {}.</p>",
            d.headers.len()
        )
    }
    s
}
/// Ejemplos de cómo se leerán las fechas y los importes con la configuración elegida.
fn reading(d: &Draft) -> String {
    let mut out = String::new();
    let (mut dates, mut amounts) = (0, 0);
    for (i, values) in d.samples.iter().enumerate() {
        let Some(v) = values.iter().find(|v| !v.is_empty()) else {
            continue;
        };
        let name = if d.headers[i].is_empty() {
            format!("Columna {}", letter(i))
        } else {
            d.headers[i].clone()
        };
        let looks_date = values
            .iter()
            .take(8)
            .filter(|v| values::date(Cell::text(v), d.dates).is_ok())
            .count()
            * 2
            > values.len().min(8);
        let has_sep = values.iter().take(8).any(|v| v.contains(['.', ',']));
        let looks_money = !looks_date
            && has_sep
            && values
                .iter()
                .take(8)
                .filter(|v| values::money(Cell::text(v), d.numbers).is_ok())
                .count()
                * 2
                > values.len().min(8);
        if looks_date && dates < 3 {
            let pick = values
                .iter()
                .find(|v| values::date_ambiguous(v))
                .unwrap_or(v);
            if let Ok(iso) = values::date(Cell::text(pick), d.dates) {
                dates += 1;
                out += &format!(
                    "<div class=row><div><b>{}</b><small>Fecha</small></div><span>{} {} <b>{}</b></span></div>",
                    esc(&name),
                    esc(pick),
                    ui::icon("arrow-right"),
                    ui::date(&iso)
                )
            }
        } else if looks_money && amounts < 3 {
            if let Ok((cents, _)) = values::money(Cell::text(v), d.numbers) {
                amounts += 1;
                out += &format!(
                    "<div class=row><div><b>{}</b><small>Número</small></div><span>{} {} <b>{}</b></span></div>",
                    esc(&name),
                    esc(v),
                    ui::icon("arrow-right"),
                    values::euros(cents)
                )
            }
        }
    }
    if out.is_empty() {
        return String::new();
    }
    format!(
        "<article><h2>Así se leerán las fechas y los números</h2><p>Si alguna interpretación no es correcta, cambia el formato arriba y actualiza la vista previa.</p>{out}</article>"
    )
}
pub async fn file_page(Path(id): Path<String>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    with(&id, |d| {
        let body = format!(
            "{}<article><h2>{}{}</h2><p>{}</p>{}</article><article><h2>Vista previa</h2><p>Primeras filas tal como se han leído. Comprueba que los encabezados están en su sitio.</p>{}</article>{}",
            warnings(&d.meta),
            ui::icon("file-spreadsheet"),
            esc(&d.file),
            facts(d),
            settings(d),
            preview(d, 12),
            reading(d),
        );
        frame(
            d,
            3,
            "Configura el archivo",
            "Indica dónde están los encabezados y cómo leer fechas y números.",
            &body,
        )
        .into_response()
    })
    .unwrap_or_else(gone)
}
/// Lo que se ha dejado fuera al leer el archivo o puede dar problemas después.
fn warnings(m: &worker::Meta) -> String {
    let mut warn = String::new();
    if m.more_rows {
        warn += &note(
            "bad",
            &format!(
                "<p>El archivo tiene más de {} filas. Para no dejar datos fuera, divídelo en varios archivos e impórtalos uno a uno.</p>",
                thousands(MAX_ROWS)
            ),
        )
    }
    if m.more_cols {
        warn += &note(
            "warn",
            &format!(
                "<p>El archivo tiene más de {MAX_COLS} columnas. Solo se han leído las {MAX_COLS} primeras: si necesitas alguna de las siguientes, muévela al principio de la hoja.</p>"
            ),
        )
    }
    if m.long_cells > 0 {
        warn += &note(
            "warn",
            &format!(
                "<p>{} más de {} caracteres. Esas filas se marcarán con un error en la revisión para que decidas qué hacer: no se recorta ni se descarta nada sin avisarte.</p>",
                if m.long_cells == 1 {
                    "Hay 1 celda con".to_owned()
                } else {
                    format!("Hay {} celdas con", thousands(m.long_cells))
                },
                thousands(MAX_CELL)
            ),
        )
    }
    if m.formulas > 0 {
        warn += &note(
            "info",
            &format!(
                "<p>El archivo contiene {}. No se ejecutan: se usa el último valor que guardó tu programa de hojas de cálculo.</p>",
                plural(m.formulas, "fórmula", "fórmulas")
            ),
        )
    }
    if m.macros {
        warn += &note(
            "info",
            "<p>El libro contiene macros. Se ignoran por completo: solo se leen los valores de las celdas.</p>",
        )
    }
    if m.error_cells > 0 {
        warn += &note(
            "warn",
            &format!(
                "<p>Hay {} con un error de Excel (por ejemplo #N/D o #¡REF!). Se tratarán como celdas vacías o como error, según el campo.</p>",
                plural(m.error_cells, "celda", "celdas")
            ),
        )
    }
    if m.format == Some(Format::Csv) && (!m.delimiter_sure || !m.encoding_sure) {
        warn += &note(
            "warn",
            "<p>No hemos podido deducir con seguridad el separador o la codificación. Comprueba en la vista previa que las columnas y los acentos se ven bien; si no, elígelos tú.</p>",
        )
    }
    warn
}
/// Resumen del archivo en una línea.
fn facts(d: &Draft) -> String {
    let m = &d.meta;
    format!(
        "{} · {}{} · {} con datos · {}",
        size(d.size),
        match m.format {
            Some(Format::Xlsx) => "Excel (XLSX)".to_owned(),
            Some(Format::Xls) => "Excel 97-2003 (XLS)".to_owned(),
            Some(Format::Csv) | None =>
                format!("Texto separado por {}", delimiter_name(&m.delimiter)),
        },
        if m.sheets.len() > 1 {
            format!(" · hoja «{}» de {}", esc(&m.sheet), m.sheets.len())
        } else {
            String::new()
        },
        plural(m.rows.saturating_sub(d.header_row + 1), "fila", "filas"),
        plural(d.headers.len(), "columna", "columnas"),
    )
}
/// Lista desplegable: `options` son valor, etiqueta y si es la elegida.
fn select(label: &str, name: &str, options: &[(&str, &str, bool)]) -> String {
    let list: String = options.iter().map(|(v, l, on)| option(v, l, *on)).collect();
    format!("<label>{label}<select name={name}>{list}</select></label>")
}
/// Formulario con todo lo que cambia la lectura del archivo.
fn settings(d: &Draft) -> String {
    let m = &d.meta;
    let mut form = format!(
        "<form method=post action='{BASE}/i/{}/archivo' class=expform>",
        d.id
    );
    if m.sheets.len() > 1 {
        let sheets: Vec<_> = m
            .sheets
            .iter()
            .map(|s| (s.as_str(), s.as_str(), *s == m.sheet))
            .collect();
        form += &select("Hoja", "hoja", &sheets)
    }
    form += &header_choice(d);
    if m.format == Some(Format::Csv) {
        form += &text_format(d)
    }
    form += &select(
        "Formato de los números",
        "numeros",
        &[
            (Numbers::Auto, "Automático"),
            (Numbers::Spanish, "1.234,56 (España)"),
            (Numbers::English, "1,234.56 (internacional)"),
        ]
        .map(|(n, label)| (n.slug(), label, d.numbers == n)),
    );
    form += &select(
        "Formato de las fechas",
        "fechas",
        &[
            (Dates::Auto, "Automático"),
            (Dates::DayFirst, "Día/mes/año (20/12/2026)"),
            (Dates::MonthFirst, "Mes/día/año (12/20/2026)"),
        ]
        .map(|(n, label)| (n.slug(), label, d.dates == n)),
    );
    form + &format!(
        "<div class=acts><button class=primary name=op value={}{}>Continuar {}</button><button name=op value={}>{}Actualizar vista previa</button></div></form>",
        FileOp::Next,
        if m.more_rows { " disabled" } else { "" },
        ui::icon("arrow-right"),
        FileOp::Preview,
        ui::icon("refresh-cw"),
    )
}
/// Fila de encabezados: se elige viendo lo que contiene cada una.
fn header_choice(d: &Draft) -> String {
    let mut s = String::from("<label>Fila de encabezados<select name=cabecera>");
    let heads = lines(&d.dir.join("rows.jsonl"), 0, 20);
    for (i, row) in heads.iter().enumerate() {
        let cells: Vec<String> = row
            .iter()
            .map(|c| Cell::raw(c).show())
            .filter(|c| !c.is_empty())
            .take(4)
            .collect();
        if cells.is_empty() && i != d.header_row {
            continue;
        }
        let text: String = cells.join(" · ").chars().take(70).collect();
        let text = if text.is_empty() { "vacía" } else { &text };
        s += &option(
            &(i + 1).to_string(),
            &format!("Fila {} — {text}", i + 1),
            i == d.header_row,
        )
    }
    s + "</select></label>"
}
/// Separador y codificación, solo para los archivos de texto.
fn text_format(d: &Draft) -> String {
    let m = &d.meta;
    let chosen = d.delimiter.map(|c| c.to_string()).unwrap_or_default();
    let auto = format!("Automático · {}", delimiter_name(&m.delimiter));
    let mut delimiters = vec![("", auto.as_str(), chosen.is_empty())];
    for (v, c) in [("pc", ";"), ("coma", ","), ("tab", "\t"), ("barra", "|")] {
        delimiters.push((v, delimiter_name(c), chosen == c))
    }
    let encoding = d.encoding.as_deref().unwrap_or_default();
    let auto = format!("Automática · {}", m.encoding);
    let mut encodings = vec![("", auto.as_str(), encoding.is_empty())];
    for (v, label) in [
        ("utf-8", "UTF-8"),
        ("windows-1252", "Windows-1252 (Excel en Windows)"),
    ] {
        encodings.push((v, label, encoding == v))
    }
    select("Separador de columnas", "separador", &delimiters)
        + &select("Codificación del texto", "codificacion", &encodings)
}
pub async fn file_save(Path(id): Path<String>, Form(f): Form<Fields>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    match configure(&id, &f).await {
        None => gone(),
        Some(true) => Redirect::to(&format!("{BASE}/i/{id}/columnas")).into_response(),
        Some(false) => Redirect::to(&format!("{BASE}/i/{id}/archivo")).into_response(),
    }
}
