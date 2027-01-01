//! Entrada de los mensajes que entrega un proveedor.
use super::*;

/// Mensaje tal como lo entrega un proveedor, ya normalizado.
#[derive(Default, Deserialize, Clone)]
#[serde(default)]
pub struct Incoming {
    pub pid: String,
    pub thread: String,
    pub folder: Role,
    pub path: String,
    pub unread: bool,
    pub starred: bool,
    pub answered: bool,
    pub date: i64,
    pub from: Addr,
    pub to: Vec<Addr>,
    pub cc: Vec<Addr>,
    pub bcc: Vec<Addr>,
    pub subject: String,
    pub mid: String,
    pub irt: String,
    pub refs: Vec<String>,
    pub text: String,
    pub html: String,
    pub atts: Vec<Att>,
    pub size: u32,
    pub cut: bool,
    pub reply_to: String,
    /// Correo masivo o automático, según sus cabeceras.
    pub bulk: bool,
    /// Solo metadatos: el contenido se pedirá después.
    pub meta: bool,
    pub snippet: String,
}
pub struct Ingested {
    pub id: u64,
    pub fresh: bool,
}
/// Registro sin Message-ID cuyo identificador ha dejado de valer, a la espera de su mensaje: la carpeta se
/// ha renumerado o la cuenta entra ahora por otro sitio.
#[derive(Default, Clone, Debug)]
pub struct Loose {
    pub id: u64,
    pub date: i64,
    pub from: String,
    pub subject: String,
}
/// Cuál de los registros sueltos es el mensaje `m`, si se puede asegurar: mismo remitente y mismo asunto a
/// la misma hora. Con más de un candidato no se elige ninguno.
pub fn adopt(loose: &[Loose], m: &Incoming) -> Option<usize> {
    let flat = |s: &str| fold(&s.split_whitespace().collect::<Vec<_>>().join(" "));
    let subject = flat(&m.subject.chars().take(SUBJECT).collect::<String>());
    let mut hits = loose.iter().enumerate().filter(|(_, l)| {
        !l.from.is_empty()
            && l.from.eq_ignore_ascii_case(&m.from.a)
            && (l.date - m.date).abs() <= 900
            && flat(&l.subject) == subject
    });
    let first = hits.next()?;
    hits.next().is_none().then_some(first.0)
}

/// Un mensaje que llega, con lo que el CRM ha sacado ya de él.
struct Arrival {
    account: u64,
    pid: String,
    flags: u8,
    snippet: String,
    /// Texto normalizado para el buscador.
    search: String,
    m: Incoming,
}
impl Arrival {
    /// Registros de un mensaje nuevo: metadatos (sin la conversación, que se decide aparte),
    /// contenido, si ha llegado, y texto para buscar.
    fn records(self, id: u64, contact: Option<u64>) -> (Msg, Option<Body>, String) {
        let m = self.m;
        let refs = cited(&m);
        let msg = Msg {
            id,
            account: self.account,
            pid: self.pid,
            folder: m.folder.code(),
            flags: self.flags,
            date: m.date,
            from: m.from,
            to: m.to,
            cc: m.cc,
            bcc: m.bcc,
            subject: m.subject.chars().take(SUBJECT).collect(),
            snippet: self.snippet,
            size: m.size,
            mid: clean_id(&m.mid),
            irt: clean_id(&m.irt),
            refs,
            contact,
            link: contact.is_some() as u8,
            pthread: clean_id(&m.thread),
            path: m.path,
            ..Default::default()
        };
        let body = (!m.meta).then(|| Body {
            text: m.text,
            html: m.html,
            atts: m.atts,
            cut: m.cut,
            reply_to: m.reply_to,
            notes: vec![],
        });
        (msg, body, self.search)
    }
}
/// Marcas con las que entra un mensaje, según lo que dice el proveedor.
fn marks(m: &Incoming) -> u8 {
    let mut flags = 0;
    for (on, bit) in [
        (m.unread, UNREAD),
        (m.starred, STAR),
        (m.answered, ANSWERED),
        (m.atts.iter().any(|a| !a.inline), ATT),
        (m.meta, NOBODY),
        (m.cut && !m.meta, PARTIAL),
        (m.folder.outbound(), OUTBOUND),
    ] {
        if on {
            flags |= bit
        }
    }
    flags
}
/// Identificadores de los mensajes que cita.
fn cited(m: &Incoming) -> Vec<String> {
    m.refs
        .iter()
        .map(|r| clean_id(r))
        .filter(|r| !r.is_empty())
        .take(40)
        .collect()
}
/// Claves de conversación que dan las cabeceras: el mensaje al que responde, los que cita
/// (del más cercano al más lejano) y él mismo.
fn header_keys(account: u64, irt: &str, refs: &[String], mid: &str) -> Vec<String> {
    std::iter::once(irt)
        .chain(refs.iter().rev().map(String::as_str))
        .chain(std::iter::once(mid))
        .filter(|r| !r.is_empty())
        .map(|r| format!("m|{account}|{r}"))
        .collect()
}
/// Todas las claves que deben llevar a la conversación de un mensaje guardado. Con hilo del
/// proveedor, lo que cita no se reserva: manda el proveedor.
pub(super) fn thread_keys(m: &Msg) -> Vec<String> {
    let account = m.account;
    if m.pthread.is_empty() {
        return header_keys(account, &m.irt, &m.refs, &m.mid);
    }
    let mut keys = vec![format!("t|{account}|{}", m.pthread)];
    if !m.mid.is_empty() {
        keys.push(format!("m|{account}|{}", m.mid));
    }
    keys
}
/// El proveedor manda en carpeta y marcas; lo que es del CRM (vínculo, categoría,
/// asignación, etiquetas) no se toca.
fn follow(old: &mut Msg, new: &Arrival) {
    let flags = new.flags;
    let keep = old.flags & (PARTIAL | NOBODY | FORWARDED);
    let (was_folder, was_flags) = (old.folder, old.flags);
    old.folder = new.m.folder.code();
    old.path = new.m.path.clone();
    old.flags = (flags & !(NOBODY | ATT | PARTIAL)) | keep | (old.flags & ATT) | (flags & ATT);
    // Lo fijado en el CRM se conserva hasta que el proveedor coincida.
    for (hold, bit) in [(HOLD_READ, UNREAD), (HOLD_STAR, STAR)] {
        if old.hold & hold != 0 {
            if (old.flags ^ was_flags) & bit == 0 {
                old.hold &= !hold
            } else {
                old.flags = (old.flags & !bit) | (was_flags & bit)
            }
        }
    }
    if old.hold & HOLD_FOLDER != 0 {
        if old.folder == was_folder {
            old.hold &= !HOLD_FOLDER
        } else {
            old.folder = was_folder
        }
    }
}

