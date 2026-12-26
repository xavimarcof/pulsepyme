//! Ajustes del correo: cuentas, acceso, sincronización, firmas, IA y capacidades.
//!
//! Las credenciales no pasan por aquí: viven cifradas en cada conector, fuera del proceso
//! del CRM. Aquí solo se guarda cómo se usa cada cuenta dentro del CRM.
use super::store::{Account, AccountState, Download, Operator, Proto};
use super::*;
use crate::states::choices;
use web::esc;

mod ops;
mod pages;
mod prefs;
use ops::{Halt, SetupOp, change};
pub use pages::{
    account, blind_note, checked, group_boxes, mine, mine_save, owner_options, page, people_boxes,
    progress, save,
};
use prefs::MineOp;

fn manage() -> bool {
    !team::preview()
        && (team::can(M::CorreoCuentas, A::Configurar) || team::can(M::Buzon, A::Configurar))
}
fn sign() -> bool {
    !team::preview() && (manage() || team::can(M::CorreoCuentas, A::Editar))
}
/// Quién puede abrir la pantalla de cuentas, aunque no pueda cambiar nada.
fn looks() -> bool {
    manage() || team::can(M::CorreoCuentas, A::Ver) || team::can(M::Buzon, A::Configurar)
}
/// Pregunta a los conectores qué cuentas tienen y qué permiten. Actualiza capacidades y
/// estado; una cuenta desconocida se registra sin acceso para nadie hasta que alguien con
/// permiso decide si es personal o compartida.
pub async fn discover() -> usize {
    let mut found = 0;
    for p in [Operator::Gmail, Operator::Imap] {
        if !provider::available(p) {
            continue;
        }
        let Ok(list) = provider::accounts(p).await else {
            continue;
        };
        for (address, state, caps) in list {
            if !address_ok(&address) {
                continue;
            }
            // Los conectores lo llaman «reauth»; en el CRM el estado es «reconectar».
            let gone = state == "reauth" || state == "reconectar";
            match store().account_by_address(&address) {
                // La misma dirección se atiende ahora por IMAP: manda lo que eligió la persona.
                Some(a) if a.provider == Operator::Imap && p != Operator::Imap => {}
                // Retirada a propósito, o en ello: que un operario la liste no la recupera.
                Some(a) if !a.active() => {}
                None if store().retired(&address) => {}
                Some(a) => {
                    if a.caps != caps
                        || a.provider != p
                        || (gone && a.state == AccountState::Ok)
                        || (!gone && a.state == AccountState::Reconnect && a.sync.error.is_empty())
                    {
                        let _ = store().edit_account(a.id, |a| {
                            a.caps = caps.clone();
                            a.provider = p;
                            if gone && a.state == AccountState::Ok {
                                a.state = AccountState::Reconnect;
                                a.sync.down = now()
                            } else if !gone
                                && a.state == AccountState::Reconnect
                                && a.sync.error.is_empty()
                            {
                                // Si fue una sincronización la que falló por credenciales,
                                // solo otra sincronización correcta lo da por resuelto.
                                a.state = AccountState::Ok
                            }
                        });
                    }
                }
                None => {
                    let _ = store().save_account(Account {
                        address,
                        provider: p,
                        state: if gone {
                            AccountState::Reconnect
                        } else {
                            AccountState::Ok
                        },
                        caps,
                        sync: store::Sync {
                            window: 30,
                            down: if gone { now() } else { 0 },
                            ..Default::default()
                        },
                        created: now(),
                        ..Default::default()
                    });
                    found += 1
                }
            }
        }
    }
    found
}
pub fn access(a: &Account) -> String {
    let live = org::live();
    if a.personal {
        let mut s = format!("Personal de {}", esc(&org::name_of(&a.owner)));
        if !a.users.is_empty() {
            s += &format!(
                " · delegado en {}",
                a.users
                    .iter()
                    .map(|u| esc(&org::name_of(u)))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        return s;
    }
    if a.everyone {
        return "Compartido · todas las personas con permiso de bandeja".into();
    }
    let mut who: Vec<String> = a.users.iter().map(|u| esc(&org::name_of(u))).collect();
    who.extend(
        a.groups
            .iter()
            .filter_map(|g| live.org.group(*g).map(|g| esc(&g.name))),
    );
    if who.is_empty() {
        "Sin configurar: nadie tiene acceso todavía".into()
    } else {
        format!("Compartido · {}", who.join(", "))
    }
}
/// ¿Le falta al titular el permiso para abrir su propio buzón? No viene con ningún rol.
pub fn blind(owner: &str) -> bool {
    let live = org::live();
    live.org
        .users
        .iter()
        .find(|u| u.login == owner)
        .is_some_and(|u| live.org.effective(u).0.get(M::BuzonPersonal, A::Ver) == perms::NONE)
}
/// Dónde se vuelve a dar acceso a una cuenta que el proveedor ha rechazado.
pub fn reconnect(a: &Account) -> Option<String> {
    if a.state != AccountState::Reconnect {
        return None;
    }
    Some(match a.provider {
        Operator::Gmail => format!("/crm/ajustes/correo/cuenta/{}#google", a.id),
        Operator::Imap | Operator::Other(_) => {
            format!("/crm/ajustes/correo/conectar?cuenta={}", a.id)
        }
    })
}
/// Lo mismo, solo para quien puede hacerlo.
pub fn way_back(a: &Account) -> Option<String> {
    reconnect(a).filter(|_| manage())
}
/// Una cuenta que ha dejado de funcionar, para quien puede arreglarla o escribe desde ella.
pub struct CutOff {
    pub id: u64,
    pub text: String,
    /// Dónde se vuelve a conectar, si la persona puede.
    pub fix: Option<String>,
}
/// Las que le tocan a esta persona. Quien ni la arregla ni la usa no recibe nada, ni su dirección. En «Ver como»
/// solo salen las que también usa quien mira (`Me::senders`).
pub fn cut_off(me: &Me) -> Vec<CutOff> {
    let list = store().accounts().into_iter();
    list.filter(|a| a.state == AccountState::Reconnect)
        .filter_map(|a| {
            let fix = way_back(&a);
            (fix.is_some() || me.sender(a.id).is_some()).then(|| CutOff {
                id: a.id,
                text: format!(
                    "{} no recibe ni envía correo{}",
                    a.address,
                    if a.sync.down > 0 {
                        format!(" desde el {}", day(a.sync.down))
                    } else {
                        String::new()
                    }
                ),
                fix,
            })
        })
        .collect()
}
/// Una cuenta para la que todavía nadie ha decidido quién la usa.
fn fresh(a: &Account) -> bool {
    !a.personal && !a.everyone && a.users.is_empty() && a.groups.is_empty()
}
pub fn is_active(live: &org::Live, login: &str) -> bool {
    live.org
        .by_login(login)
        .is_some_and(|u| u.status == org::Status::Active)
}
/// Las personas a las que se puede dar un buzón.
pub fn active(live: &org::Live) -> Vec<&org::User> {
    live.org
        .users
        .iter()
        .filter(|u| u.status == org::Status::Active)
        .collect()
}
/// Personas marcadas en el formulario, sin las que ya no están en activo.
pub fn chosen_people(f: &org::Fields, live: &org::Live) -> Vec<String> {
    f.list("persona")
        .into_iter()
        .filter(|l| is_active(live, l))
        .map(String::from)
        .take(100)
        .collect()
}
pub fn chosen_groups(f: &org::Fields, live: &org::Live) -> Vec<u64> {
    f.ids("grupo")
        .into_iter()
        .filter(|g| live.org.group(*g).is_some())
        .collect()
}
