//! Paso 6: resumen definitivo e importación. Aquí, qué hace falta para importar y qué ocurre al hacerlo.
use super::*;

mod pages;
pub use pages::{confirm, confirm_page};

/// Importación anterior del mismo archivo que sigue vigente.
fn repeated(db: &Database, kind: Kind, digest: &str) -> Option<Batch> {
    records::list::<Batch>(db, BATCHES)
        .unwrap_or_default()
        .into_iter()
        .rev()
        .find(|b| b.digest == digest && b.kind() == Some(kind) && b.state != BatchState::Undone)
}
/// Resultado de pulsar «Importar ahora».
enum Step {
    /// Hay una comprobación en marcha.
    Busy,
    /// No hay nada que importar: toca volver a la revisión.
    Review,
    /// Falta marcar una casilla; el aviso queda en el borrador.
    Unconfirmed,
    Done(u64),
    /// Los datos del CRM han cambiado desde la comprobación.
    Stale,
    Failed(String),
}
/// Comprueba que se puede importar y guarda el lote.
fn save(db: &Database, d: &mut Draft, f: &Fields) -> Step {
    if settle(d) {
        return Step::Busy;
    }
    let Some(a) = d.analysis.clone().filter(|a| a.counts.importable()) else {
        return Step::Review;
    };
    if !on(f, "confirmo") {
        d.notice = Some((
            false,
            "Marca la casilla de confirmación para importar.".into(),
        ));
        return Step::Unconfirmed;
    }
    if repeated(db, d.kind, &d.digest).is_some() && !on(f, "repetir") {
        d.notice = Some((false, "Este archivo ya se importó. Marca la casilla si de verdad quieres importarlo otra vez.".into()));
        return Step::Unconfirmed;
    }
    let saved = apply::commit(
        db,
        apply::Request {
            kind: d.kind,
            plan: &d.dir.join(format!("plan-{}.jsonl", d.ready)),
            review: &d.dir.join(format!("revision-{}.jsonl", d.ready)),
            stamp: &a.stamp,
            file: &d.file,
            digest: &d.digest,
            counts: &a.counts,
            who: &team::actor(),
            spent: a.ms,
        },
    );
    match saved {
        Ok(batch) => Step::Done(batch),
        Err(e) if e == apply::STALE => Step::Stale,
        Err(e) => Step::Failed(e),
    }
}
/// Los datos del CRM han cambiado: se comprueba el archivo otra vez para volver a la confirmación.
/// Devuelve si ha dado tiempo a terminar.
async fn recheck(db: &Db, id: &str) -> bool {
    with(id, |d| {
        d.resume_confirm = true;
        d.notice = Some((false, "Los datos del CRM han cambiado mientras revisabas el archivo. Lo hemos comprobado de nuevo: revisa el resumen y confirma otra vez. No se ha importado nada.".into()));
        launch(db, d)
    });
    let done = wait(id).await;
    if done {
        with(id, |d| d.resume_confirm = false);
    }
    done
}
/// Deja anotado en el borrador por qué no se ha importado.
fn note_failure(id: &str, e: &str) {
    with(id, |d| {
        d.notice = Some((false, format!("No se ha importado nada. {e}")))
    });
}
