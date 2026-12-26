//! El correo en las copias de seguridad.
use super::*;

/// Cuántas líneas de cada tipo lleva el correo en una copia de seguridad.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Debug, Default)]
pub struct Saved {
    pub accounts: u64,
    pub msgs: u64,
    pub outs: u64,
    pub metas: u64,
}
impl Saved {
    pub fn of(&self, kind: u8) -> u64 {
        [self.accounts, self.msgs, self.outs, self.metas][kind as usize]
    }
}
pub struct Reader(redb::ReadTransaction);
impl Reader {
    pub fn saved(&self) -> Res<Saved> {
        let n = |t: TableDefinition<u64, &str>| -> Res<u64> {
            self.0.open_table(t).map_err(err)?.len().map_err(err)
        };
        Ok(Saved {
            accounts: n(ACCOUNTS)?,
            msgs: n(MSGS)?,
            outs: n(OUT)?,
            metas: self.0.open_table(META).map_err(err)?.len().map_err(err)?,
        })
    }
    /// Hasta `n` líneas del tipo `kind` (0 cuentas, 1 mensajes, 2 salida) con clave mayor
    /// que `after`. Devuelve la última clave leída para pedir el tramo siguiente.
    pub fn batch(&self, kind: u8, after: u64, n: usize) -> Res<(u64, Vec<String>)> {
        let mut out = Vec::with_capacity(n);
        let mut last = after;
        let table = self
            .0
            .open_table([ACCOUNTS, MSGS, OUT][kind as usize])
            .map_err(err)?;
        let bodies = if kind == 1 {
            Some(self.0.open_table(BODIES).map_err(err)?)
        } else {
            None
        };
        for item in table.range(after + 1..).map_err(err)?.take(n) {
            let (k, v) = item.map_err(err)?;
            last = k.value();
            out.push(match &bodies {
                Some(b) => {
                    let body = b.get(last).map_err(err)?;
                    format!(
                        "{{\"m\":{},\"b\":{}}}",
                        v.value(),
                        body.as_ref().map_or("null", |b| b.value())
                    )
                }
                None => v.value().to_owned(),
            });
        }
        Ok((last, out))
    }
    pub fn metas(&self) -> Res<Vec<String>> {
        let t = self.0.open_table(META).map_err(err)?;
        t.iter()
            .map_err(err)?
            .map(|x| {
                let (k, v) = x.map_err(err)?;
                serde_json::to_string(&(k.value(), v.value())).map_err(err)
            })
            .collect()
    }
}

impl Store {
    /// Lectura coherente de todo el almacén: lo que se copia no cambia aunque el CRM siga en uso.
    pub fn reader(&self) -> Res<Reader> {
        Ok(Reader(self.db.begin_read().map_err(err)?))
    }
    /// Restaura un tramo de líneas de una copia, tal cual, en una sola escritura.
    /// Los envíos que estaban programados o en curso quedan retenidos: una restauración
    /// nunca hace salir correo por sí sola.
    pub fn restore_lines(&self, kind: u8, lines: &[String]) -> Res<()> {
        let tx = self.db.begin_write().map_err(err)?;
        let mut rows = vec![];
        let mut accounts = vec![];
        match kind {
            0 => accounts = restore_accounts(&tx, lines)?,
            1 => rows = restore_msgs(&tx, lines)?,
            2 => restore_outs(&tx, lines)?,
            _ => restore_metas(&tx, lines)?,
        }
        tx.commit().map_err(err)?;
        let mut idx = self.idx.write().map_err(err)?;
        for a in accounts {
            idx.accounts.retain(|x| x.id != a.id);
            idx.accounts.push(a);
        }
        for r in rows {
            idx.put(r);
        }
        Ok(())
    }
}
fn restore_accounts(tx: &redb::WriteTransaction, lines: &[String]) -> Res<Vec<Account>> {
    let mut accounts = vec![];
    let mut t = tx.open_table(ACCOUNTS).map_err(err)?;
    for l in lines {
        let a: Account = serde_json::from_str(l).map_err(err)?;
        t.insert(a.id, js(&a)?.as_str()).map_err(err)?;
        accounts.push(a);
    }
    Ok(accounts)
}
/// Mensajes con su cuerpo. El texto para buscar y las claves de conversación no van en la
/// copia: se rehacen aquí. Devuelve las filas del índice.
fn restore_msgs(tx: &redb::WriteTransaction, lines: &[String]) -> Res<Vec<Row>> {
    #[derive(Deserialize)]
    struct Line {
        m: Msg,
        b: Option<Body>,
    }
    let mut rows = vec![];
    let mut msgs = tx.open_table(MSGS).map_err(err)?;
    let mut bodies = tx.open_table(BODIES).map_err(err)?;
    let mut text = tx.open_table(TEXT).map_err(err)?;
    let mut keys = tx.open_table(KEYS).map_err(err)?;
    for l in lines {
        let Line { m, b } = serde_json::from_str(l).map_err(err)?;
        if m.id == 0 || m.account == 0 || m.pid.is_empty() {
            return Err("Mensaje de la copia sin identificador".into());
        }
        msgs.insert(m.id, js(&m)?.as_str()).map_err(err)?;
        let people = std::iter::once(&m.from)
            .chain(&m.to)
            .chain(&m.cc)
            .map(|a| format!("{} {}", a.n, a.a))
            .collect::<Vec<_>>()
            .join(" ");
        let (plain, html) = b
            .as_ref()
            .map_or(("", ""), |b| (b.text.as_str(), b.html.as_str()));
        let search = clean::search_text(&m.subject, &people, plain, html);
        text.insert(m.id, search.as_str()).map_err(err)?;
        if let Some(b) = &b {
            bodies.insert(m.id, js(b)?.as_str()).map_err(err)?;
        }
        keys.insert(format!("p|{}|{}", m.account, m.pid).as_str(), m.id)
            .map_err(err)?;
        for k in ingest::thread_keys(&m) {
            keys.insert(k.as_str(), m.thread).map_err(err)?;
        }
        rows.push(Row::of(&m));
    }
    Ok(rows)
}
fn restore_outs(tx: &redb::WriteTransaction, lines: &[String]) -> Res<()> {
    let mut t = tx.open_table(OUT).map_err(err)?;
    for l in lines {
        let mut o: Out = serde_json::from_str(l).map_err(err)?;
        if matches!(o.state, OutState::Scheduled | OutState::Sending) {
            o.state = OutState::Held;
            o.error = "Estaba pendiente cuando se hizo la copia de seguridad que se ha restaurado."
                .into();
        }
        t.insert(o.id, js(&o)?.as_str()).map_err(err)?;
    }
    Ok(())
}
fn restore_metas(tx: &redb::WriteTransaction, lines: &[String]) -> Res<()> {
    let mut t = tx.open_table(META).map_err(err)?;
    for l in lines {
        let (k, v): (String, String) = serde_json::from_str(l).map_err(err)?;
        t.insert(k.as_str(), v.as_str()).map_err(err)?;
    }
    Ok(())
}
