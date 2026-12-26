//! La base propia del acceso (`access.redb`): la contraseña y el segundo factor de cada persona,
//! cifrados. En ella está también la tabla de claves de los conectores (`mcp::KEYS`), que se crea aquí y
//! lee y escribe `mcp/store`.
use super::*;
use chacha20poly1305::{
    KeyInit, Nonce,
    aead::{Aead, Payload},
};

const TABLE_AUTH: TableDefinition<&str, &[u8]> = TableDefinition::new("auth_v1");

impl Access {
    pub fn open() -> Result<Arc<Self>, Box<dyn std::error::Error>> {
        let key = std::fs::read(
            std::path::PathBuf::from(
                env::var_os("CREDENTIALS_DIRECTORY")
                    .ok_or("Falta la credencial de autenticación")?,
            )
            .join("pulsepyme-totp"),
        )?;
        let cipher = ChaCha20Poly1305::new_from_slice(&key).map_err(|_| "Clave TOTP inválida")?;
        let db = Database::builder()
            .set_cache_size(1024 * 1024)
            .create("access.redb")?;
        let tx = db.begin_write()?;
        tx.open_table(TABLE_AUTH)?;
        tx.open_table(crate::mcp::KEYS)?;
        tx.commit()?;
        let access = Arc::new(Self {
            db,
            cipher,
            data: Mutex::default(),
        });
        let _ = HANDLE.set(access.clone());
        Ok(access)
    }
    pub(super) fn erase(&self, user: &str) -> Res<()> {
        let tx = self.db.begin_write().map_err(err)?;
        tx.open_table(TABLE_AUTH)
            .map_err(err)?
            .remove(user)
            .map_err(err)?;
        tx.commit().map_err(err)
    }
    /// Quién tiene ya su contraseña y su aplicación autenticadora.
    pub fn enrolled(&self) -> std::collections::BTreeSet<String> {
        let whole = |u: &String| matches!(self.account(u), Ok(Some(a)) if a.linked());
        self.known().into_iter().filter(whole).collect()
    }
    /// Las que tienen algo guardado para entrar.
    fn known(&self) -> std::collections::BTreeSet<String> {
        let read = || -> Res<std::collections::BTreeSet<String>> {
            let tx = self.db.begin_read().map_err(err)?;
            let t = tx.open_table(TABLE_AUTH).map_err(err)?;
            t.iter()
                .map_err(err)?
                .map(|x| Ok(x.map_err(err)?.0.value().to_owned()))
                .collect()
        };
        read().unwrap_or_default()
    }
    pub(super) fn account(&self, user: &str) -> Answer<Option<Account>> {
        let r = self.db.begin_read().map_err(|_| Unavailable)?;
        let t = r.open_table(TABLE_AUTH).map_err(|_| Unavailable)?;
        let Some(v) = t.get(user).map_err(|_| Unavailable)? else {
            return Ok(None);
        };
        let raw = self.open_sealed(user, v.value())?;
        Ok(Some(serde_json::from_slice(&raw).map_err(|_| Unavailable)?))
    }
    /// Descifra lo que cifró `seal` para lo mismo.
    pub(super) fn open_sealed(&self, what: &str, bytes: &[u8]) -> Answer<Vec<u8>> {
        let (nonce, msg) = bytes.split_at_checked(12).ok_or(Unavailable)?;
        let aad = what.as_bytes();
        self.cipher
            .decrypt(Nonce::from_slice(nonce), Payload { aad, msg })
            .map_err(|_| Unavailable)
    }
    /// Cifra algo ligado a `what`: con otro nombre no se abre.
    pub(super) fn seal(&self, what: &str, msg: &[u8]) -> Answer<Vec<u8>> {
        let nonce = random::<12>()?;
        let aad = what.as_bytes();
        let body = self
            .cipher
            .encrypt(Nonce::from_slice(&nonce), Payload { aad, msg })
            .map_err(|_| Unavailable)?;
        Ok([nonce.as_slice(), &body].concat())
    }
    pub(super) fn store(&self, user: &str, a: &Account) -> Answer<()> {
        let raw = serde_json::to_vec(a).map_err(|_| Unavailable)?;
        let bytes = self.seal(user, &raw)?;
        let tx = self.db.begin_write().map_err(|_| Unavailable)?;
        {
            let mut t = tx.open_table(TABLE_AUTH).map_err(|_| Unavailable)?;
            t.insert(user, bytes.as_slice()).map_err(|_| Unavailable)?;
        }
        tx.commit().map_err(|_| Unavailable)
    }
}
