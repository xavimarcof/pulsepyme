//! Cambios que dejó preparados el asistente o un conector y que decide una persona.
use super::rules::*;
use super::*;

/// Aprobar o rechazar. Al aprobar se aplica con los permisos de quien aprueba, no con los
/// de quien lo pidió.
pub(super) fn decide(
    org: &mut Org,
    cx: &Ctx,
    f: &Fields,
    out: &mut Change,
    approve: bool,
) -> Out<()> {
    let id = f.id("id");
    let Some(req) = org.requests.iter().find(|r| r.id == id).cloned() else {
        return bad("Solicitud no encontrada.");
    };
    if req.own(&cx.g.login) {
        not_preview(cx)?;
    } else {
        need(cx, M::Usuarios, A::Aprobar)?;
    }
    if !req.open(cx.now) {
        return bad("La solicitud ya está resuelta o ha caducado.");
    }
    if approve {
        for fields in req.steps {
            let fields = Fields(fields);
            if !fields.op().proposable() {
                return deny("La solicitud contiene una operación no permitida.");
            }
            step(org, cx, &fields, out)?;
        }
        out.origin = Some(req.origin);
    }
    let (status, action, state) = if approve {
        (
            RequestStatus::Approved,
            Action::RequestApprove,
            "Aprobada y aplicada",
        )
    } else {
        (RequestStatus::Rejected, Action::RequestReject, "Rechazada")
    };
    if let Some(r) = org.requests.iter_mut().find(|r| r.id == id) {
        r.status = status;
        r.decided_by = cx.g.login.clone();
        r.decided_at = cx.now;
    }
    out.note(
        action,
        req.title,
        format!("Preparada por {} ({})", req.by, req.origin),
        state,
    );
    out.outcome.request = id;
    // Si se aplicó algo, el mensaje es el de esa operación.
    if !approve {
        out.outcome.message = "Solicitud rechazada. No se ha cambiado nada.".into()
    } else if out.outcome.message.is_empty() {
        out.outcome.message = "Solicitud aprobada.".into()
    }
    Ok(())
}
