//! Lo que se puede hacer con un correo de la bandeja de salida: pararlo, descartarlo, comprobar si
//! salió o darlo por enviado.
use super::*;
use crate::mail::store::NO_COPY;

/// ¿Ve la persona este envío en la bandeja de salida? Los suyos siempre; los programados
/// por otros en buzones compartidos, solo quien puede cancelarlos (y sin el texto).
pub(super) fn sees_out(me: &Me, o: &Out) -> bool {
    if o.invites != 0 {
        return false;
    }
    o.author == me.login
        || (o.state == OutState::Scheduled
            && team::can(M::CorreoProgramado, A::Eliminar)
            && me.sender(o.account).is_some_and(|a| !a.personal))
}
choices! {
    /// Lo que se puede hacer con un correo de la bandeja de salida.
    pub enum OutOp {
        /// Parar uno que está a punto de salir.
        Undo = "deshacer",
        /// Parar uno programado para otro momento.
        Cancel = "cancelar",
        Discard = "descartar",
        /// Preguntar al proveedor si salió.
        Check = "comprobar",
        /// La persona sabe que salió.
        Sent = "enviado",
        /// La persona sabe que no salió.
        Retry = "reintentar",
    }
}
/// Por dónde sigue la persona después de actuar sobre un envío.
pub(super) enum Next {
    /// En la lista, a la altura del envío.
    Row,
    /// En la lista: el envío ya no está.
    List,
    /// En el redactor: el correo vuelve a ser un borrador.
    Draft,
}
/// Lo que se le dice a la persona, y si es una buena noticia.
#[derive(Default)]
pub(super) struct Told {
    pub(super) text: String,
    pub(super) good: bool,
}
impl Told {
    pub(super) fn good(text: &str) -> Told {
        Told {
            text: text.to_owned(),
            good: true,
        }
    }
    pub(super) fn bad(text: &str) -> Told {
        Told {
            good: false,
            ..Told::good(text)
        }
    }
}
/// Hace lo que se pide con un envío que la persona ve. Devuelve lo que se le dice y por dónde
/// sigue.
pub(super) async fn carry_out(
    db: &Database,
    me: &Me,
    o: &Out,
    op: OutOp,
) -> Result<(Told, Next), Refusal> {
    let (id, own) = (o.id, o.author == me.login);
    let mut next = Next::Row;
    let said = match op {
        // Deshacer un envío inmediato o cancelar uno programado: vuelve a ser un borrador.
        OutOp::Undo | OutOp::Cancel => {
            if undo(db, id, own) {
                if own {
                    next = Next::Draft;
                }
                let also = carried::unmark(db, o);
                if also.text.is_empty() {
                    Told::good("Envío cancelado: el correo vuelve a ser un borrador")
                } else {
                    also
                }
            } else {
                Told::bad("Ya no se puede deshacer: el correo ya ha salido o está saliendo")
            }
        }
        OutOp::Discard if own => {
            if o.state.editable() || o.state == OutState::Sent {
                let left = carried::orphan(o);
                let _ = store().drop_out(id);
                next = Next::List;
                left.map_or(Told::good("Descartado"), |text| Told::bad(&text))
            } else {
                Told::bad(
                    "No se puede descartar un correo que está saliendo o pendiente de comprobar",
                )
            }
        }
        OutOp::Check if own && o.state == OutState::Unsure => {
            let Some(a) = me.sender(o.account).cloned() else {
                return Err(Refusal::Forbidden);
            };
            check(db, &a, o).await
        }
        OutOp::Sent if own && o.state == OutState::Unsure => {
            let moved = store().move_out(id, &[OutState::Unsure], |o| {
                o.state = OutState::Sent;
                o.error = "Marcado como enviado a mano".into();
                o.updated = now();
            });
            if let Ok(Some(o)) = &moved {
                gone(db, o)
            }
            Told::good("Marcado como enviado")
        }
        // Reintentar es una decisión humana y vuelve a pasar por el redactor.
        OutOp::Retry if own && o.state == OutState::Unsure => {
            retry(db, id);
            next = Next::Draft;
            Told::good("El correo vuelve a ser un borrador. Revísalo y envíalo de nuevo si procede")
        }
        _ => return Err(Refusal::Invalid),
    };
    Ok((said, next))
}
/// Un envío que aún no ha salido vuelve a ser un borrador (o queda cancelado, si es de otra
/// persona). Falso si ya no se puede: ha salido o está saliendo.
fn undo(db: &Database, id: u64, own: bool) -> bool {
    let ok = store()
        .move_out(id, &[OutState::Scheduled], |o| {
            o.state = if own {
                OutState::Draft
            } else {
                OutState::Cancelled
            };
            o.due = 0;
            o.planned = false;
            o.stalled = 0;
            o.error.clear();
            o.updated = now();
        })
        .ok()
        .flatten()
        .is_some();
    if ok {
        org::record(
            db,
            &team::login(),
            org::Origin::Interface,
            org::Draft::new(org::Action::MailCancel, format!("Salida {id}"))
                .change(OutState::Scheduled.text(), "cancelado antes de salir"),
        );
    }
    ok
}
/// Se ha sabido después que este correo salió: si reenviaba otro, aquel ya está arreglado.
fn gone(db: &Database, o: &Out) {
    deliver::noted(db, o);
    if o.again != 0 {
        let copy = store().sent_as(o.account, &o.mid).unwrap_or_default();
        let copy = copy.first().map_or(NO_COPY, |m| m.id);
        bounce::resent(o.again, copy, &o.instead)
    }
}
/// Pregunta al proveedor si un envío de resultado dudoso llegó a salir.
async fn check(db: &Database, a: &Account, o: &Out) -> Told {
    match provider::check(a, &o.mid).await {
        Ok(Some(pid)) => {
            let moved = store().move_out(o.id, &[OutState::Unsure], |o| {
                o.state = OutState::Sent;
                o.receipt = pid;
                o.error.clear();
                o.updated = now();
            });
            // Mientras se preguntaba lo ha podido apuntar otra pestaña: una vez basta.
            if let Ok(Some(o)) = &moved {
                gone(db, o)
            }
            Told::good("Comprobado: el correo sí salió")
        }
        Ok(None) => Told::bad(
            "El proveedor no encuentra el correo entre los enviados. Mira en Enviados antes de decidir",
        ),
        Err(e) => Told::bad(&format!("No se ha podido comprobar. {}", e.text())),
    }
}
/// La persona decide que no salió: vuelve al redactor como un envío distinto.
fn retry(db: &Database, id: u64) {
    let _ = store().move_out(id, &[OutState::Unsure], |o| {
        o.state = OutState::Draft;
        o.error.clear();
        o.updated = now();
        // Es otro envío: clave e identificador de mensaje nuevos.
        o.round += 1;
        o.mid.clear();
        o.receipt.clear();
    });
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(org::Action::MailRetry, format!("Salida {id}"))
            .change(OutState::Unsure.text(), "borrador para reenviar a mano"),
    );
}
