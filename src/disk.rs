//! El disco: qué se hace cuando no queda sitio o falla. Tras un solo error al leer o al escribir, `redb` se
//! niega a todo hasta que se vuelve a abrir la base. Aquí se apunta que ha pasado, se le dice a quien esté
//! usando el CRM y, en cuanto se puede escribir otra vez, se acaba el proceso: el arranque lo levanta de
//! nuevo con las bases recién abiertas. Antes de llegar a eso, con muy poco sitio ya no se guarda nada.
use super::*;
use redb::{StorageBackend, backends::FileBackend};
use std::{
    io,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

mod pages;
pub(crate) use pages::gate;

/// Con menos que esto no se guarda nada nuevo: lo que queda es para no dejar una base a medio escribir.
const TIGHT: u64 = 50 << 20;
/// Con menos que esto se avisa.
const LOW: u64 = 500 << 20;
/// Alguna base ha fallado y hay que volver a abrirla.
static BROKEN: AtomicBool = AtomicBool::new(false);

/// Los bytes que quedan donde está `dir`. Nada, si el sistema no lo dice.
pub(crate) fn left(dir: &Path) -> Option<u64> {
    let v = rustix::fs::statvfs(dir).ok()?;
    (v.f_blocks > 0).then(|| v.f_bavail.saturating_mul(v.f_frsize))
}
/// ¿Ha fallado alguna base, y ya no se puede ni leer?
fn broken() -> bool {
    BROKEN.load(Ordering::Acquire)
}
/// ¿Queda tan poco sitio que no conviene guardar nada? Los datos están en la carpeta del proceso.
pub(crate) fn tight() -> bool {
    full(Path::new("."))
}
pub(crate) fn full(dir: &Path) -> bool {
    left(dir).is_some_and(|n| n < TIGHT)
}
/// Lo que se dice de un disco al que le queda poco. Nada, si va bien.
pub(crate) fn warning(dir: &Path) -> Option<String> {
    let n = left(dir).filter(|n| *n < LOW)?;
    // De diez en diez, para no repetir el aviso con cada archivo que se mueve.
    let mb = (n >> 20) / 10 * 10;
    Some(if n < TIGHT {
        "No queda sitio en el disco del servidor: no se puede guardar nada nuevo hasta que lo haya"
            .into()
    } else {
        format!("Quedan {mb} MB en el disco del servidor. Haz sitio antes de que se llene")
    })
}

// ── Las bases ──

/// El archivo de una base, que apunta si algo falla.
#[derive(Debug)]
struct Watched(FileBackend);
fn noted<T>(done: io::Result<T>) -> io::Result<T> {
    if done.is_err() {
        BROKEN.store(true, Ordering::Release)
    }
    done
}
impl StorageBackend for Watched {
    fn len(&self) -> io::Result<u64> {
        noted(self.0.len())
    }
    fn read(&self, offset: u64, out: &mut [u8]) -> io::Result<()> {
        noted(self.0.read(offset, out))
    }
    fn set_len(&self, len: u64) -> io::Result<()> {
        noted(self.0.set_len(len))
    }
    fn sync_data(&self) -> io::Result<()> {
        noted(self.0.sync_data())
    }
    fn write(&self, offset: u64, data: &[u8]) -> io::Result<()> {
        noted(self.0.write(offset, data))
    }
    fn close(&self) -> io::Result<()> {
        self.0.close()
    }
}
/// Abre una base, o la crea. Si está dañada, dice cómo se recupera.
pub(crate) fn open(path: impl AsRef<Path>, cache: usize) -> Res<Database> {
    let path = path.as_ref();
    let name = path.file_name().unwrap_or_default().display();
    let file = (std::fs::OpenOptions::new())
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)
        .map_err(|e| format!("No se puede abrir {name}: {e}"))?;
    // Con un archivo cortado, `redb` no da un error: se para en seco.
    let done = std::panic::catch_unwind(|| {
        let file = Watched(FileBackend::new(file)?);
        (redb::Builder::new().set_cache_size(cache)).create_with_backend(file)
    });
    let why = match done {
        Ok(Ok(db)) => return Ok(db),
        Ok(Err(redb::DatabaseError::DatabaseAlreadyOpen)) => {
            return Err(format!("{name} ya lo tiene abierto otro programa"));
        }
        Ok(Err(_)) | Err(_) if full(path.parent().unwrap_or(Path::new("."))) => {
            return Err("No queda sitio en el disco. Haz sitio y se abrirá solo".into());
        }
        Ok(Err(e)) => e.to_string(),
        Err(_) => "está cortado".into(),
    };
    Err(format!(
        "{name} está dañado y no se puede abrir ({why}). Recupera la última copia: «pulsepyme copias» dice cuáles hay y «pulsepyme restaurar NOMBRE» la pone. Lo que hay ahora se aparta, no se borra"
    ))
}

// ── Mientras no se puede guardar ──

/// Se puede volver a escribir: se prueba con un archivo de verdad.
fn writable() -> bool {
    use std::io::Write;
    if tight() {
        return false;
    }
    let path = Path::new(".prueba-de-disco");
    let done = std::fs::File::create(path)
        .and_then(|mut f| f.write_all(&vec![1; 1 << 20]).and_then(|()| f.sync_all()));
    let _ = std::fs::remove_file(path);
    done.is_ok()
}
/// Espera a que una base falle y a que se pueda escribir otra vez, y entonces acaba el proceso.
pub(crate) async fn watch() {
    let mut told = false;
    loop {
        tokio::time::sleep(Duration::from_secs(5)).await;
        if !broken() {
            continue;
        }
        if !told {
            told = true;
            eprintln!("El disco ha fallado o está lleno: no se guarda nada hasta que se pueda")
        }
        if writable() {
            eprintln!("Se puede volver a guardar: se abren otra vez los datos");
            std::process::exit(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Una carpeta para esta prueba, que desaparece al acabar.
    struct Dir(std::path::PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    #[test]
    fn una_base_danada_dice_como_se_recupera() {
        let dir = Dir(env::temp_dir().join(format!("pp-disco-{}", std::process::id())));
        std::fs::create_dir_all(&dir.0).unwrap();
        let path = dir.0.join("crm.redb");
        let table: TableDefinition<u64, &[u8]> = TableDefinition::new("t");
        let fill = || {
            let db = open(&path, 1 << 20).expect("se abre");
            let tx = db.begin_write().unwrap();
            for i in 0..200 {
                (tx.open_table(table).unwrap().insert(i, &[7; 4000][..])).unwrap();
            }
            tx.commit().unwrap();
        };
        fill();
        fill();
        let whole = std::fs::read(&path).unwrap();
        let broken = |bytes: &[u8]| {
            std::fs::write(&path, bytes).unwrap();
            open(&path, 1 << 20).err().expect("no se abre")
        };
        let mut head = whole.clone();
        head[..512].fill(9);
        for bytes in [&head[..], &whole[..whole.len() / 2]] {
            let why = broken(bytes);
            assert!(why.contains("pulsepyme restaurar"), "{why}");
        }
    }
    #[test]
    fn se_avisa_segun_lo_que_queda() {
        assert!(left(Path::new("/")).is_some_and(|n| n > 0));
        assert!(left(Path::new("/no/existe")).is_none() && !full(Path::new("/no/existe")));
    }
}
