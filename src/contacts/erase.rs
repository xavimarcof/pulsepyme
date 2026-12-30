//! Borrar un contacto. Solo la persona propietaria, y no se puede deshacer.
//!
//! Se va todo lo suyo menos las facturas, que hay que conservar: si las tiene, la ficha se queda con la
//! marca `erased` y lo imprescindible para que salgan en Cobros y en las exportaciones. Nadie la ve
//! (`team::sees`) ni se le encuentra (`directory`). El registro del equipo no se toca: va encadenado.
use super::*;
use std::collections::BTreeSet;

mod pages;
mod store;
pub use pages::{act, link, page};

/// Lo que hay de un contacto, para decirlo antes de borrarlo.
#[derive(Default, Debug, PartialEq)]
pub struct Tally {
    pub quotes: usize,
    pub contracts: usize,
    pub tasks: usize,
    pub projects: usize,
    pub mails: usize,
    /// Mensajes de WhatsApp.
    pub chats: usize,
    /// Las que se quedan: las registradas y las importadas de otro programa.
    pub invoices: usize,
}
/// Por qué no se ha borrado.
pub enum Halt {
    /// Ya no está, o no existe.
    Missing,
    /// Hay que esperar: se explica con estas palabras.
    Wait(&'static str),
    Broken,
}
impl From<String> for Halt {
    fn from(_: String) -> Halt {
        Halt::Broken
    }
}
pub fn may() -> bool {
    team::owner() && !team::preview()
}
/// ¿Sigue siendo la persona propietaria, según el directorio de ahora mismo?
fn still() -> bool {
    team::grant().is_none_or(|g| {
        org::lookup(&g.login).is_some_and(|(now, state)| now.owner && state == org::Status::Active)
    })
}
/// Los proyectos de esta ficha: los de sus presupuestos y los que se le han asociado.
fn projects(s: &dashboard::Settings, c: &Contact) -> BTreeSet<String> {
    let own = |k: &str| c.quotes.iter().any(|q| q.number == k);
    s.projects()
        .iter()
        .filter(|(k, p)| own(k) || p.client == c.id)
        .map(|(k, _)| k.clone())
        .collect()
}
pub fn tally(db: &Database, c: &Contact) -> Res<Tally> {
    let s = dashboard::read(db)?;
    let billed = (c.quotes.iter()).filter(|q| s.billed_to(&q.number).is_some());
    Ok(Tally {
        quotes: c.quotes.len(),
        contracts: c.quotes.iter().filter(|q| q.contract.is_some()).count(),
        tasks: c.tasks.len(),
        projects: projects(&s, c).len(),
        mails: mail::erase::count_of(db, c)?,
        chats: whatsapp::spoken(db, c.id)?,
        invoices: billed.count() + store::past(db, c.id)?,
    })
}
/// Lo que queda de la ficha: sus presupuestos facturados, sin contrato ni condiciones, y a nombre de quién
/// se facturó. Quien la llevaba sigue llevando sus cobros. Nada, si no tiene facturas.
fn remains(s: &dashboard::Settings, c: &Contact) -> Option<Contact> {
    let mut left = Contact {
        id: c.id,
        erased: true,
        stage: Stage::Archived,
        assigned: c.assigned.clone(),
        name: c.name.clone(),
        ..Default::default()
    };
    // Las que se anotaron sin preparar sus datos fiscales no los llevan dentro: están en la ficha.
    let mut bare = false;
    for q in &c.quotes {
        let Some(fiscal) = s.billed_to(&q.number) else {
            continue;
        };
        match fiscal {
            Some(d) => left.name = d.name.clone(),
            None => bare = true,
        }
        left.quotes.push(Quote {
            contract: None,
            terms: String::new(),
            client: q
                .client
                .as_ref()
                .map(|(name, _)| (name.clone(), String::new())),
            ..q.clone()
        })
    }
    if bare {
        let p = c.profile.clone();
        left.company = c.company.clone();
        left.profile = Profile {
            tax: p.tax,
            address: p.address,
            zip: p.zip,
            city: p.city,
            region: p.region,
            country: p.country,
            ..Default::default()
        }
    }
    (!left.quotes.is_empty()).then_some(left)
}
/// Borra el contacto y su correo. Quien llama ya ha comprobado el permiso y la confirmación.
pub async fn erase(db: &Database, hub: &bots::Hub, id: u64) -> Result<(), Halt> {
    let c = card(db, id)?;
    mail::erase::settle(db, &c).await.map_err(|why| match why {
        mail::erase::Halt::Sending => {
            Halt::Wait("Hay un correo enviándose a este contacto. Espera un momento y repite")
        }
        mail::erase::Halt::Syncing => {
            Halt::Wait("El correo se está sincronizando. Espera un momento y repite")
        }
        mail::erase::Halt::Broken => Halt::Broken,
    })?;
    // Mientras se esperaba puede haber cambiado, también quién es la persona propietaria. Desde aquí hasta el
    // final no se espera a nada.
    if !still() {
        return Err(Halt::Missing);
    }
    let c = card(db, id)?;
    // Primero el correo, que está en otra base: si algo falla, la ficha sigue ahí para repetirlo.
    let mails = mail::erase::erase(db, &c)?;
    let files = store::take(db, &c, mails)?;
    kanban::discard(&files);
    signing::forget(id);
    chat::forget_all();
    hub.forget(&c);
    Ok(())
}
fn card(db: &Database, id: u64) -> Result<Contact, Halt> {
    find(db, id).map_err(|why| match why {
        Refusal::Missing => Halt::Missing,
        Refusal::Broken => Halt::Broken,
    })
}
#[cfg(test)]
mod tests;
