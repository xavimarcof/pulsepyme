//! Lector aislado de hojas de cálculo.
//!
//! Se ejecuta como proceso aparte (`pulsepyme import-worker`) por cada archivo, con límites de
//! memoria, CPU y tamaño de salida. Reconoce el formato por el contenido, no ejecuta fórmulas,
//! macros ni enlaces, y escribe las filas normalizadas en un archivo de líneas JSON. Un archivo
//! corrupto o malicioso solo puede hacer fallar a este proceso.
use super::values::CellKind;
use calamine::{DataRef, Reader, SheetType, SheetVisible, Xls, Xlsx};
use serde::{Deserialize, Serialize};
use std::io::{Cursor, Read, Write};

/// Memoria virtual máxima del lector.
pub const MEMORY: u64 = 128 * 1024 * 1024;
/// Segundos de CPU.
pub const CPU: u64 = 25;
/// Tamaño máximo del archivo de filas normalizadas.
pub const OUTPUT: u64 = 96 * 1024 * 1024;
/// Contenido descomprimido máximo declarado por un XLSX.
const UNZIPPED: u64 = 320 * 1024 * 1024;
const ENTRIES: usize = 4000;

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(default)]
pub struct Job {
    pub src: String,
    pub out: String,
    pub sheet: Option<String>,
    pub delimiter: Option<char>,
    pub encoding: Option<String>,
    pub max_rows: usize,
    pub max_cols: usize,
    pub max_cell: usize,
}
/// Formato del archivo, reconocido por su contenido.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Format {
    Xlsx,
    Xls,
    /// Texto separado por comas o por otro signo.
    Csv,
}
/// Por qué no se ha podido leer un archivo.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Trouble {
    Empty,
    /// No es una hoja de cálculo.
    Binary,
    /// Un ZIP que no es un libro de Excel.
    Zip,
    Ods,
    Xlsb,
    /// Un documento de texto o una presentación.
    Office,
    /// Un XLS que no se abre, quizá por tener contraseña.
    Xls,
    NoSheets,
    Corrupt,
    /// Se descomprime en demasiado contenido.
    Complex,
    /// El sistema detuvo al lector por memoria, CPU, tamaño o tiempo.
    Limit,
    /// No se ha podido leer el archivo subido.
    Input,
    /// No se han podido escribir las filas.
    Output,
    Internal,
}
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Meta {
    /// Falta si no se ha llegado a leer.
    pub format: Option<Format>,
    pub sheets: Vec<String>,
    pub hidden: Vec<String>,
    pub sheet: String,
    pub encoding: String,
    pub delimiter: String,
    /// El separador se ha deducido sin dudas.
    pub delimiter_sure: bool,
    /// La codificación se ha deducido sin dudas.
    pub encoding_sure: bool,
    /// Líneas escritas (incluye las vacías intermedias).
    pub rows: usize,
    pub cols: usize,
    pub more_rows: bool,
    pub more_cols: bool,
    pub long_cells: usize,
    pub formulas: usize,
    pub error_cells: usize,
    pub macros: bool,
    /// Falta si la lectura fue correcta.
    pub error: Option<Trouble>,
}

