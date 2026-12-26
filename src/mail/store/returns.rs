//! Lo que hace falta para reconocer una devolución: el enviado que cita, los avisos que están por
//! mirar, lo que salió sin copia y las direcciones que no existen. Va todo en `estado`, una clave por
//! cada cosa, y con ella entra en la copia de seguridad.
use super::*;

impl Store {
    /// Enviados de la cuenta con este Message-ID: lo normal es que sea uno.
    pub fn sent_as(&self, account: u64, mid: &str) -> Res<Vec<Msg>> {
        let mid = clean_id(mid);
        let thread = {
            let r = self.db.begin_read().map_err(err)?;
            let t = r.open_table(KEYS).map_err(err)?;
            let found = t
                .get(format!("m|{account}|{mid}").as_str())
                .map_err(err)?
                .map(|v| v.value());
            match found {
                Some(thread) => thread,
                None => return Ok(vec![]),
            }
        };
        let mut list = self.msgs(&self.thread(thread))?;
        list.retain(|m| m.account == account && m.outbound() && m.mid == mid);
        Ok(list)
    }
    /// Claves de `estado` que empiezan así, con su valor.
    pub fn metas(&self, prefix: &str) -> Res<Vec<(String, String)>> {
        let r = self.db.begin_read().map_err(err)?;
        let t = r.open_table(META).map_err(err)?;
        let mut out = vec![];
        for item in t.range(prefix..).map_err(err)? {
            let (k, v) = item.map_err(err)?;
            if !k.value().starts_with(prefix) {
                break;
            }
            out.push((k.value().to_owned(), v.value().to_owned()));
        }
        Ok(out)
    }
}
