//! Las órdenes que llegan del panel de CRM. El panel, en `panel`.
use super::super::pages::{Ask, safe_back};
use super::*;
use web::esc;

mod panel;
pub use panel::panel;

/// Acciones del panel de CRM.
pub async fn run(State(db): State<Db>, Form(f): Form<Act>) -> Response {
    let me = me(&db);
    if me.login.is_empty() || team::preview() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(m) = me.msg(f.m) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    match carry_out(&db, &me, &m, &f).await {
        Ok(text) => done(&f.volver, &text),
        Err(why) => StatusCode::from(why).into_response(),
    }
}
fn done(back: &str, text: &str) -> Response {
    let back = safe_back(back);
    Redirect::to(&format!(
        "{back}{}aviso={}",
        if back.contains('?') { '&' } else { '?' },
        text.bytes()
            .map(|b| if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            })
            .collect::<String>()
    ))
    .into_response()
}
