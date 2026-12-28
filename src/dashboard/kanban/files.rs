//! Archivos adjuntos de los proyectos: se guardan en disco y se sirven con el mismo permiso
//! que el proyecto.
use super::*;

#[derive(Serialize, Deserialize)]
pub(super) struct FileRef {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) size: usize,
}
fn private_path(id: &str) -> ResultK<std::path::PathBuf> {
    if id.len() != 32 || !id.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Refusal::Invalid);
    }
    Ok(std::path::Path::new("project-files").join(id))
}
fn accessible(db: &Database, key: &str, action: perms::A) -> ResultK<Settings> {
    let s = read(db).map_err(|_| Refusal::Failed)?;
    let cs = cards_near(db, &s, key, 0).map_err(|_| Refusal::Failed)?;
    if team::preview()
        || !items(&s, &cs, &Project::default())
            .iter()
            .any(|r| r.key == key && !r.p.archived && r.reach(action))
    {
        return Err(Refusal::Denied);
    }
    Ok(s)
}
/// Archivos de los proyectos de un cliente que la persona puede descargar: proyecto, identificador,
/// nombre y tamaño. Para adjuntarlos a un correo.
pub fn client_files(db: &Database, client: u64) -> Vec<(String, String, String, usize)> {
    let (Ok(s), Ok(cs)) = (read(db), pool(db)) else {
        return vec![];
    };
    if team::preview() || !team::can(perms::M::Documentos, perms::A::Descargar) {
        return vec![];
    }
    let empty = Project::default();
    let mut out = vec![];
    for r in items(&s, &cs, &empty).iter().filter(|r| {
        !r.p.archived && r.client.is_some_and(|c| c.id == client) && r.reach(perms::A::Ver)
    }) {
        for f in &r.p.files {
            out.push((r.key.to_owned(), f.id.clone(), f.name.clone(), f.size))
        }
    }
    out
}
/// Contenido de un archivo de proyecto, con el mismo control que la descarga.
pub fn file_bytes(db: &Database, key: &str, id: &str) -> Option<(String, Vec<u8>)> {
    if !team::can(perms::M::Documentos, perms::A::Descargar) {
        return None;
    }
    let s = accessible(db, key, perms::A::Ver).ok()?;
    let file = s.projects.get(key)?.files.iter().find(|f| f.id == id)?;
    let bytes = std::fs::read(private_path(id).ok()?).ok()?;
    (bytes.len() == file.size).then(|| (file.name.clone(), bytes))
}
/// Proyectos a los que la persona puede añadir archivos: clave, título y cliente.
pub fn editable(db: &Database) -> Vec<(String, String, u64)> {
    let (Ok(s), Ok(cs)) = (read(db), pool(db)) else {
        return vec![];
    };
    if team::preview() {
        return vec![];
    }
    let empty = Project::default();
    items(&s, &cs, &empty)
        .iter()
        .filter(|r| !r.p.archived && r.reach(perms::A::Editar))
        .map(|r| {
            (
                r.key.to_owned(),
                format!("{} · {}", r.title, r.customer()),
                r.client.map_or(0, |c| c.id),
            )
        })
        .collect()
}
/// Guarda un archivo en un proyecto con las mismas reglas que la subida manual:
/// PDF, JPEG o PNG reales, hasta 5 MB y 12 archivos por proyecto.
pub fn add_file(
    db: &Database,
    key: &str,
    rev: Option<usize>,
    name: String,
    bytes: &[u8],
    note: &str,
) -> ResultK<()> {
    use std::io::Write;
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    let ok = match ext.as_str() {
        "pdf" => bytes.starts_with(b"%PDF-"),
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => bytes.starts_with(&[255, 216, 255]),
        _ => false,
    };
    if !ok || bytes.len() > 5 * 1024 * 1024 {
        return Err(Refusal::Invalid);
    }
    // Check visibility and revision after streaming the request.
    let mut s = accessible(db, key, perms::A::Editar)?;
    let p = s.projects.entry(key.to_owned()).or_default();
    if rev.is_some_and(|r| r != p.log.len()) || p.files.len() >= 12 {
        return Err(Refusal::Conflict);
    }
    let mut buf = [0; 16];
    getrandom::getrandom(&mut buf).map_err(|_| Refusal::Failed)?;
    let id = format!("{:032x}", u128::from_be_bytes(buf));
    let path = private_path(&id)?;
    std::fs::create_dir_all("project-files").map_err(|_| Refusal::Failed)?;
    let mut file = std::fs::File::create_new(&path).map_err(|_| Refusal::Failed)?;
    let result = (|| {
        let p = s.projects.get_mut(key).ok_or(Refusal::Failed)?;
        file.write_all(bytes)
            .and_then(|_| file.sync_all())
            .map_err(|_| Refusal::Failed)?;
        p.log
            .push(format!("{} · {} · {note} · {name}", stamp(), team::actor()));
        p.files.push(FileRef {
            id,
            name,
            size: bytes.len(),
        });
        save(db, &s).map_err(|_| Refusal::Failed)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(path);
    }
    result
}
impl Project {
    /// Los archivos del proyecto, por su identificador.
    pub(crate) fn file_ids(&self) -> impl Iterator<Item = String> {
        self.files.iter().map(|f| f.id.clone())
    }
}
/// Borra del disco los archivos de unos proyectos que ya no existen.
pub fn discard(ids: &[String]) {
    for path in ids.iter().filter_map(|id| private_path(id).ok()) {
        let _ = std::fs::remove_file(path);
    }
}
/// Nombre y contenido de un archivo para descargarlo, comprobado con el tamaño anotado.
pub(super) fn stored(db: &Database, key: &str, id: &str) -> ResultK<(String, Vec<u8>)> {
    let s = accessible(db, key, perms::A::Ver)?;
    let file = s
        .projects
        .get(key)
        .and_then(|p| p.files.iter().find(|f| f.id == id))
        .ok_or(Refusal::Missing)?;
    let bytes = std::fs::read(private_path(id)?).map_err(|_| Refusal::Missing)?;
    if bytes.len() != file.size {
        return Err(Refusal::Failed);
    }
    Ok((file.name.clone(), bytes))
}
