//! Almacén de correo. Vive en su propia base (`mail.redb`), separada de la del CRM: el
//! binario anterior la ignora y la base principal no crece con el correo.
//!
//! En disco: una fila por mensaje (metadatos), otra por cuerpo y otra con el texto
//! normalizado para buscar. En memoria: un índice compacto, ordenado por fecha, con lo
//! justo para listar, filtrar y contar sin leer la base (≈200 bytes por mensaje).
use super::*;
use redb::ReadableTableMetadata;
use std::collections::{HashMap, HashSet};
use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};

mod backup;
mod closing;
mod erase;
mod ingest;
mod list;
mod model;
mod outbox;
mod returns;
pub use crate::search::fold;
pub use backup::Saved;
pub use closing::{Census, LOST};
pub use erase::Trail;
pub use ingest::{Incoming, Ingested, Loose, adopt};
pub use list::{Cards, Counts, Hit, Query, View, Vis};
pub use model::{Account, Addr, Att, Body, Caps, Carried, Cat, Folder, Msg, Op, Out, Sync};
pub use model::{AccountState, Answer, Download, Operator, OutState, Pending, Proto, Role};
pub use model::{Fate, Mend, NO_COPY, Return, Why};
pub use model::{HOLD_FOLDER, HOLD_READ, HOLD_STAR};

const ACCOUNTS: TableDefinition<u64, &str> = TableDefinition::new("cuentas");
const MSGS: TableDefinition<u64, &str> = TableDefinition::new("mensajes");
const BODIES: TableDefinition<u64, &str> = TableDefinition::new("cuerpos");
const TEXT: TableDefinition<u64, &str> = TableDefinition::new("texto");
/// `p|cuenta|id del proveedor` → mensaje · `t|cuenta|hilo del proveedor` → hilo ·
/// `m|cuenta|Message-ID` → hilo. La cuenta va siempre en la clave: dos cuentas nunca
/// comparten mensajes ni hilos aunque coincidan sus identificadores.
const KEYS: TableDefinition<&str, u64> = TableDefinition::new("claves");
const OUT: TableDefinition<u64, &str> = TableDefinition::new("salida");
const OPS: TableDefinition<u64, &str> = TableDefinition::new("pendientes");
const META: TableDefinition<&str, &str> = TableDefinition::new("estado");
pub const SCHEMA: u32 = 1;
/// Claves de `estado`: números de mensaje y de cuenta por debajo de los cuales no se reutiliza.
const FLOOR: &str = "suelo";
const FLOOR_ACCOUNTS: &str = "suelo_cuentas";
/// Huellas de las direcciones que alguien ha eliminado del CRM.
const RETIRED: &str = "retirados";
/// Registros que se cambian en una sola escritura cuando hay que recorrer una cuenta entera.
const CHUNK: usize = 500;

pub const INBOX: u8 = 0;
pub const SENT: u8 = 1;
pub const DRAFTS: u8 = 2;
pub const ARCHIVE: u8 = 3;
pub const SPAM: u8 = 4;
pub const TRASH: u8 = 5;
/// Carpeta propia del buzón (IMAP), sin función conocida. Su nombre está en `Msg::path`.
pub const OTHER: u8 = 6;

pub const UNREAD: u8 = 1;
pub const STAR: u8 = 2;
pub const ATT: u8 = 4;
pub const ANSWERED: u8 = 8;
pub const FORWARDED: u8 = 16;
/// El cuerpo guardado está recortado (mensajes importados por la versión anterior).
pub const PARTIAL: u8 = 32;
/// Solo hay metadatos: el contenido se pide al proveedor al abrir el mensaje.
pub const NOBODY: u8 = 64;
/// Mensaje enviado desde una de nuestras cuentas.
pub const OUTBOUND: u8 = 128;

