//! Un archivo cifrado con la clave que solo tienen los procesos del servicio (`pulsepyme-agents`): las claves
//! de otros servicios que usa el CRM. Va fuera de la base y no entra en las copias de seguridad.
use super::*;
use chacha20poly1305::{
    ChaCha20Poly1305, Nonce,
    aead::{Aead, KeyInit},
};
use serde::de::DeserializeOwned;
use std::sync::Mutex;

pub(crate) const FAIL: &str = "No se han podido guardar las claves. Inténtalo de nuevo.";
type Check<T> = Result<T, &'static str>;

pub(crate) struct Vault<T> {
    cipher: ChaCha20Poly1305,
    data: Mutex<T>,
    file: &'static str,
}
/// La clave con la que se cifran. Nada, si el servicio no la tiene.
pub(crate) fn key() -> Option<Vec<u8>> {
    let folder = env::var_os("CREDENTIALS_DIRECTORY")?;
    std::fs::read(std::path::PathBuf::from(folder).join("pulsepyme-agents")).ok()
}
impl<T: Clone + Default + Serialize + DeserializeOwned> Vault<T> {
    fn open(key: &[u8], file: &'static str) -> Check<Self> {
        let cipher = ChaCha20Poly1305::new_from_slice(key).map_err(|_| FAIL)?;
        let data = match std::fs::read(file) {
            Ok(bytes) => {
                let (nonce, body) = bytes.split_at_checked(12).ok_or(FAIL)?;
                let raw = cipher
                    .decrypt(Nonce::from_slice(nonce), body)
                    .map_err(|_| FAIL)?;
                serde_json::from_slice(&raw).map_err(|_| FAIL)?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => T::default(),
            Err(_) => return Err(FAIL),
        };
        Ok(Vault {
            cipher,
            data: Mutex::new(data),
            file,
        })
    }
    /// Lo abre al arrancar. Si el archivo no se puede leer con la clave actual (se ha restaurado en otro
    /// servidor), se aparta: el CRM arranca igual y las claves hay que volver a ponerlas.
    pub(crate) fn at_start(file: &'static str) -> Option<Self> {
        let key = key()?;
        Self::open(&key, file)
            .or_else(|_| {
                eprintln!("No se pueden leer las claves guardadas; se apartan en {file}.ilegible");
                let _ = std::fs::rename(file, format!("{file}.ilegible"));
                Self::open(&key, file)
            })
            .ok()
    }
    pub fn read(&self) -> T {
        self.data.lock().map(|d| d.clone()).unwrap_or_default()
    }
    pub fn edit(&self, f: impl FnOnce(&mut T) -> Check<()>) -> Check<()> {
        let mut guard = self.data.lock().map_err(|_| FAIL)?;
        let mut data = guard.clone();
        f(&mut data)?;
        let mut nonce = [0u8; 12];
        getrandom::getrandom(&mut nonce).map_err(|_| FAIL)?;
        let raw = serde_json::to_vec(&data).map_err(|_| FAIL)?;
        let mut bytes = nonce.to_vec();
        bytes.extend(
            self.cipher
                .encrypt(Nonce::from_slice(&nonce), raw.as_slice())
                .map_err(|_| FAIL)?,
        );
        let draft = format!("{}.tmp", self.file.trim_end_matches(".enc"));
        std::fs::write(&draft, bytes).map_err(|_| FAIL)?;
        std::fs::rename(&draft, self.file).map_err(|_| FAIL)?;
        *guard = data;
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cifrado_y_atado_a_su_clave() {
        let dir = std::env::temp_dir().join(format!("cofre-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file: &'static str = Box::leak(dir.join("x.enc").to_string_lossy().into_owned().into());
        let v = Vault::<Vec<String>>::open(&[7; 32], file).unwrap();
        v.edit(|d| {
            d.push("clave-CENTINELA".into());
            Ok(())
        })
        .unwrap();
        let sealed = std::fs::read(file).unwrap();
        assert!(!String::from_utf8_lossy(&sealed).contains("CENTINELA"));
        assert!(Vault::<Vec<String>>::open(&[8; 32], file).is_err());
        let again = Vault::<Vec<String>>::open(&[7; 32], file).unwrap();
        assert_eq!(again.read(), ["clave-CENTINELA"]);
        // Un cambio que no vale no deja nada a medias.
        assert!(
            again
                .edit(|d| {
                    d.clear();
                    Err("no")
                })
                .is_err()
        );
        assert_eq!(again.read().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
