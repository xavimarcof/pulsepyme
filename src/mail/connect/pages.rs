//! Pantallas del asistente: el marco de los pasos y la puerta de cada uno. Los pasos van en los
//! módulos, y `save` recibe lo que se envía en ellos.
use super::*;
use setup::checked;
use web::esc;

mod access;
mod check;
mod choice;
mod save;
use access::{access_step, address, microsoft, password_form, providers};
pub use check::checks;
use check::{conn, state_of, test_page};
use choice::{Missing, personal_page, summary};
pub use choice::{color_field, sync_fields};
pub use save::save;

const URL: &str = "/crm/ajustes/correo/conectar";
const FORM: &str = "<form method=post action='/crm/ajustes/correo/conectar' class=wform>";
const STEPS: [&str; 6] = [
    "Proveedor",
    "Dirección",
    "Acceso",
    "Comprobación",
    "Personalización",
    "Resumen",
];
/// Huella de la sesión: liga cada alta a quien la empezó sin enseñar la cookie al operario.
pub fn session(headers: &HeaderMap) -> Option<String> {
    use sha2::{Digest, Sha256};
    let c = auth::cookie(headers)?;
    Some(format!("{:x}", Sha256::digest(format!("alta|{c}"))))
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Ask {
    paso: u8,
    p: String,
    /// Alta provisional en el operario.
    a: String,
    /// Cuenta cuya conexión se cambia.
    cuenta: u64,
    aviso: String,
}

// ── Piezas de pantalla ──
fn wizard(step: usize, title: &str, sub: &str, notice: &str, body: &str) -> Html<String> {
    let list: String = STEPS
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let n = i + 1;
            format!(
                "<li{}><i>{}</i><span>{s}</span></li>",
                if n == step {
                    " aria-current=step"
                } else if n < step {
                    " class=done"
                } else {
                    ""
                },
                if n < step {
                    ui::icon("check")
                } else {
                    n.to_string()
                }
            )
        })
        .collect();
    // Una marca delante distingue lo que ha salido bien de lo que hay que corregir.
    let alert = if notice.is_empty() {
        String::new()
    } else if let Some(good) = notice.strip_prefix('✓') {
        format!(
            "<p class='mnote ok' role=status>{}{}</p>",
            ui::icon("circle-check"),
            esc(good)
        )
    } else {
        format!(
            "<p class='mnote warn' role=alert>{}{}</p>",
            ui::icon("circle-alert"),
            esc(notice)
        )
    };
    Html(web::settings_page(&format!(
        "<style>{}{}</style><div class=wiz>{}<ol class=wsteps aria-label='Pasos'>{list}</ol>{alert}{body}</div><script>{}</script>",
        ui::MAIL.as_str(),
        integraciones::CSS.as_str(),
        ui::header(
            &format!("Conectar un buzón · Paso {step} de {}", STEPS.len()),
            title,
            sub,
            ""
        ),
        integraciones::SCRIPT
    )))
}
fn problem(title: &str, text: &str) -> Response {
    wizard(
        1,
        title,
        "",
        text,
        &format!("<p><a class='btn primary' href='{URL}'>Volver a empezar</a></p>"),
    )
    .into_response()
}
fn pick(name: &str, current: &str, options: &[(&str, &str)]) -> String {
    let list: String = options
        .iter()
        .map(|(k, l)| {
            format!(
                "<option value='{k}'{}>{l}</option>",
                if *k == current { " selected" } else { "" }
            )
        })
        .collect();
    format!("<select name={name}>{list}</select>")
}

// ── Entradas ──
async fn draft_of(headers: &HeaderMap, draft: &str) -> Result<Value, Response> {
    let s = session(headers).ok_or_else(|| StatusCode::FORBIDDEN.into_response())?;
    provider::setup(json!({"op": "draft_get", "session": s, "draft": draft}), 15)
        .await
        .map_err(|f| problem("No se puede continuar", f.text()))
}
pub async fn page(
    State(_db): State<Db>,
    headers: HeaderMap,
    Query(q): Query<Ask>,
) -> Result<Response, StatusCode> {
    if !may() {
        return Err(StatusCode::FORBIDDEN);
    }
    if q.cuenta != 0 && q.a.is_empty() {
        return edit_page(&headers, &q).await;
    }
    if !q.a.is_empty() {
        return Ok(draft_page(&headers, &q).await);
    }
    if q.paso == 2 && (q.p == "otro" || catalog::mail(&q.p).is_some()) {
        return Ok(address(&q.p, "", &q.aviso).into_response());
    }
    Ok(providers().into_response())
}
/// Cambiar la conexión de una cuenta que ya existe.
async fn edit_page(headers: &HeaderMap, q: &Ask) -> Result<Response, StatusCode> {
    let a = store().account(q.cuenta).ok_or(StatusCode::NOT_FOUND)?;
    if a.provider != Operator::Imap {
        // Las de Google no tienen servidores ni contraseña: se autorizan en su página.
        return Ok(
            Redirect::to(&format!("/crm/ajustes/correo/cuenta/{}#google", a.id)).into_response(),
        );
    }
    let s = session(headers).ok_or(StatusCode::FORBIDDEN)?;
    let req = json!({"op": "account_get", "session": s, "account": a.address});
    Ok(match provider::setup(req, 15).await {
        Ok(v) if v["auth"] == "oauth" => match catalog::mail(a.mark()) {
            Some(p) => microsoft(p, &a.address, "").await.into_response(),
            None => return Err(StatusCode::NOT_FOUND),
        },
        Ok(v) => password_form(
            &Access {
                account: a.id,
                p: a.mark().to_owned(),
                ..Access::from_json(&v)
            },
            &q.aviso,
        )
        .into_response(),
        // El operario no la conoce (una restauración, por ejemplo): se da de alta otra vez.
        Err(f) if f.code == "account" => password_form(
            &Access::of(catalog::mail(a.mark()), &a.address),
            "Hay que volver a escribir la contraseña de esta cuenta.",
        )
        .into_response(),
        Err(f) => problem("No se puede abrir la conexión", f.text()),
    })
}
/// Un paso de un alta empezada: la prueba, la personalización, el resumen o volver a los datos.
async fn draft_page(headers: &HeaderMap, q: &Ask) -> Response {
    let v = match draft_of(headers, &q.a).await {
        Ok(v) => v,
        Err(r) => return r,
    };
    let email = v["address"].as_str().unwrap_or_default();
    match q.paso {
        3 => password_form(
            &Access {
                draft: q.a.clone(),
                account: store()
                    .account_by_address(v["edit"].as_str().unwrap_or_default())
                    .map_or(0, |a| a.id),
                ..Access::from_json(&v)
            },
            &q.aviso,
        ),
        5 => personal_page(&q.a, &v, &load_choice(&q.a, email), &q.aviso, None),
        6 => summary(&q.a, &v, &load_choice(&q.a, email), &q.aviso),
        _ => test_page(&q.a, &v, &q.aviso),
    }
    .into_response()
}
fn go(step: u8, draft: &str, notice: &str) -> Response {
    let enc: String = notice
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    Redirect::to(&format!(
        "{URL}?paso={step}&a={draft}{}",
        if enc.is_empty() {
            String::new()
        } else {
            format!("&aviso={enc}")
        }
    ))
    .into_response()
}
