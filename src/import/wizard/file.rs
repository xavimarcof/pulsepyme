//! Paso 3: hoja, fila de encabezados, separador y formato de fechas y números. Aquí, qué cambia en el
//! borrador con lo que se elige.
use super::*;

mod pages;
pub use pages::{file_page, file_save};

choices! {
    /// Botones del formulario.
    enum FileOp {
        /// Pasar a las columnas.
        Next = "seguir",
        /// Quedarse aquí y leer el archivo con lo elegido.
        Preview = "ver",
    }
}
/// Cómo se leía el archivo antes de un cambio: hoja, separador y codificación.
type Reading = (Option<String>, Option<char>, Option<String>);

/// Aplica la configuración elegida, leyendo otra vez el archivo si hace falta. Devuelve si se puede
/// pasar a las columnas; `None` si el borrador ya no existe.
async fn configure(id: &str, f: &Fields) -> Option<bool> {
    let rerun = with(id, |d| reconfigure(d, f))?;
    let mut sheet_changed = false;
    if let Some((job, previous)) = rerun {
        match read_again(id, job, previous).await? {
            Reread::Failed => return Some(false),
            Reread::Done { new_sheet } => sheet_changed = new_sheet,
        }
    }
    with(id, |d| choose_header(d, f, sheet_changed))
}
/// Anota la configuración elegida. Si obliga a leer otra vez el archivo, devuelve el trabajo
/// para hacerlo y la configuración anterior, por si falla.
fn reconfigure(d: &mut Draft, f: &Fields) -> Option<(worker::Job, Reading)> {
    let sheet =
        Some(val(f, "hoja").to_owned()).filter(|s| d.meta.sheets.contains(s) && *s != d.meta.sheet);
    let delimiter = match val(f, "separador") {
        "pc" => Some(';'),
        "coma" => Some(','),
        "tab" => Some('\t'),
        "barra" => Some('|'),
        _ => None,
    };
    let encoding = Some(val(f, "codificacion").to_owned())
        .filter(|e| matches!(e.as_str(), "utf-8" | "windows-1252"));
    d.numbers = Numbers::parse(val(f, "numeros"));
    d.dates = Dates::parse(val(f, "fechas"));
    let csv = d.meta.format == Some(Format::Csv);
    if sheet.is_none() && !(csv && (delimiter != d.delimiter || encoding != d.encoding)) {
        return None;
    }
    let previous = (d.sheet.clone(), d.delimiter, d.encoding.clone());
    if sheet.is_some() {
        d.sheet = sheet
    }
    if csv {
        d.delimiter = delimiter;
        d.encoding = encoding;
    }
    Some((job(d), previous))
}
enum Reread {
    Done { new_sheet: bool },
    Failed,
}
/// Vuelve a leer el archivo con otra configuración. `None` si el borrador ya no existe.
async fn read_again(id: &str, job: worker::Job, previous: Reading) -> Option<Reread> {
    let asked = job.sheet.is_some();
    let meta = read(job).await;
    if let Some(why) = meta.error {
        // Se restaura la lectura anterior para que el borrador siga siendo coherente.
        let redo = with(id, |d| {
            (d.sheet, d.delimiter, d.encoding) = previous;
            d.notice = Some((
                false,
                format!(
                    "Con esa configuración no se puede leer el archivo. {}",
                    why.explain()
                ),
            ));
            self::job(d)
        })?;
        let meta = read(redo).await;
        with(id, |d| {
            if meta.error.is_none() {
                d.meta = meta
            }
        });
        return Some(Reread::Failed);
    }
    with(id, |d| {
        let new_sheet = asked && meta.sheet != d.meta.sheet;
        d.meta = meta;
        if new_sheet {
            d.header_row = detect_header(&lines(&d.dir.join("rows.jsonl"), 0, 20), d.kind)
        }
        setup(d);
        Reread::Done { new_sheet }
    })
}
/// Aplica la fila de encabezados elegida. Devuelve si se puede pasar a las columnas.
fn choose_header(d: &mut Draft, f: &Fields, sheet_changed: bool) -> bool {
    let row = val(f, "cabecera")
        .parse::<usize>()
        .unwrap_or(d.header_row + 1)
        .clamp(1, 20)
        - 1;
    // Al cambiar de hoja, la fila que venía en el formulario era de la anterior.
    if row != d.header_row && !sheet_changed {
        d.header_row = row;
        setup(d)
    }
    if d.headers.is_empty() {
        d.notice = Some((false, "La fila elegida no tiene encabezados. Elige la fila donde están los nombres de las columnas.".into()));
        return false;
    }
    FileOp::parse(val(f, "op")) == FileOp::Next && !d.meta.more_rows
}
