//! Pasos 1 y 2: elegir el tipo de datos y subir el archivo. Aquí, lo que se guarda de lo recibido y
//! el borrador que se abre con ello.
use super::columns::{fits, use_preset};
use super::*;

mod pages;
pub use pages::{cancel, kinds, start, upload};

fn clean_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let safe: String = base.chars().filter(|c| !c.is_control()).take(120).collect();
    let safe = safe.trim();
    if safe.is_empty() {
        "archivo".into()
    } else {
        safe.to_owned()
    }
}
/// Por qué no se puede seguir con el archivo.
enum Refusal {
    TooBig,
    /// La subida se ha cortado a medias.
    Cut,
    /// No se ha podido guardar en el servidor.
    Unsaved,
    Missing,
    Empty,
    /// Ya hay demasiadas importaciones a medias.
    Busy,
    /// El lector no lo entiende.
    Unreadable(Trouble),
}
/// Archivo que se guarda en disco según llega, sin tenerlo entero en memoria.
struct Incoming<'a> {
    dir: &'a FsPath,
    file: Option<std::fs::File>,
    hash: Sha256,
    size: usize,
    /// Bytes escritos y todavía sin volcar a disco.
    unsynced: usize,
    /// Motivo por el que ya no se guarda lo que sigue llegando.
    refused: Option<Refusal>,
}
impl<'a> Incoming<'a> {
    fn new(dir: &'a FsPath) -> Self {
        Incoming {
            dir,
            file: None,
            hash: Sha256::new(),
            size: 0,
            unsynced: 0,
            refused: None,
        }
    }
    fn write(&mut self, chunk: &[u8]) {
        if self.refused.is_some() {
            return;
        }
        if self.size + chunk.len() > MAX_FILE {
            self.refused = Some(Refusal::TooBig);
            return;
        }
        if self.file.is_none() {
            self.file = create(self.dir).ok()
        }
        let saved = self
            .file
            .as_mut()
            .is_some_and(|f| std::io::Write::write_all(f, chunk).is_ok());
        if !saved {
            self.refused = Some(Refusal::Unsaved);
            return;
        }
        self.hash.update(chunk);
        self.size += chunk.len();
        // Volcado por tramos: ver `Steady`.
        self.unsynced += chunk.len();
        if self.unsynced >= STEADY_STEP {
            self.unsynced = 0;
            self.sync()
        }
    }
    fn sync(&self) {
        if let Some(f) = &self.file {
            let _ = f.sync_data();
        }
    }
}
fn create(dir: &FsPath) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(dir.join("original"))
}
/// Archivo recibido: nombre, tamaño y huella.
struct Upload {
    file: String,
    size: usize,
    digest: String,
}
/// Identificador de un borrador nuevo y carpeta en la que se guarda su archivo.
fn reserve() -> Result<(String, PathBuf), Refusal> {
    let mut buf = [0; 16];
    if getrandom::getrandom(&mut buf).is_err() {
        return Err(Refusal::Unsaved);
    }
    let id = format!("{:032x}", u128::from_be_bytes(buf));
    let dir = PathBuf::from(TMP).join(&id);
    Ok((id, dir))
}
/// Abre el borrador con lo que se ha recibido. Si la subida ha fallado o el archivo no sirve, borra
/// lo que se hubiera guardado y dice por qué.
async fn open(
    db: &Database,
    kind: Kind,
    received: Result<Upload, Refusal>,
    id: &str,
    dir: &FsPath,
) -> Result<(), Refusal> {
    let draft = match received {
        Ok(up) => prepare(db, kind, up, id, dir).await,
        Err(why) => Err(why),
    };
    match draft {
        Ok(d) => {
            if let Ok(mut drafts) = DRAFTS.lock() {
                drafts.insert(id.to_owned(), d);
            }
            Ok(())
        }
        Err(why) => {
            let _ = std::fs::remove_dir_all(dir);
            Err(why)
        }
    }
}
/// Lee el archivo recibido y deja propuesto cómo importarlo.
async fn prepare(
    db: &Database,
    kind: Kind,
    up: Upload,
    id: &str,
    dir: &FsPath,
) -> Result<Draft, Refusal> {
    sweep();
    if open_drafts().len() >= MAX_DRAFTS {
        return Err(Refusal::Busy);
    }
    let mut d = Draft {
        id: id.to_owned(),
        by: team::actor(),
        kind,
        dir: dir.to_owned(),
        file: up.file,
        size: up.size,
        digest: up.digest,
        touched: Instant::now(),
        meta: worker::Meta::default(),
        sheet: None,
        delimiter: None,
        encoding: None,
        header_row: 0,
        numbers: Numbers::Auto,
        dates: Dates::Auto,
        headers: vec![],
        samples: vec![],
        guesses: vec![],
        mapping: vec![],
        mapped: false,
        fixes: HashMap::new(),
        excluded: HashSet::new(),
        decisions: HashMap::new(),
        policy: Policy::default(),
        generation: 0,
        job: None,
        analysis: None,
        ready: 0,
        rights: String::new(),
        used: (Numbers::Auto, Dates::Auto),
        failure: None,
        notice: None,
        resume_confirm: false,
    };
    load(&mut d).await?;
    choose_sheet(&mut d).await?;
    apply_saved(db, &mut d);
    Ok(d)
}
/// Lee la hoja elegida y propone la fila de encabezados y las columnas.
async fn load(d: &mut Draft) -> Result<(), Refusal> {
    let meta = read(job(d)).await;
    if let Some(why) = meta.error {
        return Err(Refusal::Unreadable(why));
    }
    d.meta = meta;
    d.header_row = detect_header(&lines(&d.dir.join("rows.jsonl"), 0, 20), d.kind);
    setup(d);
    Ok(())
}
/// Libro con varias hojas: si la primera no contiene datos de este tipo (una portada, por
/// ejemplo), se prueba con las demás hojas visibles y se propone la que mejor encaja.
async fn choose_sheet(d: &mut Draft) -> Result<(), Refusal> {
    let known = |d: &Draft| d.mapping.iter().flatten().count();
    let complete = |d: &Draft| {
        let mapped: Vec<&str> = d.mapping.iter().flatten().copied().collect();
        fields::missing(d.kind, &mapped).is_empty()
    };
    if d.meta.sheets.len() <= 1 || (complete(d) && known(d) >= 2) {
        return Ok(());
    }
    let score = |d: &Draft| known(d) + 100 * usize::from(complete(d));
    let first = d.meta.sheet.clone();
    let others: Vec<String> = d
        .meta
        .sheets
        .iter()
        .filter(|s| **s != first && !d.meta.hidden.contains(s))
        .take(6)
        .cloned()
        .collect();
    let (mut top, mut best) = (score(d), first.clone());
    for name in others {
        d.sheet = Some(name.clone());
        if load(d).await.is_err() {
            continue;
        }
        if score(d) > top {
            (top, best) = (score(d), name)
        }
    }
    d.sheet = (best != first).then(|| best.clone());
    load(d).await?;
    if best != first {
        d.notice = Some((
            true,
            format!(
                "El libro tiene varias hojas. Hemos elegido «{best}» porque es la que contiene {}. Puedes cambiarla aquí abajo.",
                d.kind.noun().1
            ),
        ))
    }
    Ok(())
}
/// Una configuración guardada que encaje con estos encabezados se aplica sola.
fn apply_saved(db: &Database, d: &mut Draft) {
    let presets = import::presets(db);
    let Some(p) = presets
        .iter()
        .find(|p| p.kind() == Some(d.kind) && fits(p, &d.headers))
    else {
        return;
    };
    use_preset(d, p);
    d.notice = Some((
        true,
        format!(
            "Hemos aplicado tu configuración guardada «{}». Revísala en el paso «Columnas».",
            p.name
        ),
    ))
}
