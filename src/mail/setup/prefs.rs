//! Las preferencias de correo de cada persona: avisos, firma y qué hace con su buzón personal.
use super::*;
use link::Notice;

choices! {
    /// Lo que cada persona cambia en sus preferencias de correo.
    pub(super) enum MineOp {
        Notices = "avisos",
        Signature = "firma",
        /// Dejar que otras personas lean su buzón personal.
        Delegate = "delegar",
        /// Convertir su buzón personal en uno compartido.
        Share = "compartir",
    }
}
/// Guarda las preferencias de la persona (avisos, firma, delegación de su buzón).
pub(super) fn change(db: &Database, me: &Me, f: &org::Fields) -> Result<&'static str, Refusal> {
    match MineOp::parse(f.get("op")) {
        MineOp::Notices => {
            let want: Vec<Notice> = f
                .list("aviso")
                .into_iter()
                .filter_map(Notice::parse)
                .collect();
            link::want(&me.login, &want).map_err(|_| Refusal::Broken)?;
            Ok("Avisos guardados")
        }
        MineOp::Signature => {
            let html = clean::compose_html(&clean::typed_html(f.get("firma")));
            store()
                .set_meta(
                    &format!("firma|{}", me.login),
                    if f.get("firma").is_empty() { "" } else { &html },
                )
                .map_err(|_| Refusal::Broken)?;
            Ok("Firma guardada")
        }
        MineOp::Share => share(db, me, f),
        MineOp::Delegate => delegate(db, me, f),
        MineOp::Unknown => Err(Refusal::Invalid),
    }
}
/// La cuenta que se nombra, solo si es el buzón personal de quien lo pide.
fn own(me: &Me, f: &org::Fields) -> Result<Account, Refusal> {
    store()
        .account(f.id("id"))
        .filter(|a| a.personal && a.owner == me.login)
        .ok_or(Refusal::Missing)
}
fn share(db: &Database, me: &Me, f: &org::Fields) -> Result<&'static str, Refusal> {
    let a = own(me, f)?;
    if f.get("confirmar") != "si" {
        return Err(Refusal::Invalid);
    }
    store()
        .edit_account(a.id, |a| {
            a.personal = false;
            a.everyone = false;
            // De momento lo sigue viendo solo quien era su titular.
            a.users = vec![a.owner.clone()];
        })
        .map_err(|_| Refusal::Broken)?;
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(org::Action::MailShare, a.address.clone())
            .change("Buzón personal", "Convertido en compartido por su titular"),
    );
    Ok("Tu buzón ahora es compartido")
}
fn delegate(db: &Database, me: &Me, f: &org::Fields) -> Result<&'static str, Refusal> {
    let a = own(me, f)?;
    let live = org::live();
    let before = a.users.join(", ");
    let users: Vec<String> = f
        .list("persona")
        .into_iter()
        .filter(|l| *l != me.login && is_active(&live, l))
        .map(String::from)
        .take(20)
        .collect();
    let after = users.join(", ");
    // Delegar no concede permisos: quien recibe la delegación necesita además el
    // permiso de buzón personal en su perfil. Si le falta, se dice.
    let lacking = users.iter().any(|l| {
        live.org
            .by_login(l)
            .is_some_and(|u| live.org.effective(u).0.get(M::BuzonPersonal, A::Ver) == perms::NONE)
    });
    store()
        .edit_account(a.id, |a| a.users = users)
        .map_err(|_| Refusal::Broken)?;
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(org::Action::MailDelegate, a.address.clone()).change(before, after),
    );
    Ok(if lacking {
        "Delegación guardada. Alguna de las personas elegidas no tiene todavía el permiso «Buzón personal»: hasta que se lo den en Equipo y permisos no verá el buzón"
    } else {
        "Delegación guardada"
    })
}
