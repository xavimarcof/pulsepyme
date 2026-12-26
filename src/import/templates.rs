//! Plantillas descargables para cada tipo de dato.
//!
//! El libro de Excel trae tres hojas: «Datos» (vacía, con encabezados, formatos y listas),
//! «Instrucciones» y «Ejemplos». El importador lee «Datos» y nunca importa «Ejemplos».
use super::fields::{self, Field, Kind, Ty};
use super::sheets::{self, ACCENT, LINE, NAVY, SOFT, fail};
use crate::*;
use rust_xlsxwriter::{
    Color, DataValidation, DataValidationErrorStyle, DocProperties, Format, FormatAlign,
    FormatBorder, Note, Workbook, Worksheet,
};

mod pages;
pub use pages::download;

/// Filas de la hoja «Datos» que llevan formato y listas desplegables.
const ROWS: u32 = 2000;

fn listed(kind: Kind) -> Vec<&'static Field> {
    fields::fields(kind)
        .iter()
        .filter(|f| f.key != "id_crm")
        .collect()
}
fn title(f: &Field) -> String {
    if f.required {
        format!("{} *", f.label)
    } else {
        f.label.to_owned()
    }
}
fn width(f: &Field) -> f64 {
    let base: f64 = match f.ty {
        Ty::Long => 42.0,
        Ty::Email | Ty::Url => 32.0,
        Ty::Text | Ty::Tags => 26.0,
        Ty::Date | Ty::Money | Ty::Phone | Ty::Tax | Ty::User | Ty::Choice => 18.0,
        _ => 14.0,
    };
    base.max(title(f).chars().count() as f64 + 4.0)
}
fn expects(f: &Field) -> String {
    let kind = match f.ty {
        Ty::Text | Ty::Long => format!("Texto de hasta {} caracteres.", f.max),
        Ty::Email => "Una dirección de correo, como nombre@empresa.es.".into(),
        Ty::Phone => "Teléfono nacional o internacional. Se conservan el prefijo y los ceros iniciales.".into(),
        Ty::Tax => "NIF, NIE o CIF español (se comprueba la letra) o identificador fiscal extranjero.".into(),
        Ty::Zip => "Código postal. Se conservan los ceros iniciales (08001).".into(),
        Ty::Date => "Fecha: 20/12/2026 o 2026-12-20.".into(),
        Ty::Money => "Importe en euros: 1.234,56 o 1234.56. Con o sin el símbolo €.".into(),
        Ty::Percent => "Porcentaje entre 0 y 100: 21 o 21 %.".into(),
        Ty::Choice => format!("Uno de estos valores: {}.", f.choices.join(", ")),
        Ty::Bool => "Sí o No.".into(),
        Ty::Tags => "Varias etiquetas separadas por comas.".into(),
        Ty::Url => "Dirección web, como www.empresa.es.".into(),
        Ty::User => "Cuenta de un comercial del equipo. Vacío para el propietario.".into(),
        Ty::Hours => "Horas en decimal (1,5) o como 1:30.".into(),
        Ty::Id => "Identificador del registro en tu programa anterior. Sirve para no duplicar al repetir la importación.".into(),
    };
    if f.help.is_empty() {
        kind
    } else {
        format!("{} {kind}", f.help)
    }
}
fn steps(kind: Kind) -> Vec<String> {
    let mut s = vec![
        "Escribe tus datos en la hoja «Datos», a partir de la fila 2. No cambies ni borres los encabezados de la fila 1.".to_owned(),
        "Los encabezados con asterisco (*) y fondo amarillo son imprescindibles. El resto puedes dejarlos vacíos o borrar la columna.".to_owned(),
        "La hoja «Ejemplos» muestra filas ficticias para orientarte. No se importa nunca: no hace falta borrarla.".to_owned(),
        "Guarda el libro y súbelo en el CRM: Ajustes → Importar y exportar → Importar.".to_owned(),
        "Antes de guardar nada verás un resumen con los errores y los duplicados, y podrás corregirlos. Una importación se puede deshacer después desde el historial, con permiso para ello.".to_owned(),
    ];
    match kind {
        Kind::Clients => s.push("Para no duplicar contactos se comparan el NIF/CIF, el correo y el ID externo. Dos fichas no se fusionan nunca solo por tener un nombre parecido, ni solo por el ID externo.".into()),
        Kind::Products => s.push("Para no duplicar productos se compara la referencia. El precio es sin IVA.".into()),
        Kind::Deals => s.push("Cada oportunidad se asocia a un cliente del CRM por su nombre, su NIF o su correo. Importa antes tus clientes.".into()),
        Kind::Projects => s.push("Para añadir varias tareas a un proyecto, repite el nombre del proyecto en varias filas con una tarea en cada una, o escribe todas en «Tareas» separadas por punto y coma.".into()),
        Kind::Invoices => s.push("Estas facturas se guardan como histórico de consulta: no se emiten de nuevo, no alteran tu numeración y no se envían a Hacienda ni a VERI*FACTU.".into()),
    }
    s
}
/// Formatos que comparten las hojas «Datos» y «Ejemplos».
struct Styles {
    required: Format,
    optional: Format,
}
impl Styles {
    fn new() -> Self {
        Styles {
            required: Format::new()
                .set_bold()
                .set_font_color(Color::RGB(NAVY))
                .set_background_color(Color::RGB(ACCENT))
                .set_align(FormatAlign::VerticalCenter)
                .set_border_bottom(FormatBorder::Medium)
                .set_border_color(Color::RGB(NAVY))
                .set_text_wrap(),
            optional: sheets::header_format().set_text_wrap(),
        }
    }
    fn header(&self, f: &Field) -> &Format {
        if f.required {
            &self.required
        } else {
            &self.optional
        }
    }
}
pub fn xlsx(kind: Kind) -> Res<Vec<u8>> {
    let list = listed(kind);
    let styles = Styles::new();
    let mut book = Workbook::new();
    book.set_properties(
        &DocProperties::new()
            .set_title(format!("Plantilla de importación · {}", kind.label()))
            .set_author("Mostrador")
            .set_company("Mostrador")
            .set_comment("Plantilla generada por Mostrador. Rellena la hoja «Datos»."),
    );
    data_sheet(book.add_worksheet(), &list, &styles)?;
    help_sheet(book.add_worksheet(), kind, &list)?;
    demo_sheet(book.add_worksheet(), &list, &styles)?;
    book.save_to_buffer().map_err(fail)
}
/// «Datos»: vacía, con los encabezados, el formato de cada columna y sus listas desplegables.
fn data_sheet(data: &mut Worksheet, list: &[&Field], styles: &Styles) -> Res<()> {
    let text = Format::new().set_num_format("@");
    let date = Format::new().set_num_format("dd/mm/yyyy");
    let money = Format::new().set_num_format("#,##0.00 \"€\"");
    let number = Format::new().set_num_format("0.##");
    let column = |f: &Field| match f.ty {
        Ty::Date => &date,
        Ty::Money => &money,
        Ty::Percent | Ty::Hours => &number,
        _ => &text,
    };

    data.set_name("Datos").map_err(fail)?;
    data.set_tab_color(Color::RGB(ACCENT));
    data.set_row_height(0, 30).map_err(fail)?;
    for (i, f) in list.iter().enumerate() {
        let col = i as u16;
        data.set_column_width(col, width(f)).map_err(fail)?;
        data.set_column_format(col, column(f)).map_err(fail)?;
        data.write_string_with_format(0, col, title(f), styles.header(f))
            .map_err(fail)?;
        data.insert_note(
            0,
            col,
            &Note::new(expects(f))
                .set_author("Mostrador")
                .set_width(260)
                .set_height(110),
        )
        .map_err(fail)?;
        choices(data, f, col)?;
    }
    data.set_freeze_panes(1, 0).map_err(fail)?;
    data.autofilter(0, 0, ROWS, list.len() as u16 - 1)
        .map_err(fail)?;
    data.set_active(true);
    Ok(())
}
/// Lista desplegable de una columna con valores cerrados. Avisa, pero deja escribir otro.
fn choices(data: &mut Worksheet, f: &Field, col: u16) -> Res<()> {
    let choices: &[&str] = match f.ty {
        Ty::Bool => &fields::YES_NO,
        _ => f.choices,
    };
    if !choices.is_empty() {
        let rule = DataValidation::new()
            .allow_list_strings(choices)
            .map_err(fail)?
            .set_error_style(DataValidationErrorStyle::Warning)
            .set_error_title("Valor no reconocido")
            .map_err(fail)?
            .set_error_message(format!("Elige uno de la lista: {}.", choices.join(", ")))
            .map_err(fail)?;
        data.add_data_validation(1, col, ROWS, col, &rule)
            .map_err(fail)?;
    }
    Ok(())
}
/// «Instrucciones»: los pasos y una tabla con lo que se espera en cada columna.
fn help_sheet(help: &mut Worksheet, kind: Kind, list: &[&Field]) -> Res<()> {
    help.set_name("Instrucciones").map_err(fail)?;
    help.set_tab_color(Color::RGB(NAVY));
    let wrap = Format::new().set_text_wrap().set_align(FormatAlign::Top);
    for (i, w) in [28.0, 16.0, 70.0, 34.0].iter().enumerate() {
        help.set_column_width(i as u16, *w).map_err(fail)?;
    }
    cover(help, kind)?;
    let mut row = 3;
    for (i, s) in steps(kind).iter().enumerate() {
        help.set_row_height(row, 32).map_err(fail)?;
        help.merge_range(row, 0, row, 3, &format!("{}. {s}", i + 1), &wrap)
            .map_err(fail)?;
        row += 1;
    }
    row = guide(help, list, row + 1)?;
    row += 2;
    help.merge_range(row, 0, row, 3, "Tus archivos se procesan únicamente en el servidor de tu CRM. No se envían a servicios externos.", &wrap).map_err(fail)?;
    Ok(())
}
/// Portada con el nombre del CRM y el de la plantilla.
fn cover(help: &mut Worksheet, kind: Kind) -> Res<()> {
    let brand = Format::new()
        .set_bold()
        .set_font_size(18)
        .set_font_color(Color::RGB(0xFFFFFF))
        .set_background_color(Color::RGB(NAVY))
        .set_align(FormatAlign::VerticalCenter)
        .set_indent(1);
    let band = Format::new()
        .set_font_color(Color::RGB(NAVY))
        .set_background_color(Color::RGB(ACCENT))
        .set_bold()
        .set_indent(1);
    help.set_row_height(0, 40).map_err(fail)?;
    help.merge_range(0, 0, 0, 3, "Mostrador", &brand)
        .map_err(fail)?;
    help.merge_range(
        1,
        0,
        1,
        3,
        &format!("Plantilla de importación · {}", kind.label()),
        &band,
    )
    .map_err(fail)?;
    Ok(())
}
/// Tabla de columnas a partir de una fila. Devuelve la última que ocupa.
fn guide(help: &mut Worksheet, list: &[&Field], mut row: u32) -> Res<u32> {
    let head = sheets::header_format();
    let cell = Format::new()
        .set_text_wrap()
        .set_align(FormatAlign::Top)
        .set_border_bottom(FormatBorder::Thin)
        .set_border_color(Color::RGB(LINE));
    let must = Format::new()
        .set_bold()
        .set_text_wrap()
        .set_align(FormatAlign::Top)
        .set_border_bottom(FormatBorder::Thin)
        .set_border_color(Color::RGB(LINE))
        .set_background_color(Color::RGB(SOFT));
    for (i, t) in ["Columna", "¿Obligatoria?", "Qué escribir", "Ejemplo"]
        .iter()
        .enumerate()
    {
        help.write_string_with_format(row, i as u16, *t, &head)
            .map_err(fail)?;
    }
    for f in list {
        row += 1;
        help.write_string_with_format(row, 0, f.label, if f.required { &must } else { &cell })
            .map_err(fail)?;
        help.write_string_with_format(row, 1, if f.required { "Sí" } else { "No" }, &cell)
            .map_err(fail)?;
        help.write_string_with_format(row, 2, expects(f), &cell)
            .map_err(fail)?;
        help.write_string_with_format(row, 3, f.example[0], &cell)
            .map_err(fail)?;
    }
    Ok(row)
}
/// «Ejemplos»: filas ficticias que el importador no lee.
fn demo_sheet(demo: &mut Worksheet, list: &[&Field], styles: &Styles) -> Res<()> {
    demo.set_name("Ejemplos").map_err(fail)?;
    let warn = Format::new()
        .set_bold()
        .set_font_color(Color::RGB(0x93510D))
        .set_background_color(Color::RGB(0xFFF8E6))
        .set_indent(1);
    let ghost = Format::new()
        .set_italic()
        .set_font_color(Color::RGB(0x626D82));
    demo.merge_range(
        0,
        0,
        0,
        (list.len() as u16 - 1).max(1),
        "EJEMPLOS FICTICIOS · Esta hoja no se importa. Escribe tus datos en la hoja «Datos».",
        &warn,
    )
    .map_err(fail)?;
    for (i, f) in list.iter().enumerate() {
        let col = i as u16;
        demo.set_column_width(col, width(f)).map_err(fail)?;
        demo.write_string_with_format(1, col, title(f), styles.header(f))
            .map_err(fail)?;
        for (r, example) in f.example.iter().enumerate() {
            demo.write_string_with_format(2 + r as u32, col, *example, &ghost)
                .map_err(fail)?;
        }
    }
    demo.set_freeze_panes(2, 0).map_err(fail)?;
    Ok(())
}
/// Plantilla en CSV: encabezados y dos filas de ejemplo que el importador reconoce e ignora.
pub fn csv(kind: Kind) -> Vec<u8> {
    let list = listed(kind);
    let quote = |v: &str| format!("\"{}\"", v.replace('"', "\"\""));
    let mut out = String::from("\u{feff}");
    out += &list
        .iter()
        .map(|f| quote(&title(f)))
        .collect::<Vec<_>>()
        .join(";");
    out += "\r\n";
    for r in 0..2 {
        let cells: Vec<String> = list
            .iter()
            .enumerate()
            .map(|(i, f)| {
                if i == 0 {
                    quote(&format!("EJEMPLO (no se importa) {}", f.example[r]))
                } else {
                    quote(f.example[r])
                }
            })
            .collect();
        out += &cells.join(";");
        out += "\r\n";
    }
    out.into_bytes()
}
