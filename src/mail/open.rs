//! Abrir un mensaje: se completa su contenido si faltaba, se marca como leído y se reúne su
//! conversación.
use super::store::{self, Role};
use super::*;

/// Un mensaje abierto, tal como queda después de abrirlo.
pub(super) struct Opened {
    pub(super) m: Msg,
    /// Su conversación, por orden de fecha. Sin agrupar, solo él.
    pub(super) thread: Vec<Msg>,
    /// Por qué no se enseña el contenido completo, si falta.
    pub(super) note: Option<String>,
}
/// Abre un mensaje que la persona puede ver; `threads`, con el resto de su conversación.
pub(super) async fn open(db: &Db, me: &Me, id: u64, threads: bool) -> Option<Opened> {
    let mut m = me.msg(id)?;
    let a = me.account(m.account)?.clone();
    let note = if me.may(Do::Read, &m) {
        complete(db, &a, &m).await
    } else {
        None
    };
    if note.is_none() {
        m = me.msg(id)?;
    }
    // Abrir un mensaje lo marca como leído, si la persona puede marcar.
    if m.is(store::UNREAD) && me.may(Do::Mark, &m) && me.may(Do::Read, &m) {
        if let Some(done) = act::opened(me, m.id) {
            m = done;
        }
    }
    let mut thread: Vec<Msg> = if threads {
        store()
            .msgs(&store().thread(m.thread))
            .unwrap_or_default()
            .into_iter()
            .filter(|x| x.id == m.id || (x.account == m.account && me.may(Do::See, x)))
            .collect()
    } else {
        vec![m.clone()]
    };
    thread.sort_by_key(|x| (x.date, x.id));
    Some(Opened { m, thread, note })
}
/// Completa el contenido de un mensaje del que solo había metadatos o un cuerpo recortado.
pub(super) async fn complete(db: &Db, a: &Account, m: &Msg) -> Option<String> {
    if !(m.is(store::NOBODY) || m.is(store::PARTIAL)) {
        return None;
    }
    // Sin identificador del proveedor actual no hay nada que pedir: se enseña lo guardado.
    if m.pid.starts_with(store::LOST) {
        return Some(
            "El proveedor ya no ofrece el original de este mensaje. Se muestra la copia que guardaba el CRM.".into(),
        );
    }
    match provider::body(a, m).await {
        Ok(mut full) => {
            full.pid = m.pid.clone();
            full.meta = false;
            // Se conserva el estado local: solo se quiere el contenido.
            full.folder = Role::of(m.folder);
            full.path = m.path.clone();
            full.unread = m.is(store::UNREAD);
            full.starred = m.is(store::STAR);
            full.answered = m.is(store::ANSWERED);
            let linker = Linker::new(db);
            let _ = take(a, full, &linker, &rules::Set::default());
            None
        }
        Err(f) => Some(format!(
            "No se ha podido descargar el contenido completo. {}",
            f.text()
        )),
    }
}
