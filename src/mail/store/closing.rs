//! Retirada de una cuenta: qué hay guardado, qué se borra y qué se conserva.
use super::*;

/// Así empieza el identificador de un mensaje apartado: el suyo ha dejado de valer.
pub const LOST: &str = "perdido:";

/// Lo que hay guardado de una cuenta, para decidir qué hacer al retirarla.
#[derive(Default, Clone)]
pub struct Census {
    pub messages: u64,
    /// Vinculados a una ficha del CRM.
    pub linked: u64,
    pub with_files: u64,
    pub first: i64,
    pub last: i64,
}

impl Store {
    fn mark_of(address: &str) -> String {
        use sha2::{Digest, Sha256};
        format!("{:x}", Sha256::digest(address.trim().to_ascii_lowercase()))
    }
    fn retired_list(&self) -> Vec<String> {
        self.meta(RETIRED)
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    /// ¿Se eliminó esta cuenta del CRM a propósito? Entonces, aunque un operario la siga listando, no se
    /// vuelve a crear sola. Solo se guarda la huella: la dirección no se conserva.
    pub fn retired(&self, address: &str) -> bool {
        self.retired_list().contains(&Self::mark_of(address))
    }
    /// Anota que la cuenta se ha eliminado (`on`) o que alguien la vuelve a conectar.
    pub fn retire(&self, address: &str, on: bool) -> Res<()> {
        let mark = Self::mark_of(address);
        let mut list = self.retired_list();
        if list.contains(&mark) == on {
            return Ok(());
        }
        if on {
            list.push(mark)
        } else {
            list.retain(|x| *x != mark)
        }
        self.set_meta(RETIRED, &serde_json::to_string(&list).map_err(err)?)
    }
    pub fn census(&self, account: u64) -> Census {
        let mut c = Census::default();
        self.scan(|r| {
            if r.account == account {
                c.messages += 1;
                c.linked += (r.contact != 0) as u64;
                c.with_files += r.is(ATT) as u64;
                c.last = c.last.max(r.date);
                c.first = if c.first == 0 {
                    r.date
                } else {
                    c.first.min(r.date)
                };
            }
            true
        });
        c
    }
    /// Borra del CRM un tramo de mensajes de la cuenta (nunca del proveedor). Con `keep`
    /// respeta los vinculados a una ficha. Devuelve cuántos ha borrado y las huellas de los
    /// adjuntos que tenían; 0 cuando ya no queda nada que borrar.
    pub fn purge(&self, account: u64, keep: bool, n: usize) -> Res<(usize, Vec<String>)> {
        let ids: Vec<u64> = {
            let idx = self.idx.read().map_err(err)?;
            idx.rows
                .iter()
                .filter(|r| r.account == account && !(keep && r.contact != 0))
                .take(n)
                .map(|r| r.id)
                .collect()
        };
        if ids.is_empty() {
            return Ok((0, vec![]));
        }
        let mut shas = vec![];
        let tx = self.db.begin_write().map_err(err)?;
        {
            let mut msgs = tx.open_table(MSGS).map_err(err)?;
            let mut bodies = tx.open_table(BODIES).map_err(err)?;
            let mut text = tx.open_table(TEXT).map_err(err)?;
            let mut keys = tx.open_table(KEYS).map_err(err)?;
            for id in &ids {
                if let Some(v) = msgs.remove(*id).map_err(err)? {
                    let m: Msg = serde_json::from_str(v.value()).map_err(err)?;
                    keys.remove(format!("p|{account}|{}", m.pid).as_str())
                        .map_err(err)?;
                }
                if let Some(v) = bodies.remove(*id).map_err(err)? {
                    if let Ok(b) = serde_json::from_str::<Body>(v.value()) {
                        shas.extend(b.atts.into_iter().map(|a| a.sha).filter(|s| !s.is_empty()));
                    }
                }
                text.remove(*id).map_err(err)?;
            }
        }
        self.raise(&tx, ids.iter().copied().max().unwrap_or(0))?;
        tx.commit().map_err(err)?;
        let gone: HashSet<u64> = ids.iter().copied().collect();
        let mut idx = self.idx.write().map_err(err)?;
        idx.rows.retain(|r| !gone.contains(&r.id));
        for id in &ids {
            idx.dates.remove(id);
        }
        idx.version += 1;
        Ok((ids.len(), shas))
    }
    /// Borra un tramo de los identificadores guardados de la cuenta (Message-ID, hilos y
    /// claves del proveedor). Devuelve si queda alguno.
    pub fn purge_keys(&self, account: u64, n: usize) -> Res<bool> {
        let tx = self.db.begin_write().map_err(err)?;
        let mut more = false;
        {
            let mut keys = tx.open_table(KEYS).map_err(err)?;
            let mut list: Vec<String> = vec![];
            for kind in ['p', 't', 'm'] {
                let from = format!("{kind}|{account}|");
                let to = format!("{kind}|{account}}}");
                for item in keys.range(from.as_str()..to.as_str()).map_err(err)? {
                    if list.len() >= n {
                        more = true;
                        break;
                    }
                    list.push(item.map_err(err)?.0.value().to_owned());
                }
            }
            for k in &list {
                keys.remove(k.as_str()).map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        Ok(more)
    }
    /// Quita los envíos y cambios pendientes de una cuenta. Devuelve las huellas de los
    /// adjuntos que llevaban los envíos.
    pub fn purge_outs(&self, account: u64) -> Res<Vec<String>> {
        let outs: Vec<Out> = self
            .outs()?
            .into_iter()
            .filter(|o| o.account == account)
            .collect();
        let ops: Vec<u64> = self
            .ops()?
            .into_iter()
            .filter(|o| o.account == account)
            .map(|o| o.id)
            .collect();
        let tx = self.db.begin_write().map_err(err)?;
        {
            let mut t = tx.open_table(OUT).map_err(err)?;
            for o in &outs {
                t.remove(o.id).map_err(err)?;
            }
            let mut t = tx.open_table(OPS).map_err(err)?;
            for id in ops {
                t.remove(id).map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        Ok(outs
            .into_iter()
            .flat_map(|o| o.atts.into_iter().map(|a| a.sha))
            .collect())
    }
    pub fn drop_account(&self, id: u64) -> Res<()> {
        let tx = self.db.begin_write().map_err(err)?;
        {
            tx.open_table(ACCOUNTS)
                .map_err(err)?
                .remove(id)
                .map_err(err)?;
            let mut meta = tx.open_table(META).map_err(err)?;
            let top: u64 = meta
                .get(FLOOR_ACCOUNTS)
                .map_err(err)?
                .and_then(|v| v.value().parse().ok())
                .unwrap_or(0);
            if id > top {
                meta.insert(FLOOR_ACCOUNTS, id.to_string().as_str())
                    .map_err(err)?;
            }
        }
        tx.commit().map_err(err)?;
        let mut idx = self.idx.write().map_err(err)?;
        idx.accounts.retain(|a| a.id != id);
        idx.version += 1;
        Ok(())
    }
    /// De estas huellas de adjuntos, las que ya no usa ningún mensaje ni envío.
    pub fn orphans(&self, shas: HashSet<String>) -> Res<HashSet<String>> {
        let mut left = shas;
        for o in self.outs()? {
            for a in &o.atts {
                left.remove(&a.sha);
            }
        }
        let ids: Vec<u64> = {
            let idx = self.idx.read().map_err(err)?;
            idx.rows
                .iter()
                .filter(|r| r.is(ATT))
                .map(|r| r.id)
                .collect()
        };
        let r = self.db.begin_read().map_err(err)?;
        let t = r.open_table(BODIES).map_err(err)?;
        for id in ids {
            if left.is_empty() {
                break;
            }
            if let Some(v) = t.get(id).map_err(err)? {
                // Buscar la huella en bruto evita interpretar cuerpos enormes.
                left.retain(|s| !v.value().contains(s.as_str()));
            }
        }
        Ok(left)
    }
    /// Registros de la cuenta sin Message-ID que esperan a su mensaje, con lo que permite reconocerlos.
    pub fn loose(&self, account: u64) -> Res<Vec<Loose>> {
        let ids: Vec<u64> = {
            let idx = self.idx.read().map_err(err)?;
            idx.rows
                .iter()
                .filter(|r| r.loose && r.account == account)
                .map(|r| r.id)
                .take(20_000)
                .collect()
        };
        Ok(self
            .msgs(&ids)?
            .into_iter()
            .filter(|m| m.pid.starts_with(LOST))
            .map(|m| Loose {
                id: m.id,
                date: m.date,
                from: m.from.a,
                subject: m.subject,
            })
            .collect())
    }
    /// Aparta los identificadores de una carpeta que el proveedor ha renumerado: esperan a
    /// que el mismo mensaje (mismo Message-ID) vuelva a llegar con su número nuevo.
    ///
    /// Trabaja por tramos: hay que repetir mientras devuelva algo distinto de cero.
    pub fn unseat(&self, account: u64, prefix: &str) -> Res<usize> {
        if prefix.len() < 4 {
            return Ok(0);
        }
        self.displace(account, prefix)
    }
    /// Igual, con todos los mensajes de la cuenta: pasa de POP3 a IMAP, o de la contraseña al botón de
    /// Google, y sus identificadores dejan de valer. Nada se borra ni se duplica.
    pub fn unseat_all(&self, account: u64) -> Res<usize> {
        self.displace(account, "")
    }
    fn displace(&self, account: u64, prefix: &str) -> Res<usize> {
        let tx = self.db.begin_write().map_err(err)?;
        let mut n = 0;
        {
            let mut keys = tx.open_table(KEYS).map_err(err)?;
            let from = format!("p|{account}|{prefix}");
            let mut hit: Vec<(String, u64)> = vec![];
            for item in keys.range(from.as_str()..).map_err(err)? {
                let (k, v) = item.map_err(err)?;
                if !k.value().starts_with(&from) {
                    break;
                }
                if !k.value().contains(&format!("|{LOST}")) && !k.value().contains("|local:") {
                    hit.push((k.value().to_owned(), v.value()));
                    if hit.len() >= CHUNK {
                        break;
                    }
                }
            }
            let mut msgs = tx.open_table(MSGS).map_err(err)?;
            for (k, id) in hit {
                let Some(mut m) = load(&msgs, id)? else {
                    // Una clave sin mensaje no sirve para nada y no debe volver a salir.
                    keys.remove(k.as_str()).map_err(err)?;
                    n += 1;
                    continue;
                };
                m.pid = format!("{LOST}{id}");
                keys.remove(k.as_str()).map_err(err)?;
                keys.insert(format!("p|{account}|{}", m.pid).as_str(), id)
                    .map_err(err)?;
                msgs.insert(id, js(&m)?.as_str()).map_err(err)?;
                n += 1;
            }
        }
        tx.commit().map_err(err)?;
        Ok(n)
    }
}
