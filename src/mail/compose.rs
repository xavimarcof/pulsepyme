//! Redactor y bandeja de salida.
//!
//! Un envío nunca sale dos veces: todo correo pasa por la bandeja de salida con un estado
//! guardado en disco *antes* de hablar con el proveedor.
//!
//! borrador → programado (con hora, o con unos segundos para deshacer) → enviando →
//!   enviado · fallido (el proveedor aseguró que no salió) · comprobar (no se sabe)
//!
//! Solo una transición «programado → enviando» puede ganar; dobles clics, recargas y
//! reintentos encuentran el estado ya cambiado. Lo que queda en «comprobar» no se reintenta
//! solo: una persona lo comprueba y decide.
//!
//! Lo escrito no se pierde: primero se guarda, también lo que esté mal, y después se dice qué falta.
use super::store::{Account, AccountState, Addr, Answer, Att, Msg, Out, OutState, SUBJECT};
use super::*;
use crate::states::choices;
use provider::Fail;

mod again;
mod carried;
mod check;
mod deliver;
mod draft;
mod invite;
mod outbox;
mod pages;
mod store;
use again::{correct, offer, past};
pub use again::{going, repeats};
pub use carried::{Way, way};
use check::{Fault, Field, Review, faults};
pub use deliver::{left, reconcile, tick};
use draft::{Fields, Start, Upload, add_file, claim, quoted, start, store_draft, takes_files};
pub use invite::{copied, invitation, invite, letters, sweep};
use outbox::{Next, OutOp, Told, carry_out, sees_out};
pub use pages::{
    attach, attachment, forget, handed, holds, missing, outbox, outbox_act, page, people,
    quote_note, quote_rows, rescue, save, send, under_way,
};
use store::{annotate, resolve};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    New,
    Reply,
    Forward,
}
impl Kind {
    fn of(o: &Out) -> Kind {
        match o.kind {
            Answer::Reply | Answer::All => Kind::Reply,
            Answer::Forward => Kind::Forward,
            Answer::New | Answer::Other(_) => Kind::New,
        }
    }
    fn module(self) -> M {
        match self {
            Kind::New => M::Correo,
            Kind::Reply => M::CorreoRespuestas,
            Kind::Forward => M::CorreoReenvios,
        }
    }
}
choices! {
    /// Botones del redactor. Todos guardan el borrador primero.
    enum ComposeOp {
        Send = "enviar",
        Schedule = "programar",
        Save = "guardar",
        Preview = "previa",
        /// Adjuntar un documento del CRM.
        Document = "documento",
    }
}
/// ¿Puede preparar un correo de este tipo? (Ver = redactar y guardar borradores.)
pub fn may(k: Kind) -> bool {
    !team::agent() && !team::preview() && team::can(k.module(), A::Ver)
}
fn may_send(k: Kind) -> bool {
    !team::agent() && !team::preview() && team::can(k.module(), A::Enviar)
}
pub fn may_write() -> bool {
    may(Kind::New) || may(Kind::Reply) || may(Kind::Forward)
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Open {
    /// Borrador existente.
    b: u64,
    /// Cuenta.
    c: u64,
    /// Responder a / reenviar el mensaje.
    r: u64,
    rv: u64,
    todos: u8,
    /// Ficha.
    ct: u64,
    /// Presupuesto de esa ficha que se quiere enviar.
    presupuesto: Option<usize>,
    /// Respuesta que ha propuesto la IA para esa ficha.
    propuesta: u64,
    para: String,
    asunto: String,
    aviso: String,
    /// Enviado que no ha llegado a todos y se va a corregir.
    corregir: u64,
    /// Lo que se ha intentado hacer con el borrador, para decir qué falta (`ComposeOp`).
    revisar: String,
    /// La hora que se había elegido y las erratas ya vistas, que no se guardan con el borrador.
    cuando: String,
    visto: String,
    /// Se había marcado guardar la dirección en la ficha.
    ficha: u64,
}
/// Borrador de la persona (o nada). Nadie abre borradores ajenos.
fn mine(me: &Me, id: u64) -> Option<Out> {
    store()
        .out(id)
        .ok()
        .flatten()
        .filter(|o| o.author == me.login && !me.login.is_empty() && o.invites == 0)
}
/// Por qué un correo no ha quedado en la bandeja de salida.
enum Unsent {
    /// Hay algo que corregir. El número es el del borrador, que ya tiene lo escrito; 0 si no se ha
    /// podido guardar.
    Refused(u64, Vec<Fault>),
    /// El correo ya no existe.
    Gone,
}
/// Guarda el borrador y lo deja en la bandeja de salida; quien lo envía es `tick`. Devuelve el
/// correo tal como ha quedado, también si ya estaba en marcha, y lo que haya que decir además.
async fn queue(
    db: &Database,
    me: &Me,
    f: &mut Fields,
    files: Vec<Upload>,
) -> Result<(Out, Told), Unsent> {
    let _turn = match claim(me, f).await {
        Ok(t) => t,
        Err(no) => return Err(Unsent::Refused(0, vec![no])),
    };
    if let Some(o) = already(me, f.b) {
        return Ok((o, Told::default()));
    }
    let (mut o, mut wrong) = match store_draft(db, me, f, files).await {
        Ok(x) => x,
        Err(no) => return Err(Unsent::Refused(0, vec![no])),
    };
    let plan = f.op == ComposeOp::Schedule;
    // Nada sale sin que se sepa lo que le falta: ya está guardado sin ello.
    let review = Review {
        plan: plan.then_some(f.cuando.as_str()),
        heeded: &f.visto,
    };
    wrong.extend(faults(db, me, &o, &review));
    wrong.sort_by_key(|x| x.field);
    let ready = me.sender(o.account).cloned().zip(departure(&review));
    let Some((a, due)) = ready.filter(|_| wrong.is_empty()) else {
        return Err(Unsent::Refused(o.id, wrong));
    };
    let paper = match carried::paper(db, &o) {
        Ok(p) => p,
        Err(no) => return Err(Unsent::Refused(o.id, vec![no])),
    };
    let marks = paper.as_ref().is_some_and(|p| p.draft);
    if o.again == 0 {
        o.again = carried::first(me, &o)
    }
    let offer = offer(db, me, &o).filter(|x| x.card == f.ficha);
    let (again, instead) = (o.again, again::instead(&o));
    // Desde aquí hasta marcar el presupuesto o la propuesta no se espera a nada: `tick` no puede colarse en medio.
    let moved = store().move_out(o.id, &OutState::EDITABLE, |o| {
        if let Some(p) = paper {
            p.put(o)
        }
        o.again = again;
        o.instead = instead;
        o.state = OutState::Scheduled;
        o.due = due;
        o.planned = plan;
        o.stalled = 0;
        o.error.clear();
        o.returns.clear();
        o.updated = now();
    });
    match moved {
        Ok(Some(o)) => {
            if marks && let Err(e) = carried::mark(db, &o) {
                let text = format!(
                    "No se ha podido marcar el presupuesto como «Enviado», y el correo no sale. {e}"
                );
                return Err(Unsent::Refused(
                    o.id,
                    vec![recalled(&o, Refusal::Broken, &text)],
                ));
            }
            if o.proposal != 0 {
                let no = match resolve(db, &o) {
                    Ok(true) => None,
                    Ok(false) => Some((
                        Refusal::Busy,
                        "La propuesta ya se ha contestado o descartado. Si aun así quieres escribir, revísalo y envíalo".to_owned(),
                    )),
                    Err(e) => Some((Refusal::Broken, format!("El correo no sale. {e}"))),
                };
                if let Some((why, text)) = no {
                    return Err(Unsent::Refused(o.id, vec![recalled(&o, why, &text)]));
                }
            }
            record_send(db, &a, &o, plan);
            let said = offer.map_or(Told::default(), |x| correct(db, &x, &o));
            let said = if marks { carried::said(&o, said) } else { said };
            Ok((o, said))
        }
        // Otra petición ganó la carrera: se informa del estado que haya quedado.
        Ok(None) => match store().out(o.id) {
            Ok(Some(o)) => Ok((o, Told::default())),
            _ => Err(Unsent::Gone),
        },
        Err(e) => Err(Unsent::Refused(
            o.id,
            vec![Fault::general(Refusal::Broken, &e)],
        )),
    }
}
/// Lo que tenía que quedar hecho a la vez no se ha podido hacer: el correo sale de la salida y vuelve a ser un
/// borrador. Si lleva un presupuesto y ni eso se pudiera guardar, a su hora no saldrá (`carried::halted`).
fn recalled(o: &Out, why: Refusal, text: &str) -> Fault {
    let _ = store().move_out(o.id, &[OutState::Scheduled], |o| {
        o.state = OutState::Draft;
        o.due = 0;
        o.proposal = 0;
        if let Some(k) = &mut o.quote {
            k.marks = false
        }
    });
    Fault::general(why, text)
}
/// Un segundo clic o una recarga llegan cuando el correo ya está en la salida: no se
/// guarda ni se programa de nuevo, solo se informa del estado.
fn already(me: &Me, id: u64) -> Option<Out> {
    if id == 0 {
        return None;
    }
    mine(me, id).filter(|o| {
        matches!(
            o.state,
            OutState::Scheduled | OutState::Sending | OutState::Sent | OutState::Unsure
        )
    })
}
/// Cuándo sale: a la hora elegida o tras el margen para deshacer. Nada si la hora no vale.
fn departure(r: &Review) -> Option<i64> {
    match r.plan {
        None => Some(now() + settings().undo as i64),
        Some(when) => parse_local(when).filter(|t| *t > now() + 60 && *t < now() + 366 * 86400),
    }
}
/// Deja constancia de quién envía, desde dónde y a cuántas personas.
fn record_send(db: &Database, a: &Account, o: &Out, plan: bool) {
    let action = if plan {
        org::Action::MailSchedule
    } else {
        org::Action::MailSend
    };
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(action, format!("Salida {}", o.id)).change(
            "",
            format!(
                "{} → {} · {}",
                a.address,
                count(o.to.len() + o.cc.len() + o.bcc.len(), "destinatario"),
                o.subject
            ),
        ),
    );
}
/// A quién se puede escribir, según se teclea: fichas que la persona ve y compañeros del equipo.
/// De cada uno, nombre, dirección y empresa.
fn suggest(me: &Me, q: &str) -> Vec<(String, String, String)> {
    let find = search::Query::new(q);
    let mut out = vec![];
    if q.trim().chars().count() >= 2 && !me.login.is_empty() && may_write() {
        let mut hits: Vec<&Card> = me
            .people
            .values()
            .filter(|c| !c.email.is_empty() && c.stage != Stage::Archived)
            .filter(|c| find.finds(&[&c.name, &c.email, &c.company]))
            .collect();
        hits.sort_by(|a, b| a.name.cmp(&b.name));
        for c in hits.into_iter().take(8) {
            out.push((c.name.clone(), c.email.clone(), c.company.clone()));
        }
        // A quien viene de una empresa de fuera no se le da la lista de correos del equipo.
        let live = org::live();
        let inside = live.org.place(&me.login) == org::Place::House;
        for u in live.org.users.iter().filter(|_| inside) {
            if out.len() >= 10 {
                break;
            }
            if u.status == org::Status::Active
                && address_ok(&u.email)
                && find.finds(&[&u.full(), &u.email])
            {
                out.push((u.full(), u.email.clone(), "Equipo".into()));
            }
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::deliver::failure;
    use super::draft::re;
    use super::*;
    #[test]
    fn asuntos() {
        assert_eq!(re("Re", "Presupuesto"), "Re: Presupuesto");
        assert_eq!(re("Re", "RE: Presupuesto"), "RE: Presupuesto");
        assert_eq!(re("RV", "Fwd: Presupuesto"), "Fwd: Presupuesto");
    }
    #[test]
    fn fallo_sin_certeza_no_se_reintenta() {
        let unknown = Fail {
            code: "network".into(),
            sent: None,
            ..Default::default()
        };
        assert_eq!(failure(&unknown).0, OutState::Unsure);
        let timeout = Fail {
            code: "network".into(),
            ..Default::default()
        };
        assert_eq!(failure(&timeout).0, OutState::Unsure);
        let no = Fail {
            code: "limit".into(),
            sent: Some(false),
            ..Default::default()
        };
        assert_eq!(failure(&no).0, OutState::Failed);
        let auth = Fail {
            code: "auth".into(),
            ..Default::default()
        };
        assert_eq!(failure(&auth).0, OutState::Failed);
    }
}
