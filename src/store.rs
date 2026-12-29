//! La base de datos del CRM: cómo se abre y qué tablas tiene. Cada módulo define las suyas.
use super::*;
use std::sync::OnceLock;

pub type Db = Arc<Database>;
/// La base del servicio en marcha, para quien no la recibe: los contadores del menú y los apuntes de
/// la puerta y de los accesos. Sirve también para distinguirla de una copia o de una de prueba.
pub static DB: OnceLock<Db> = OnceLock::new();

/// El detalle queda en el registro del servicio; a la persona se le dice solo que ha fallado.
pub fn err<E: std::fmt::Display>(e: E) -> String {
    eprintln!("{e}");
    "Error de almacenamiento".into()
}
/// Abre la base de datos y crea las tablas que falten.
pub fn open() -> Result<Db, Box<dyn std::error::Error>> {
    let db = Arc::new(
        redb::Builder::new()
            .set_cache_size(4 * 1024 * 1024)
            .create("crm.redb")?,
    );
    let tx = db.begin_write()?;
    tx.open_table(TABLE)?;
    tx.open_table(directory::CHANGES)?;
    tx.open_table(sales::PRODUCTS)?;
    tx.open_table(dashboard::SETTINGS)?;
    tx.open_table(dashboard::facturas::archive::FILES)?;
    tx.open_table(iphone::DEVICES)?;
    tx.open_table(avisar::STATE)?;
    tx.open_table(calendario::google::STATE)?;
    tx.open_table(import::records::PAST)?;
    tx.open_table(import::records::BATCHES)?;
    tx.open_table(import::records::JOURNALS)?;
    tx.open_table(import::records::PRESETS)?;
    tx.open_table(whatsapp::THREADS)?;
    tx.open_table(whatsapp::MESSAGES)?;
    tx.open_table(whatsapp::FILES)?;
    tx.open_table(whatsapp::INDEX)?;
    tx.open_table(whatsapp::STATE)?;
    tx.commit()?;
    control::init(&db)?;
    Ok(db)
}
