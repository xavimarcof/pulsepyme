//! Asistente de importación: los borradores en memoria, la lectura del archivo y su comprobación. Los
//! pasos 1 a 6 van en los módulos, cada uno con sus pantallas en `pages`.
//!
//! El archivo se lee en un proceso aparte y el análisis corre en un hilo auxiliar; el servidor
//! solo escribe en la base al confirmar, en una única transacción.
use super::analysis::{self, Action, Analysis, Counts, Group, Input, Outcome, Policy, Review};
use super::fields::{self, Guess, Kind, Ty};
use super::records::{self, BATCHES, Batch, BatchState, Preset};
use super::values::{self, Cell, CellKind, Dates, Numbers};
use super::{STEADY_STEP, apply, kind_may, worker};
use crate::states::choices;
use crate::*;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::path::{Path as FsPath, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};
use worker::{Format, Trouble};

mod columns;
mod confirm;
mod file;
mod pages;
mod review;
mod start;
pub use columns::{columns_page, columns_save};
pub use confirm::{confirm, confirm_page};
pub use file::{file_page, file_save};
pub use pages::{forbidden, note, sorry, steps};
pub use review::{progress, review_page, review_save, row_page};
pub use start::{cancel, kinds, start, upload};

/// Tamaño máximo del archivo subido.
pub const MAX_FILE: usize = 20 * 1024 * 1024;
/// Filas de datos por importación.
pub const MAX_ROWS: usize = 20_000;
pub const MAX_COLS: usize = 80;
pub const MAX_CELL: usize = 4_000;
/// Importaciones abiertas a la vez por usuario.
const MAX_DRAFTS: usize = 2;
const EXPIRY: Duration = Duration::from_secs(2 * 3600);
pub const TMP: &str = "import-tmp";
pub const BASE: &str = "/crm/datos";

struct Running {
    progress: Arc<AtomicUsize>,
    slot: Arc<Mutex<Option<Res<(Analysis, Numbers, Dates)>>>>,
    generation: u32,
}
struct Draft {
    id: String,
    by: String,
    kind: Kind,
    dir: PathBuf,
    file: String,
    size: usize,
    digest: String,
    touched: Instant,
    meta: worker::Meta,
    sheet: Option<String>,
    delimiter: Option<char>,
    encoding: Option<String>,
    header_row: usize,
    numbers: Numbers,
    dates: Dates,
    headers: Vec<String>,
    samples: Vec<Vec<String>>,
    guesses: Vec<Guess>,
    mapping: Vec<Option<&'static str>>,
    mapped: bool,
    fixes: HashMap<(u32, String), String>,
    excluded: HashSet<u32>,
    decisions: HashMap<u32, Action>,
    policy: Policy,
    generation: u32,
    job: Option<Running>,
    analysis: Option<Analysis>,
    /// Generación a la que pertenece `analysis`.
    ready: u32,
    /// Permisos con los que se hizo la última comprobación.
    rights: String,
    used: (Numbers, Dates),
    failure: Option<String>,
    notice: Option<(bool, String)>,
    /// Volver a la confirmación cuando termine el análisis en curso.
    resume_confirm: bool,
}
static DRAFTS: LazyLock<Mutex<HashMap<String, Draft>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));
/// Un solo trabajo pesado a la vez (lectura de archivo o análisis), para no superar la memoria del servicio.
static HEAVY: AtomicBool = AtomicBool::new(false);
struct Turn;
impl Turn {
    fn take() -> Turn {
        while HEAVY
            .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
            .is_err()
        {
            std::thread::sleep(Duration::from_millis(15))
        }
        Turn
    }
}
impl Drop for Turn {
    fn drop(&mut self) {
        HEAVY.store(false, Ordering::SeqCst)
    }
}