/// Una entrada en curso: las tablas que se tocan, abiertas en la misma escritura.
struct Entry<'t> {
    tx: &'t redb::WriteTransaction,
    keys: redb::Table<'t, &'static str, u64>,
    msgs: redb::Table<'t, u64, &'static str>,
}
impl<'t> Entry<'t> {
    fn open(tx: &'t redb::WriteTransaction) -> Res<Self> {
        Ok(Entry {
            tx,
            keys: tx.open_table(KEYS).map_err(err)?,
            msgs: tx.open_table(MSGS).map_err(err)?,
        })
    }
    fn key(&self, k: &str) -> Res<Option<u64>> {
        Ok(self.keys.get(k).map_err(err)?.map(|v| v.value()))
    }
    fn point(&mut self, k: &str, to: u64) -> Res<()> {
        self.keys.insert(k, to).map_err(err)?;
        Ok(())
    }
    fn save(&mut self, m: &Msg) -> Res<()> {
        self.msgs.insert(m.id, js(m)?.as_str()).map_err(err)?;
        Ok(())
    }
    fn save_text(&self, id: u64, search: &str) -> Res<()> {
        self.tx
            .open_table(TEXT)
            .map_err(err)?
            .insert(id, search)
            .map_err(err)?;
        Ok(())
    }
    /// Pone al día un mensaje que ya estaba: carpeta, marcas y lo que le faltara.
    fn update(&mut self, id: u64, new: &Arrival) -> Res<Msg> {
        let mut old = load(&self.msgs, id)?.ok_or("Mensaje ausente")?;
        let had_body = !old.is(NOBODY) && !old.is(PARTIAL);
        follow(&mut old, new);
        if old.mid.is_empty() && !new.m.mid.is_empty() {
            self.join(&mut old, new)?;
        } else if old.outbound() && !new.m.mid.is_empty() {
            // Hay proveedores que cambian el Message-ID al enviar: manda el que lleva de verdad,
            // que es el que citan las respuestas y las devoluciones. El otro sigue llevando aquí.
            let mid = clean_id(&new.m.mid);
            if old.mid != mid {
                self.point(&format!("m|{}|{mid}", new.account), old.thread)?;
                old.mid = mid;
            }
        }
        if !new.m.meta && !had_body {
            self.complete(&mut old, new)?;
        }
        self.save(&old)?;
        Ok(old)
    }
    /// Un registro del lector anterior no traía cabeceras: las toma del mensaje completo y se
    /// une a la conversación que le corresponde.
    fn join(&mut self, old: &mut Msg, new: &Arrival) -> Res<()> {
        let account = new.account;
        old.mid = clean_id(&new.m.mid);
        old.irt = clean_id(&new.m.irt);
        old.refs = cited(&new.m);
        let pthread = clean_id(&new.m.thread);
        let names = if pthread.is_empty() {
            header_keys(account, &old.irt, &old.refs, &old.mid)
        } else {
            vec![
                format!("t|{account}|{pthread}"),
                format!("m|{account}|{}", old.mid),
            ]
        };
        for k in &names {
            if let Some(thread) = self.key(k)? {
                old.thread = thread;
                break;
            }
        }
        for k in &names {
            if self.key(k)?.is_none() {
                self.point(k, old.thread)?;
            }
        }
        if old.pthread.is_empty() {
            old.pthread = pthread;
        }
        Ok(())
    }
    /// Completa el contenido de un mensaje que no lo tenía o lo tenía recortado.
    fn complete(&mut self, old: &mut Msg, new: &Arrival) -> Res<()> {
        let m = &new.m;
        old.flags &= !(PARTIAL | NOBODY);
        if m.cut {
            old.flags |= PARTIAL
        }
        // Si solo llegan las cabeceras, el texto que ya hubiera se conserva hasta
        // que alguien abra el mensaje y se descargue entero.
        let full = !m.text.is_empty() || !m.html.is_empty();
        if full || !new.snippet.is_empty() {
            old.snippet = new.snippet.clone();
        }
        old.size = m.size;
        if old.subject.is_empty() {
            old.subject = m.subject.chars().take(SUBJECT).collect();
        }
        if old.to.is_empty() {
            old.to = m.to.clone();
            old.cc = m.cc.clone();
        }
        if old.from.n.is_empty() {
            old.from = m.from.clone();
        }
        let mut bodies = self.tx.open_table(BODIES).map_err(err)?;
        let before = match bodies.get(old.id).map_err(err)? {
            Some(v) => serde_json::from_str::<Body>(v.value()).map_err(err)?,
            None => Body::default(),
        };
        let keep = !full && !(before.text.is_empty() && before.html.is_empty());
        let body = Body {
            text: if keep { before.text } else { m.text.clone() },
            html: if keep { before.html } else { m.html.clone() },
            atts: m.atts.clone(),
            cut: m.cut,
            reply_to: m.reply_to.clone(),
            notes: before.notes,
        };
        bodies.insert(old.id, js(&body)?.as_str()).map_err(err)?;
        if !keep {
            self.save_text(old.id, &new.search)?;
        }
        Ok(())
    }
    /// Conversaciones a las que llevan esas claves, sin repetir y en su orden.
    fn threads(&self, names: &[String]) -> Res<Vec<u64>> {
        let mut found: Vec<u64> = Vec::new();
        for k in names {
            if let Some(thread) = self.key(k)? {
                if !found.contains(&thread) {
                    found.push(thread)
                }
            }
        }
        Ok(found)
    }
    /// Pasa unos mensajes a otra conversación, con todo lo que citan.
    fn fuse(&mut self, ids: Vec<u64>, thread: u64, moved: &mut Vec<Msg>) -> Res<()> {
        for id in ids {
            let Some(mut o) = load(&self.msgs, id)? else {
                continue;
            };
            o.thread = thread;
            for k in header_keys(o.account, &o.irt, &o.refs, &o.mid) {
                self.point(&k, thread)?;
            }
            self.save(&o)?;
            moved.push(o);
        }
        Ok(())
    }
}

