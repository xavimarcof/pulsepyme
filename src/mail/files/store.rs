//! La caché de adjuntos en disco: cada archivo, bajo la huella de su contenido.
use super::super::store::OutState;
use super::*;
use sha2::{Digest, Sha256};

const DIR: &str = "mail-adjuntos";
pub fn init() {
    use std::os::unix::fs::DirBuilderExt;
    let _ = std::fs::DirBuilder::new().mode(0o700).create(DIR);
}
fn path(sha: &str) -> Option<std::path::PathBuf> {
    (sha.len() == 64 && sha.bytes().all(|b| b.is_ascii_hexdigit()))
        .then(|| std::path::Path::new(DIR).join(sha))
}
/// Guarda el contenido bajo su huella. Idempotente.
pub fn keep(data: &[u8]) -> Res<String> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let sha: String = Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let p = path(&sha).ok_or("Huella inválida")?;
    if p.exists() {
        return Ok(sha);
    }
    init();
    let tmp = p.with_extension("tmp");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(err)?;
    f.write_all(data).and_then(|_| f.sync_all()).map_err(err)?;
    std::fs::rename(&tmp, &p).map_err(err)?;
    Ok(sha)
}
pub fn load(sha: &str) -> Option<Vec<u8>> {
    std::fs::read(path(sha)?).ok()
}
/// Espacio ocupado por la caché: (bytes, archivos).
pub fn usage() -> (u64, u64) {
    std::fs::read_dir(DIR).map_or((0, 0), |d| {
        d.flatten()
            .filter_map(|e| e.metadata().ok())
            .fold((0, 0), |(b, n), m| (b + m.len(), n + 1))
    })
}
/// Borra del disco los adjuntos indicados.
pub fn discard(shas: &HashSet<String>) -> usize {
    shas.iter()
        .filter_map(|s| path(s))
        .filter(|p| std::fs::remove_file(p).is_ok())
        .count()
}
/// Libera espacio cuando la caché supera su tope: primero lo más antiguo. Los archivos de
/// borradores y envíos pendientes no se tocan; los de mensajes recibidos se pueden volver a pedir.
pub fn sweep() {
    let cap = settings().cache_mb as u64 * 1_048_576;
    let Ok(dir) = std::fs::read_dir(DIR) else {
        return;
    };
    let mut files: Vec<(std::time::SystemTime, u64, std::path::PathBuf)> = dir
        .flatten()
        .filter_map(|e| {
            let m = e.metadata().ok()?;
            Some((m.modified().ok()?, m.len(), e.path()))
        })
        .collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= cap {
        return;
    }
    let keep: HashSet<String> = store()
        .outs()
        .unwrap_or_default()
        .into_iter()
        .filter(|o| !matches!(o.state, OutState::Sent | OutState::Cancelled))
        .flat_map(|o| o.atts.into_iter().map(|a| a.sha))
        .collect();
    files.sort();
    for (_, len, p) in files {
        if total <= cap {
            break;
        }
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        if keep.contains(name) {
            continue;
        }
        if std::fs::remove_file(&p).is_ok() {
            total -= len
        }
    }
}
