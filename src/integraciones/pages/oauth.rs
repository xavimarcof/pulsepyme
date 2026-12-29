//! La salida hacia el inicio de sesión de un proveedor y la vuelta con su autorización.
use super::*;

/// Qué se está conectando, y adónde se vuelve si no se termina.
pub(crate) struct Trip {
    /// Como sigue a «conectar»: «el buzón».
    pub what: &'static str,
    pub back: &'static str,
}
const MAILBOX: Trip = Trip {
    what: "el buzón",
    back: "/crm/ajustes/correo",
};
/// Pantalla de salida hacia el inicio de sesión de un proveedor.
pub fn leave(name: &str, logo: &str, url: &str) -> Response {
    leave_with(name, logo, url, &MAILBOX)
}
pub(crate) fn leave_with(name: &str, logo: &str, url: &str, trip: &Trip) -> Response {
    // Aquí sí: es el botón «Conectar con…» que las guías de Google y Microsoft admiten.
    let mark = match logo {
        "gmail" | "workspace" | "google" => "google",
        "outlook" | "microsoft365" | "microsoft" => "microsoft",
        k => k,
    };
    let who = match mark {
        "google" => "Google",
        "microsoft" => "Microsoft",
        _ => name,
    };
    Html(web::settings_page(&format!(
        "<style>{}{}</style><div class=wiz>{}<article class=card><p>{who} te pedirá que elijas la cuenta y que aceptes los permisos. Cuando termines volverás al CRM para confirmar la conexión.</p><div class=wacts><a class=btn href='{}'>Cancelar</a><a class='btn wleave' rel=noreferrer href='{}'>{}Continuar en {who}</a></div></article></div>",
        ui::MAIL.as_str(),
        CSS.as_str(),
        ui::header(
            &format!("Conectar {}", trip.what),
            &format!("Continúa en {who}"),
            "",
            ""
        ),
        trip.back,
        esc(url),
        brand::logo(mark, 20),
    )))
    .into_response()
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Back {
    code: String,
    state: String,
    error: String,
}
pub async fn callback(Query(b): Query<Back>) -> Response {
    returned(
        &b.code,
        &b.state,
        &b.error,
        &format!("{PAGE}/retorno"),
        "",
        "Si tu empresa usa Microsoft 365 y la pantalla decía que hace falta la aprobación de un administrador, pídele que acepte los permisos de esta aplicación y vuelve a intentarlo.",
        &MAILBOX,
    )
}
/// La cookie de sesión es SameSite=Strict: en la vuelta desde el proveedor no llega. Esta
/// página no hace nada más que devolver los datos como formulario; quien canjea el código es
/// el POST a `action`, con sesión, origen y permiso comprobados. `field` es lo que haya que añadir
/// al formulario y `hint`, qué mirar si no se ha terminado.
pub(crate) fn returned(
    code: &str,
    state: &str,
    error: &str,
    action: &str,
    field: &str,
    hint: &str,
    trip: &Trip,
) -> Response {
    let (what, back) = (trip.what, trip.back);
    let ok = error.is_empty()
        && !code.is_empty()
        && code.len() <= 8192
        && state.len() == 43
        && state
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c));
    let inner = if ok {
        format!(
            "<h1>Conectar {what}</h1><p>Confirma solo si acabas de elegir la cuenta en la página de tu proveedor.</p><form action='{action}' method=post>{field}<input type=hidden name=state value='{}'><input type=hidden name=code value='{}'><button>Confirmar conexión</button></form><p><a href='{back}'>Cancelar</a></p>",
            esc(state),
            esc(code)
        )
    } else {
        format!(
            "<h1>Conexión sin terminar</h1><p>Se ha cancelado la autorización o el enlace no es válido. No se ha conectado nada.</p><p>{hint}</p><p><a href='{back}'>Volver a intentarlo</a></p>"
        )
    };
    Html(format!(
        "<!doctype html><html lang=es><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1,viewport-fit=cover'><meta name=referrer content=origin><title>Conectar {what}</title><style>body{{font:17px/1.5 system-ui;color:#101828;background:#f7f8fa;padding:6vw;margin:0}}main{{max-width:28rem;margin:auto;background:#fff;padding:2rem;border-radius:16px}}button{{background:#0f3b32;color:#fff;min-height:44px;padding:0 1.2rem;border:0;border-radius:8px;font:inherit}}@media(prefers-color-scheme:dark){{body{{background:#0a0e1a;color:#eceff6}}main{{background:#111727}}button{{background:#eef1f8;color:#0f3b32}}a{{color:#8fd9c2}}}}</style><main>{inner}</main></html>"
    ))
    .into_response()
}
pub async fn finish(headers: HeaderMap, Form(b): Form<Back>) -> Result<Response, StatusCode> {
    if !mail::connect::may() {
        return Err(StatusCode::FORBIDDEN);
    }
    let s = mail::connect::session(&headers).ok_or(StatusCode::FORBIDDEN)?;
    let r = mail::provider::setup(
        json!({"op": "oauth_finish", "session": s, "state": b.state, "code": b.code}),
        40,
    )
    .await;
    Ok(match r {
        Ok(v) => Redirect::to(&format!(
            "/crm/ajustes/correo/conectar?paso=4&a={}",
            enc_id(v["draft"].as_str().unwrap_or_default())
        ))
        .into_response(),
        Err(e) => Redirect::to(&format!(
            "{PAGE}?mal=1&aviso={}",
            enc(if e.code == "account" {
                "La cuenta elegida no es la dirección que querías conectar."
            } else {
                e.text()
            })
        ))
        .into_response(),
    })
}
fn enc_id(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || "-_".contains(*c))
        .collect()
}
#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn la_vuelta_no_ejecuta_ni_refleja_html() {
        let r = callback(Query(Back {
            code: "\"><script>".into(),
            state: "a".repeat(43),
            error: String::new(),
        }))
        .await;
        let b = axum::body::to_bytes(r.into_body(), 100_000).await.unwrap();
        let t = String::from_utf8_lossy(&b);
        assert!(!t.contains("<script>") && t.contains("Confirmar conexión"));
        let r = callback(Query(Back {
            error: "access_denied".into(),
            ..Default::default()
        }))
        .await;
        let b = axum::body::to_bytes(r.into_body(), 100_000).await.unwrap();
        assert!(!String::from_utf8_lossy(&b).contains("<form"));
    }
}
