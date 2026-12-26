//! Las claves de la instalación. Se crean solas la primera vez y se quedan en `claves/`, que solo puede
//! leer quien ejecuta el programa. Sin ellas no se abre lo que cifran: van también dentro de cada copia.
use super::settings::Settings;
use crate::{Res, err};
use base64::{Engine, engine::general_purpose::URL_SAFE};
use std::{
    fs,
    io::Write,
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

/// La que abre las copias de seguridad. Es la única que alguien tiene que apuntar.
pub(crate) const COPIES: &str = "copias.clave";
/// La que piden las órdenes de administración: quien puede leerla, administra este servidor.
pub(crate) const SERVICE: &str = "servicio.clave";
const PUSH: &str = "mostrador-push";

pub(crate) fn folder(s: &Settings) -> PathBuf {
    s.data.join("claves")
}
/// Una carpeta que solo abre quien ejecuta el programa.
pub(crate) fn private_dir(dir: &Path) -> Res<()> {
    let say = |e: std::io::Error| format!("No se puede usar la carpeta {}: {e}", dir.display());
    (fs::DirBuilder::new().recursive(true).mode(0o700))
        .create(dir)
        .map_err(say)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700)).map_err(say)
}
/// Escribe un archivo privado de una vez: o queda entero o no queda.
pub(crate) fn write_private(path: &Path, bytes: &[u8]) -> Res<()> {
    let part = path.with_extension("nuevo");
    let _ = fs::remove_file(&part);
    let mut file = (fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600))
    .open(&part)
    .map_err(|e| format!("No se puede escribir en {}: {e}", path.display()))?;
    file.write_all(bytes)
        .and_then(|_| file.sync_all())
        .and_then(|_| fs::rename(&part, path))
        .map_err(err)
}
fn random<const N: usize>() -> Res<[u8; N]> {
    let mut buf = [0; N];
    getrandom::getrandom(&mut buf).map_err(err)?;
    Ok(buf)
}
/// Seis grupos de cinco letras y cifras que no se confunden entre sí: 150 bits, y se puede dictar.
fn readable() -> Res<String> {
    let group = |g: &[u8]| {
        g.iter()
            .map(|b| LETTERS[*b as usize % 32] as char)
            .collect()
    };
    let groups: Vec<String> = random::<30>()?.chunks(5).map(group).collect();
    Ok(groups.join("-"))
}
const LETTERS: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
/// La misma clave, la escriba como la escriba: en minúsculas, con espacios o con la O por el cero.
pub(crate) fn tidy(key: &str) -> String {
    let same = |c: char| match c.to_ascii_uppercase() {
        'O' => '0',
        'I' | 'L' => '1',
        c => c,
    };
    let clean: Vec<char> = (key.chars().filter(|c| c.is_ascii_alphanumeric()))
        .map(same)
        .collect();
    let groups: Vec<String> = clean.chunks(5).map(|g| g.iter().collect()).collect();
    groups.join("-")
}
/// Crea las que falten. En una instalación que ya tiene datos no se inventa ninguna: con otra clave, lo
/// que cifró la anterior no se abriría y parecería perdido.
pub(crate) fn ensure(s: &Settings) -> Res<()> {
    let dir = folder(s);
    let used = s.data.join("crm/crm.redb").exists();
    private_dir(&dir)?;
    let make: [(&str, fn() -> Res<Vec<u8>>); 7] = [
        ("mostrador-totp", || Ok(random::<32>()?.to_vec())),
        ("mostrador-agents", || Ok(random::<32>()?.to_vec())),
        (PUSH, crate::push::key),
        // Las de los operarios de correo, en el formato que espera su cifrado (Fernet).
        ("buzones.key", || {
            Ok(URL_SAFE.encode(random::<32>()?).into())
        }),
        ("vault.key", || Ok(URL_SAFE.encode(random::<32>()?).into())),
        (COPIES, || Ok(readable()?.into())),
        (SERVICE, || Ok(readable()?.into())),
    ];
    for (name, fresh) in make {
        let path = dir.join(name);
        if path.exists() {
            continue;
        }
        // La de servicio no cifra nada: se puede volver a crear.
        if used && name != SERVICE {
            return Err(format!(
                "Falta la clave {} y ya hay datos guardados con ella. Recupérala de una copia: mostrador restaurar",
                path.display()
            ));
        }
        write_private(&path, &fresh()?)?
    }
    Ok(())
}
/// Una clave que se escribe con letras.
pub(crate) fn text(s: &Settings, name: &str) -> Res<String> {
    let path = folder(s).join(name);
    match fs::read_to_string(&path) {
        Ok(key) if !key.trim().is_empty() => Ok(key.trim().to_owned()),
        Ok(_) => Err(format!("La clave {} está vacía", path.display())),
        Err(e) => Err(format!("No se puede leer {}: {e}", path.display())),
    }
}
#[test]
fn keys_can_be_dictated() {
    let key = readable().unwrap();
    assert_eq!((key.len(), key.matches('-').count()), (35, 5));
    assert_eq!(tidy(&key), key);
    assert_eq!(tidy(&key.to_lowercase().replace('-', " ")), key);
    assert_eq!(tidy("o1l-i0"), "01110");
    assert_ne!(readable().unwrap(), key);
}
/// Un socket que solo puede abrir quien ejecuta esto. Quita el que dejara un arranque anterior, no el de otro en marcha.
pub(crate) fn bind_socket(p: &std::path::Path) -> std::io::Result<tokio::net::UnixListener> {
    use std::os::unix::fs::{FileTypeExt, PermissionsExt};
    if let Ok(meta) = p.symlink_metadata() {
        if meta.file_type().is_socket()
            && std::os::unix::net::UnixStream::connect(p)
                .is_err_and(|e| e.kind() == std::io::ErrorKind::ConnectionRefused)
        {
            std::fs::remove_file(p)?;
        }
    }
    let socket = tokio::net::UnixListener::bind(p)?;
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600))?;
    Ok(socket)
}