#[derive(Clone)]
pub struct Row {
    pub id: u64,
    pub account: u64,
    pub thread: u64,
    pub date: i64,
    pub folder: u8,
    pub flags: u8,
    pub contact: u64,
    /// `Cat::code`: en el índice cada byte cuenta.
    cat: u8,
    /// Huella de la ruta si está en una carpeta propia del buzón; 0 en las demás.
    pub dir: u32,
    /// Sin Message-ID: solo se reconoce por remitente, asunto y fecha.
    pub loose: bool,
    pub assigned: Box<str>,
    pub labels: Box<str>,
    /// remitente \x01 destinatarios \x01 asunto \x01 extracto, en minúsculas y sin acentos.
    pub hay: Box<str>,
}
impl Row {
    fn of(m: &Msg) -> Row {
        let people = |list: &[Addr]| {
            list.iter()
                .map(|a| format!("{} {}", a.n, a.a))
                .collect::<Vec<_>>()
                .join(" ")
        };
        Row {
            id: m.id,
            account: m.account,
            thread: m.thread,
            date: m.date,
            folder: m.folder,
            // El informe que adjunta el aviso de un correo devuelto no es un archivo que alguien haya mandado.
            flags: if m.outbound() || m.returns.is_empty() {
                m.flags
            } else {
                m.flags & !ATT
            },
            contact: m.contact.unwrap_or(0),
            cat: m.cat.code(),
            dir: if m.folder == OTHER {
                dir_tag(&m.path)
            } else {
                0
            },
            loose: m.mid.is_empty(),
            assigned: m.assigned.as_str().into(),
            labels: fold(&m.labels.join("\x01")).into(),
            hay: fold(&format!(
                "{} {}\x01{} {}\x01{}\x01{}",
                m.from.n,
                m.from.a,
                people(&m.to),
                people(&m.cc),
                m.subject,
                m.snippet
            ))
            .into(),
        }
    }
    #[inline(always)]
    pub fn is(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
    #[inline(always)]
    pub fn cat(&self) -> Cat {
        Cat::ALL[self.cat as usize]
    }
    fn field(&self, n: usize) -> &str {
        self.hay.split('\x01').nth(n).unwrap_or("")
    }
}
/// Dispersión para identificadores propios. Cada petición recorre el índice entero, y la de la
/// biblioteca estándar, pensada para resistir claves hostiles, se llevaba la mayor parte del
/// tiempo con cien mil mensajes. No sirve para claves que elija alguien de fuera.
#[derive(Default, Clone, Copy)]
pub struct Quick(u64);
impl std::hash::Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(*b as u64)
        }
    }
    fn write_u32(&mut self, n: u32) {
        self.write_u64(n as u64)
    }
    fn write_u64(&mut self, n: u64) {
        let x = (self.0.rotate_left(5) ^ n).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = x ^ (x >> 32);
    }
}
pub type Fast = std::hash::BuildHasherDefault<Quick>;
pub type Ids = HashSet<u64, Fast>;

#[derive(Default)]
struct Index {
    rows: Vec<Row>,
    dates: HashMap<u64, i64>,
    accounts: Vec<Account>,
    /// Cambia con cada escritura: sirve para saber si hay novedades.
    version: u64,
}
impl Index {
    fn find(&self, id: u64) -> Option<usize> {
        let date = *self.dates.get(&id)?;
        self.rows
            .binary_search_by(|r| (date, id).cmp(&(r.date, r.id)))
            .ok()
    }
    fn put(&mut self, row: Row) {
        if let Some(i) = self.find(row.id) {
            if self.rows[i].date == row.date {
                self.rows[i] = row;
                self.version += 1;
                return;
            }
            self.rows.remove(i);
        }
        let at = self
            .rows
            .binary_search_by(|r| (row.date, row.id).cmp(&(r.date, r.id)))
            .unwrap_or_else(|i| i);
        self.dates.insert(row.id, row.date);
        self.rows.insert(at, row);
        self.version += 1;
    }
    fn remove(&mut self, id: u64) {
        if let Some(i) = self.find(id) {
            self.rows.remove(i);
            self.dates.remove(&id);
            self.version += 1;
        }
    }
}

/// Mensaje guardado, leído dentro de una escritura.
fn load(t: &redb::Table<u64, &str>, id: u64) -> Res<Option<Msg>> {
    t.get(id)
        .map_err(err)?
        .map(|v| serde_json::from_str(v.value()).map_err(err))
        .transpose()
}

