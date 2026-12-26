//! Bandeja de salida y cambios pendientes de aplicar en el proveedor.
use super::*;

impl Store {
    pub fn out(&self, id: u64) -> Res<Option<Out>> {
        let r = self.db.begin_read().map_err(err)?;
        let t = r.open_table(OUT).map_err(err)?;
        t.get(id)
            .map_err(err)?
            .map(|v| serde_json::from_str(v.value()).map_err(err))
            .transpose()
    }
    pub fn outs(&self) -> Res<Vec<Out>> {
        let r = self.db.begin_read().map_err(err)?;
        let t = r.open_table(OUT).map_err(err)?;
        t.iter()
            .map_err(err)?
            .rev()
            .map(|x| serde_json::from_str(x.map_err(err)?.1.value()).map_err(err))
            .collect()
    }
    pub fn save_out(&self, mut o: Out) -> Res<Out> {
        let tx = self.db.begin_write().map_err(err)?;
        {
            let mut t = tx.open_table(OUT).map_err(err)?;
            if o.id == 0 {
                o.id = t.last().map_err(err)?.map_or(1, |p| p.0.value() + 1);
                o.created = Utc::now().timestamp();
            }
            o.updated = Utc::now().timestamp();
            t.insert(o.id, js(&o)?.as_str()).map_err(err)?;
        }
        tx.commit().map_err(err)?;
        self.bump();
        Ok(o)
    }
    /// Cambia el estado de un envío solo si sigue en uno de los estados esperados. Es lo
    /// que impide dos envíos del mismo mensaje: la transición se decide dentro de la escritura.
    pub fn move_out(
        &self,
        id: u64,
        from: &[OutState],
        f: impl FnOnce(&mut Out),
    ) -> Res<Option<Out>> {
        let tx = self.db.begin_write().map_err(err)?;
        let out = {
            let mut t = tx.open_table(OUT).map_err(err)?;
            let Some(mut o) = t
                .get(id)
                .map_err(err)?
                .map(|v| serde_json::from_str::<Out>(v.value()).map_err(err))
                .transpose()?
            else {
                return Ok(None);
            };
            if !from.contains(&o.state) {
                return Ok(None);
            }
            f(&mut o);
            o.updated = Utc::now().timestamp();
            t.insert(id, js(&o)?.as_str()).map_err(err)?;
            o
        };
        tx.commit().map_err(err)?;
        self.bump();
        Ok(Some(out))
    }
    pub fn drop_out(&self, id: u64) -> Res<()> {
        let tx = self.db.begin_write().map_err(err)?;
        tx.open_table(OUT).map_err(err)?.remove(id).map_err(err)?;
        tx.commit().map_err(err)?;
        self.bump();
        Ok(())
    }
    pub fn push_op(&self, mut op: Op) -> Res<()> {
        let tx = self.db.begin_write().map_err(err)?;
        {
            let mut t = tx.open_table(OPS).map_err(err)?;
            op.id = t.last().map_err(err)?.map_or(1, |p| p.0.value() + 1);
            t.insert(op.id, js(&op)?.as_str()).map_err(err)?;
        }
        tx.commit().map_err(err)
    }
    pub fn ops(&self) -> Res<Vec<Op>> {
        let r = self.db.begin_read().map_err(err)?;
        let t = r.open_table(OPS).map_err(err)?;
        t.iter()
            .map_err(err)?
            .map(|x| serde_json::from_str(x.map_err(err)?.1.value()).map_err(err))
            .collect()
    }
    /// Quita de una vez los cambios que otro posterior del mismo mensaje deja sin efecto.
    pub fn drop_ops(&self, ids: &[u64]) -> Res<()> {
        if ids.is_empty() {
            return Ok(());
        }
        let tx = self.db.begin_write().map_err(err)?;
        {
            let mut t = tx.open_table(OPS).map_err(err)?;
            for id in ids {
                t.remove(*id).map_err(err)?;
            }
        }
        tx.commit().map_err(err)
    }
    /// Termina con un cambio (`done`) o lo guarda con sus reintentos actualizados.
    pub fn settle_op(&self, op: &Op, done: bool) -> Res<()> {
        let tx = self.db.begin_write().map_err(err)?;
        {
            let mut t = tx.open_table(OPS).map_err(err)?;
            if done {
                t.remove(op.id).map_err(err)?;
            } else {
                t.insert(op.id, js(op)?.as_str()).map_err(err)?;
            }
        }
        tx.commit().map_err(err)
    }
}
