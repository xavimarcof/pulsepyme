//! Las copias de seguridad. Cada una es un solo archivo con todo lo que hace falta para volver a empezar en
//! otro servidor: los datos, el correo, los archivos, las cuentas conectadas, quién entra y las claves.
//! Va cifrada con la clave de las copias (`age.rs`) y no se da por buena hasta que se ha restaurado aparte
//! y se ha vuelto a leer entera.
use super::{
    age::{Opener, Sealer, WRONG},
    keys,
    settings::Settings,
};
use crate::{Res, admin, err};
use chrono::Local;
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, Read, Write},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, SystemTime},
};

const NAME: &str = "pulsepyme-";
const END: &str = ".tar.gz.age";
/// Lo que se guarda tal como está: cada archivo se sustituye de una vez, así que nunca se lee a medias.
const FOLDERS: [&str; 3] = ["claves", "buzones", "google"];
const LOOSE: [&str; 3] = ["agents.enc", "ia.enc", "whatsapp.enc"];
const FILES: &str = "project-files";
/// Donde se prepara una copia, y donde se abre la que se recupera.
const MAKING: &str = ".en-curso";
const WORK: &str = ".recuperando";
/// Las últimas que no se borran nunca, por antiguas que sean.
const KEEP: usize = 3;

pub(crate) struct Copy {
    pub path: PathBuf,
    pub size: u64,
    pub made: SystemTime,
}
pub(crate) fn folder(s: &Settings) -> PathBuf {
    s.data.join("copias")
}
/// Las que hay, de la más reciente a la más antigua.
pub(crate) fn list(s: &Settings) -> Vec<Copy> {
    let Ok(dir) = fs::read_dir(folder(s)) else {
        return vec![];
    };
    let mut all: Vec<Copy> = dir
        .filter_map(|e| {
            let e = e.ok()?;
            let name = e.file_name().into_string().ok()?;
            let meta = e.metadata().ok()?;
            (name.starts_with(NAME) && name.ends_with(END) && meta.is_file()).then_some(Copy {
                path: e.path(),
                size: meta.len(),
                made: meta.modified().ok()?,
            })
        })
        .collect();
    all.sort_by(|a, b| b.path.file_name().cmp(&a.path.file_name()));
    all
}
/// Un cerrojo mientras dure. Si ya lo tiene otro, no se espera.
pub(crate) fn lock(path: &Path, busy: &str) -> Res<File> {
    let file = (fs::OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(false))
    .open(path)
    .map_err(|e| format!("No se puede usar {}: {e}", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => Err(busy.into()),
        Err(fs::TryLockError::Error(e)) => Err(err(e)),
    }
}
/// Cuenta y resume lo que pasa por él, para comprobar después que lo guardado es lo mismo.
struct Digesting<T>(T, Sha256);
impl<W: Write> Write for Digesting<W> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        let n = self.0.write(data)?;
        self.1.update(&data[..n]);
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}
/// La carpeta de trabajo, que desaparece al acabar, bien o mal.
struct Workshop(PathBuf);
impl Workshop {
    fn open(path: PathBuf) -> Res<Self> {
        let _ = fs::remove_dir_all(&path);
        keys::private_dir(&path)?;
        Ok(Self(path))
    }
}
impl Drop for Workshop {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

// ── Hacer una copia ──

pub(crate) fn create(s: &Settings, days: u64) -> Res<PathBuf> {
    let dir = folder(s);
    keys::private_dir(&dir)?;
    let _lock = lock(&dir.join(".cerrojo"), "Ya se está haciendo una copia")?;
    // También antes: si el disco se ha llenado de copias, la de hoy no cabría nunca.
    prune(s, days);
    let work = Workshop::open(dir.join(MAKING))?;
    let made = make(s, &work);
    if made.is_err() && crate::disk::full(&dir) {
        return Err("No queda sitio en el disco para hacer la copia".into());
    }
    let path = dir.join(format!(
        "{NAME}{}{END}",
        Local::now().format("%Y%m%d-%H%M%S")
    ));
    fs::rename(made?, &path).map_err(err)?;
    let _ = File::open(&dir).and_then(|d| d.sync_all());
    prune(s, days);
    Ok(path)
}
/// La hace en la carpeta de trabajo y la comprueba.
fn make(s: &Settings, work: &Workshop) -> Res<PathBuf> {
    let key = keys::text(s, keys::COPIES)?;
    let data = work.0.join("datos.jsonl");
    let mut out = File::create_new(&data).map_err(err)?;
    admin::snapshot(&mut out)?;
    out.sync_all().map_err(err)?;
    // Restaurarla aparte es la única prueba de que sirve.
    let trial = work.0.join("prueba");
    rebuild(&data, &trial)?;
    fs::remove_dir_all(&trial).map_err(err)?;
    let mut access = vec![];
    (admin::ask("access".into())?)
        .read_to_end(&mut access)
        .map_err(err)?;
    if access.is_empty() {
        return Err("Faltan los accesos en la copia".into());
    }
    let part = work.0.join("copia");
    let file = BufWriter::new(File::create_new(&part).map_err(err)?);
    let gz = GzEncoder::new(Sealer::new(file, &key)?, Compression::default());
    let mut tar = tar::Builder::new(Digesting(gz, Sha256::new()));
    fill(&mut tar, s, &data, &access).map_err(err)?;
    let Digesting(gz, sum) = tar.into_inner().map_err(err)?;
    let file = (gz.finish())
        .and_then(Sealer::finish)
        .and_then(|b| b.into_inner().map_err(|e| e.into_error()))
        .map_err(err)?;
    file.sync_all().map_err(err)?;
    drop(file);
    if digest(&part, &key)? != sum.finalize().as_slice() {
        return Err("La copia no se ha podido volver a leer".into());
    }
    Ok(part)
}
/// Todo lo que lleva, en orden: primero cómo se abre y al final lo que más ocupa.
fn fill<W: Write>(
    tar: &mut tar::Builder<W>,
    s: &Settings,
    data: &Path,
    access: &[u8],
) -> std::io::Result<()> {
    let about = json!({
        "formato": 1,
        "programa": env!("CARGO_PKG_VERSION"),
        "fecha": Local::now().to_rfc3339(),
        "direccion": s.origin,
    });
    add(tar, "LEEME.txt", include_bytes!("copia.txt"))?;
    add(tar, "copia.json", about.to_string().as_bytes())?;
    add(tar, "crm/access.redb", access)?;
    for name in LOOSE {
        carry(tar, &s.data.join("crm").join(name), &format!("crm/{name}"))?
    }
    for name in FOLDERS {
        walk(tar, &s.data.join(name), name)?
    }
    let size = data.metadata()?.len();
    let mut file = File::open(data)?;
    tar.append_data(&mut header(size), "datos.jsonl", &mut file)?;
    walk(
        tar,
        &s.data.join("crm").join(FILES),
        &format!("crm/{FILES}"),
    )
}
fn header(size: u64) -> tar::Header {
    let mut h = tar::Header::new_gnu();
    h.set_size(size);
    h.set_mode(0o600);
    h.set_mtime(Local::now().timestamp().max(0) as u64);
    h
}
fn add<W: Write>(tar: &mut tar::Builder<W>, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    tar.append_data(&mut header(bytes.len() as u64), name, bytes)
}
/// Un archivo que puede no estar o desaparecer mientras se mira.
fn carry<W: Write>(tar: &mut tar::Builder<W>, path: &Path, name: &str) -> std::io::Result<()> {
    match fs::read(path) {
        Ok(bytes) => add(tar, name, &bytes),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}
fn walk<W: Write>(tar: &mut tar::Builder<W>, dir: &Path, name: &str) -> std::io::Result<()> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    let mut entries = entries.collect::<Result<Vec<_>, _>>()?;
    entries.sort_by_key(|e| e.file_name());
    for e in entries {
        let Some(own) = e.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let (kind, name) = (e.file_type()?, format!("{name}/{own}"));
        if kind.is_dir() {
            walk(tar, &e.path(), &name)?
        } else if kind.is_file() && own != keys::SERVICE {
            carry(tar, &e.path(), &name)?
        }
    }
    Ok(())
}
fn open(path: &Path, key: &str) -> Res<GzDecoder<Opener<BufReader<File>>>> {
    let file = File::open(path).map_err(|e| format!("No se puede leer {}: {e}", path.display()))?;
    Ok(GzDecoder::new(Opener::new(BufReader::new(file), key)?))
}
fn digest(path: &Path, key: &str) -> Res<Vec<u8>> {
    let mut sum = Digesting(std::io::sink(), Sha256::new());
    let mut input = open(path, key)?;
    std::io::copy(&mut input, &mut sum).map_err(err)?;
    // Detrás de lo comprimido no hay nada: leer hasta el final comprueba también la última marca.
    std::io::copy(&mut input.into_inner(), &mut std::io::sink()).map_err(err)?;
    Ok(sum.1.finalize().to_vec())
}
/// Borra las que ya son viejas.
fn prune(s: &Settings, days: u64) {
    let age = Duration::from_secs(days.max(1) * 86400);
    for old in list(s).into_iter().skip(KEEP) {
        if old.made.elapsed().is_ok_and(|e| e > age) {
            let _ = fs::remove_file(old.path);
        }
    }
}
/// Crea en `dir` las bases de datos de una copia y comprueba que han quedado iguales.
fn rebuild(data: &Path, dir: &Path) -> Res<()> {
    keys::private_dir(dir)?;
    let exe = std::env::current_exe().map_err(err)?;
    let out = Command::new(exe)
        .arg("restore")
        .current_dir(dir)
        .stdin(File::open(data).map_err(err)?)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .map_err(err)?;
    if out.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&out.stderr);
    let why = why.trim().trim_start_matches("pulsepyme: ");
    Err(format!("La copia no se puede restaurar: {why}"))
}

