//! Las pantallas de los ajustes del correo, una por archivo. Aquí, las piezas que comparten y el
//! progreso de las descargas.
use super::*;

mod account;
mod mine;
mod overview;
mod save;
pub use account::account;
pub use mine::{mine, mine_save};
pub use overview::page;
pub use save::save;

/// Se dice donde se puede remediar, a la vista de quien administra.
pub fn blind_note(owner: &str) -> String {
    format!(
        "<p class='mnote warn' role=alert>{} todavía no puede abrirlo: su perfil no incluye el permiso «Buzón personal». Concédeselo en <a class=und href='/crm/ajustes/equipo'>Equipo y permisos</a>.</p>",
        esc(&org::name_of(owner))
    )
}
/// Fase de la cuenta: cuando cambia, la página se vuelve a pintar entera.
fn phase(a: &Account) -> String {
    format!(
        "{}{}{}{}",
        a.state,
        a.sync.ready as u8,
        a.sync.paused as u8,
        !a.sync.error.is_empty() as u8
    )
}
/// Estado de todas las cuentas para refrescar la pantalla sin recargarla.
pub async fn progress() -> Result<Response, StatusCode> {
    if !looks() {
        return Err(StatusCode::FORBIDDEN);
    }
    let mut out = serde_json::Map::new();
    for a in store().accounts() {
        out.insert(
            a.id.to_string(),
            serde_json::json!({
                "text": sync::status(&a).1,
                "pct": sync::percent(&a),
                "moving": sync::busy(a.id) || a.state == AccountState::Wiping || (!a.sync.ready && sync::automatic(&a)),
                "key": phase(&a),
            }),
        );
    }
    Ok(axum::Json(out).into_response())
}
/// Aviso de la operación que acaba de hacerse.
fn notice(q: &HashMap<String, String>) -> String {
    q.get("aviso").map_or(String::new(), |t| {
        format!("<p class=mnote role=status>{}</p>", esc(t))
    })
}
pub fn checked(on: bool) -> &'static str {
    if on { " checked" } else { "" }
}
pub fn owner_options(users: &[&org::User], owner: &str) -> String {
    users
        .iter()
        .map(|u| {
            format!(
                "<option value='{}'{}>{}</option>",
                esc(&u.login),
                if owner == u.login { " selected" } else { "" },
                esc(&u.full())
            )
        })
        .collect()
}
pub fn people_boxes(users: &[&org::User], chosen: &[String]) -> String {
    users
        .iter()
        .map(|u| {
            format!(
                "<label class=wide><input type=checkbox name=persona value='{}'{}> {}</label>",
                esc(&u.login),
                checked(chosen.contains(&u.login)),
                esc(&u.full())
            )
        })
        .collect()
}
pub fn group_boxes(live: &org::Live, chosen: &[u64]) -> String {
    live.org
        .groups
        .iter()
        .map(|g| {
            format!(
                "<label class=wide><input type=checkbox name=grupo value={}{}> {} <small>{}</small></label>",
                g.id,
                checked(chosen.contains(&g.id)),
                esc(&g.name),
                if g.kind == org::Kind::Dept {
                    "departamento"
                } else {
                    "equipo"
                }
            )
        })
        .collect()
}
