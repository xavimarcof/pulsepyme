//! Lo que un envío lee y deja escrito en la base del CRM.
use super::*;

/// Cómo está el presupuesto que lleva un correo. Nada si ya no está en su sitio. Lo pregunta quien envía en
/// segundo plano: no hay ninguna persona de la que mirar permisos.
pub(super) fn quote_status(
    db: &Database,
    id: u64,
    index: usize,
    number: &str,
) -> Res<Option<QuoteStatus>> {
    let r = db.begin_read().map_err(err)?;
    let t = r.open_table(TABLE).map_err(err)?;
    let Some(row) = t.get(id).map_err(err)? else {
        return Ok(None);
    };
    let c: Contact = serde_json::from_str(row.value()).map_err(err)?;
    let q = c.quotes.get(index).filter(|q| q.number == number);
    Ok(q.map(|q| q.status))
}

/// Da por contestada la propuesta de la IA a la que da salida este correo. Falso si ya lo estaba, se ha
/// descartado o la persona ya no puede: lo que se lee y lo que se guarda van en la misma escritura.
pub(super) fn resolve(db: &Database, o: &Out) -> Res<bool> {
    let w = db.begin_write().map_err(err)?;
    {
        let id = o.contact.unwrap_or(0);
        crate::directory::mark(&w, id)?;
        let mut t = w.open_table(TABLE).map_err(err)?;
        let Some(mut c) = t
            .get(id)
            .map_err(err)?
            .and_then(|v| serde_json::from_str::<Contact>(v.value()).ok())
        else {
            return Ok(false);
        };
        if !approvals::may(&c) || !approvals::claim_reply(&mut c, o.proposal) {
            return Ok(false);
        }
        t.insert(id, serde_json::to_string(&c).map_err(err)?.as_str())
            .map_err(err)?;
    }
    w.commit().map_err(err)?;
    // Resuelta queda aunque después se deshaga el envío: el correo vuelve a ser un borrador y ya la tiene escrita.
    store().move_out(o.id, &[OutState::Scheduled], |o| o.proposal = 0)?;
    Ok(true)
}
/// Apunte en el historial de la ficha.
pub(super) fn annotate(db: &Database, id: u64, a: &Account, o: &Out) -> Res<()> {
    let w = db.begin_write().map_err(err)?;
    {
        crate::directory::mark(&w, 0)?;
        let mut t = w.open_table(TABLE).map_err(err)?;
        let Some(mut c) = t
            .get(id)
            .map_err(err)?
            .and_then(|v| serde_json::from_str::<Contact>(v.value()).ok())
        else {
            return Ok(());
        };
        c.history.push(format!(
            "{} UTC · {} · Correo enviado desde {} · {}",
            Utc::now().format("%d/%m/%Y %H:%M"),
            org::name_of(&o.author),
            a.address,
            o.subject
        ));
        t.insert(id, serde_json::to_string(&c).map_err(err)?.as_str())
            .map_err(err)?;
    }
    w.commit().map_err(err)
}
