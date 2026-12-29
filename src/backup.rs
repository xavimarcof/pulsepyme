//! La copia de seguridad: prepararla con el servicio en marcha y restaurarla comprobando que quedó
//! igual.
use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use dashboard::facturas::archive::{FILES, MAX, digest};
use import::records::{self, Journal, json};
use std::io::BufRead;
use tokio::io::AsyncWriteExt;
/// Formato de la copia. Solo se restaura una del mismo.
const FORMAT: u32 = 1;
/// La primera línea de la copia. Detrás va, línea a línea, lo que no cabe en memoria de una vez.
#[derive(Serialize, Deserialize)]
struct Snapshot {
    version: u32,
    /// `snapshot` no lee las fichas ni los diarios: se escriben de uno en uno (`contacts`, `journals`).
    contacts: Vec<Contact>,
    dashboard: dashboard::Settings,
    products: Vec<sales::Product>,
    // Lo que dejan las importaciones.
    past: Vec<import::records::Past>,
    imports: Vec<import::records::Batch>,
    journals: Vec<(u64, import::records::Journal)>,
    presets: Vec<import::records::Preset>,
    org: org::Org,
    /// Fotos de usuario. Cada una va después en su propia línea, tras los PDF.
    avatars: Vec<u64>,
    /// Entradas del registro de actividad. Van detrás de las fotos, una por línea.
    audit: u64,
    /// Cuántas cuentas, mensajes, envíos y ajustes del correo van al final, uno por línea.
    mail: mail::store::Saved,
    /// Conversaciones, mensajes y archivos de WhatsApp: los últimos de todos. Las copias de antes no lo traen.
    #[serde(default)]
    whatsapp: u64,
}
fn snapshot(db: &Database, mail: mail::store::Saved) -> Res<Snapshot> {
    // The server runs on a single thread and no writes interleave before the first await.
    let dashboard = dashboard::read(db)?;
    let (org, avatars, audit) = org::stored(db)?;
    Ok(Snapshot {
        version: FORMAT,
        mail,
        whatsapp: whatsapp::size(&db.begin_read().map_err(err)?)?,
        org,
        avatars,
        audit,
        dashboard,
        contacts: vec![],
        products: sales::catalog(db)?,
        past: import::records::list(db, import::records::PAST)?,
        imports: import::records::list(db, import::records::BATCHES)?,
        journals: vec![],
        presets: import::records::presets(db)?,
    })
}
/// Las fichas y los diarios de las importaciones, uno a uno y ya escritos. Todos juntos pueden ocupar más que
/// la memoria del servicio.
fn contacts(tx: &redb::ReadTransaction) -> Res<impl Iterator<Item = Res<String>> + use<>> {
    let rows = records::rows::<Contact>(tx, TABLE)?.rev();
    Ok(rows.map(|row| json(&row?.1)))
}
fn journals(tx: &redb::ReadTransaction) -> Res<impl Iterator<Item = Res<String>> + use<>> {
    Ok(records::rows::<Journal>(tx, records::JOURNALS)?.map(|row| json(&row?)))
}
/// Escribe la primera línea hasta la lista `key`, que va vacía, y dentro sus elementos. Devuelve lo que
/// queda de la línea. La clave solo puede salir ahí: dentro de un texto llevaría las comillas escapadas.
async fn write_list<'a>(
    stream: &mut tokio::net::UnixStream,
    line: &'a str,
    key: &str,
    items: impl Iterator<Item = Res<String>>,
) -> Res<&'a str> {
    let key = format!("\"{key}\":[");
    let (head, rest) = line.split_once(&key).ok_or("Copia incompleta")?;
    stream.write_all(head.as_bytes()).await.map_err(err)?;
    stream.write_all(key.as_bytes()).await.map_err(err)?;
    let mut gap = "";
    for item in items {
        let item = format!("{gap}{}", item?);
        stream.write_all(item.as_bytes()).await.map_err(err)?;
        gap = ","
    }
    Ok(rest)
}
// Stream PDFs individually to keep memory independent of archive size.
pub(crate) async fn send(db: &Database, stream: &mut tokio::net::UnixStream) -> Res<()> {
    // El correo vive en su propio almacén: se lee de una sola vez, igual que el resto.
    let letters = mail::store().reader()?;
    let data = snapshot(db, letters.saved()?)?;
    // Misma lectura para todo lo que se envía después: no cambia aunque el CRM siga en uso.
    let tx = db.begin_read().map_err(err)?;
    let table = tx.open_table(FILES).map_err(err)?;
    let line = json(&data)?;
    let rest = write_list(stream, &line, "contacts", contacts(&tx)?).await?;
    let rest = write_list(stream, rest, "journals", journals(&tx)?).await?;
    stream.write_all(rest.as_bytes()).await.map_err(err)?;
    for hash in data.dashboard.originals.values() {
        let file = table
            .get(hash.as_str())
            .map_err(err)?
            .ok_or("PDF ausente")?;
        let encoded = STANDARD.encode(file.value());
        stream.write_all(b"\n").await.map_err(err)?;
        stream.write_all(encoded.as_bytes()).await.map_err(err)?;
    }
    let photos = tx.open_table(org::AVATARS).map_err(err)?;
    for id in &data.avatars {
        let photo = photos.get(*id).map_err(err)?.ok_or("Foto ausente")?;
        let encoded = STANDARD.encode(photo.value());
        stream.write_all(b"\n").await.map_err(err)?;
        stream.write_all(encoded.as_bytes()).await.map_err(err)?;
    }
    let events = tx.open_table(org::AUDIT).map_err(err)?;
    for seq in 1..=data.audit {
        let line = events
            .get(seq)
            .map_err(err)?
            .ok_or("Registro de actividad incompleto")?
            .value()
            .to_owned();
        stream.write_all(b"\n").await.map_err(err)?;
        stream.write_all(line.as_bytes()).await.map_err(err)?;
    }
    // Cuentas, mensajes con su cuerpo y bandeja de salida, por tramos: la memoria no depende del
    // tamaño del buzón. Los adjuntos descargados son una caché y no se copian.
    for kind in 0..3u8 {
        let (mut after, mut sent) = (0, 0);
        loop {
            let (last, lines) = letters.batch(kind, after, 200)?;
            if lines.is_empty() {
                break;
            }
            for line in &lines {
                stream.write_all(b"\n").await.map_err(err)?;
                stream.write_all(line.as_bytes()).await.map_err(err)?;
            }
            sent += lines.len() as u64;
            after = last;
        }
        if sent != data.mail.of(kind) {
            return Err("Copia del correo incompleta".into());
        }
    }
    for line in letters.metas()? {
        stream.write_all(b"\n").await.map_err(err)?;
        stream.write_all(line.as_bytes()).await.map_err(err)?;
    }
    for line in whatsapp::backup(&tx)? {
        stream.write_all(b"\n").await.map_err(err)?;
        stream.write_all(line?.as_bytes()).await.map_err(err)?;
    }
    Ok(())
}
pub fn restore() -> Res<()> {
    let mut created = false;
    let mut letters = false;
    let result = restore_into(&mut created, &mut letters);
    // Una copia rechazada no deja nada a medias: la base recién creada se retira para que
    // el servicio no pueda arrancar sobre unos datos que no han pasado la verificación.
    if result.is_err() && created {
        let _ = std::fs::remove_file("crm.redb");
    }
    if result.is_err() && letters {
        let _ = std::fs::remove_file("mail.redb");
    }
    result
}
fn restore_into(created: &mut bool, letters: &mut bool) -> Res<()> {
    let mut lines = std::io::stdin().lock().lines();
    let first = lines.next().ok_or("Copia vacía")?.map_err(err)?;
    #[derive(Deserialize)]
    struct Head {
        version: u32,
    }
    if serde_json::from_str::<Head>(&first).map_err(err)?.version != FORMAT {
        return Err("La copia tiene otro formato: restáurala con el programa que la hizo".into());
    }
    let mut data: Snapshot = serde_json::from_str(&first).map_err(err)?;
    drop(first);
    org::settle(&mut data.org);
    std::fs::File::create_new("crm.redb").map_err(err)?;
    *created = true;
    let db = Database::create("crm.redb").map_err(err)?;
    let tx = db.begin_write().map_err(err)?;
    {
        tx.open_table(dashboard::SETTINGS)
            .map_err(err)?
            .insert(
                0,
                serde_json::to_string(&data.dashboard)
                    .map_err(err)?
                    .as_str(),
            )
            .map_err(err)?;
        let mut files = tx.open_table(FILES).map_err(err)?;
        for hash in data.dashboard.originals.values() {
            let bytes = STANDARD
                .decode(lines.next().ok_or("Falta un PDF")?.map_err(err)?)
                .map_err(err)?;
            if bytes.len() > MAX || digest(&bytes) != *hash {
                return Err("PDF corrupto".into());
            }
            files.insert(hash.as_str(), bytes.as_slice()).map_err(err)?;
        }
        org::restore(&tx, &data.org)?;
        let mut photos = tx.open_table(org::AVATARS).map_err(err)?;
        for id in &data.avatars {
            let bytes = STANDARD
                .decode(lines.next().ok_or("Falta una foto")?.map_err(err)?)
                .map_err(err)?;
            if bytes.len() > org::AVATAR_MAX {
                return Err("Foto de usuario demasiado grande".into());
            }
            photos.insert(*id, bytes.as_slice()).map_err(err)?;
        }
        let mut events = tx.open_table(org::AUDIT).map_err(err)?;
        for seq in 1..=data.audit {
            let line = lines
                .next()
                .ok_or("Registro de actividad incompleto")?
                .map_err(err)?;
            // Detrás del registro va el correo: un apunte que falta o sobra se detecta
            // aquí, antes de tomar una línea del correo por un apunte (o al revés).
            #[derive(Deserialize)]
            struct Numbered {
                seq: u64,
            }
            if serde_json::from_str::<Numbered>(&line).ok().map(|n| n.seq) != Some(seq) {
                return Err("Registro de actividad alterado".into());
            }
            events.insert(seq, line.as_str()).map_err(err)?;
        }
        // El correo va al final, en su propio almacén. Los envíos pendientes quedan
        // retenidos y la cola de cambios hacia el proveedor no se copia: restaurar no
        // envía, mueve ni borra nada fuera del CRM.
        std::fs::File::create_new("mail.redb").map_err(err)?;
        *letters = true;
        let store = mail::store::Store::open(std::path::Path::new("mail.redb"))?;
        for kind in 0..4u8 {
            let mut left = data.mail.of(kind);
            while left > 0 {
                let mut chunk = Vec::with_capacity(200);
                while left > 0 && chunk.len() < 200 {
                    chunk.push(
                        lines
                            .next()
                            .ok_or("Copia del correo incompleta")?
                            .map_err(err)?,
                    );
                    left -= 1;
                }
                store.restore_lines(kind, &chunk)?;
            }
        }
        if store.reader()?.saved()? != data.mail {
            return Err("Correo restaurado incorrectamente".into());
        }
        whatsapp::restore(
            &tx,
            (0..data.whatsapp).map(|_| {
                let line = lines.next().ok_or("Copia de WhatsApp incompleta")?;
                line.map_err(err)
            }),
        )?;
        if lines.next().is_some() {
            return Err("Datos inesperados".into());
        }
        let mut contacts = tx.open_table(TABLE).map_err(err)?;
        let mut products = tx.open_table(sales::PRODUCTS).map_err(err)?;
        for c in &data.contacts {
            contacts
                .insert(c.id, serde_json::to_string(c).map_err(err)?.as_str())
                .map_err(err)?;
        }
        for p in &data.products {
            products
                .insert(p.id, serde_json::to_string(p).map_err(err)?.as_str())
                .map_err(err)?;
        }
        import::records::restore(
            &tx,
            &data.past,
            &data.imports,
            &data.journals,
            &data.presets,
        )?;
    }
    tx.commit().map_err(err)?;
    drop(db);
    let db = Database::open("crm.redb").map_err(err)?;
    let table = db
        .begin_read()
        .map_err(err)?
        .open_table(FILES)
        .map_err(err)?;
    for hash in data.dashboard.originals.values() {
        if digest(
            table
                .get(hash.as_str())
                .map_err(err)?
                .ok_or("PDF ausente")?
                .value(),
        ) != *hash
        {
            return Err("PDF restaurado incorrectamente".into());
        }
    }
    // El registro de actividad va encadenado: una copia alterada no se restaura.
    if org::verify(&db)? != (data.audit, None) {
        return Err("Registro de actividad alterado".into());
    }
    let tx = db.begin_read().map_err(err)?;
    let same = data.contacts.iter().map(json).eq(contacts(&tx)?)
        && data.journals.iter().map(json).eq(journals(&tx)?);
    (data.contacts, data.journals) = (vec![], vec![]);
    if !same || json(&snapshot(&db, data.mail)?)? != json(&data)? {
        return Err("Restauración incompleta".into());
    }
    println!("Restauración verificada");
    Ok(())
}
