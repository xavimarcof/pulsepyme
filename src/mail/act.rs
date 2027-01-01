//! Acciones sobre mensajes: leído, destacado, archivar, papelera, spam, recuperar,
//! categoría, etiquetas y asignación. Una a una o en bloque.
//!
//! El cambio se aplica primero en el CRM y se encola para el proveedor. Si el proveedor no
//! lo admite (falta `gmail.modify`, por ejemplo) el cambio queda guardado solo en el CRM y
//! la sincronización lo respeta. Nada se borra definitivamente desde aquí.
use super::store::{self, Cat, Msg, Op, Pending};
use super::*;
use crate::states::choices;
use std::sync::Mutex;

mod pages;
pub use pages::{run, toast};

/// Estado anterior de los mensajes de la última acción de cada persona.
struct Undo {
    at: i64,
    /// (mensaje, carpeta, leído+destacado, estado local)
    items: Vec<(u64, u8, u8, u8)>,
}
static UNDO: Mutex<Option<HashMap<String, Undo>>> = Mutex::new(None);
const UNDO_SECS: i64 = 120;

choices! {
    /// Lo que se puede pedir sobre los mensajes elegidos, desde la lista o con uno abierto.
    pub enum MailOp {
        Read = "leido",
        Unread = "noleido",
        Star = "destacar",
        Unstar = "nodestacar",
        Archive = "archivar",
        Trash = "papelera",
        Spam = "spam",
        Restore = "recuperar",
        Category = "categoria",
        Label = "etiquetar",
        Unlabel = "quitar",
        Assign = "asignar",
        /// Mover a una carpeta propia del buzón.
        Folder = "carpeta",
        /// Volver atrás la última acción de la persona.
        Undo = "deshacer",
    }
}
impl MailOp {
    /// Permiso que pide sobre cada mensaje. «Carpeta» y «deshacer» van por su cuenta.
    fn need(self) -> Option<Do> {
        match self {
            MailOp::Read
            | MailOp::Unread
            | MailOp::Star
            | MailOp::Unstar
            | MailOp::Category
            | MailOp::Label
            | MailOp::Unlabel => Some(Do::Mark),
            MailOp::Archive => Some(Do::Archive),
            MailOp::Trash | MailOp::Spam => Some(Do::Trash),
            MailOp::Restore => Some(Do::Restore),
            MailOp::Assign => Some(Do::Assign),
            MailOp::Folder | MailOp::Undo | MailOp::Unknown => None,
        }
    }
    /// El cambio que hay que llevar al proveedor, si también lo guarda.
    fn remote(self) -> Option<Pending> {
        match self {
            MailOp::Read => Some(Pending::Read),
            MailOp::Unread => Some(Pending::Unread),
            MailOp::Star => Some(Pending::Star),
            MailOp::Unstar => Some(Pending::Unstar),
            MailOp::Archive | MailOp::Trash | MailOp::Spam | MailOp::Restore => Some(Pending::Move),
            MailOp::Category
            | MailOp::Label
            | MailOp::Unlabel
            | MailOp::Assign
            | MailOp::Folder
            | MailOp::Undo
            | MailOp::Unknown => None,
        }
    }
    /// Cómo se anota en el registro de actividad, si se anota.
    fn logged(self) -> Option<org::Action> {
        match self {
            MailOp::Trash => Some(org::Action::MailTrash),
            MailOp::Spam => Some(org::Action::MailSpam),
            MailOp::Assign => Some(org::Action::MailAssign),
            MailOp::Category => Some(org::Action::MailCategory),
            _ => None,
        }
    }
    /// Cambia el mensaje de carpeta.
    fn moves(self) -> bool {
        self.remote() == Some(Pending::Move)
    }
}
fn target(op: MailOp, m: &Msg) -> u8 {
    match op {
        MailOp::Archive => store::ARCHIVE,
        MailOp::Trash => store::TRASH,
        MailOp::Spam => store::SPAM,
        _ if m.outbound() => store::SENT,
        _ => store::INBOX,
    }
}
/// ¿Puede el proveedor de la cuenta reflejar este cambio?
pub(super) fn reflects(a: &Account, what: Pending, folder: u8) -> bool {
    sync::change_of(what, folder).is_some_and(|(c, _)| provider::can(&a.caps, &c))
}
/// Amplía la selección a la conversación entera cuando la bandeja agrupa por conversaciones.
fn widen(me: &Me, ids: &[u64], op: MailOp) -> Vec<u64> {
    let mut out: Vec<u64> = vec![];
    for id in ids {
        let Some(m) = me.msg(*id) else { continue };
        let mut group = vec![m.id];
        for other in store().msgs(&store().thread(m.thread)).unwrap_or_default() {
            if other.id == m.id || other.account != m.account || other.folder == store::DRAFTS {
                continue;
            }
            let joins = match op {
                MailOp::Archive => other.folder == store::INBOX,
                MailOp::Trash => other.folder != store::TRASH,
                MailOp::Spam => {
                    matches!(other.folder, store::INBOX | store::ARCHIVE | store::OTHER)
                }
                MailOp::Restore | MailOp::Read | MailOp::Unread => other.folder == m.folder,
                MailOp::Assign => true,
                MailOp::Star
                | MailOp::Unstar
                | MailOp::Category
                | MailOp::Label
                | MailOp::Unlabel
                | MailOp::Folder
                | MailOp::Undo
                | MailOp::Unknown => false,
            };
            if joins {
                group.push(other.id)
            }
        }
        for g in group {
            if !out.contains(&g) {
                out.push(g)
            }
        }
    }
    out.truncate(2000);
    out
}
/// ¿Puede la persona llevar el mensaje a esta carpeta? Pide lo mismo que el botón que hace eso: tirar, sacar
/// de la papelera, del spam o del archivo, o archivar.
pub(super) fn may_move(me: &Me, m: &Msg, to: u8) -> bool {
    let what = match (m.folder, to) {
        (_, store::TRASH | store::SPAM) => Do::Trash,
        (store::TRASH | store::SPAM, _) | (store::ARCHIVE, store::INBOX) => Do::Restore,
        _ => Do::Archive,
    };
    me.may(what, m)
}
/// Mueve los mensajes a una carpeta real del buzón. Se hace en el proveedor en el momento:
/// si no lo confirma, en el CRM no cambia nada.
async fn to_folder(me: &Me, ids: &[u64], path: &str) -> Result<usize, String> {
    let mut list: Vec<Msg> = ids
        .iter()
        .take(100)
        .filter_map(|id| me.msg(*id))
        .filter(|m| m.path != path && m.folder != store::DRAFTS)
        .collect();
    let Some(a) = list.first().and_then(|m| me.account(m.account)) else {
        return Ok(0);
    };
    let Some(dir) = a.known.iter().find(|f| f.path == path) else {
        return Err("Esa carpeta no existe en el buzón".into());
    };
    list.retain(|m| may_move(me, m, dir.code()));
    if list.is_empty() {
        return Ok(0);
    }
    if !a.caps.folders || !a.active() || list.iter().any(|m| m.account != a.id) {
        return Err(
            "Los mensajes son de buzones distintos o el proveedor no permite moverlos".into(),
        );
    }
    let refs: Vec<&Msg> = list.iter().collect();
    let moved = provider::modify(
        a,
        &refs,
        &provider::Change {
            path: Some(path.to_owned()),
            ..Default::default()
        },
    )
    .await
    .map_err(|f| f.text().to_owned())?;
    let mut n = 0;
    for (old, new, to) in moved {
        if let Some(m) = list.iter().find(|m| m.pid == old) {
            let _ = store().repid(m.id, &new, &to);
            let _ = store().edit(m.id, |m| {
                m.folder = dir.code();
                m.hold &= !store::HOLD_FOLDER;
            });
            n += 1;
        }
    }
    Ok(n)
}
/// Aplica `op` a los mensajes que la persona puede tocar. Devuelve los mensajes cambiados.
pub async fn apply(me: &Me, ids: &[u64], op: MailOp, arg: &str) -> Vec<Msg> {
    change(me, ids, op, arg, true)
}
/// Marca como leído al abrir: no ocupa el «deshacer» de la persona.
pub fn opened(me: &Me, id: u64) -> Option<Msg> {
    change(me, &[id], MailOp::Read, "", false)
        .into_iter()
        .next()
}
fn change(me: &Me, ids: &[u64], op: MailOp, arg: &str, undoable: bool) -> Vec<Msg> {
    let Some(what) = op.need() else {
        return vec![];
    };
    let mut allowed: Vec<Msg> = ids
        .iter()
        .filter_map(|id| me.msg(*id))
        .filter(|m| me.may(what, m))
        .collect();
    // Lo que ya está como se pide no se toca (ni genera trabajo para el proveedor).
    allowed.retain(|m| match op {
        MailOp::Read => m.is(store::UNREAD),
        MailOp::Unread => !m.is(store::UNREAD),
        MailOp::Star => !m.is(store::STAR),
        MailOp::Unstar => m.is(store::STAR),
        MailOp::Archive | MailOp::Trash | MailOp::Spam | MailOp::Restore => {
            m.folder != target(op, m) && m.folder != store::DRAFTS
        }
        MailOp::Category
        | MailOp::Label
        | MailOp::Unlabel
        | MailOp::Assign
        | MailOp::Folder
        | MailOp::Undo
        | MailOp::Unknown => true,
    });
    if allowed.is_empty() {
        return vec![];
    }
    let arg = arg.trim();
    let cat = Cat::parse(arg);
    match op {
        MailOp::Category if cat.is_none() => return vec![],
        MailOp::Label | MailOp::Unlabel if arg.is_empty() || arg.chars().count() > 30 => {
            return vec![];
        }
        // A quien no ve esa bandeja no le llegaría nunca.
        MailOp::Assign if !arg.is_empty() => {
            allowed.retain(|m| {
                let a = me.account(m.account);
                a.is_some_and(|a| readers(a).iter().any(|(l, _)| l == arg))
            });
            if allowed.is_empty() {
                return vec![];
            }
        }
        _ => {}
    }
    let keep: Vec<(u64, u8, u8, u8)> = allowed
        .iter()
        .map(|m| {
            (
                m.id,
                m.folder,
                m.flags & (store::UNREAD | store::STAR),
                m.hold,
            )
        })
        .collect();
    let list: Vec<u64> = allowed.iter().map(|m| m.id).collect();
    let done = store()
        .edit_many(&list, |m| match op {
            MailOp::Read => {
                m.flags &= !store::UNREAD;
                m.hold |= store::HOLD_READ
            }
            MailOp::Unread => {
                m.flags |= store::UNREAD;
                m.hold |= store::HOLD_READ
            }
            MailOp::Star => {
                m.flags |= store::STAR;
                m.hold |= store::HOLD_STAR
            }
            MailOp::Unstar => {
                m.flags &= !store::STAR;
                m.hold |= store::HOLD_STAR
            }
            MailOp::Archive | MailOp::Trash | MailOp::Spam | MailOp::Restore => {
                m.folder = target(op, m);
                m.hold |= store::HOLD_FOLDER
            }
            MailOp::Category => {
                m.cat = cat.unwrap_or_default();
                // La ha puesto una persona: deja de ser una sugerencia.
                m.cat_ok = !m.cat.unset()
            }
            MailOp::Label => {
                if m.labels.len() < 8 && !m.labels.iter().any(|l| l.eq_ignore_ascii_case(arg)) {
                    m.labels.push(arg.to_owned())
                }
            }
            MailOp::Unlabel => m.labels.retain(|l| l != arg),
            MailOp::Assign => m.assigned = arg.to_owned(),
            MailOp::Folder | MailOp::Undo | MailOp::Unknown => {}
        })
        .unwrap_or_default();
    if let Some(what) = op.remote() {
        for m in &done {
            let Some(a) = me.account(m.account) else {
                continue;
            };
            if m.pid.is_empty() || !reflects(a, what, m.folder) {
                // El proveedor no admite el cambio: queda como estado local, a la vista.
                continue;
            }
            let _ = store().push_op(Op {
                account: m.account,
                msg: m.id,
                what,
                target: m.folder,
                ..Default::default()
            });
        }
        if undoable && let Ok(mut u) = UNDO.lock() {
            u.get_or_insert_with(HashMap::new).insert(
                me.login.clone(),
                Undo {
                    at: now(),
                    items: keep,
                },
            );
        }
    }
    if op == MailOp::Label {
        let mut all: Vec<String> = store()
            .meta("etiquetas")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        if all.len() < 200 && !all.iter().any(|l| l == arg) {
            all.push(arg.to_owned());
            all.sort();
            let _ = store().set_meta(
                "etiquetas",
                &serde_json::to_string(&all).unwrap_or_default(),
            );
        }
    }
    done
}
/// Deshace la última acción de la persona, si sigue reciente.
pub async fn undo(me: &Me) -> usize {
    let taken = UNDO
        .lock()
        .ok()
        .and_then(|mut u| u.as_mut().and_then(|u| u.remove(&me.login)));
    let Some(u) = taken.filter(|u| now() - u.at <= UNDO_SECS) else {
        return 0;
    };
    let mut n = 0;
    for (id, folder, flags, hold) in u.items {
        let Some(m) = me.msg(id) else { continue };
        let Some(a) = me.account(m.account) else {
            continue;
        };
        let moved = m.folder != folder;
        let read = (m.flags ^ flags) & store::UNREAD != 0;
        let star = (m.flags ^ flags) & store::STAR != 0;
        if !(moved || read || star) {
            continue;
        }
        let Ok(m) = store().edit(id, |m| {
            m.folder = folder;
            m.flags = (m.flags & !(store::UNREAD | store::STAR)) | flags;
            // Si el cambio llegó al proveedor, la vuelta atrás también es un cambio pendiente.
            m.hold = hold
                | if moved { store::HOLD_FOLDER } else { 0 }
                | if read { store::HOLD_READ } else { 0 }
                | if star { store::HOLD_STAR } else { 0 };
        }) else {
            continue;
        };
        n += 1;
        let push = |what: Pending| {
            if !m.pid.is_empty() && reflects(a, what, folder) {
                let _ = store().push_op(Op {
                    account: m.account,
                    msg: m.id,
                    what,
                    target: folder,
                    ..Default::default()
                });
            }
        };
        if moved {
            push(Pending::Move);
        }
        if read {
            push(if flags & store::UNREAD != 0 {
                Pending::Unread
            } else {
                Pending::Read
            });
        }
        if star {
            push(if flags & store::STAR != 0 {
                Pending::Star
            } else {
                Pending::Unstar
            });
        }
    }
    n
}
/// ¿Tiene la persona algo que deshacer ahora mismo?
pub fn pending(login: &str) -> bool {
    UNDO.lock()
        .ok()
        .and_then(|u| {
            u.as_ref()
                .and_then(|u| u.get(login).map(|x| now() - x.at <= UNDO_SECS))
        })
        .unwrap_or(false)
}
/// Hace lo que se pide con los mensajes elegidos y lo anota. Con `whole`, sobre sus
/// conversaciones enteras. Devuelve cuántos han cambiado y si el cambio se queda en el CRM.
async fn carry_out(
    db: &Database,
    me: &Me,
    mut list: Vec<u64>,
    op: MailOp,
    arg: &str,
    whole: bool,
) -> (usize, bool) {
    if whole {
        list = widen(me, &list, op);
    }
    let done = apply(me, &list, op, arg).await;
    let local = op.remote().is_some_and(|what| {
        !done.is_empty()
            && done.iter().all(|m| {
                me.account(m.account)
                    .is_none_or(|a| !reflects(a, what, m.folder))
            })
    });
    if let Some(action) = op.logged().filter(|_| !done.is_empty()) {
        org::record(
            db,
            &team::login(),
            org::Origin::Interface,
            org::Draft::new(action, count(done.len(), "mensaje")).change("", arg),
        );
    }
    (done.len(), local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use perms::{ALL, Cells, Grant, OWN};

    /// Mover a una carpeta no puede hacer lo que la persona no puede hacer con su botón.
    #[test]
    fn mover_de_carpeta_pide_lo_mismo_que_cada_boton() {
        use store::{ARCHIVE, INBOX, OTHER, SPAM, TRASH};
        let me = Me {
            accounts: vec![Account {
                id: 1,
                state: store::AccountState::Ok,
                ..Default::default()
            }],
            vis: store::Vis {
                accounts: [1].into_iter().collect(),
                full: [1].into_iter().collect(),
                ..Default::default()
            },
            ..Default::default()
        };
        let msg = |folder, assigned: &str| Msg {
            account: 1,
            folder,
            assigned: assigned.into(),
            ..Default::default()
        };
        // Carlos archiva en todo el buzón, y tira y recupera solo en lo suyo.
        let mut cells = Cells::default();
        for (a, scope) in [
            (A::Ver, ALL),
            (A::Archivar, ALL),
            (A::Eliminar, OWN),
            (A::Restaurar, OWN),
        ] {
            cells.set(M::Buzon, a, scope);
        }
        let carlos = team::Principal::User(Arc::new(Grant {
            login: "carlos".into(),
            cells,
            ..Default::default()
        }));
        team::USER.sync_scope(carlos, || {
            for (from, to, others) in [
                (INBOX, ARCHIVE, true),
                (INBOX, OTHER, true),
                (ARCHIVE, OTHER, true),
                (INBOX, TRASH, false),
                (OTHER, SPAM, false),
                (TRASH, INBOX, false),
                (SPAM, OTHER, false),
                (ARCHIVE, INBOX, false),
            ] {
                assert!(may_move(&me, &msg(from, "carlos"), to), "{from} → {to}");
                assert_eq!(
                    may_move(&me, &msg(from, "laura"), to),
                    others,
                    "{from} → {to}"
                );
            }
        });
    }
}