/// Tiempo sin actividad tras el que un borrador caduca. `CRM_IMPORT_TTL` (segundos) lo acorta
/// en las pruebas automáticas.
fn expiry() -> Duration {
    static TTL: std::sync::OnceLock<Duration> = std::sync::OnceLock::new();
    *TTL.get_or_init(|| {
        std::env::var("CRM_IMPORT_TTL")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|s| *s > 0)
            .map_or(EXPIRY, Duration::from_secs)
    })
}
/// Borra los archivos temporales de sesiones anteriores y programa la retirada periódica de
/// los borradores caducados. Se llama al arrancar, dentro del entorno asíncrono.
pub fn clean() {
    let _ = std::fs::remove_dir_all(TMP);
    tokio::spawn(async {
        let mut tick = tokio::time::interval(expiry().min(Duration::from_secs(600)));
        loop {
            tick.tick().await;
            sweep()
        }
    });
}
/// Retira los borradores caducados y sus archivos.
fn sweep() {
    let Ok(mut drafts) = DRAFTS.lock() else {
        return;
    };
    let old: Vec<String> = drafts
        .values()
        .filter(|d| d.touched.elapsed() > expiry() && d.job.is_none())
        .map(|d| d.id.clone())
        .collect();
    for id in old {
        if let Some(d) = drafts.remove(&id) {
            let _ = std::fs::remove_dir_all(&d.dir);
        }
    }
}
fn with<T>(id: &str, f: impl FnOnce(&mut Draft) -> T) -> Option<T> {
    let mut drafts = DRAFTS.lock().ok()?;
    let d = drafts.get_mut(id).filter(|d| d.by == team::actor())?;
    d.touched = Instant::now();
    Some(f(d))
}
fn discard(id: &str) {
    if let Ok(mut drafts) = DRAFTS.lock() {
        if let Some(d) = drafts.remove(id) {
            let _ = std::fs::remove_dir_all(&d.dir);
        }
    }
}
/// Borradores abiertos del usuario: identificador, tipo, archivo y paso por el que va.
pub fn open_drafts() -> Vec<(String, Kind, String, &'static str)> {
    sweep();
    let Ok(drafts) = DRAFTS.lock() else {
        return vec![];
    };
    let me = team::actor();
    let mut out: Vec<_> = drafts
        .values()
        .filter(|d| d.by == me)
        .map(|d| {
            let step = if d.analysis.is_some() || d.job.is_some() {
                "revisar"
            } else if d.mapped {
                "columnas"
            } else {
                "archivo"
            };
            (d.id.clone(), d.kind, d.file.clone(), step)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

type Fields = Vec<(String, String)>;
fn val<'a>(f: &'a Fields, key: &str) -> &'a str {
    f.iter().find(|p| p.0 == key).map_or("", |p| p.1.as_str())
}
fn on(f: &Fields, key: &str) -> bool {
    !val(f, key).is_empty()
}
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push('.')
        }
        out.push(c)
    }
    out
}
/// La cantidad con su nombre: «1 fila», «1.200 filas».
pub fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{} {}", thousands(n), noun(n, one, many))
}
/// Solo el nombre, para cuando la cifra va aparte.
pub fn noun<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}
fn lines(path: &FsPath, skip: usize, take: usize) -> Vec<Vec<String>> {
    let Ok(file) = std::fs::File::open(path) else {
        return vec![];
    };
    BufReader::new(file)
        .lines()
        .skip(skip)
        .take(take)
        .map(|l| {
            l.ok()
                .and_then(|l| serde_json::from_str(&l).ok())
                .unwrap_or_default()
        })
        .collect()
}

// ── Preparación del archivo ──────────────────────────────────────────────────

