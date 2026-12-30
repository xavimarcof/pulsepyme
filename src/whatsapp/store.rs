//! Las conversaciones, sus mensajes y sus archivos. Lo que se escribe de una vez se escribe con `change`.
use super::*;
use redb::Table;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU64, Ordering};

pub const THREADS: TableDefinition<u64, &str> = TableDefinition::new("whatsapp");
/// Por conversación y número de mensaje.
pub const MESSAGES: TableDefinition<(u64, u64), &str> = TableDefinition::new("whatsapp_mensajes");
pub const FILES: TableDefinition<(u64, u64), &[u8]> = TableDefinition::new("whatsapp_archivos");
/// De quién es cada teléfono (`wa:`), cada persona (`id:`), cada mensaje de Meta (`m:`) y cada envío (`k:`).
pub const INDEX: TableDefinition<&str, (u64, u64)> = TableDefinition::new("whatsapp_indice");
/// Cómo va la conexión, las plantillas y lo que falta por bajar. No va en las copias.
pub const STATE: TableDefinition<&str, &str> = TableDefinition::new("whatsapp_estado");

fn text(v: &impl Serialize) -> Res<String> {
    serde_json::to_string(v).map_err(err)
}
fn value<T: serde::de::DeserializeOwned>(raw: &str) -> Res<T> {
    serde_json::from_str(raw).map_err(err)
}

// ── Leer ──

/// Cambia con cada escritura: mientras no cambie, vale lo que ya se ha leído.
static VERSION: AtomicU64 = AtomicU64::new(1);
type List = Arc<Vec<Thread>>;
thread_local! { static CACHE: RefCell<(u64, List)> = RefCell::default(); }

/// Todas las conversaciones, sin mirar los permisos de nadie. El menú de cada página las cuenta.
pub(super) fn threads(db: &Database) -> Res<List> {
    let live = (crate::store::DB.get()).is_some_and(|active| std::ptr::eq(active.as_ref(), db));
    let version = VERSION.load(Ordering::Acquire);
    if let Some(list) = live
        .then(|| CACHE.with_borrow(|c| (c.0 == version).then(|| c.1.clone())))
        .flatten()
    {
        return Ok(list);
    }
    let tx = db.begin_read().map_err(err)?;
    let mut list = vec![];
    for row in tx.open_table(THREADS).map_err(err)?.iter().map_err(err)? {
        list.push(value(row.map_err(err)?.1.value())?)
    }
    let list = Arc::new(list);
    if live {
        CACHE.set((version, list.clone()))
    }
    Ok(list)
}
pub(super) fn thread(db: &Database, id: u64) -> Res<Option<Thread>> {
    Ok(threads(db)?.iter().find(|t| t.id == id).cloned())
}
pub(super) fn message(db: &Database, id: u64, seq: u64) -> Res<Option<Message>> {
    let tx = db.begin_read().map_err(err)?;
    let table = tx.open_table(MESSAGES).map_err(err)?;
    let row = table.get((id, seq)).map_err(err)?;
    row.map(|r| value(r.value())).transpose()
}
/// Los `most` mensajes anteriores a `before`, del más antiguo al más reciente.
pub(super) fn talk(db: &Database, id: u64, before: u64, most: usize) -> Res<Vec<(u64, Message)>> {
    let tx = db.begin_read().map_err(err)?;
    let table = tx.open_table(MESSAGES).map_err(err)?;
    let mut list = vec![];
    for row in (table.range((id, 0)..(id, before)).map_err(err)?)
        .rev()
        .take(most)
    {
        let (k, v) = row.map_err(err)?;
        list.push((k.value().1, value(v.value())?))
    }
    list.reverse();
    Ok(list)
}
pub(super) fn file(db: &Database, id: u64, seq: u64) -> Res<Option<Vec<u8>>> {
    let tx = db.begin_read().map_err(err)?;
    let table = tx.open_table(FILES).map_err(err)?;
    let row = table.get((id, seq)).map_err(err)?;
    Ok(row.map(|r| r.value().to_vec()))
}
pub(super) fn state<T: serde::de::DeserializeOwned + Default>(db: &Database, key: &str) -> Res<T> {
    let tx = db.begin_read().map_err(err)?;
    let table = tx.open_table(STATE).map_err(err)?;
    let row = table.get(key).map_err(err)?;
    row.map_or_else(|| Ok(T::default()), |r| value(r.value()))
}