pub struct Store {
    db: Database,
    idx: RwLock<Index>,
    /// Número de mensaje más alto que se ha borrado: los siguientes van siempre por encima.
    /// Así un enlace, una pestaña abierta o un «deshacer» no acaban en otro mensaje.
    floor: AtomicU64,
}

/// Huella corta de una ruta de carpeta (FNV-1a), nunca 0.
pub fn dir_tag(path: &str) -> u32 {
    path.bytes()
        .fold(0x811c_9dc5u32, |h, b| {
            (h ^ b as u32).wrapping_mul(0x0100_0193)
        })
        .max(1)
}
/// Tope del asunto: el de una línea de cabecera (RFC 5322).
pub const SUBJECT: usize = 998;
pub fn clean_id(s: &str) -> String {
    s.trim()
        .trim_matches(|c| c == '<' || c == '>')
        .chars()
        .filter(|c| !c.is_control() && *c != '|')
        .take(300)
        .collect()
}
fn js<T: Serialize>(v: &T) -> Res<String> {
    serde_json::to_string(v).map_err(err)
}

/// Lo que el CRM sabía de `g` pasa a `k`, sin pisar lo que `k` ya tenga decidido.
fn inherit(k: &mut Msg, g: &Msg) {
    // Un «desvinculado a mano» en el que se queda es una decisión: no se pisa.
    if k.contact.is_none() && k.link != 3 && (g.contact.is_some() || g.link == 3) {
        k.contact = g.contact;
        k.link = g.link;
    }
    if !k.cat_ok && (g.cat_ok || k.cat.unset()) && !g.cat.unset() {
        k.cat = g.cat;
        k.cat_ok = g.cat_ok;
    }
    if k.assigned.is_empty() {
        k.assigned = g.assigned.clone();
    }
    for l in &g.labels {
        if !k.labels.contains(l) {
            k.labels.push(l.clone());
        }
    }
    for r in &g.returns {
        Return::merge(&mut k.returns, r.clone());
    }
    if k.about == 0 {
        k.about = g.about;
    }
    if k.by.is_empty() {
        k.by = g.by.clone();
    }
    k.flags |= g.flags & (ANSWERED | FORWARDED);
}
/// Borra el cuerpo de `gone` y lleva sus notas internas al de `keep`.
fn move_notes(tx: &redb::WriteTransaction, keep: u64, gone: u64) -> Res<()> {
    let mut bodies = tx.open_table(BODIES).map_err(err)?;
    let old = bodies
        .remove(gone)
        .map_err(err)?
        .map(|v| serde_json::from_str::<Body>(v.value()).map_err(err))
        .transpose()?;
    if let Some(old) = old.filter(|b| !b.notes.is_empty()) {
        let mut body = match bodies.get(keep).map_err(err)? {
            Some(v) => serde_json::from_str::<Body>(v.value()).map_err(err)?,
            None => Body::default(),
        };
        for n in old.notes {
            if !body.notes.contains(&n) {
                body.notes.push(n);
            }
        }
        bodies.insert(keep, js(&body)?.as_str()).map_err(err)?;
    }
    Ok(())
}
/// Los envíos que respondían a `gone` o lo corregían, o cuya copia era `gone`, pasan a `keep`.
fn redirect_outs(tx: &redb::WriteTransaction, keep: u64, gone: u64) -> Res<()> {
    let mut outs = tx.open_table(OUT).map_err(err)?;
    let mut moved: Vec<Out> = vec![];
    for x in outs.iter().map_err(err)? {
        let o: Out = serde_json::from_str(x.map_err(err)?.1.value()).map_err(err)?;
        if [o.origin, o.sent, o.again].contains(&gone) {
            moved.push(o);
        }
    }
    for mut o in moved {
        if o.origin == gone {
            o.origin = keep;
        }
        if o.sent == gone {
            o.sent = keep;
        }
        if o.again == gone {
            o.again = keep;
        }
        outs.insert(o.id, js(&o)?.as_str()).map_err(err)?;
    }
    Ok(())
}

