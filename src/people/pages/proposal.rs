//! La propuesta que deja preparada el asistente, tal como se enseña en su conversación.
use super::*;
use org::RequestStatus;

/// Propuesta pendiente, con su botón de aprobar, para pintarla en el asistente.
pub fn card(id: u64, back_to: &str) -> String {
    let live = org::live();
    let Some(g) = team::grant() else {
        return String::new();
    };
    let Some(r) = live.org.requests.iter().find(|r| r.id == id) else {
        return String::new();
    };
    if r.by != g.login {
        return String::new();
    }
    if !r.open(org::now()) {
        return format!(
            "<article class=review><small>{}Propuesta de cambio en el equipo</small><h2>{}</h2><p class=muted>{}</p></article>",
            ui::icon("shield-check"),
            esc(&r.title),
            match r.status {
                RequestStatus::Approved => {
                    "Aprobada y aplicada. Queda anotada en el registro de actividad."
                }
                RequestStatus::Rejected => "Rechazada. No se ha cambiado nada.",
                RequestStatus::Pending | RequestStatus::Other(_) => {
                    "Ha caducado sin aplicarse. Vuelve a pedirla si la necesitas."
                }
            }
        );
    }
    let detail: String = r
        .detail
        .iter()
        .map(|d| format!("<li>{}</li>", esc(d)))
        .collect();
    format!(
        "<article class=review><small>{}Propuesta sin confirmar · cambio en el equipo</small><h2>{}</h2><ul>{detail}</ul><form method=post action='{BASE}/usuarios'><input type=hidden name=id value={}><input type=hidden name=volver value='{}'>{}<label class=wide><input type=checkbox required> He revisado el cambio y quiero aplicarlo</label>{}<button name=op value={} formnovalidate>Rechazar</button></form><small>Nada cambia hasta que lo apruebes. Queda anotado en el registro con origen «IA».</small></article>",
        ui::icon("shield-alert"),
        esc(&r.title),
        r.id,
        esc(back_to),
        auth::proof("Código de tu aplicación autenticadora", RECENT),
        button(Op::Approve, "primary", "Aprobar y aplicar"),
        Op::Reject,
    )
}