struct Sink {
    out: super::Steady,
    job: Job,
    meta: Meta,
    line: String,
}
impl Sink {
    fn new(job: &Job, meta: Meta) -> Result<Self, Trouble> {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&job.out)
            .map_err(|_| Trouble::Output)?;
        Ok(Self {
            out: super::Steady::new(file),
            job: job.clone(),
            meta,
            line: String::new(),
        })
    }
    fn full(&self) -> bool {
        self.meta.rows >= self.job.max_rows
    }
    /// Escribe una fila. Las celdas llegan ya con su prefijo de tipo.
    fn row(&mut self, mut cells: Vec<String>) -> Result<(), Trouble> {
        if self.full() {
            self.meta.more_rows = true;
            return Ok(());
        }
        while cells.last().is_some_and(String::is_empty) {
            cells.pop();
        }
        if cells.len() > self.job.max_cols {
            cells.truncate(self.job.max_cols);
            self.meta.more_cols = true;
        }
        self.meta.cols = self.meta.cols.max(cells.len());
        self.line.clear();
        self.line.push('[');
        for (i, c) in cells.iter().enumerate() {
            if i > 0 {
                self.line.push(',');
            }
            self.line
                .push_str(&serde_json::to_string(c).map_err(|_| Trouble::Output)?);
        }
        self.line.push_str("]\n");
        self.out
            .write_all(self.line.as_bytes())
            .map_err(|_| Trouble::Output)?;
        self.meta.rows += 1;
        Ok(())
    }
    /// Celda de texto, recortada si excede la longitud máxima.
    fn text(&mut self, v: &str) -> String {
        let v = v.trim_matches(|c: char| c.is_whitespace() || c == '\u{feff}' || c == '\u{a0}');
        if v.is_empty() {
            return String::new();
        }
        let clean: String = v
            .chars()
            .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
            .collect();
        if clean.chars().count() > self.job.max_cell {
            self.meta.long_cells += 1;
            let cut: String = clean.chars().take(self.job.max_cell).collect();
            CellKind::Cut.cell(cut)
        } else {
            CellKind::Text.cell(clean)
        }
    }
    fn finish(mut self) -> Result<Meta, Trouble> {
        self.out.finish().map_err(|_| Trouble::Output)?;
        Ok(self.meta)
    }
}
fn number(f: f64) -> String {
    if !f.is_finite() {
        return String::new();
    }
    if f.fract() == 0.0 && f.abs() < 1e15 {
        CellKind::Number.cell(f as i64)
    } else {
        // Diez decimales bastan para importes y porcentajes y eliminan el ruido binario.
        let s = format!("{f:.10}");
        let s = s.trim_end_matches('0').trim_end_matches('.');
        CellKind::Number.cell(s)
    }
}
fn date(d: &calamine::ExcelDateTime) -> String {
    if d.is_duration() {
        return number(d.as_f64());
    }
    match d.as_datetime() {
        Some(t) if t.time() == chrono::NaiveTime::MIN => CellKind::Date.cell(t.date()),
        Some(t) if d.as_f64() < 1.0 => CellKind::Text.cell(t.time().format("%H:%M")),
        Some(t) => CellKind::Date.cell(t.format("%Y-%m-%dT%H:%M:%S")),
        None => number(d.as_f64()),
    }
}
fn cell(sink: &mut Sink, v: &DataRef) -> String {
    match v {
        DataRef::Empty => String::new(),
        DataRef::Int(i) => CellKind::Number.cell(i),
        DataRef::Float(f) => number(*f),
        DataRef::String(s) => sink.text(s),
        DataRef::SharedString(s) => sink.text(s),
        DataRef::Bool(b) => CellKind::Bool.cell(u8::from(*b)),
        DataRef::DateTime(d) => date(d),
        DataRef::DateTimeIso(s) => {
            let day = s.split('T').next().unwrap_or_default();
            if chrono::NaiveDate::parse_from_str(day, "%Y-%m-%d").is_ok() {
                CellKind::Date.cell(s)
            } else {
                sink.text(s)
            }
        }
        DataRef::DurationIso(s) => sink.text(s),
        DataRef::Error(_) => {
            sink.meta.error_cells += 1;
            CellKind::Error.cell("")
        }
    }
}
fn pick(names: &[String], wanted: &Option<String>) -> Option<String> {
    if let Some(w) = wanted {
        return names.iter().find(|n| *n == w).cloned();
    }
    // La plantilla del CRM guarda los datos en «Datos»; si no, la primera hoja.
    names
        .iter()
        .find(|n| n.eq_ignore_ascii_case("datos"))
        .or(names.first())
        .cloned()
}
fn sheets<R: Reader<Cursor<Vec<u8>>>>(book: &R, meta: &mut Meta) {
    for s in book.sheets_metadata() {
        if s.typ != SheetType::WorkSheet {
            continue;
        }
        meta.sheets.push(s.name.clone());
        if s.visible != SheetVisible::Visible {
            meta.hidden.push(s.name.clone())
        }
    }
}
fn xlsx(bytes: Vec<u8>, job: &Job) -> Result<Meta, Trouble> {
    let mut meta = Meta {
        format: Some(Format::Xlsx),
        ..Meta::default()
    };
    {
        let mut zip = zip::ZipArchive::new(Cursor::new(&bytes)).map_err(|_| Trouble::Corrupt)?;
        if zip.len() > ENTRIES {
            return Err(Trouble::Complex);
        }
        let mut total = 0u64;
        let mut book = false;
        let mut other = Trouble::Zip;
        for i in 0..zip.len() {
            let f = zip.by_index_raw(i).map_err(|_| Trouble::Corrupt)?;
            total = total.saturating_add(f.size());
            match f.name().ok().as_deref() {
                Some("xl/workbook.xml") => book = true,
                Some("xl/vbaProject.bin") => meta.macros = true,
                Some("content.xml") => other = Trouble::Ods,
                Some("word/document.xml" | "ppt/presentation.xml") => other = Trouble::Office,
                Some("xl/workbook.bin") => other = Trouble::Xlsb,
                _ => {}
            }
        }
        if total > UNZIPPED {
            return Err(Trouble::Complex);
        }
        if !book {
            return Err(other);
        }
    }
    let mut book: Xlsx<_> = Xlsx::new(Cursor::new(bytes)).map_err(|_| Trouble::Corrupt)?;
    sheets(&book, &mut meta);
    let Some(name) = pick(&meta.sheets, &job.sheet) else {
        return Err(Trouble::NoSheets);
    };
    meta.sheet = name.clone();
    let mut sink = Sink::new(job, meta)?;
    {
        let mut reader = book
            .worksheet_cells_reader(&name)
            .map_err(|_| Trouble::Corrupt)?;
        let mut current = 0u32;
        let mut cells: Vec<String> = vec![];
        while let Some(c) = reader.next_cell().map_err(|_| Trouble::Corrupt)? {
            let (r, col) = c.get_position();
            if r as usize >= job.max_rows {
                sink.meta.more_rows = true;
                break;
            }
            while current < r {
                sink.row(std::mem::take(&mut cells))?;
                current += 1;
            }
            let col = col as usize;
            if col >= job.max_cols {
                if !matches!(c.get_value(), DataRef::Empty) {
                    sink.meta.more_cols = true;
                }
                continue;
            }
            let v = cell(&mut sink, c.get_value());
            if v.is_empty() {
                continue;
            }
            if cells.len() <= col {
                cells.resize(col + 1, String::new());
            }
            cells[col] = v;
        }
        if !cells.is_empty() {
            sink.row(cells)?;
        }
    }
    // Las fórmulas no se evalúan: solo se cuentan para avisar de que se usa el valor guardado.
    if let Ok(mut reader) = book.worksheet_cells_reader(&name) {
        let mut n = 0usize;
        while let Ok(Some(f)) = reader.next_formula() {
            if f.get_position().0 as usize >= job.max_rows {
                break;
            }
            if !f.get_value().is_empty() {
                n += 1
            }
        }
        sink.meta.formulas = n;
    }
    sink.finish()
}
fn xls(bytes: Vec<u8>, job: &Job) -> Result<Meta, Trouble> {
    let mut meta = Meta {
        format: Some(Format::Xls),
        ..Meta::default()
    };
    let mut book: Xls<_> = Xls::new(Cursor::new(bytes)).map_err(|_| Trouble::Xls)?;
    sheets(&book, &mut meta);
    meta.macros = matches!(book.vba_project(), Ok(Some(_)));
    let Some(name) = pick(&meta.sheets, &job.sheet) else {
        return Err(Trouble::NoSheets);
    };
    meta.sheet = name.clone();
    let range = book.worksheet_range(&name).map_err(|_| Trouble::Corrupt)?;
    let formulas = book
        .worksheet_formula(&name)
        .map(|f| f.used_cells().filter(|(_, _, v)| !v.is_empty()).count())
        .unwrap_or(0);
    let mut sink = Sink::new(job, meta)?;
    sink.meta.formulas = formulas;
    let (top, left) = range.start().unwrap_or((0, 0));
    for _ in 0..top {
        sink.row(vec![])?;
    }
    for row in range.rows() {
        if sink.full() {
            sink.meta.more_rows = true;
            break;
        }
        let mut cells = vec![String::new(); left as usize];
        for v in row {
            use calamine::Data;
            let r = match v {
                Data::Int(i) => DataRef::Int(*i),
                Data::Float(f) => DataRef::Float(*f),
                Data::String(s) => DataRef::SharedString(s),
                Data::Bool(b) => DataRef::Bool(*b),
                Data::DateTime(d) => DataRef::DateTime(*d),
                Data::DateTimeIso(s) => DataRef::DateTimeIso(s.clone()),
                Data::DurationIso(s) => DataRef::DurationIso(s.clone()),
                Data::Error(e) => DataRef::Error(e.clone()),
                Data::Empty => DataRef::Empty,
            };
            cells.push(cell(&mut sink, &r));
        }
        sink.row(cells)?;
    }
    sink.finish()
}
/// UTF-16 sin la marca inicial que dice que lo es. En un texto con alfabeto latino, casi uno de
/// cada dos bytes es cero y siempre el mismo de la pareja; en un archivo binario, no.
fn bare_utf16(bytes: &[u8]) -> Option<(String, &'static str, bool)> {
    let zeros = |at: usize| {
        bytes
            .iter()
            .skip(at)
            .step_by(2)
            .filter(|b| **b == 0)
            .count()
    };
    // Las letras fuera de lo corriente («€», «’») rompen el patrón de vez en cuando.
    let clear = |many: usize, few: usize| many * 4 >= bytes.len() && few * 20 < many;
    let encoding = match (zeros(0), zeros(1)) {
        (few, many) if clear(many, few) => encoding_rs::UTF_16LE,
        (many, few) if clear(many, few) => encoding_rs::UTF_16BE,
        _ => return None,
    };
    let text = encoding.decode_without_bom_handling_and_without_replacement(bytes)?;
    let plain = |c: char| !c.is_control() || matches!(c, '\t' | '\r' | '\n');
    text.chars()
        .all(plain)
        .then(|| (text.into_owned(), "utf-16", true))
}
/// Decodifica el texto y devuelve la codificación usada y si se dedujo sin dudas.
fn decode(bytes: &[u8], forced: &Option<String>) -> Result<(String, &'static str, bool), Trouble> {
    use encoding_rs::{UTF_16BE, UTF_16LE, WINDOWS_1252};
    if bytes.starts_with(&[0xff, 0xfe]) {
        return Ok((UTF_16LE.decode(bytes).0.into_owned(), "utf-16", true));
    }
    if bytes.starts_with(&[0xfe, 0xff]) {
        return Ok((UTF_16BE.decode(bytes).0.into_owned(), "utf-16", true));
    }
    if bytes.contains(&0) {
        return bare_utf16(bytes).ok_or(Trouble::Binary);
    }
    let body = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(bytes);
    match forced.as_deref() {
        Some("windows-1252") => Ok((
            WINDOWS_1252.decode(body).0.into_owned(),
            "windows-1252",
            true,
        )),
        Some("utf-8") => Ok((String::from_utf8_lossy(body).into_owned(), "utf-8", true)),
        _ => match std::str::from_utf8(body) {
            // Texto solo ASCII: cualquiera de las dos lecturas da lo mismo.
            Ok(s) => Ok((s.to_owned(), "utf-8", true)),
            Err(_) => {
                let (s, _, _) = WINDOWS_1252.decode(body);
                // Bytes sin asignar en Windows-1252 indican otra codificación.
                let odd = body
                    .iter()
                    .any(|b| matches!(b, 0x81 | 0x8d | 0x8f | 0x90 | 0x9d));
                Ok((s.into_owned(), "windows-1252", !odd))
            }
        },
    }
}
/// Cuenta separadores fuera de comillas en las primeras líneas y elige el más regular.
fn delimiter(text: &str) -> (u8, bool) {
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim().is_empty())
        .take(30)
        .collect();
    let mut best = (b';', 0usize, false);
    let mut scores = vec![];
    for d in [b';', b',', b'\t', b'|'] {
        let counts: Vec<usize> = lines
            .iter()
            .map(|l| {
                let mut quoted = false;
                l.bytes()
                    .filter(|b| {
                        if *b == b'"' {
                            quoted = !quoted
                        }
                        !quoted && *b == d
                    })
                    .count()
            })
            .collect();
        let first = counts.first().copied().unwrap_or(0);
        if first == 0 {
            continue;
        }
        let regular = counts.iter().filter(|c| **c == first).count();
        // Puntuación: columnas de la cabecera por la proporción de líneas con el mismo recuento.
        let score = first * regular * 100 / counts.len().max(1);
        scores.push((d, score, regular == counts.len()));
    }
    scores.sort_by_key(|s| std::cmp::Reverse(s.1));
    if let Some(top) = scores.first() {
        let clear = scores.get(1).is_none_or(|next| top.1 >= next.1 * 2) && top.2;
        best = (top.0, top.1, clear);
    }
    // Una sola columna es válida, pero conviene que el usuario lo confirme si hay varias líneas.
    if best.1 == 0 {
        return (b';', lines.len() <= 1);
    }
    (best.0, best.2)
}
fn text(bytes: Vec<u8>, job: &Job) -> Result<Meta, Trouble> {
    for magic in [
        &b"%PDF"[..],
        b"{\\rtf",
        b"\x89PNG",
        b"\xff\xd8\xff",
        b"GIF8",
        b"<!DOCTYPE",
        b"<html",
    ] {
        if bytes.starts_with(magic) {
            return Err(Trouble::Binary);
        }
    }
    let (content, encoding, encoding_sure) = decode(&bytes, &job.encoding)?;
    drop(bytes);
    let (sep, sure) = match job.delimiter {
        Some(c) if c.is_ascii() => (c as u8, true),
        _ => delimiter(&content),
    };
    let meta = Meta {
        format: Some(Format::Csv),
        encoding: encoding.into(),
        encoding_sure,
        delimiter: (sep as char).to_string(),
        delimiter_sure: sure,
        ..Meta::default()
    };
    let mut sink = Sink::new(job, meta)?;
    let mut reader = csv::ReaderBuilder::new()
        .delimiter(sep)
        .has_headers(false)
        .flexible(true)
        .from_reader(content.as_bytes());
    let mut record = csv::StringRecord::new();
    loop {
        match reader.read_record(&mut record) {
            Ok(true) => {}
            Ok(false) => break,
            Err(_) => return Err(Trouble::Corrupt),
        }
        if sink.full() {
            sink.meta.more_rows = true;
            break;
        }
        let cells: Vec<String> = record.iter().map(|v| sink.text(v)).collect();
        sink.row(cells)?;
    }
    sink.finish()
}
fn read(job: &Job) -> Result<Meta, Trouble> {
    let mut bytes = vec![];
    std::fs::File::open(&job.src)
        .map_err(|_| Trouble::Input)?
        .read_to_end(&mut bytes)
        .map_err(|_| Trouble::Input)?;
    if bytes.iter().all(|b| b.is_ascii_whitespace()) {
        return Err(Trouble::Empty);
    }
    if bytes.starts_with(b"PK\x03\x04") || bytes.starts_with(b"PK\x05\x06") {
        xlsx(bytes, job)
    } else if bytes.starts_with(&[0xd0, 0xcf, 0x11, 0xe0, 0xa1, 0xb1, 0x1a, 0xe1]) {
        xls(bytes, job)
    } else {
        text(bytes, job)
    }
}
/// Punto de entrada del proceso lector: trabajo por stdin, metadatos por stdout.
pub fn main() -> Result<(), Box<dyn std::error::Error>> {
    use rustix::process::{Resource, Rlimit, setrlimit};
    let limit = |r, v: u64| {
        setrlimit(
            r,
            Rlimit {
                current: Some(v),
                maximum: Some(v),
            },
        )
    };
    let memory = std::env::var("CRM_IMPORT_MEMORY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(MEMORY);
    // Si el grupo de control del servicio se queda sin memoria, que el sistema elija antes a
    // este proceso desechable que al servidor web.
    let _ = std::fs::write("/proc/self/oom_score_adj", "1000");
    limit(Resource::As, memory)?;
    limit(Resource::Cpu, CPU)?;
    limit(Resource::Fsize, OUTPUT)?;
    limit(Resource::Core, 0)?;
    let mut input = String::new();
    std::io::stdin().take(65536).read_to_string(&mut input)?;
    let job: Job = serde_json::from_str(&input)?;
    // Un fallo interno del analizador no debe dejar rastro del contenido en el diario del sistema.
    std::panic::set_hook(Box::new(|_| {}));
    let meta = match std::panic::catch_unwind(|| read(&job)) {
        Ok(Ok(meta)) => meta,
        Ok(Err(why)) => why.into(),
        Err(_) => Trouble::Corrupt.into(),
    };
    println!("{}", serde_json::to_string(&meta)?);
    Ok(())
}
/// Lanza el lector desde el servidor y espera su resultado con un tiempo máximo.
pub fn run(job: &Job) -> Meta {
    use std::process::{Command, Stdio};
    let Ok(exe) = std::env::current_exe() else {
        return Trouble::Internal.into();
    };
    let mut cmd = Command::new(exe);
    cmd.arg("import-worker")
        .env_clear()
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    if let Ok(v) = std::env::var("CRM_IMPORT_MEMORY") {
        cmd.env("CRM_IMPORT_MEMORY", v);
    }
    let Ok(mut child) = cmd.spawn() else {
        return Trouble::Internal.into();
    };
    if let (Some(mut stdin), Ok(body)) = (child.stdin.take(), serde_json::to_vec(job)) {
        let _ = stdin.write_all(&body);
    }
    let started = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let mut out = String::new();
                if let Some(stdout) = child.stdout.take() {
                    let _ = stdout.take(1 << 20).read_to_string(&mut out);
                }
                return match serde_json::from_str::<Meta>(out.trim()) {
                    Ok(meta) if status.success() => meta,
                    // Sin respuesta: el sistema lo detuvo por memoria, CPU o tamaño de salida.
                    _ => Trouble::Limit.into(),
                };
            }
            Ok(None) if started.elapsed().as_secs() > 60 => {
                let _ = child.kill();
                let _ = child.wait();
                return Trouble::Limit.into();
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(15)),
            Err(_) => return Trouble::Internal.into(),
        }
    }
}
impl From<Trouble> for Meta {
    fn from(why: Trouble) -> Self {
        Meta {
            error: Some(why),
            ..Meta::default()
        }
    }
}
impl Trouble {
    /// Explicación en lenguaje llano.
    pub fn explain(self) -> &'static str {
        match self {
            Trouble::Empty => {
                "El archivo está vacío. Comprueba que has elegido el archivo correcto."
            }
            Trouble::Binary => {
                "Este archivo no es una hoja de cálculo. Sube un Excel (XLSX o XLS) o un archivo CSV."
            }
            Trouble::Zip => {
                "Este archivo comprimido no es un libro de Excel. Abre la hoja en tu programa y guárdala como XLSX o CSV."
            }
            Trouble::Ods => {
                "Las hojas de OpenDocument (ODS) no se admiten todavía. Guárdala como Excel (XLSX) o CSV y vuelve a subirla."
            }
            Trouble::Xlsb => {
                "El formato binario de Excel (XLSB) no se admite. Guarda el libro como XLSX y vuelve a subirlo."
            }
            Trouble::Office => {
                "Este archivo es un documento de texto o una presentación, no una hoja de cálculo."
            }
            Trouble::Xls => {
                "No se puede abrir este libro de Excel. Si está protegido con contraseña, quítala y vuelve a guardarlo."
            }
            Trouble::NoSheets => "El libro no contiene ninguna hoja con datos.",
            Trouble::Corrupt => {
                "El archivo está dañado o incompleto y no se puede leer. Ábrelo en tu programa de hojas de cálculo, guárdalo de nuevo y vuelve a intentarlo."
            }
            Trouble::Complex | Trouble::Limit => {
                "El archivo es demasiado grande o complejo para procesarlo con seguridad. Divídelo en varios archivos más pequeños."
            }
            Trouble::Input | Trouble::Output | Trouble::Internal => {
                "No se ha podido leer el archivo. Vuelve a intentarlo dentro de un momento."
            }
        }
    }
}