impl Store {
    pub fn open(path: &std::path::Path) -> Res<Store> {
        let db = redb::Builder::new()
            .set_cache_size(16 * 1024 * 1024)
            .create(path)
            .map_err(err)?;
        let tx = db.begin_write().map_err(err)?;
        tx.open_table(ACCOUNTS).map_err(err)?;
        tx.open_table(MSGS).map_err(err)?;
        tx.open_table(BODIES).map_err(err)?;
        tx.open_table(TEXT).map_err(err)?;
        tx.open_table(KEYS).map_err(err)?;
        tx.open_table(OUT).map_err(err)?;
        tx.open_table(OPS).map_err(err)?;
        {
            let mut meta = tx.open_table(META).map_err(err)?;
            let stored = meta
                .get("esquema")
                .map_err(err)?
                .map(|v| v.value().to_owned());
            match stored.as_deref().map(str::parse::<u32>) {
                None => {
                    meta.insert("esquema", SCHEMA.to_string().as_str())
                        .map_err(err)?;
                }
                Some(Ok(v)) if v <= SCHEMA => {}
                _ => return Err("La base de correo es de una versión posterior".into()),
            }
        }
        tx.commit().map_err(err)?;
        let store = Store {
            db,
            idx: RwLock::new(Index::default()),
            floor: AtomicU64::new(0),
        };
        if let Some(n) = store.meta(FLOOR).and_then(|v| v.parse().ok()) {
            store.floor.store(n, Ordering::Relaxed);
        }
        store.load()?;
        Ok(store)
    }
    fn load(&self) -> Res<()> {
        let r = self.db.begin_read().map_err(err)?;
        let mut rows = Vec::new();
        for item in r.open_table(MSGS).map_err(err)?.iter().map_err(err)? {
            let (_, v) = item.map_err(err)?;
            let m: Msg = serde_json::from_str(v.value()).map_err(err)?;
            rows.push(Row::of(&m));
        }
        rows.sort_by(|a, b| (b.date, b.id).cmp(&(a.date, a.id)));
        let mut accounts = Vec::new();
        for item in r.open_table(ACCOUNTS).map_err(err)?.iter().map_err(err)? {
            accounts.push(serde_json::from_str(item.map_err(err)?.1.value()).map_err(err)?);
        }
        let mut idx = self.idx.write().map_err(err)?;
        idx.dates = rows.iter().map(|r| (r.id, r.date)).collect();
        idx.rows = rows;
        idx.accounts = accounts;
        idx.version += 1;
        Ok(())
    }
    pub fn version(&self) -> u64 {
        self.idx.read().map(|i| i.version).unwrap_or(0)
    }