/// Fila que con más probabilidad contiene los encabezados.
fn detect_header(rows: &[Vec<String>], kind: Kind) -> usize {
    let mut best = (0usize, 0usize, 0usize);
    for (i, row) in rows.iter().enumerate().take(20) {
        let heads: Vec<String> = row.iter().map(|c| Cell::raw(c).show()).collect();
        let filled = row
            .iter()
            .filter(|c| Cell::raw(c).kind == CellKind::Text && !Cell::raw(c).is_empty())
            .count();
        if filled == 0 {
            continue;
        }
        // Una fila con correos, números, fechas o textos largos es de datos, no de encabezados:
        // así no se gasta tiempo comparándola con el catálogo de campos.
        let data = row.iter().any(|c| {
            let c = Cell::raw(c);
            !c.is_empty() && (c.kind != CellKind::Text || c.v.contains('@') || c.v.len() > 80)
        });
        let known = if data {
            0
        } else {
            fields::guess(kind, &heads, &[])
                .iter()
                .filter(|g| g.confidence >= 60)
                .count()
        };
        if known > best.1 || (best.1 == 0 && best.2 < 2 && filled > best.2) {
            best = (i, known, filled)
        }
    }
    best.0
}
fn reset(d: &mut Draft) {
    d.fixes.clear();
    d.excluded.clear();
    d.decisions.clear();
    d.analysis = None;
    d.job = None;
    d.failure = None;
    d.mapped = false;
}
/// Lee encabezados y muestras, y propone la asociación de columnas.
fn setup(d: &mut Draft) {
    let rows = lines(&d.dir.join("rows.jsonl"), d.header_row, 201);
    let head = rows.first().cloned().unwrap_or_default();
    let width = rows.iter().map(Vec::len).max().unwrap_or(0).min(MAX_COLS);
    d.headers = (0..width)
        .map(|i| head.get(i).map(|c| Cell::raw(c).show()).unwrap_or_default())
        .collect();
    d.samples = (0..width)
        .map(|i| {
            rows.iter()
                .skip(1)
                .filter_map(|r| r.get(i))
                .map(|c| Cell::raw(c).show())
                .filter(|v| !v.is_empty())
                .take(40)
                .collect()
        })
        .collect();
    d.guesses = fields::guess(d.kind, &d.headers, &d.samples);
    d.mapping = proposal(&d.guesses);
    reset(d)
}
/// Asociación de columnas que se propone: la que alcanza una confianza razonable.
fn proposal(guesses: &[Guess]) -> Vec<Option<&'static str>> {
    guesses
        .iter()
        .map(|g| if g.confidence >= 60 { g.key } else { None })
        .collect()
}
fn job(d: &Draft) -> worker::Job {
    worker::Job {
        src: d.dir.join("original").to_string_lossy().into_owned(),
        out: d.dir.join("rows.jsonl").to_string_lossy().into_owned(),
        sheet: d.sheet.clone(),
        delimiter: d.delimiter,
        encoding: d.encoding.clone(),
        // Una fila de más para saber si el archivo supera el límite; las de cabecera no cuentan.
        max_rows: MAX_ROWS + 21,
        max_cols: MAX_COLS,
        max_cell: MAX_CELL,
    }
}
async fn read(job: worker::Job) -> worker::Meta {
    tokio::task::spawn_blocking(move || {
        let _turn = Turn::take();
        worker::run(&job)
    })
    .await
    .unwrap_or_else(|_| Trouble::Internal.into())
}
/// Las columnas de porcentaje que vienen en tanto por uno: con alguna fracción, o con números de Excel, y sin nada
/// mayor que uno.
fn parts(input: &Input) -> HashSet<&'static str> {
    let cols: Vec<(usize, &'static str)> = (input.mapping.iter().enumerate())
        .filter_map(|(i, key)| key.map(|k| (i, k)))
        .filter(|(_, k)| fields::field(input.kind, k).is_some_and(|f| f.ty == Ty::Percent))
        .collect();
    let (mut hint, mut whole) = (HashSet::new(), HashSet::new());
    let file = (!cols.is_empty()).then(|| std::fs::File::open(&input.rows).ok());
    let Some(Some(file)) = file else {
        return hint;
    };
    for line in BufReader::new(file)
        .lines()
        .skip(input.header_row + 1)
        .map_while(Result::ok)
    {
        let Ok(cells) = serde_json::from_str::<Vec<String>>(&line) else {
            continue;
        };
        for (i, key) in &cols {
            let Some(c) = cells.get(*i).map(|c| Cell::raw(c)) else {
                continue;
            };
            match c.v.trim().replace(',', ".").parse::<f64>() {
                Ok(v) if v > 1.0 => whole.insert(*key),
                Ok(v) if v > 0.0 && (v < 1.0 || c.kind == CellKind::Number) => hint.insert(*key),
                _ => false,
            };
        }
    }
    hint.retain(|k| !whole.contains(k));
    hint
}
/// Con formato automático, deduce del archivo entero el orden de las fechas y el estilo numérico.
fn styles(input: &Input) -> (Numbers, Dates) {
    let mut numbers = input.numbers;
    let mut dates = input.dates;
    if numbers != Numbers::Auto && dates != Dates::Auto {
        return (numbers, dates);
    }
    let mut cols: Vec<(usize, bool)> = vec![];
    for (i, key) in input.mapping.iter().enumerate() {
        match key.and_then(|k| fields::field(input.kind, k)).map(|f| f.ty) {
            Some(Ty::Date) => cols.push((i, true)),
            Some(Ty::Money | Ty::Hours) => cols.push((i, false)),
            _ => {}
        }
    }
    let (mut day, mut month, mut es, mut en) = (0, 0, 0, 0);
    if let Ok(file) = std::fs::File::open(&input.rows) {
        for line in BufReader::new(file)
            .lines()
            .skip(input.header_row + 1)
            .map_while(Result::ok)
        {
            let Ok(cells) = serde_json::from_str::<Vec<String>>(&line) else {
                continue;
            };
            for (i, is_date) in &cols {
                let Some(c) = cells.get(*i).map(|c| Cell::raw(c)) else {
                    continue;
                };
                if c.kind != CellKind::Text {
                    continue;
                }
                if *is_date {
                    match values::date_hint(c.v) {
                        Some(Dates::DayFirst) => day += 1,
                        Some(Dates::MonthFirst) => month += 1,
                        _ => {}
                    }
                } else {
                    match values::number_hint(c.v) {
                        Some(Numbers::Spanish) => es += 1,
                        Some(Numbers::English) => en += 1,
                        _ => {}
                    }
                }
            }
        }
    }
    if dates == Dates::Auto {
        dates = match (day, month) {
            (d, 0) if d > 0 => Dates::DayFirst,
            (0, m) if m > 0 => Dates::MonthFirst,
            _ => Dates::Auto,
        }
    }
    if numbers == Numbers::Auto {
        numbers = match (es, en) {
            (s, 0) if s > 0 => Numbers::Spanish,
            (0, e) if e > 0 => Numbers::English,
            _ => Numbers::Auto,
        }
    }
    (numbers, dates)
}
/// Lo que decide qué alcanza y qué ve quien importa, para saber si lo comprobado le sigue valiendo.
fn rights() -> String {
    use perms::{A, M};
    let Some(g) = team::grant() else {
        return String::new();
    };
    let scopes: Vec<u8> = [
        M::Leads,
        M::Contactos,
        M::Oportunidades,
        M::Proyectos,
        M::Facturacion,
        M::Catalogo,
    ]
    .iter()
    .flat_map(|m| {
        [
            A::Ver,
            A::Importar,
            A::Importes,
            A::Asignar,
            A::Crear,
            A::Editar,
            A::Archivar,
            A::Restaurar,
        ]
        .map(|a| g.scope(*m, a))
    })
    .collect();
    // Quién hay en su equipo o en su departamento solo cuenta si algún permiso llega justo hasta ahí.
    let people = scopes
        .iter()
        .any(|s| (perms::TEAM..perms::ALL).contains(s))
        .then_some((&g.team, &g.dept));
    format!("{scopes:?} {} {people:?}", g.hidden)
}
/// Lanza el análisis en un hilo auxiliar. No compara nada para quien ya no puede importar esos datos.
fn launch(db: &Db, d: &mut Draft) {
    if !kind_may(d.kind) {
        d.job = None;
        withdraw(d, apply::FORBIDDEN);
        return;
    }
    d.rights = rights();
    d.generation += 1;
    let generation = d.generation;
    let input = Input {
        kind: d.kind,
        rows: d.dir.join("rows.jsonl"),
        review: d.dir.join(format!("revision-{generation}.jsonl")),
        plan: d.dir.join(format!("plan-{generation}.jsonl")),
        header_row: d.header_row,
        sheet: d.meta.sheet.clone(),
        mapping: d.mapping.clone(),
        numbers: d.numbers,
        dates: d.dates,
        parts: Default::default(),
        fixes: d.fixes.clone(),
        excluded: d.excluded.clone(),
        decisions: d.decisions.clone(),
        policy: d.policy.clone(),
        owner: team::actor(),
        mine: import::responsible(d.kind),
        users: import::assigns(d.kind).then(|| {
            let people = org::assignable().into_iter();
            people.map(|(login, _)| login).collect()
        }),
    };
    let progress = Arc::new(AtomicUsize::new(0));
    let slot = Arc::new(Mutex::new(None));
    let (p, s, db) = (progress.clone(), slot.clone(), db.clone());
    // En el otro hilo no hay persona: hay que llevarla para que la comprobación respete lo que alcanza.
    let who = team::USER.try_with(Clone::clone).ok();
    tokio::task::spawn_blocking(move || {
        let _turn = Turn::take();
        let mut input = input;
        let (numbers, dates) = styles(&input);
        input.numbers = numbers;
        input.dates = dates;
        input.parts = parts(&input);
        let check = || analysis::run(&db, &input, &p);
        let result = match who {
            Some(who) => team::USER.sync_scope(who, check),
            None => check(),
        }
        .map(|a| (a, numbers, dates));
        if let Ok(mut slot) = s.lock() {
            *slot = Some(result)
        }
        super::relax();
    });
    d.job = Some(Running {
        progress,
        slot,
        generation,
    });
    d.failure = None;
}
/// Recoge el resultado de un análisis terminado, y lo retira si los permisos de la persona ya no son
/// aquellos con los que se hizo. Devuelve verdadero si sigue en marcha.
///
/// En vista previa los permisos son los de otro perfil, pero los de la persona no han cambiado.
fn settle(d: &mut Draft) -> bool {
    let running = collect(d);
    if d.analysis.is_some() && !team::preview() && d.rights != rights() {
        withdraw(
            d,
            "Tus permisos han cambiado desde que se comprobó el archivo.",
        )
    }
    running
}
/// Retira lo comprobado y deja dicho por qué.
fn withdraw(d: &mut Draft, why: &str) {
    forget(d, d.ready);
    d.ready = 0;
    d.analysis = None;
    d.failure = Some(why.into())
}
/// Borra lo que dejó escrito una comprobación.
fn forget(d: &Draft, generation: u32) {
    for name in ["revision", "plan"] {
        let _ = std::fs::remove_file(d.dir.join(format!("{name}-{generation}.jsonl")));
    }
}
fn collect(d: &mut Draft) -> bool {
    let Some(job) = &d.job else {
        return false;
    };
    let done = job.slot.lock().ok().and_then(|mut s| s.take());
    let generation = job.generation;
    match done {
        None => return true,
        Some(Ok((analysis, numbers, dates))) => {
            let old = d.ready;
            d.analysis = Some(analysis);
            d.ready = generation;
            d.used = (numbers, dates);
            if old != generation && old != 0 {
                forget(d, old)
            }
        }
        Some(Err(e)) => {
            d.analysis = None;
            d.failure = Some(e)
        }
    }
    d.job = None;
    false
}
/// Espera un momento a que termine el análisis, para ahorrar la pantalla de progreso en archivos pequeños.
async fn wait(id: &str) -> bool {
    for _ in 0..60 {
        if !with(id, settle).unwrap_or(false) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(25)).await
    }
    false
}
