//! Borrar el correo de un contacto: qué es suyo, cómo se quita y cómo no vuelve a entrar.
use super::*;

/// Claves de `estado` con lo que no debe volver a entrar: solo la huella del mensaje o de la dirección.
/// Van ahí para que las lleve también la copia de seguridad.
const BURIED: &str = "borrado:";

/// El correo que se va con un contacto.
#[derive(Default, Debug, PartialEq)]
pub struct Trail {
    pub msgs: Vec<u64>,
    pub outs: Vec<u64>,
    /// Hay uno saliendo ahora mismo.
    pub sending: bool,
}
fn tomb(what: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("{BURIED}{:x}", Sha256::digest(what))
}
/// El rastro de un mensaje: su Message-ID, que no cambia al moverlo de carpeta, o el número del proveedor.
fn mark(mailbox: &str, mid: &str, pid: &str) -> String {
    let id = if mid.is_empty() { pid } else { mid };
    tomb(&format!("{}|{id}", mailbox.to_ascii_lowercase()))
}
fn grave(address: &str) -> String {
    tomb(&address.trim().to_ascii_lowercase())
}
/// ¿Es de esa dirección, o para ella y nadie más? Lo mandado a varios es también de los demás.
fn between(address: &str, outbound: bool, from: &Addr, to: &[&[Addr]]) -> bool {
    let is = |a: &Addr| a.a.trim().eq_ignore_ascii_case(address);
    if address.is_empty() {
        return false;
    }
    if !outbound {
        return is(from);
    }
    let mut all = to.iter().copied().flatten();
    matches!((all.next(), all.next()), (Some(one), None) if is(one))
}