    // ── Cuentas ──
    pub fn accounts(&self) -> Vec<Account> {
        self.idx
            .read()
            .map(|i| i.accounts.clone())
            .unwrap_or_default()
    }
    pub fn account(&self, id: u64) -> Option<Account> {
        self.idx
            .read()
            .ok()?
            .accounts
            .iter()
            .find(|a| a.id == id)
            .cloned()
    }
    pub fn account_by_address(&self, address: &str) -> Option<Account> {
        self.idx
            .read()
            .ok()?
            .accounts
            .iter()
            .find(|a| a.address == address)
            .cloned()
    }
    /// Guarda una cuenta. Con `id == 0` la crea.
    pub fn save_account(&self, mut a: Account) -> Res<Account> {
        let tx = self.db.begin_write().map_err(err)?;
        {
            let mut t = tx.open_table(ACCOUNTS).map_err(err)?;
            if a.id == 0 {
                // Nunca el número de una cuenta retirada: podría quedar algo que la nombre.
                let gone: u64 = tx
                    .open_table(META)
                    .map_err(err)?
                    .get(FLOOR_ACCOUNTS)
                    .map_err(err)?
                    .and_then(|v| v.value().parse().ok())
                    .unwrap_or(0);
                a.id = t
                    .last()
                    .map_err(err)?
                    .map_or(1, |p| p.0.value() + 1)
                    .max(gone + 1);
            }
            t.insert(a.id, js(&a)?.as_str()).map_err(err)?;
        }
        tx.commit().map_err(err)?;
        let mut idx = self.idx.write().map_err(err)?;
        match idx.accounts.iter_mut().find(|x| x.id == a.id) {
            Some(slot) => *slot = a.clone(),
            None => idx.accounts.push(a.clone()),
        }
        idx.version += 1;
        Ok(a)
    }
    /// Cambia una cuenta dentro de una sola escritura: evita pisar el cursor de una
    /// sincronización en curso con una copia antigua.
    pub fn edit_account(&self, id: u64, f: impl FnOnce(&mut Account)) -> Res<Account> {
        let mut a = self.account(id).ok_or("Cuenta inexistente")?;
        f(&mut a);
        self.save_account(a)
    }
    // ── Lectura ──
    pub fn msg(&self, id: u64) -> Res<Option<Msg>> {
        let r = self.db.begin_read().map_err(err)?;
        let t = r.open_table(MSGS).map_err(err)?;
        t.get(id)
            .map_err(err)?
            .map(|v| serde_json::from_str(v.value()).map_err(err))
            .transpose()
    }
    pub fn msgs(&self, ids: &[u64]) -> Res<Vec<Msg>> {
        let r = self.db.begin_read().map_err(err)?;
        let t = r.open_table(MSGS).map_err(err)?;
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            if let Some(v) = t.get(*id).map_err(err)? {
                out.push(serde_json::from_str(v.value()).map_err(err)?);
            }
        }
        Ok(out)
    }
    pub fn body(&self, id: u64) -> Res<Body> {
        let r = self.db.begin_read().map_err(err)?;
        let t = r.open_table(BODIES).map_err(err)?;
        Ok(match t.get(id).map_err(err)? {
            Some(v) => serde_json::from_str(v.value()).map_err(err)?,
            None => Body::default(),
        })
    }
    pub fn by_pid(&self, account: u64, pid: &str) -> Res<Option<u64>> {
        let r = self.db.begin_read().map_err(err)?;
        let t = r.open_table(KEYS).map_err(err)?;
        Ok(t.get(format!("p|{account}|{pid}").as_str())
            .map_err(err)?
            .map(|v| v.value()))
    }
    /// Mensajes de una conversación, del más antiguo al más reciente.
    pub fn thread(&self, thread: u64) -> Vec<u64> {
        let Ok(idx) = self.idx.read() else {
            return vec![];
        };
        let mut ids: Vec<(i64, u64)> = idx
            .rows
            .iter()
            .filter(|r| r.thread == thread)
            .map(|r| (r.date, r.id))
            .collect();
        ids.sort();
        ids.into_iter().map(|p| p.1).collect()
    }
    /// Recorre el índice en orden (más reciente primero).
    pub fn scan(&self, mut f: impl FnMut(&Row) -> bool) {
        if let Ok(idx) = self.idx.read() {
            for r in &idx.rows {
                if !f(r) {
                    break;
                }
            }
        }
    }

    // ── Escritura ──
    /// Escritura que aún no se fuerza a disco: la consolida la siguiente escritura normal. Solo
    /// para el interior de un lote de sincronización, que termina guardando el cursor con una
    /// escritura normal: si el equipo se apaga antes, se pierden a la vez los mensajes y el
    /// avance, y se vuelven a pedir.
    fn write(&self, soft: bool) -> Res<redb::WriteTransaction> {
        let mut tx = self.db.begin_write().map_err(err)?;
        if soft {
            tx.set_durability(redb::Durability::None).map_err(err)?;
        }
        Ok(tx)
    }
    /// El proveedor ha cambiado el identificador de un mensaje (al moverlo de carpeta, por ejemplo).
    pub fn repid(&self, id: u64, pid: &str, path: &str) -> Res<()> {
        self.repid_as(id, pid, path, false)
    }
    /// Igual; con `soft`, dentro de un lote que termina en una escritura forzada a disco.
    pub fn repid_as(&self, id: u64, pid: &str, path: &str, soft: bool) -> Res<()> {
        let pid = clean_id(pid);
        if pid.is_empty() {
            return Ok(());
        }
        let tx = self.write(soft)?;
        {
            let mut t = tx.open_table(MSGS).map_err(err)?;
            let Some(mut m) = load(&t, id)? else {
                return Ok(());
            };
            let mut keys = tx.open_table(KEYS).map_err(err)?;
            keys.remove(format!("p|{}|{}", m.account, m.pid).as_str())
                .map_err(err)?;
            keys.insert(format!("p|{}|{pid}", m.account).as_str(), id)
                .map_err(err)?;
            m.pid = pid;
            m.path = path.to_owned();
            t.insert(id, js(&m)?.as_str()).map_err(err)?;
        }
        tx.commit().map_err(err)
    }
    /// Cambia un mensaje. Devuelve el mensaje ya cambiado.
    pub fn edit(&self, id: u64, f: impl FnOnce(&mut Msg)) -> Res<Msg> {
        self.edit_as(id, false, f)
    }
    pub fn edit_as(&self, id: u64, soft: bool, f: impl FnOnce(&mut Msg)) -> Res<Msg> {
        let tx = self.write(soft)?;
        let m = {
            let mut t = tx.open_table(MSGS).map_err(err)?;
            let mut m = load(&t, id)?.ok_or("Mensaje inexistente")?;
            f(&mut m);
            m.id = id;
            t.insert(id, js(&m)?.as_str()).map_err(err)?;
            m
        };
        tx.commit().map_err(err)?;
        self.idx.write().map_err(err)?.put(Row::of(&m));
        Ok(m)
    }
    /// Cambia varios mensajes en una sola escritura.
    pub fn edit_many(&self, ids: &[u64], mut f: impl FnMut(&mut Msg)) -> Res<Vec<Msg>> {
        let tx = self.db.begin_write().map_err(err)?;
        let mut done = Vec::new();
        {
            let mut t = tx.open_table(MSGS).map_err(err)?;
            for id in ids {
                let Some(mut m) = load(&t, *id)? else {
                    continue;
                };
                f(&mut m);
                m.id = *id;
                t.insert(*id, js(&m)?.as_str()).map_err(err)?;
                done.push(m);
            }
        }
        tx.commit().map_err(err)?;
        let mut idx = self.idx.write().map_err(err)?;
        for m in &done {
            idx.put(Row::of(m));
        }
        Ok(done)
    }
    pub fn edit_body(&self, id: u64, f: impl FnOnce(&mut Body)) -> Res<Body> {
        let tx = self.db.begin_write().map_err(err)?;
        let b = {
            let mut t = tx.open_table(BODIES).map_err(err)?;
            let mut b: Body = match t.get(id).map_err(err)? {
                Some(v) => serde_json::from_str(v.value()).map_err(err)?,
                None => Body::default(),
            };
            f(&mut b);
            t.insert(id, js(&b)?.as_str()).map_err(err)?;
            b
        };
        tx.commit().map_err(err)?;
        Ok(b)
    }
    /// Otro registro de la misma cuenta con el mismo Message-ID: el mismo mensaje con otro
    /// identificador del proveedor (lo han movido desde otro programa de correo). Solo se
    /// reconoce si hay exactamente uno; con duda, no se une nada.
    pub fn twin(&self, m: &Msg) -> Option<u64> {
        if m.mid.is_empty() {
            return None;
        }
        let thread = {
            let r = self.db.begin_read().ok()?;
            let t = r.open_table(KEYS).ok()?;
            t.get(format!("m|{}|{}", m.account, m.mid).as_str())
                .ok()??
                .value()
        };
        let ids: Vec<u64> = self
            .thread(thread)
            .into_iter()
            .filter(|i| *i != m.id)
            .collect();
        let mut same = self
            .msgs(&ids)
            .ok()?
            .into_iter()
            .filter(|x| x.account == m.account && x.mid == m.mid);
        let first = same.next()?;
        same.next().is_none().then_some(first.id)
    }
    /// Une dos registros del mismo mensaje: `keep` se queda y recibe lo que el CRM sabía de
    /// `gone` (ficha, categoría, asignación, etiquetas, notas, clave anterior); `gone`
    /// desaparece. Los envíos que apuntaban a `gone` pasan a `keep`.
    pub fn absorb(&self, keep: u64, gone: u64) -> Res<()> {
        if keep == gone {
            return Ok(());
        }
        let tx = self.db.begin_write().map_err(err)?;
        let kept = {
            let mut msgs = tx.open_table(MSGS).map_err(err)?;
            let (Some(mut k), Some(g)) = (load(&msgs, keep)?, load(&msgs, gone)?) else {
                return Ok(());
            };
            if k.account != g.account {
                return Err("Mensajes de cuentas distintas".into());
            }
            inherit(&mut k, &g);
            msgs.insert(keep, js(&k)?.as_str()).map_err(err)?;
            msgs.remove(gone).map_err(err)?;
            move_notes(&tx, keep, gone)?;
            tx.open_table(TEXT)
                .map_err(err)?
                .remove(gone)
                .map_err(err)?;
            tx.open_table(KEYS)
                .map_err(err)?
                .remove(format!("p|{}|{}", g.account, g.pid).as_str())
                .map_err(err)?;
            redirect_outs(&tx, keep, gone)?;
            k
        };
        self.raise(&tx, gone)?;
        tx.commit().map_err(err)?;
        let mut idx = self.idx.write().map_err(err)?;
        idx.remove(gone);
        idx.put(Row::of(&kept));
        Ok(())
    }
    /// El proveedor ya no tiene el mensaje. Solo se aplica a identificadores concretos que
    /// el proveedor ha dado por borrados: nunca a «todo lo que no ha venido».
    pub fn forget(&self, account: u64, pid: &str) -> Res<bool> {
        let Some(id) = self.by_pid(account, pid)? else {
            return Ok(false);
        };
        // Si el mismo mensaje sigue en la cuenta con otro identificador, no se ha borrado:
        // se ha movido. Lo que el CRM sabía de él pasa al registro que queda.
        if let Some(twin) = self.msg(id)?.and_then(|m| self.twin(&m)) {
            self.absorb(twin, id)?;
            return Ok(true);
        }
        let tx = self.db.begin_write().map_err(err)?;
        {
            let mut msgs = tx.open_table(MSGS).map_err(err)?;
            let Some(m) = load(&msgs, id)? else {
                return Ok(false);
            };
            // Lo vinculado a una ficha se conserva en la papelera local: es historial comercial.
            if m.contact.is_some() {
                let mut kept = m;
                kept.folder = TRASH;
                msgs.insert(id, js(&kept)?.as_str()).map_err(err)?;
                drop(msgs);
                tx.commit().map_err(err)?;
                self.idx.write().map_err(err)?.put(Row::of(&kept));
                return Ok(true);
            }
            msgs.remove(id).map_err(err)?;
            tx.open_table(BODIES)
                .map_err(err)?
                .remove(id)
                .map_err(err)?;
            tx.open_table(TEXT).map_err(err)?.remove(id).map_err(err)?;
            tx.open_table(KEYS)
                .map_err(err)?
                .remove(format!("p|{account}|{pid}").as_str())
                .map_err(err)?;
        }
        self.raise(&tx, id)?;
        tx.commit().map_err(err)?;
        self.idx.write().map_err(err)?.remove(id);
        Ok(true)
    }

    /// Anota el número más alto que se ha borrado: ningún mensaje nuevo lo volverá a llevar.
    fn raise(&self, tx: &redb::WriteTransaction, id: u64) -> Res<()> {
        if self.floor.fetch_max(id, Ordering::Relaxed) < id {
            tx.open_table(META)
                .map_err(err)?
                .insert(FLOOR, id.to_string().as_str())
                .map_err(err)?;
        }
        Ok(())
    }
    /// Hay novedades que no están en el índice (envíos, ajustes).
    fn bump(&self) {
        if let Ok(mut i) = self.idx.write() {
            i.version += 1;
        }
    }

    // ── Ajustes y estado ──
    pub fn meta(&self, key: &str) -> Option<String> {
        let r = self.db.begin_read().ok()?;
        let t = r.open_table(META).ok()?;
        t.get(key).ok()?.map(|v| v.value().to_owned())
    }
    pub fn set_meta(&self, key: &str, value: &str) -> Res<()> {
        let tx = self.db.begin_write().map_err(err)?;
        {
            let mut t = tx.open_table(META).map_err(err)?;
            if value.is_empty() {
                t.remove(key).map_err(err)?;
            } else {
                t.insert(key, value).map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        self.bump();
        Ok(())
    }
}
#[cfg(test)]
mod tests;
