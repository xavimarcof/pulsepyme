//! Datos de los conectores: un solo registro, en la base de accesos, con las claves (su huella,
//! nunca la clave) y la actividad reciente.
use super::*;

pub const KEYS: TableDefinition<u8, &str> = TableDefinition::new("remote_mcp");
impl Registry {
    pub(super) fn load(access: &auth::Access) -> ResultM<Self> {
        let tx = access.db.begin_read().map_err(fail)?;
        let t = tx.open_table(KEYS).map_err(fail)?;
        match t.get(0).map_err(fail)? {
            Some(v) => serde_json::from_str(v.value()).map_err(fail),
            None => Ok(Self::default()),
        }
    }
    pub(super) fn save(&self, access: &auth::Access) -> ResultM<()> {
        let w = access.db.begin_write().map_err(fail)?;
        w.open_table(KEYS)
            .map_err(fail)?
            .insert(0, serde_json::to_string(self).map_err(fail)?.as_str())
            .map_err(fail)?;
        w.commit().map_err(fail)
    }
}