// ── Escribir ──

/// Las tablas abiertas dentro de una escritura.
pub(super) struct Desk<'t> {
    pub tx: &'t redb::WriteTransaction,
    threads: Table<'t, u64, &'static str>,
    messages: Table<'t, (u64, u64), &'static str>,
    files: Table<'t, (u64, u64), &'static [u8]>,
    index: Table<'t, &'static str, (u64, u64)>,
    state: Table<'t, &'static str, &'static str>,
}
impl<'t> Desk<'t> {
    fn open(tx: &'t redb::WriteTransaction) -> Res<Self> {
        Ok(Desk {
            tx,
            threads: tx.open_table(THREADS).map_err(err)?,
            messages: tx.open_table(MESSAGES).map_err(err)?,
            files: tx.open_table(FILES).map_err(err)?,
            index: tx.open_table(INDEX).map_err(err)?,
            state: tx.open_table(STATE).map_err(err)?,
        })
    }
    pub fn thread(&self, id: u64) -> Res<Option<Thread>> {
        let row = self.threads.get(id).map_err(err)?;
        row.map(|r| value(r.value())).transpose()
    }
    /// Una conversación nueva, con su número.
    pub fn begin(&self) -> Res<Thread> {
        let last = self.threads.last().map_err(err)?.map_or(0, |r| r.0.value());
        // El número de una borrada no se vuelve a usar: un enlace viejo llevaría a otra persona.
        let used: u64 = self.state("ultima")?;
        Ok(Thread {
            id: last.max(used) + 1,
            ..Default::default()
        })
    }
    pub fn put(&mut self, t: &Thread) -> Res<()> {
        if self.state::<u64>("ultima")? < t.id {
            self.set("ultima", &t.id)?
        }
        for (mark, who) in [("wa", &t.wa), ("id", &t.user)] {
            if !who.is_empty() {
                self.point(&format!("{mark}:{who}"), (t.id, 0))?
            }
        }
        self.threads
            .insert(t.id, text(t)?.as_str())
            .map_err(err)
            .map(drop)
    }
    pub fn message(&self, id: u64, seq: u64) -> Res<Option<Message>> {
        let row = self.messages.get((id, seq)).map_err(err)?;
        row.map(|r| value(r.value())).transpose()
    }
    pub fn say(&mut self, id: u64, seq: u64, m: &Message) -> Res<()> {
        for (mark, what) in [("m", &m.id), ("k", &m.key)] {
            if !what.is_empty() {
                self.point(&format!("{mark}:{what}"), (id, seq))?
            }
        }
        self.messages
            .insert((id, seq), text(m)?.as_str())
            .map_err(err)
            .map(drop)
    }
    pub fn keep(&mut self, id: u64, seq: u64, bytes: &[u8]) -> Res<()> {
        self.files.insert((id, seq), bytes).map_err(err).map(drop)
    }
    pub fn at(&self, key: &str) -> Res<Option<(u64, u64)>> {
        Ok(self.index.get(key).map_err(err)?.map(|r| r.value()))
    }
    fn point(&mut self, key: &str, to: (u64, u64)) -> Res<()> {
        self.index.insert(key, to).map_err(err).map(drop)
    }
    pub fn state<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> Res<T> {
        let row = self.state.get(key).map_err(err)?;
        row.map_or_else(|| Ok(T::default()), |r| value(r.value()))
    }
    pub fn set(&mut self, key: &str, v: &impl Serialize) -> Res<()> {
        self.state
            .insert(key, text(v)?.as_str())
            .map_err(err)
            .map(drop)
    }
    /// Borra una conversación con todo lo suyo.
    pub fn drop(&mut self, id: u64) -> Res<()> {
        let all = (id, 0)..=(id, u64::MAX);
        self.messages
            .retain_in(all.clone(), |_, _| false)
            .map_err(err)?;
        self.files.retain_in(all, |_, _| false).map_err(err)?;
        self.index.retain(|_, to| to.0 != id).map_err(err)?;
        self.threads.remove(id).map_err(err)?;
        let mut late: Vec<Late> = self.state(LATE)?;
        late.retain(|l| l.thread != id);
        self.set(LATE, &late)
    }
    /// Las de una ficha.
    pub fn of(&self, card: u64) -> Res<Vec<u64>> {
        let mut list = vec![];
        for row in self.threads.iter().map_err(err)? {
            let t: Thread = value(row.map_err(err)?.1.value())?;
            if t.card == card {
                list.push(t.id)
            }
        }
        Ok(list)
    }
}
/// Escribe todo o nada.
pub(super) fn change<T, E: From<String>>(
    db: &Database,
    work: impl FnOnce(&mut Desk) -> Result<T, E>,
) -> Result<T, E> {
    let tx = db.begin_write().map_err(err)?;
    let done = work(&mut Desk::open(&tx)?)?;
    tx.commit().map_err(err)?;
    VERSION.fetch_add(1, Ordering::AcqRel);
    Ok(done)
}
/// ¿Tiene conversaciones esa ficha? Dentro de la misma escritura.
pub fn talks(tx: &redb::WriteTransaction, card: u64) -> Res<bool> {
    Ok(!Desk::open(tx)?.of(card)?.is_empty())
}
/// Las conversaciones de un contacto que se borra, dentro de esa misma escritura.
pub fn erase(tx: &redb::WriteTransaction, card: u64) -> Res<usize> {
    let mut desk = Desk::open(tx)?;
    let list = desk.of(card)?;
    for id in &list {
        desk.drop(*id)?
    }
    Ok(list.len())
}
/// Lo borrado o repuesto fuera de `change` ya está guardado.
pub fn stale() {
    VERSION.fetch_add(1, Ordering::AcqRel);
}