// ── Recuperarla ──

/// Está mientras se cambian unos datos por otros. Si sigue ahí al arrancar, se cortó a mitad.
const HALF: &str = ".cambiando-datos";
/// Lo que deja un corte: una recuperación a mitad no se puede poner en marcha, y lo que estuviera a medio
/// hacer sobra, y no va cifrado.
pub(crate) fn settle(s: &Settings) -> Res<()> {
    if s.data.join(HALF).exists() {
        return Err("Se cortó la recuperación de una copia y los datos están a medias. Repítela: «pulsepyme copias» dice cuáles hay y «pulsepyme restaurar NOMBRE» la pone. Lo de antes está en la carpeta «antes-de-recuperar-»".into());
    }
    let _ = fs::remove_dir_all(s.data.join(WORK));
    let _ = fs::remove_dir_all(folder(s).join(MAKING));
    Ok(())
}
fn settled(dir: &Path) {
    let _ = File::open(dir).and_then(|d| d.sync_all());
}
/// Deja la instalación como estaba en la copia. Lo que hubiera se aparta, no se borra. Devuelve dónde.
/// `copy` es un archivo o el nombre de una de las que hay en la lista.
pub(crate) fn restore(s: &Settings, copy: &Path, key: Option<&str>) -> Res<Option<PathBuf>> {
    let listed = folder(s).join(copy.file_name().unwrap_or_default());
    let copy = if copy.exists() {
        copy
    } else {
        listed.as_path()
    };
    keys::private_dir(&s.data)?;
    let _lock = lock(
        &s.data.join(".en-uso"),
        "PulsePyme está en marcha: páralo antes de recuperar una copia",
    )?;
    let own = keys::text(s, keys::COPIES).ok();
    let input = match (key, own) {
        (Some(key), _) => open(copy, &keys::tidy(key))?,
        (None, Some(own)) => open(copy, &own)?,
        (None, None) => return Err(WRONG.into()),
    };
    let work = Workshop::open(s.data.join(WORK))?;
    let new = work.0.join("nuevo");
    keys::private_dir(&new)?;
    let mut tar = tar::Archive::new(input);
    tar.set_preserve_permissions(false);
    tar.set_unpack_xattrs(false);
    for entry in tar.entries().map_err(err)? {
        let mut entry = entry.map_err(err)?;
        if !entry.header().entry_type().is_file() {
            return Err("La copia trae algo que no es un archivo".into());
        }
        if !entry.unpack_in(&new).map_err(err)? {
            return Err("La copia trae un archivo fuera de su sitio".into());
        }
    }
    let mut input = tar.into_inner().into_inner();
    std::io::copy(&mut input, &mut std::io::sink()).map_err(err)?;
    let data = new.join("datos.jsonl");
    if !data.exists() || !new.join("claves").is_dir() || !new.join("crm/access.redb").exists() {
        return Err("La copia está incompleta".into());
    }
    let built = work.0.join("bases");
    rebuild(&data, &built)?;
    for e in fs::read_dir(&built).map_err(err)? {
        let e = e.map_err(err)?;
        fs::rename(e.path(), new.join("crm").join(e.file_name())).map_err(err)?;
    }
    close(&new)?;
    // Hasta aquí no se ha tocado nada de lo que había.
    let parts = ["crm"].into_iter().chain(FOLDERS);
    let aside = s.data.join(format!(
        "antes-de-recuperar-{}",
        Local::now().format("%Y%m%d-%H%M%S")
    ));
    let half = s.data.join(HALF);
    // Si la anterior se cortó, sigue a medias hasta que una acabe.
    let before = half.exists();
    File::create(&half).map_err(err)?;
    settled(&s.data);
    let mut done = vec![];
    let swapped = parts.into_iter().try_for_each(|name| {
        let (old, new, kept) = (s.data.join(name), new.join(name), aside.join(name));
        if fs::read_dir(&old).is_ok_and(|mut d| d.next().is_some()) {
            keys::private_dir(&aside)?;
            shift(old.clone(), kept, &mut done)?
        }
        let _ = fs::remove_dir(&old);
        if new.exists() {
            shift(new, old, &mut done)?
        }
        Ok(())
    });
    if let Err(why) = swapped {
        // O se cambia todo o nada: media copia con medio de lo de antes no sirve para ninguna de las dos.
        for (from, to) in done.into_iter().rev() {
            let _ = fs::rename(to, from);
        }
        let _ = fs::remove_dir(&aside);
        if !before {
            let _ = fs::remove_file(&half);
        }
        return Err(why);
    }
    settled(&s.data);
    fs::remove_file(&half).map_err(err)?;
    Ok(aside.exists().then_some(aside))
}
/// Mueve una carpeta y apunta de dónde a dónde.
fn shift(from: PathBuf, to: PathBuf, done: &mut Vec<(PathBuf, PathBuf)>) -> Res<()> {
    fs::rename(&from, &to).map_err(|e| format!("No se puede mover {}: {e}", from.display()))?;
    done.push((from, to));
    Ok(())
}
/// Los permisos de siempre, traiga los que traiga la copia.
fn close(dir: &Path) -> Res<()> {
    use std::os::unix::fs::PermissionsExt;
    keys::private_dir(dir)?;
    for e in fs::read_dir(dir).map_err(err)? {
        let e = e.map_err(err)?;
        if e.file_type().map_err(err)?.is_dir() {
            close(&e.path())?
        } else {
            fs::set_permissions(e.path(), fs::Permissions::from_mode(0o600)).map_err(err)?
        }
    }
    Ok(())
}
