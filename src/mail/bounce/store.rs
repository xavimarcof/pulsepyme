//! Lo que una devolución deja escrito en la base del CRM.
use super::*;

/// La dirección que tiene hoy una ficha.
pub(super) fn email_of(db: &Database, id: u64) -> Res<Option<String>> {
    let r = db.begin_read().map_err(err)?;
    let t = r.open_table(TABLE).map_err(err)?;
    let card = t.get(id).map_err(err)?;
    card.map(|v| serde_json::from_str::<Contact>(v.value()).map_err(err))
        .transpose()
        .map(|c| c.map(|c| c.email))
}
/// Apunte en el historial de la ficha que tiene esa dirección. Lo del servidor ajeno no se copia aquí.
pub(super) fn annotate(db: &Database, id: u64, r: &Return, unsent: bool) -> Res<()> {
    let w = db.begin_write().map_err(err)?;
    {
        let mut t = w.open_table(TABLE).map_err(err)?;
        let Some(mut c) = t
            .get(id)
            .map_err(err)?
            .and_then(|v| serde_json::from_str::<Contact>(v.value()).ok())
            .filter(|c| c.email.eq_ignore_ascii_case(&r.a))
        else {
            return Ok(());
        };
        crate::directory::mark(&w, id)?;
        c.history.push(format!(
            "{} UTC · Correo · No ha {} un correo a {}: {}",
            Utc::now().format("%d/%m/%Y %H:%M"),
            if unsent { "salido" } else { "llegado" },
            r.a,
            r.why.label()
        ));
        t.insert(id, serde_json::to_string(&c).map_err(err)?.as_str())
            .map_err(err)?;
    }
    w.commit().map_err(err)
}
