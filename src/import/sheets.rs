//! Salida de tablas a CSV y a Excel, con protección frente a la inyección de fórmulas.
use crate::*;
use rust_xlsxwriter::{Color, Format, FormatAlign, FormatBorder, Workbook};

pub const NAVY: u32 = 0x0F3B32;
pub const ACCENT: u32 = 0xFFC32B;
pub const LINE: u32 = 0xE4E7EC;
pub const SOFT: u32 = 0xF2F4F7;

#[derive(Clone, Debug, PartialEq)]
pub enum V {
    Empty,
    Text(String),
    /// Importe en céntimos.
    Money(i64),
    Int(i64),
    Pct(i64),
    /// Fecha ISO (AAAA-MM-DD). Si no es válida se escribe como texto.
    Date(String),
    /// Minutos, que se muestran como horas decimales.
    Hours(u32),
    Bool(bool),
}
impl V {
    pub fn text(s: &str) -> V {
        if s.is_empty() {
            V::Empty
        } else {
            V::Text(s.to_owned())
        }
    }
}
pub struct Col {
    pub title: String,
    pub width: f64,
}
pub struct Table {
    /// Nombre de la hoja.
    pub name: String,
    pub cols: Vec<Col>,
    pub rows: Vec<Vec<V>>,
    /// Añadir una fila final con la suma de las columnas de importe.
    pub totals: bool,
}
/// Texto seguro para una celda: los que empiezan como una fórmula se anteponen con un apóstrofo.
pub fn neutral(v: &str) -> String {
    if v.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        format!("'{v}")
    } else {
        v.to_owned()
    }
}
fn quoted(v: &str) -> String {
    format!("\"{}\"", neutral(v).replace('"', "\"\""))
}
fn decimal(cents: i64) -> String {
    format!(
        "{}{},{:02}",
        if cents < 0 { "-" } else { "" },
        cents.unsigned_abs() / 100,
        cents.unsigned_abs() % 100
    )
}
fn hours(minutes: u32) -> String {
    let h = format!("{:.2}", f64::from(minutes) / 60.0);
    h.trim_end_matches('0')
        .trim_end_matches('.')
        .replace('.', ",")
}
/// CSV con punto y coma, BOM y saltos de línea de Windows: lo que Excel en español abre sin preguntar.
pub fn csv(t: &Table) -> Vec<u8> {
    let mut out = String::from("\u{feff}");
    out += &t
        .cols
        .iter()
        .map(|c| quoted(&c.title))
        .collect::<Vec<_>>()
        .join(";");
    out += "\r\n";
    for row in &t.rows {
        let cells: Vec<String> = row
            .iter()
            .map(|v| match v {
                V::Empty => String::new(),
                V::Text(s) => quoted(s),
                V::Money(c) => decimal(*c),
                V::Int(n) | V::Pct(n) => n.to_string(),
                V::Date(d) => quoted(d),
                V::Hours(m) => hours(*m),
                V::Bool(b) => if *b { "Sí" } else { "No" }.into(),
            })
            .collect();
        out += &cells.join(";");
        out += "\r\n";
    }
    out.into_bytes()
}
pub fn header_format() -> Format {
    Format::new()
        .set_bold()
        .set_font_color(Color::RGB(0xFFFFFF))
        .set_background_color(Color::RGB(NAVY))
        .set_align(FormatAlign::VerticalCenter)
        .set_border_bottom(FormatBorder::Medium)
        .set_border_color(Color::RGB(ACCENT))
}
pub fn fail<E: std::fmt::Display>(e: E) -> String {
    eprintln!("xlsx: {e}");
    "No se ha podido generar el archivo de Excel.".into()
}
/// Libro de Excel con cabecera fija, filtros, anchos, formatos de importe y fechas reales.
pub fn xlsx(t: &Table) -> Res<Vec<u8>> {
    let mut book = Workbook::new();
    let _ = std::fs::create_dir_all(super::wizard::TMP);
    let _ = book.set_tempdir(super::wizard::TMP);
    let sheet = book.add_worksheet_with_constant_memory().map_err(fail)?;
    sheet.set_name(&t.name).map_err(fail)?;
    let head = header_format();
    let money = Format::new().set_num_format("#,##0.00 \"€\"");
    let date = Format::new().set_num_format("dd/mm/yyyy");
    let pct = Format::new().set_num_format("0\" %\"");
    let hour = Format::new().set_num_format("0.00");
    for (i, c) in t.cols.iter().enumerate() {
        sheet.set_column_width(i as u16, c.width).map_err(fail)?;
    }
    sheet.set_row_height(0, 22).map_err(fail)?;
    for (i, c) in t.cols.iter().enumerate() {
        sheet
            .write_string_with_format(0, i as u16, &c.title, &head)
            .map_err(fail)?;
    }
    let mut sums = vec![None::<i64>; t.cols.len()];
    for (r, row) in t.rows.iter().enumerate() {
        let r = r as u32 + 1;
        for (c, v) in row.iter().enumerate() {
            let col = c as u16;
            match v {
                V::Empty => {}
                // Siempre como texto: Excel no interpreta nunca el contenido como fórmula.
                V::Text(s) => {
                    sheet.write_string(r, col, s.as_str()).map_err(fail)?;
                }
                V::Money(n) => {
                    if let Some(sum) = sums.get_mut(c) {
                        *sum = Some(sum.unwrap_or(0) + n)
                    }
                    sheet
                        .write_number_with_format(r, col, *n as f64 / 100.0, &money)
                        .map_err(fail)?;
                }
                V::Int(n) => {
                    sheet.write_number(r, col, *n as f64).map_err(fail)?;
                }
                V::Pct(n) => {
                    sheet
                        .write_number_with_format(r, col, *n as f64, &pct)
                        .map_err(fail)?;
                }
                V::Date(d) => match NaiveDate::parse_from_str(d, "%Y-%m-%d") {
                    Ok(day) => {
                        sheet
                            .write_datetime_with_format(r, col, day, &date)
                            .map_err(fail)?;
                    }
                    Err(_) => {
                        sheet.write_string(r, col, d.as_str()).map_err(fail)?;
                    }
                },
                V::Hours(m) => {
                    sheet
                        .write_number_with_format(r, col, f64::from(*m) / 60.0, &hour)
                        .map_err(fail)?;
                }
                V::Bool(b) => {
                    sheet
                        .write_string(r, col, if *b { "Sí" } else { "No" })
                        .map_err(fail)?;
                }
            }
        }
    }
    let last = t.rows.len() as u32;
    if t.totals && !t.rows.is_empty() && sums.iter().any(Option::is_some) {
        let bold = Format::new()
            .set_bold()
            .set_background_color(Color::RGB(SOFT));
        let total = Format::new()
            .set_bold()
            .set_background_color(Color::RGB(SOFT))
            .set_num_format("#,##0.00 \"€\"");
        for c in 0..t.cols.len() {
            match sums[c] {
                Some(n) => sheet
                    .write_number_with_format(last + 1, c as u16, n as f64 / 100.0, &total)
                    .map_err(fail)?,
                None => sheet
                    .write_string_with_format(
                        last + 1,
                        c as u16,
                        if c == 0 { "Total" } else { "" },
                        &bold,
                    )
                    .map_err(fail)?,
            };
        }
    }
    if !t.cols.is_empty() {
        sheet
            .autofilter(0, 0, last.max(1), t.cols.len() as u16 - 1)
            .map_err(fail)?;
    }
    sheet.set_freeze_panes(1, 0).map_err(fail)?;
    book.save_to_buffer().map_err(fail)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn csv_neutralises_formulas_and_keeps_numbers() {
        let t = Table {
            name: "Datos".into(),
            cols: vec![
                Col {
                    title: "Nombre".into(),
                    width: 20.0,
                },
                Col {
                    title: "Importe".into(),
                    width: 12.0,
                },
                Col {
                    title: "Teléfono".into(),
                    width: 12.0,
                },
            ],
            rows: vec![
                vec![
                    V::text("=HYPERLINK(\"http://x\")"),
                    V::Money(-123456),
                    V::text("+34 600 111 222"),
                ],
                vec![V::text("Ana; \"la\" jefa"), V::Money(5), V::text("0034600")],
            ],
            totals: false,
        };
        let out = String::from_utf8(csv(&t)).unwrap();
        assert!(out.starts_with('\u{feff}'));
        assert!(out.contains("\"'=HYPERLINK(\"\"http://x\"\")\";-1234,56;\"'+34 600 111 222\""));
        assert!(out.contains("\"Ana; \"\"la\"\" jefa\";0,05;\"0034600\""));
    }
    #[test]
    fn xlsx_is_a_zip_without_formulas() {
        let t = Table {
            name: "Datos".into(),
            cols: vec![
                Col {
                    title: "Nombre".into(),
                    width: 20.0,
                },
                Col {
                    title: "Total".into(),
                    width: 12.0,
                },
                Col {
                    title: "Fecha".into(),
                    width: 12.0,
                },
            ],
            rows: vec![vec![
                V::text("=1+1"),
                V::Money(1000),
                V::Date("2026-12-20".into()),
            ]],
            totals: true,
        };
        let bytes = xlsx(&t).unwrap();
        assert!(bytes.starts_with(b"PK"));
        let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        let mut xml = String::new();
        std::io::Read::read_to_string(
            &mut zip.by_name("xl/worksheets/sheet1.xml").unwrap(),
            &mut xml,
        )
        .unwrap();
        assert!(!xml.contains("<f>"), "no debe haber fórmulas");
    }
}
