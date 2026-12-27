//! El correo de un contacto que se borra. Se quita de este CRM, también de los buzones personales; del
//! buzón de verdad, nada.
use super::store::Trail;
use super::*;
use std::time::Duration;

/// Lo que se espera, como mucho, a que terminen de sincronizar las cuentas.
const PATIENCE: usize = 75;
const STEP: Duration = Duration::from_millis(200);

/// Por qué no se puede borrar todavía.
#[derive(Debug, PartialEq)]
pub enum Halt {
    Sending,
    Syncing,
    Broken,
}
/// Su dirección, si no la tiene también otra ficha: entonces no se sabe de quién es cada correo y solo
/// cuenta lo vinculado.
fn address(db: &Database, c: &Contact) -> Res<String> {
    let own = c.email.trim();
    let taken = |x: &Contact| x.id != c.id && x.email.trim().eq_ignore_ascii_case(own);
    Ok(if stored_contacts(db)?.iter().any(taken) {
        String::new()
    } else {
        own.to_ascii_lowercase()
    })
}
fn trail(db: &Database, c: &Contact) -> Res<Trail> {
    store().trail(c.id, &address(db, c)?)
}
/// Cuántos correos suyos hay, contando los que están sin enviar.
pub fn count_of(db: &Database, c: &Contact) -> Res<usize> {
    let t = trail(db, c)?;
    Ok(t.msgs.len() + t.outs.len())
}
/// Espera a que nadie esté metiendo ni sacando correo.
pub async fn settle(db: &Database, c: &Contact) -> Result<(), Halt> {
    for _ in 0..PATIENCE {
        if !store().accounts().iter().any(|a| sync::busy(a.id)) {
            let sending = trail(db, c).map_err(|_| Halt::Broken)?.sending;
            return if sending { Err(Halt::Sending) } else { Ok(()) };
        }
        tokio::time::sleep(STEP).await;
    }
    Err(Halt::Syncing)
}
/// Lo borra. Sin esperas de por medio: entre `settle`, esto y borrar la ficha no entra nada más.
pub fn erase(db: &Database, c: &Contact) -> Res<usize> {
    let own = address(db, c)?;
    let t = store().trail(c.id, &own)?;
    let shas = store().erase(&t, &own, now())?;
    files::discard(&store().orphans(shas)?);
    bounce::bury(&t, c.id, &own);
    Ok(t.msgs.len() + t.outs.len())
}