// ── Las copias de seguridad ──

/// Una línea de la copia.
#[derive(Serialize, Deserialize)]
enum Line {
    #[serde(rename = "c")]
    Thread(Thread),
    #[serde(rename = "m")]
    Message(u64, u64, Box<Message>),
    #[serde(rename = "a")]
    File(u64, u64, String),
}
/// Cuántas líneas ocupa en la copia.
pub fn size(tx: &redb::ReadTransaction) -> Res<u64> {
    use redb::ReadableTableMetadata;
    Ok(tx.open_table(THREADS).map_err(err)?.len().map_err(err)?
        + tx.open_table(MESSAGES).map_err(err)?.len().map_err(err)?
        + tx.open_table(FILES).map_err(err)?.len().map_err(err)?)
}
/// Todo, línea a línea: los archivos, de uno en uno.
pub fn lines(tx: &redb::ReadTransaction) -> Res<impl Iterator<Item = Res<String>> + use<>> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let threads = tx.open_table(THREADS).map_err(err)?;
    let messages = tx.open_table(MESSAGES).map_err(err)?;
    let files = tx.open_table(FILES).map_err(err)?;
    let threads = threads.range::<u64>(..).map_err(err)?.map(|r| {
        let raw = r.map_err(err)?.1;
        text(&Line::Thread(value(raw.value())?))
    });
    let messages = messages.range::<(u64, u64)>(..).map_err(err)?.map(|r| {
        let (k, v) = r.map_err(err)?;
        let (id, seq) = k.value();
        text(&Line::Message(id, seq, value(v.value())?))
    });
    let files = files.range::<(u64, u64)>(..).map_err(err)?.map(|r| {
        let (k, v) = r.map_err(err)?;
        let (id, seq) = k.value();
        text(&Line::File(id, seq, STANDARD.encode(v.value())))
    });
    Ok(threads.chain(messages).chain(files))
}
/// Repone lo que trae una copia. El índice y lo que falta por bajar se rehacen.
pub fn restore(tx: &redb::WriteTransaction, lines: impl Iterator<Item = Res<String>>) -> Res<()> {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut desk = Desk::open(tx)?;
    let mut late: Vec<Late> = vec![];
    for line in lines {
        match value(&line?)? {
            Line::Thread(t) => desk.put(&t)?,
            Line::Message(id, seq, m) => {
                if m.waits() {
                    late.push(Late::new(id, seq))
                }
                desk.say(id, seq, &m)?
            }
            Line::File(id, seq, body) => {
                desk.keep(id, seq, &STANDARD.decode(body).map_err(err)?)?
            }
        }
    }
    desk.set(LATE, &late)
}