impl Store {
    /// Lo que hay de un contacto: lo vinculado a su ficha y, sin vincular a ninguna, lo que se ha cruzado
    /// con su dirección. Con la dirección vacía, solo lo vinculado.
    pub fn trail(&self, contact: u64, address: &str) -> Res<Trail> {
        let find = fold(address);
        let (mut ids, mut maybe) = (Ids::default(), vec![]);
        self.scan(|r| {
            if r.contact == contact {
                ids.insert(r.id);
            } else if r.contact == 0 && !find.is_empty() && r.hay.contains(&find) {
                maybe.push(r.id)
            }
            true
        });
        for m in self.msgs(&maybe)? {
            if between(address, m.outbound(), &m.from, &[&m.to, &m.cc, &m.bcc]) {
                ids.insert(m.id);
            }
        }
        // El aviso de que uno de esos no llegó también dice su dirección. Está en su conversación.
        let mut threads = Ids::default();
        self.scan(|r| {
            if ids.contains(&r.id) {
                threads.insert(r.thread);
            }
            true
        });
        let mut beside = vec![];
        self.scan(|r| {
            if threads.contains(&r.thread) && !ids.contains(&r.id) {
                beside.push(r.id)
            }
            true
        });
        for m in self.msgs(&beside)? {
            if m.about != 0 && ids.contains(&m.about) {
                ids.insert(m.id);
            }
        }
        let mut out = Trail {
            msgs: ids.iter().copied().collect(),
            ..Default::default()
        };
        out.msgs.sort_unstable();
        for o in self.outs()? {
            let own = o.contact == Some(contact)
                || o.contact.is_none()
                    && between(address, true, &Addr::default(), &[&o.to, &o.cc, &o.bcc])
                || o.sent != 0 && ids.contains(&o.sent);
            if own {
                out.sending |= o.state == OutState::Sending;
                out.outs.push(o.id)
            }
        }
        Ok(out)
    }
    /// Quita ese correo del CRM, nunca del proveedor, y deja dicho que no vuelva a entrar: ni esos
    /// mensajes ni nada anterior a `until` de esa dirección. Devuelve las huellas de sus adjuntos.
    pub fn erase(&self, trail: &Trail, address: &str, until: i64) -> Res<HashSet<String>> {
        let gone: Ids = trail.msgs.iter().copied().collect();
        let mailboxes: HashMap<u64, String> = (self.accounts().into_iter())
            .map(|a| (a.id, a.address))
            .collect();
        let mut shas = HashSet::new();
        let tx = self.db.begin_write().map_err(err)?;
        {
            let mut msgs = tx.open_table(MSGS).map_err(err)?;
            let mut bodies = tx.open_table(BODIES).map_err(err)?;
            let mut text = tx.open_table(TEXT).map_err(err)?;
            let mut keys = tx.open_table(KEYS).map_err(err)?;
            let mut meta = tx.open_table(META).map_err(err)?;
            if !address.is_empty() {
                meta.insert(grave(address).as_str(), until.to_string().as_str())
                    .map_err(err)?;
            }
            for id in &trail.msgs {
                let Some(m) = load(&msgs, *id)? else {
                    continue;
                };
                let mailbox = mailboxes.get(&m.account).map_or("", String::as_str);
                meta.insert(mark(mailbox, &m.mid, &m.pid).as_str(), "1")
                    .map_err(err)?;
                keys.remove(format!("p|{}|{}", m.account, m.pid).as_str())
                    .map_err(err)?;
                msgs.remove(*id).map_err(err)?;
                text.remove(*id).map_err(err)?;
                if let Some(v) = bodies.remove(*id).map_err(err)?
                    && let Ok(b) = serde_json::from_str::<Body>(v.value())
                {
                    shas.extend(b.atts.into_iter().map(|a| a.sha))
                }
            }
            let mut outs = tx.open_table(OUT).map_err(err)?;
            for id in &trail.outs {
                if let Some(v) = outs.remove(*id).map_err(err)?
                    && let Ok(o) = serde_json::from_str::<Out>(v.value())
                {
                    shas.extend(o.atts.into_iter().map(|a| a.sha))
                }
            }
            // Los de otras personas que salían de uno de esos dejan de nombrarlo.
            let mut loose = vec![];
            for x in outs.iter().map_err(err)? {
                let o: Out = serde_json::from_str(x.map_err(err)?.1.value()).map_err(err)?;
                if gone.contains(&o.origin) || gone.contains(&o.again) {
                    loose.push(o)
                }
            }
            for mut o in loose {
                for id in [&mut o.origin, &mut o.again] {
                    if gone.contains(id) {
                        *id = 0
                    }
                }
                outs.insert(o.id, js(&o)?.as_str()).map_err(err)?;
            }
            let mut ops = tx.open_table(OPS).map_err(err)?;
            let mut idle = vec![];
            for x in ops.iter().map_err(err)? {
                let op: Op = serde_json::from_str(x.map_err(err)?.1.value()).map_err(err)?;
                if gone.contains(&op.msg) {
                    idle.push(op.id)
                }
            }
            for id in idle {
                ops.remove(id).map_err(err)?;
            }
        }
        self.raise(&tx, trail.msgs.last().copied().unwrap_or(0))?;
        tx.commit().map_err(err)?;
        let mut idx = self.idx.write().map_err(err)?;
        idx.rows.retain(|r| !gone.contains(&r.id));
        for id in &trail.msgs {
            idx.dates.remove(id);
        }
        idx.version += 1;
        shas.remove("");
        Ok(shas)
    }
    /// ¿Se borró este mensaje, o es de antes de borrar a quien lo escribió o lo recibió?
    pub fn buried(&self, mailbox: &str, m: &Incoming) -> bool {
        if self
            .meta(&mark(mailbox, &clean_id(&m.mid), &clean_id(&m.pid)))
            .is_some()
        {
            return true;
        }
        let who = if !m.folder.outbound() {
            Some(&m.from)
        } else {
            m.to.first().or(m.cc.first()).or(m.bcc.first())
        };
        who.is_some_and(|w| {
            between(&w.a, m.folder.outbound(), &m.from, &[&m.to, &m.cc, &m.bcc])
                && self
                    .meta(&grave(&w.a))
                    .and_then(|v| v.parse::<i64>().ok())
                    .is_some_and(|until| m.date <= until)
        })
    }
}
