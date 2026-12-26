//! El correo dentro del CRM: ficha del remitente, vínculos, altas a partir de un mensaje,
//! notas internas y avisos.
//!
//! Regla de oro: un correo solo se vincula solo cuando su dirección coincide exactamente con
//! la de una única ficha. Los parecidos de nombre o de dominio se enseñan como sugerencia y
//! los decide una persona. Nada de lo que aparece aquí se muestra si la persona no puede ver
//! la ficha por sus propios permisos.
use super::store::{self, Cat, Msg};
use super::*;
use crate::states::{choices, states};

mod actions;
mod pages;
use actions::{Act, LinkOp, carry_out};
pub use pages::{panel, run};

/// Dominios de correo gratuito: coincidir en ellos no dice nada sobre la empresa.
const FREE: [&str; 14] = [
    "gmail.com",
    "googlemail.com",
    "hotmail.com",
    "hotmail.es",
    "outlook.com",
    "outlook.es",
    "live.com",
    "yahoo.com",
    "yahoo.es",
    "icloud.com",
    "me.com",
    "proton.me",
    "protonmail.com",
    "telefonica.net",
];
fn domain(address: &str) -> &str {
    address.rsplit_once('@').map_or("", |x| x.1)
}
/// Sugerencias: misma dirección en varias fichas, o mismo dominio de empresa.
/// Son solo eso; el vínculo lo decide quien mira.
fn hints<'a>(me: &'a Me, address: &str) -> Vec<(u64, &'a Card, &'static str)> {
    let host = domain(address);
    let mut hints = vec![];
    for (id, c) in &me.people {
        if c.stage == Stage::Archived {
            continue;
        }
        if !address.is_empty() && c.email == address {
            hints.push((*id, c, "misma dirección"))
        } else if !host.is_empty() && !FREE.contains(&host) && domain(&c.email) == host {
            hints.push((*id, c, "mismo dominio"))
        }
    }
    hints.sort_by_key(|h| (h.2 != "misma dirección", h.0));
    hints
}
/// La otra parte de la conversación: quien escribe o, en un enviado, el primer destinatario.
fn other(m: &Msg) -> store::Addr {
    if m.outbound() {
        m.to.first().cloned().unwrap_or_default()
    } else {
        m.from.clone()
    }
}

// ── Avisos ──
states! {
    /// Avisos de correo que elige cada persona, en el orden en que se ofrecen.
    pub enum Notice {
        Any = "nuevos",
        Clients = "clientes",
        Quotes = "presupuestos",
        Accepted = "aceptados",
        Urgent = "urgentes",
        Assigned = "asignadas",
        FollowUps = "seguimientos",
        Bounced = "devueltos",
    }
}
impl Notice {
    pub fn label(self) -> &'static str {
        match self {
            Notice::Any => "Cualquier correo nuevo en la bandeja de entrada",
            Notice::Clients => "Respuestas de clientes y contactos con ficha",
            Notice::Quotes => "Solicitudes de presupuesto",
            Notice::Accepted => "Presupuestos aceptados",
            Notice::Urgent => "Correos urgentes",
            Notice::Assigned => "Conversaciones que me asignan",
            Notice::FollowUps => "Seguimientos vencidos (envíos sin respuesta en tres días)",
            Notice::Bounced => "Correos míos que rebotan o no llegan a salir",
            Notice::Other(_) => "",
        }
    }
}
/// Los de quien todavía no ha elegido.
const DEFAULT: [Notice; 5] = [
    Notice::Clients,
    Notice::Quotes,
    Notice::Accepted,
    Notice::Urgent,
    Notice::Assigned,
];
/// El de los correos propios vino después: quien eligió antes no dijo que no, así que lo que se
/// apunta aparte es que no lo quiere.
fn unwanted(login: &str) -> String {
    format!("sinrebotes|{login}")
}
pub fn wanted(login: &str) -> Vec<Notice> {
    let mut list: Vec<Notice> = store()
        .meta(&format!("avisos|{login}"))
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| DEFAULT.to_vec());
    list.retain(|n| *n != Notice::Bounced);
    if store().meta(&unwanted(login)).is_none_or(|v| v.is_empty()) {
        list.push(Notice::Bounced)
    }
    list
}
pub fn want(login: &str, list: &[Notice]) -> Res<()> {
    let no = if list.contains(&Notice::Bounced) {
        ""
    } else {
        "1"
    };
    store().set_meta(&unwanted(login), no)?;
    let list = serde_json::to_string(list).map_err(err)?;
    store().set_meta(&format!("avisos|{login}"), &list)
}
/// Claves de lo que hay que avisar a la persona de la petición. El aviso que sale hacia el
/// teléfono no lleva remitente, asunto ni texto: solo dice que hay correo. Lo que una
/// persona no puede ver no genera aviso. Con `mine`, solo lo suyo: su buzón, lo que tiene asignado y lo
/// de sus fichas; quien pregunta ya trae recortado el alcance de lo demás.
pub fn alerts(db: &Database, mine: bool) -> Vec<String> {
    if !ready() {
        return vec![];
    }
    let mut me = me(db);
    if mine {
        // Un buzón personal que le han delegado sigue siendo de otra persona.
        for a in me.accounts.iter().filter(|a| a.owner != me.login) {
            me.vis.full.remove(&a.id);
        }
    }
    // Que un mensaje sea de alguien con ficha solo se dice a quien ve esa ficha.
    let known = |r: &store::Row| r.contact != 0 && me.people.contains_key(&r.contact);
    let want = wanted(&me.login);
    let has = |k: Notice| want.contains(&k);
    let since = now() - 3 * 86400;
    let mut out = vec![];
    // Los correos propios que no llegan, tenga o no bandeja.
    if has(Notice::Bounced) {
        let fresh = bounce::news(&me).into_iter().filter(|n| n.fresh);
        out.extend(fresh.map(|n| format!("correo2:rebote:{}:{}", n.key, n.at)));
    }
    if me.accounts.is_empty() || want.is_empty() {
        return out;
    }
    store().scan(|r| {
        if r.date < since || out.len() >= 200 {
            return false;
        }
        if r.folder != store::INBOX
            || !r.is(store::UNREAD)
            || r.is(store::OUTBOUND)
            || !me.vis.sees(r)
        {
            return true;
        }
        let cat = r.cat();
        let hit = (has(Notice::Any) && !cat.automatic())
            || (has(Notice::Clients) && known(r) && !cat.automatic())
            || (has(Notice::Quotes) && cat == Cat::Quote)
            || (has(Notice::Accepted) && cat == Cat::Accepted)
            || (has(Notice::Urgent) && cat == Cat::Urgent)
            || (has(Notice::Assigned) && *r.assigned == *me.login);
        if hit {
            out.push(format!("correo2:{}", r.id))
        }
        true
    });
    if has(Notice::FollowUps) {
        let q = store::Query {
            view: store::View::FollowUp,
            threads: true,
            ..Default::default()
        };
        let hits = store().list(&q, &me.vis, &me.cards, &me.login, 0, 50).hits;
        let mut late: std::collections::BTreeMap<u64, bool> =
            hits.iter().map(|h| (h.thread, false)).collect();
        store().scan(|r| {
            if let Some(linked) = late.get_mut(&r.thread) {
                *linked |= known(r) && me.vis.sees(r)
            }
            true
        });
        for (thread, _) in late.into_iter().filter(|(_, linked)| *linked) {
            out.push(format!("correo2:seg:{thread}"))
        }
    }
    out
}