impl Store {
    /// Incorpora un mensaje del proveedor. Si ya existe, actualiza su estado (carpeta y
    /// marcas) y completa el contenido que faltara; nunca lo duplica.
    pub fn ingest(
        &self,
        account: u64,
        m: Incoming,
        snippet: String,
        search: String,
        soft: bool,
        link: impl FnOnce(&Incoming) -> Option<u64>,
    ) -> Res<Ingested> {
        let pid = clean_id(&m.pid);
        if pid.is_empty() {
            return Err("Mensaje sin identificador".into());
        }
        let new = Arrival {
            account,
            pid,
            flags: marks(&m),
            snippet,
            search,
            m,
        };
        let tx = self.write(soft)?;
        let mut moved: Vec<Msg> = Vec::new();
        let (msg, fresh) = {
            let mut entry = Entry::open(&tx)?;
            // Se busca dentro de la escritura: dos entregas del mismo mensaje no pueden
            // creer a la vez que es nuevo.
            match entry.key(&format!("p|{account}|{}", new.pid))? {
                Some(id) => (entry.update(id, &new)?, false),
                None => {
                    let contact = link(&new.m);
                    (self.add(&mut entry, new, contact, &mut moved)?, true)
                }
            }
        };
        tx.commit().map_err(err)?;
        // Primero el disco y después la memoria: el índice nunca enseña algo sin guardar.
        let out = Ingested { id: msg.id, fresh };
        let mut idx = self.idx.write().map_err(err)?;
        for o in &moved {
            idx.put(Row::of(o));
        }
        idx.put(Row::of(&msg));
        Ok(out)
    }
    /// Guarda un mensaje nuevo en la conversación que le corresponde. En `moved` quedan los
    /// mensajes que ya estaban y han cambiado de conversación al llegar este.
    fn add(
        &self,
        entry: &mut Entry,
        new: Arrival,
        contact: Option<u64>,
        moved: &mut Vec<Msg>,
    ) -> Res<Msg> {
        let id = entry
            .msgs
            .last()
            .map_err(err)?
            .map_or(1, |p| p.0.value() + 1)
            .max(self.floor.load(Ordering::Relaxed) + 1);
        let account = new.account;
        let (mut msg, body, search) = new.records(id, contact);
        // Hilo: el del proveedor si lo da; si no, las cabeceras. Nunca el asunto.
        // Los mensajes pueden llegar en cualquier orden (lo normal es del más reciente
        // al más antiguo), así que cada mensaje reserva también los identificadores
        // que cita: cuando llegue el citado, encontrará el hilo de quien lo citaba.
        let names = if msg.pthread.is_empty() {
            header_keys(account, &msg.irt, &msg.refs, &msg.mid)
        } else {
            vec![format!("t|{account}|{}", msg.pthread)]
        };
        let found = entry.threads(&names)?;
        msg.thread = found.first().copied().unwrap_or(id);
        if !found.is_empty() {
            self.inherit(entry, &mut msg)?
        }
        // Dos ramas de la misma conversación que llegaron por separado se funden.
        for other in found.iter().skip(1) {
            let ids = self.branch(account, *other)?;
            entry.fuse(ids, msg.thread, moved)?;
        }
        entry.point(&format!("p|{account}|{}", msg.pid), id)?;
        for k in thread_keys(&msg) {
            entry.point(&k, msg.thread)?;
        }
        entry.save(&msg)?;
        if let Some(body) = body {
            entry
                .tx
                .open_table(BODIES)
                .map_err(err)?
                .insert(id, js(&body)?.as_str())
                .map_err(err)?;
        }
        entry.save_text(id, &search)?;
        Ok(msg)
    }
    /// Lo que se decidió a mano para la conversación vale también para lo que llega después: a quién está
    /// asignada y de qué ficha es, o que no es de ninguna.
    fn inherit(&self, entry: &Entry, msg: &mut Msg) -> Res<()> {
        // De la más reciente a la más antigua: la primera es lo último que se sabe de la conversación.
        let near = |r: &&Row| r.account == msg.account && r.thread == msg.thread;
        let last = self
            .idx
            .read()
            .map_err(err)?
            .rows
            .iter()
            .find(near)
            .map(|r| r.id);
        let Some(last) = last.map(|id| load(&entry.msgs, id)).transpose()?.flatten() else {
            return Ok(());
        };
        msg.assigned = last.assigned;
        // Quien ya tiene su ficha sigue en ella, salvo que se haya dicho que la conversación no es de nadie.
        if last.link == 3 || last.link == 2 && msg.contact.is_none() {
            msg.contact = last.contact;
            msg.link = last.link
        }
        Ok(())
    }
    /// Lleva un mensaje suelto a la conversación de otro de su cuenta.
    pub fn gather(&self, id: u64, with: u64) -> Res<()> {
        let tx = self.write(false)?;
        let m = {
            let mut entry = Entry::open(&tx)?;
            let to = load(&entry.msgs, with)?.ok_or("Mensaje ausente")?;
            let one = load(&entry.msgs, id)?;
            let Some(mut m) = one.filter(|m| m.account == to.account && m.thread != to.thread)
            else {
                return Ok(());
            };
            m.thread = to.thread;
            // Solo lo que responda a él: lo que cita lo escribe un desconocido.
            if !m.mid.is_empty() {
                entry.point(&format!("m|{}|{}", m.account, m.mid), m.thread)?;
            }
            entry.save(&m)?;
            m
        };
        tx.commit().map_err(err)?;
        self.idx.write().map_err(err)?.put(Row::of(&m));
        Ok(())
    }
    /// Mensajes de una conversación de la cuenta, según el índice.
    fn branch(&self, account: u64, thread: u64) -> Res<Vec<u64>> {
        Ok(self
            .idx
            .read()
            .map_err(err)?
            .rows
            .iter()
            .filter(|r| r.account == account && r.thread == thread)
            .map(|r| r.id)
            .take(500)
            .collect())
    }
}
