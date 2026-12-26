//! Las invitaciones al equipo. Salen de la cuenta de la empresa y por la misma bandeja de salida que los demás
//! correos, así que ninguna sale dos veces; pero no las ha escrito nadie, y en ella no se enseñan.
//!
//! Su texto lleva el enlace con el que se entra. Quien puede leer el buzón de la empresa no tiene por qué poder
//! entrar en lugar de otra persona: el texto se borra en cuanto deja de hacer falta, y la copia que guarde el
//! proveedor en Enviados no entra en el CRM.
use super::*;
use crate::mail::store::{Incoming, Role};

/// Veces que se mira si ha salido antes de contestar a quien invita, cada dos décimas.
const LOOKS: u32 = 100;
/// Lo que se recuerda una invitación, por si rebota.
const KEPT: i64 = 30 * 86_400;

/// Invita a la persona `user` y espera a saber qué ha pasado. Nada si la empresa no tiene desde dónde escribir
/// o la dirección no vale.
pub async fn invite(user: u64, to: &str, subject: &str, body: &str) -> Option<OutState> {
    let a = house().filter(|a| check::offline(a).is_none() && address_ok(to))?;
    let html = clean::compose_html(&clean::typed_html(body));
    let o = Out {
        account: a.id,
        author: team::login(),
        to: vec![Addr::new("", to)],
        subject: draft::subject(subject),
        text: clean::html_text(&html),
        html,
        state: OutState::Scheduled,
        due: now(),
        created: now(),
        updated: now(),
        invites: user,
        ..Default::default()
    };
    let id = store().save_out(o).ok()?.id;
    // Lo que pasara con la anterior ya no importa.
    bounce::invited(user);
    for _ in 0..LOOKS {
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
        let state = store().out(id).ok().flatten().map(|o| o.state);
        if let Some(state) = state.filter(|s| !leaving(*s)) {
            return Some(state);
        }
    }
    Some(OutState::Sending)
}
fn leaving(s: OutState) -> bool {
    matches!(s, OutState::Scheduled | OutState::Sending)
}
/// Las que han salido de esta cuenta.
pub fn letters(account: u64) -> Vec<Out> {
    let mut all = store().outs().unwrap_or_default();
    all.retain(|o| o.invites != 0 && o.account == account);
    all
}
/// La que salió de esta cuenta con ese Message-ID.
pub fn invitation(account: u64, mid: &str) -> Option<Out> {
    let mut all = letters(account).into_iter();
    all.find(|o| !mid.is_empty() && o.mid == mid)
}
/// ¿Es este mensaje la copia de una de ellas? El proveedor puede haberle puesto otro Message-ID, y es el que
/// citará el aviso si rebota.
pub fn copied(list: &[Out], m: &Incoming) -> bool {
    let mid = crate::mail::store::clean_id(&m.mid);
    let same =
        |o: &&Out| (!mid.is_empty() && o.mid == mid) || (!m.pid.is_empty() && o.receipt == m.pid);
    let Some(o) = list.iter().find(same).filter(|_| m.folder == Role::Sent) else {
        return false;
    };
    if !mid.is_empty() && o.mid != mid {
        let _ = store().move_out(o.id, &[o.state], |o| o.mid = mid);
    }
    true
}
/// Borra el texto de una que ya no va a salir, o que ya ha salido.
pub(super) fn wipe(o: &Out) {
    if o.invites != 0 && !leaving(o.state) {
        let _ = store().move_out(o.id, &[o.state], |o| {
            o.html.clear();
            o.text.clear()
        });
    }
}
/// Olvida las antiguas.
pub fn sweep() {
    for o in store().outs().unwrap_or_default() {
        if o.invites != 0 && !leaving(o.state) && o.updated < now() - KEPT {
            let _ = store().drop_out(o.id);
        }
    }
}
