//! Análisis de un archivo: validación por fila, detección de duplicados y plan de cambios.
//!
//! Se ejecuta en un hilo aparte sobre una instantánea de lectura de la base. No escribe en ella:
//! produce `revision.jsonl` (lo que se enseña) y `plan.jsonl` (lo que se aplicará al confirmar).
use super::fields::{self, Kind};
use super::records::{self, Past, PastState};
use super::values::{self, Cell, CellKind, Dates, Numbers, fold};
use crate::states::choices;
use crate::*;
use client::Need;
use index::{Ids, Index, invoice_ref, titled};
use order::{
    Facts, Hit, Id, Known, Match, Order, Pair, Rank, Rel, Shape, Shelf, Sketch, Thing, Tie, exact,
    given, mark, sum,
};
use projects::Project;
use rows::{Columns, Row, annotate, kept, short};
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use verdict::{Verdict, note, patch, withhold};
use words::{deal_state, decoration, payment, phase, priority, stage_of};

mod client;
mod clients;
mod deals;
mod index;
mod invoices;
mod order;
mod products;
mod projects;
mod rows;
#[cfg(test)]
mod tests;
mod verdict;
mod words;
pub use index::stamp;
pub use rows::ACCOUNTS;
pub use verdict::Outcome;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Action {
    #[default]
    Skip,
    Fill,
    Update,
    Create,
    Review,
}
impl Action {
    pub fn slug(self) -> &'static str {
        match self {
            Action::Skip => "omitir",
            Action::Fill => "completar",
            Action::Update => "actualizar",
            Action::Create => "crear",
            Action::Review => "revisar",
        }
    }
    pub fn parse(v: &str) -> Option<Action> {
        [
            Action::Skip,
            Action::Fill,
            Action::Update,
            Action::Create,
            Action::Review,
        ]
        .into_iter()
        .find(|a| a.slug() == v)
    }
    pub fn label(self) -> &'static str {
        match self {
            Action::Skip => "Omitir el duplicado",
            Action::Fill => "Completar solo los campos vacíos",
            Action::Update => "Actualizar los campos seleccionados",
            Action::Create => "Crear un registro independiente",
            Action::Review => "Revisar uno a uno",
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Policy {
    /// Qué hacer con los duplicados seguros.
    pub dup: Action,
    /// Qué hacer con los posibles duplicados (teléfono, nombre o solo el identificador externo). Nunca se
    /// fusionan solos.
    pub weak: Action,
    /// El identificador externo es propio de cada registro y basta para reconocerlo.
    pub own_ids: bool,
    /// Campos que «Actualizar» puede sobrescribir.
    pub update: Vec<String>,
    /// Vaciar en el CRM los campos seleccionados que lleguen vacíos.
    pub clear: bool,
    /// Importar la fila dejando vacío un dato opcional incorrecto (el original queda en el informe).
    pub lenient: bool,
    /// Crear la ficha de los clientes citados que no existan.
    pub create_clients: bool,
    /// Ajustar la fase del contacto según sus oportunidades.
    pub move_stage: bool,
    pub default_rate: i64,
}
impl Default for Policy {
    fn default() -> Self {
        Self {
            dup: Action::Skip,
            weak: Action::Review,
            own_ids: false,
            update: vec![],
            clear: false,
            lenient: false,
            create_clients: false,
            move_stage: true,
            default_rate: 21,
        }
    }
}
impl Policy {
    /// ¿Se crean las fichas de los clientes citados que falten? Si se ha elegido y la persona puede: nacen
    /// como clientes.
    pub fn new_clients(&self) -> bool {
        self.create_clients && import::stage_may(Stage::Client)
    }
}
pub struct Input {
    pub kind: Kind,
    pub rows: PathBuf,
    pub review: PathBuf,
    pub plan: PathBuf,
    pub header_row: usize,
    pub sheet: String,
    pub mapping: Vec<Option<&'static str>>,
    pub numbers: Numbers,
    pub dates: Dates,
    /// Columnas con los porcentajes en tanto por uno: ahí, «1» es el 100 %.
    pub parts: HashSet<&'static str>,
    pub fixes: HashMap<(u32, String), String>,
    pub excluded: HashSet<u32>,
    pub decisions: HashMap<u32, Action>,
    pub policy: Policy,
    pub owner: String,
    /// Responsable de lo que se crea sin decir otro: la propia persona, si no ve lo de toda la empresa.
    /// Sin él, dejaría de ver lo que acaba de importar. Vacío para quien lo ve todo.
    pub mine: String,
    /// Cuentas a las que puede asignar registros. `None` si su perfil no puede asignarlos.
    pub users: Option<Vec<String>>,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Counts {
    /// Filas con datos.
    pub rows: usize,
    pub new: usize,
    pub update: usize,
    pub dup: usize,
    pub review: usize,
    pub errors: usize,
    pub excluded: usize,
    pub ignored: usize,
    pub blank: usize,
    pub warnings: usize,
    /// Fichas de cliente que se crearán de paso.
    pub clients_new: usize,
    /// Registros que se crearán (en proyectos, varias filas forman uno).
    pub records_new: usize,
    pub staged: usize,
    pub missing_clients: usize,
    pub ambiguous_dates: usize,
    pub ambiguous_numbers: usize,
    pub lenient: usize,
    /// Motivo por el que la importación no cabe en el CRM; vacío si cabe.
    pub over: String,
}
/// Cuántos caben para que el programa siga siendo pequeño. Medido con datos ficticios:
/// cada página carga todos los contactos, así que el techo lo marca el total, no el archivo.
/// Con 30.000 contactos el pico de memoria es de 163 MB; con 50.000 pasa de 256.
pub const MAX_CONTACTS: usize = 30_000;
pub const MAX_PRODUCTS: usize = 20_000;
pub const MAX_PAST: usize = 30_000;
/// Los proyectos viven en el mismo documento que los ajustes, que se lee en cada petición.
pub const MAX_PROJECTS: usize = 2_000;
impl Counts {
    /// Hay algo que importar y cabe en el CRM.
    pub fn importable(&self) -> bool {
        self.over.is_empty() && self.new + self.update + self.clients_new > 0
    }
}
#[derive(Clone)]
pub struct Analysis {
    pub counts: Counts,
    pub stamp: String,
    /// Milisegundos que ha tardado la comprobación.
    pub ms: u64,
}
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Issue {
    /// Campo del archivo al que se refiere; vacío si es de la fila entera.
    pub f: String,
    pub m: String,
    pub e: bool,
}
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Dup {
    pub id: String,
    pub label: String,
    /// Dato por el que coincide: «el correo electrónico», «el NIF»…
    pub by: String,
    /// En qué más coincide, si no es seguro: «el cliente y en la fecha».
    pub also: String,
    /// Y en qué no: «el número ni en el total».
    pub but: String,
    pub weak: bool,
    /// Lo dice su identificador externo, y nada más lo confirma.
    pub code: bool,
    /// La casilla «Cada registro tiene su propio ID externo» lo daría por bueno.
    pub settles: bool,
    /// Fila anterior del propio archivo, si el duplicado está dentro de él.
    pub row: u32,
    /// Campo, valor actual, valor nuevo y si el cambio se aplicará.
    pub diffs: Vec<Shown>,
}
type Shown = (String, String, String, bool);
#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Review {
    pub n: u32,
    pub s: Outcome,
    pub label: String,
    pub issues: Vec<Issue>,
    /// Campo del archivo y valor leído.
    pub vals: Vec<(String, String)>,
    pub dup: Option<Dup>,
    pub act: Action,
    pub can: Vec<Action>,
    /// Lo que traía la fila y no se importa aunque ella sí.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<String>,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug)]
pub enum Target {
    None,
    Id(u64),
    /// Ficha que crea este mismo lote.
    New(u32),
}
type Set = Vec<(String, String)>;
#[derive(Serialize, Deserialize)]
pub enum Op {
    Contact {
        row: u32,
        tmp: u32,
        label: String,
        set: Set,
    },
    PatchContact {
        row: u32,
        id: u64,
        hash: String,
        label: String,
        set: Set,
    },
    Product {
        row: u32,
        label: String,
        set: Set,
    },
    PatchProduct {
        row: u32,
        id: u64,
        hash: String,
        label: String,
        set: Set,
    },
    Deal {
        row: u32,
        client: Target,
        label: String,
        set: Set,
        stage: bool,
    },
    PatchDeal {
        row: u32,
        client: u64,
        deal: u64,
        hash: String,
        label: String,
        set: Set,
    },
    Project {
        row: u32,
        client: Target,
        label: String,
        sheet: kanban::Sheet,
    },
    Past {
        row: u32,
        client: Target,
        label: String,
        set: Set,
    },
    PatchPast {
        row: u32,
        id: u64,
        hash: String,
        label: String,
        set: Set,
    },
}
impl Op {
    /// Identificador externo que da al registro que crea o cambia, y desde qué fila.
    fn ext(&self) -> Option<(&str, u32)> {
        let (row, set) = match self {
            Op::Contact { row, set, .. }
            | Op::PatchContact { row, set, .. }
            | Op::Product { row, set, .. }
            | Op::PatchProduct { row, set, .. }
            | Op::Deal { row, set, .. }
            | Op::PatchDeal { row, set, .. }
            | Op::Past { row, set, .. }
            | Op::PatchPast { row, set, .. } => (row, set),
            Op::Project { .. } => return None,
        };
        let ext = set.iter().find(|(k, _)| k == "ext")?;
        Some((&ext.1, *row))
    }
}
const EXT: &str = "El identificador externo";
const BY_EXT: &str = "el identificador externo";
/// Lo que ya han dado al CRM las filas comprobadas.
#[derive(Default)]
struct Seen {
    ext: Ids<u32>,
    refs: Ids<u32>,
    mail: HashMap<String, u32>,
    tax: HashMap<String, u32>,
    /// Registros del CRM que ya cambia una fila, con su número.
    changed: HashMap<Id, u32>,
    /// Clientes nuevos que crea este lote, por clave de referencia.
    clients: HashMap<String, u32>,
    /// La primera fila de cada proyecto, por su cliente y su nombre y, para las que no lo traen, por su cliente y su
    /// identificador externo.
    leads: Vec<projects::Lead>,
    titled: HashMap<String, Vec<usize>>,
    coded: HashMap<String, usize>,
}
/// Comprobación en curso.
struct Job<'a> {
    input: &'a Input,
    pos: &'a Columns,
    /// La hoja de ejemplos de la plantilla no se importa.
    examples: bool,
    ix: Index,
    tx: &'a redb::ReadTransaction,
    seen: Seen,
    /// De quién es cada fila, leído el archivo entero.
    order: Order,
    counts: Counts,
    plan: super::Steady,
    projects: Vec<Project>,
    /// Cliente que falta, citado en la fila que se está leyendo, y su ficha provisional.
    draft: Option<(u32, client::Cited)>,
    /// Última ficha provisional: las que crea este lote aún no tienen identificador.
    next_tmp: u32,
}
impl Job<'_> {
    /// Añade una operación al plan y apunta el identificador externo que da.
    fn emit(&mut self, op: &Op) -> Res<()> {
        if let Some((ext, row)) = op.ext() {
            self.seen.ext.insert(ext, row)
        }
        serde_json::to_writer(&mut self.plan, op).map_err(err)?;
        self.plan.write_all(b"\n").map_err(err)
    }
    /// Lleva al plan el cambio de un registro y dice si lo ha hecho. No, si es otra fila del archivo la que lo
    /// cambia: esta se ha comparado con lo que había antes y al guardar ya no sería así.
    fn emit_change(&mut self, n: u32, hit: &Hit, op: &Op, verdict: &mut Verdict) -> Res<bool> {
        let earlier = self.seen.changed.get(&hit.id).copied();
        if let Some(row) = earlier.or(hit.rival.map(|r| r.row)) {
            verdict.already(row);
            return Ok(false);
        }
        self.seen.changed.insert(hit.id, n);
        self.emit(op).map(|()| true)
    }
    /// Quita de una fila los datos que identifican a un solo registro si ya son de otro, y lo avisa. De cada
    /// uno (`uses`): campo, nombre, qué registro del CRM lo tiene y qué fila anterior lo ha dado al suyo. Si se ha
    /// reconocido por otra cosa (`Hit::keeps`), tampoco cambia el código que ya lleve.
    fn leave_taken(
        &self,
        hit: &Hit,
        current: &dyn Fn(&str) -> String,
        rec: &mut Set,
        uses: &[(&str, &str, Option<Id>, Option<&u32>)],
        other: &dyn Fn(&str, u64) -> String,
        verdict: &mut Verdict,
    ) {
        let id = hit.id;
        for (key, what, owner, row) in uses {
            let had = current(key);
            let new = |(k, v): &(String, String)| k == key && !v.is_empty() && *v != had;
            let why = match owner {
                Some(owner) if *owner != id => other(key, owner.0),
                None if row.is_some() && *row != self.seen.changed.get(&id) => {
                    used(row.copied().unwrap_or_default())
                }
                None if hit.keeps() && *key == "ext" && !fold(&had).is_empty() => {
                    "no es el que ya tiene este registro".into()
                }
                _ => continue,
            };
            if rec.iter().any(new) {
                rec.retain(|(k, _)| k != key);
                verdict.note(format!("{what} de esta fila {why} y no se cambiará."))
            }
        }
    }
    /// Una fila nueva que repite el identificador externo de otro registro, sin ser el mismo, entra sin él.
    /// `other`, si es de uno del CRM.
    fn leave_ext(&self, ext: &str, rec: &mut Set, other: Option<String>, verdict: &mut Verdict) {
        if self.ext_taken(ext, other, verdict) {
            rec.retain(|(k, _)| k != "ext")
        }
    }
    /// ¿Es ya de otro registro el identificador externo de una fila nueva? Si lo es, se avisa.
    fn ext_taken(&self, ext: &str, other: Option<String>, verdict: &mut Verdict) -> bool {
        let row = || self.seen.ext.get(ext).map(|row| used(*row));
        let why = other.or_else(row);
        if let Some(why) = &why {
            verdict.note(format!("{EXT} de esta fila {why} y no se guardará."))
        }
        why.is_some()
    }
    /// Un registro tal como está guardado y su huella, para saber al aplicar si ha cambiado.
    fn stored<T: for<'b> Deserialize<'b>>(
        &self,
        table: TableDefinition<u64, &str>,
        id: u64,
        missing: &str,
    ) -> Res<(T, String)> {
        let t = self.tx.open_table(table).map_err(err)?;
        let raw = t.get(id).map_err(err)?.ok_or(missing)?;
        Ok((
            serde_json::from_str(raw.value()).map_err(err)?,
            records::hash(raw.value()),
        ))
    }
    fn contact(&self, id: u64) -> Res<(Contact, String)> {
        self.stored(TABLE, id, "Ficha inexistente")
    }
    /// Decide qué hacer con una fila que coincide con un registro existente: lo elegido para ella o, si no se
    /// ha elegido o ya no se puede, el criterio general.
    fn decide(&self, n: u32, weak: bool, can: &[Action]) -> Action {
        let policy = &self.input.policy;
        let (general, last) = if weak {
            (policy.weak, Action::Review)
        } else {
            (policy.dup, Action::Skip)
        };
        let own = self.input.decisions.get(&n).copied();
        [own, Some(general)]
            .into_iter()
            .flatten()
            .find(|a| *a == Action::Review || can.contains(a))
            .unwrap_or(last)
    }
    /// ¿Está vacía la fila en todas las columnas que se importan?
    fn blank(&self, n: u32, cells: &[String]) -> bool {
        let used = self
            .pos
            .values()
            .any(|c| cells.get(*c).is_some_and(|v| !Cell::raw(v).is_empty()));
        !used && !self.input.fixes.keys().any(|k| k.0 == n)
    }
    /// Lo primero que trae la fila y, si no es de datos, por qué no se importa.
    fn leftover(&self, cells: &[String]) -> (String, Option<&'static str>) {
        let mut cells = cells.iter().map(|c| Cell::raw(c).plain());
        let first = cells.find(|c| !c.is_empty()).unwrap_or_default();
        let why = match self.examples {
            true => Some("La hoja «Ejemplos» de la plantilla no se importa."),
            false => decoration(&first),
        };
        (first, why)
    }
    /// ¿No entra esta fila, diga lo que diga? Es un adorno, la han quitado o se ha elegido omitirla.
    fn left_out(&self, n: u32, cells: &[String]) -> bool {
        self.input.excluded.contains(&n)
            || self.input.decisions.get(&n) == Some(&Action::Skip)
            || self.leftover(cells).1.is_some()
    }
    /// Comprueba una fila con datos y suma su resultado a los contadores.
    fn check(&mut self, n: u32, cells: &[String]) -> Res<Review> {
        self.counts.rows += 1;
        let mut r = Row::new(self.input, self.pos, n, cells);
        let (first, leftover) = self.leftover(cells);
        let mut out = Review {
            n,
            ..Review::default()
        };
        if let Some(why) = leftover {
            out.s = Outcome::Ignored;
            out.label = short(&first);
            out.issues.push(note(why.into()));
            self.counts.ignored += 1;
        } else if self.input.excluded.contains(&n) {
            out.s = Outcome::Excluded;
            let title = r.title();
            out.label = short(if title.is_empty() { &first } else { &title });
            out.issues
                .push(note("Excluida a mano durante la revisión.".into()));
            self.counts.excluded += 1;
            if self.input.kind == Kind::Projects {
                self.skip_project(&r)
            }
        } else {
            self.judge(&mut r, &mut out)?
        }
        out.vals = r.values();
        Ok(out)
    }
    /// Valida la fila según su tipo, la compara con lo que ya hay y decide qué pasará con ella.
    fn judge(&mut self, r: &mut Row, out: &mut Review) -> Res<()> {
        let (label, verdict) = match self.input.kind {
            Kind::Clients => self.clients(r)?,
            Kind::Products => self.products(r)?,
            Kind::Deals => self.deals(r)?,
            Kind::Projects => self.projects(r)?,
            Kind::Invoices => self.invoices(r)?,
        };
        out.label = short(&label);
        out.s = if r.failed() {
            Outcome::Failed
        } else {
            verdict.status
        };
        out.dup = verdict.dup;
        out.act = verdict.act;
        out.can = verdict.can;
        out.issues = std::mem::take(&mut r.issues);
        out.issues.extend(verdict.notes);
        out.lost = std::mem::take(&mut r.lost);
        let c = &mut self.counts;
        match out.s {
            Outcome::New => c.new += 1,
            Outcome::Updated => c.update += 1,
            Outcome::Duplicate => c.dup += 1,
            Outcome::Undecided => c.review += 1,
            Outcome::Failed | Outcome::Excluded | Outcome::Ignored | Outcome::Other(_) => {
                c.errors += 1
            }
        }
        c.warnings += usize::from(warned(out));
        c.lenient += usize::from(r.lenient_used);
        c.ambiguous_dates += usize::from(r.ambiguous_date);
        c.ambiguous_numbers += usize::from(r.ambiguous_number);
        Ok(())
    }
    /// Motivo por el que lo que se va a crear no cabe en el CRM; vacío si cabe.
    fn over(&self) -> String {
        use crate::import::wizard::thousands;
        use redb::ReadableTableMetadata;
        let stored = |t: TableDefinition<u64, &str>| {
            self.tx
                .open_table(t)
                .ok()
                .and_then(|t| t.len().ok())
                .unwrap_or(0) as usize
        };
        let (kind, c) = (self.input.kind, &self.counts);
        let contacts = c.clients_new + usize::from(kind == Kind::Clients) * c.records_new;
        // Cuántos hay solo se dice a quien los ve todos.
        let whole = |m| team::scope(m, perms::A::Ver) == perms::ALL;
        let people = whole(perms::M::Leads) && whole(perms::M::Contactos);
        // Qué se guarda, cuánto hay, cuánto se admite y si la persona lo ve todo.
        let own = match kind {
            Kind::Clients | Kind::Deals => None,
            Kind::Products => Some(("productos", stored(sales::PRODUCTS), MAX_PRODUCTS, true)),
            Kind::Invoices => Some(("facturas históricas", stored(records::PAST), MAX_PAST, true)),
            Kind::Projects => Some((
                "proyectos",
                self.ix.project_count,
                MAX_PROJECTS,
                whole(perms::M::Proyectos),
            )),
        }
        .map(|own| (own, c.records_new));
        [
            Some((("contactos", stored(TABLE), MAX_CONTACTS, people), contacts)),
            own,
        ]
        .into_iter()
        .flatten()
        .find(|((_, now, max, _), new)| now + new > *max)
        .map_or_else(String::new, |((what, now, max, all), new)| {
            let count = if all {
                format!(
                    "Ahora hay {} y con este archivo serían {}.",
                    thousands(now),
                    thousands(now + new)
                )
            } else {
                "Con este archivo se superan.".to_owned()
            };
            format!(
                "El CRM admite hasta {} {what} con la memoria que tiene asignada el servicio. {count} Importa menos filas (puedes excluir las que sobren o dividir el archivo).",
                thousands(max)
            )
        })
    }
}
/// Por qué no se puede usar un dato que ya ha dado al suyo esta fila.
fn used(row: u32) -> String {
    format!("ya lo usa la fila {row} de este archivo")
}
/// La fila se importa, pero con algún aviso.
fn warned(r: &Review) -> bool {
    r.s != Outcome::Failed && !r.issues.is_empty()
}
/// Columna de cada campo. Si dos columnas apuntan al mismo, vale la primera.
fn columns(mapping: &[Option<&'static str>]) -> Columns {
    let mut pos = Columns::new();
    for (i, key) in mapping.iter().enumerate() {
        if let Some(key) = key {
            pos.entry(key).or_insert(i);
        }
    }
    pos
}
fn create(p: &PathBuf) -> Res<super::Steady> {
    std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(p)
        .map(super::Steady::new)
        .map_err(err)
}
/// Guarda el resultado de una fila. El estado y el aviso van delante, para filtrar sin leer el resto.
fn write_row(out: &mut super::Steady, r: &Review) -> Res<()> {
    let warned = if warned(r) { 'w' } else { '-' };
    out.write_all(format!("{}\t{warned}\t", r.s).as_bytes())
        .map_err(err)?;
    serde_json::to_writer(&mut *out, r).map_err(err)?;
    out.write_all(b"\n").map_err(err)
}
/// Las filas que van detrás del encabezado, con su número.
fn lines(input: &Input) -> Res<impl Iterator<Item = Res<(u32, Vec<String>)>> + use<>> {
    let file = BufReader::new(std::fs::File::open(&input.rows).map_err(err)?);
    let rows = file.lines().enumerate().skip(input.header_row + 1);
    Ok(rows.map(|(i, line)| {
        let cells = serde_json::from_str(&line.map_err(err)?).map_err(err)?;
        Ok((i as u32 + 1, cells))
    }))
}
pub fn run(db: &Database, input: &Input, progress: &AtomicUsize) -> Res<Analysis> {
    let started = std::time::Instant::now();
    let tx = db.begin_read().map_err(err)?;
    let stamp = stamp(&tx, input.kind)?;
    let ix = Index::read(&tx, input.kind)?;
    let mut review = create(&input.review)?;
    let mut job = Job {
        input,
        pos: &columns(&input.mapping),
        examples: fold(&input.sheet) == "ejemplos",
        ix,
        tx: &tx,
        seen: Seen::default(),
        order: Order::default(),
        counts: Counts::default(),
        plan: create(&input.plan)?,
        projects: vec![],
        draft: None,
        next_tmp: 0,
    };
    job.read_order()?;
    for row in lines(input)? {
        let (n, cells) = row?;
        if n % 256 == 0 {
            progress.store(n as usize, Ordering::Relaxed)
        }
        if job.blank(n, &cells) {
            job.counts.blank += 1;
            continue;
        }
        let out = job.check(n, &cells)?;
        write_row(&mut review, &out)?;
    }
    job.emit_projects()?;
    if input.kind != Kind::Projects {
        job.counts.records_new = job.counts.new
    }
    job.counts.over = job.over();
    job.plan.finish().map_err(err)?;
    review.finish().map_err(err)?;
    Ok(Analysis {
        counts: job.counts,
        stamp,
        ms: started.elapsed().as_millis() as u64,
    })
}
choices! {
    /// Grupo de filas que se enseña en la revisión.
    pub enum Group {
        All = "T",
        Failed = "E",
        Undecided = "R",
        Duplicate = "D",
        New = "N",
        Updated = "U",
        /// Se importan, pero con algún aviso.
        Warned = "W",
        /// Las que no se importan: excluidas a mano e ignoradas.
        Excluded = "X",
        /// Las que no piden nada: ni tienen errores ni están por decidir.
        Settled = "S",
    }
}
impl Group {
    fn has(self, row: Outcome, warned: bool) -> bool {
        match self {
            Group::All => true,
            Group::Failed => row == Outcome::Failed,
            Group::Undecided => row == Outcome::Undecided,
            Group::Duplicate => row == Outcome::Duplicate,
            Group::New => row == Outcome::New,
            Group::Updated => row == Outcome::Updated,
            Group::Warned => warned,
            Group::Excluded => matches!(row, Outcome::Excluded | Outcome::Ignored),
            Group::Settled => !matches!(row, Outcome::Failed | Outcome::Undecided),
            Group::Unknown => false,
        }
    }
}
/// Página de filas revisadas de un grupo. Devuelve las filas y el total que coincide.
pub fn page(
    path: &std::path::Path,
    group: Group,
    skip: usize,
    take: usize,
) -> Res<(Vec<Review>, usize)> {
    let file = BufReader::new(std::fs::File::open(path).map_err(err)?);
    let mut out = vec![];
    let mut matched = 0;
    for line in file.lines() {
        let line = line.map_err(err)?;
        let mut parts = line.splitn(3, '\t');
        let (Some(status), Some(warn), Some(json)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let status = Outcome::parse(status).unwrap_or(Outcome::Failed);
        if !group.has(status, warn == "w") {
            continue;
        }
        if matched >= skip && out.len() < take {
            out.push(serde_json::from_str(json).map_err(err)?)
        }
        matched += 1;
    }
    Ok((out, matched))
}
/// Una fila concreta de la revisión.
pub fn row(path: &std::path::Path, n: u32) -> Res<Option<Review>> {
    let file = BufReader::new(std::fs::File::open(path).map_err(err)?);
    let needle = format!("{{\"n\":{n},");
    for line in file.lines() {
        let line = line.map_err(err)?;
        if let Some(json) = line.splitn(3, '\t').nth(2) {
            if json.starts_with(&needle) {
                return serde_json::from_str(json).map(Some).map_err(err);
            }
        }
    }
    Ok(None)
}
