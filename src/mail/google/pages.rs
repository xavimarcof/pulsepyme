//! Las acciones de Google en los ajustes del correo, la vuelta desde Google y lo que se responde.
use super::*;
use web::esc;

const POST: &str = "<form action='/crm/ajustes/correo/google' method=post>";
/// Lo que se puede hacer con una cuenta de Google ya conectada: volver a autorizarla o pedir un
/// permiso mayor. Se muestra en su página.
pub fn tools(a: &Account) -> String {
    if a.provider != Operator::Gmail || !may() || !provider::available(Operator::Gmail) {
        return String::new();
    }
    let email = esc(&a.address);
    let modify = a.caps.scopes.iter().any(|s| s.ends_with("gmail.modify"));
    let mut h = format!(
        "<article class=card id=google><div class=cardhead><h2>Conexión con Google</h2><small>{}</small></div>{POST}<input type=hidden name=email value='{email}'><p>Si Google ha caducado o retirado el acceso, vuelve a autorizar la misma cuenta. No se pierde ningún mensaje.</p><button name=op value={start}>Volver a conectar</button></form>",
        if a.caps.scopes.is_empty() {
            "permisos desconocidos".to_owned()
        } else {
            esc(&a.caps.scopes.join(" · "))
        },
        start = GoogleOp::Start
    );
    if !modify {
        h += &format!(
            "<details><summary>Ampliar el permiso para modificar el buzón</summary><p>Con <code>gmail.modify</code> el CRM puede marcar como leído, destacar, archivar y mover a la papelera o a spam dentro de Gmail; hoy esos cambios se guardan solo en el CRM. Es un permiso restringido: antes de pedirlo hay que añadirlo a tu aplicación en Google Cloud y marcarlo en <a class=und href='/crm/ajustes/integraciones/google'>Integraciones → Google</a>.</p>{POST}<input type=hidden name=email value='{email}'><input type=hidden name=modify value=1><label class=wide><input type=checkbox name=confirm value=yes required> Quiero pedir a Google el permiso para modificar este buzón</label><button name=op value={}>Solicitar el permiso en Google</button></form></details>",
            GoogleOp::Start
        );
    }
    h + "</article>"
}
/// Vuelve a Correo con lo que haya que contar.
fn notice(text: &str) -> Response {
    let q: String = text
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    Redirect::to(&format!("/crm/ajustes/correo?aviso={q}")).into_response()
}
pub async fn callback(Query(a): Query<Action>) -> Response {
    // Google solo admite una dirección de vuelta por aplicación registrada: vale para el correo y para el
    // calendario de cada persona.
    if let Some(page) = calendario::google::returned(&a.code, &a.state, &a.error) {
        return page;
    }
    integraciones::returned(
        &a.code,
        &a.state,
        &a.error,
        "/crm/ajustes/correo/google",
        &format!("<input type=hidden name=op value={}>", GoogleOp::Finish),
        "Si Google decía que la aplicación está en pruebas o que tu organización la ha bloqueado, revísalo en Ajustes → Integraciones → Google y vuelve a intentarlo.",
        &integraciones::Trip {
            what: "el buzón",
            back: "/crm/ajustes/correo",
        },
    )
}
pub async fn action(State(db): State<Db>, headers: HeaderMap, Form(a): Form<Action>) -> Response {
    if !may() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(session) = auth::cookie(&headers) else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let done = match perform(&db, session, a).await {
        Ok(done) => done,
        Err(Halt::Invalid) => return notice("Revisa la dirección y la confirmación"),
        Err(Halt::Taken(why)) => return notice(&why),
        Err(Halt::Failed(f)) => {
            return notice(match f.code.as_str() {
                "account" => "La cuenta elegida en Google no es la dirección que querías conectar",
                "auth" => {
                    "Google no ha dado acceso. Acepta todos los permisos que pide y vuelve a intentarlo"
                }
                "scope" => {
                    "Falta algún permiso. Acéptalos todos en Google; si has pedido el de modificar el buzón, márcalo antes en Ajustes → Integraciones → Google"
                }
                "unsupported" => "Se ha alcanzado el número máximo de cuentas de Google",
                "config" => {
                    "Falta la aplicación de Google. Añádela en Ajustes → Integraciones → Google"
                }
                _ => f.text(),
            });
        }
        Err(Halt::Untrusted) => return StatusCode::BAD_GATEWAY.into_response(),
    };
    match done {
        Done::Leave(url) => integraciones::leave("Google", "google", &url),
        // Lo siguiente es decidir quién la usa: se abre directamente su configuración.
        Done::Connected(Some(id)) => Redirect::to(&format!(
            "/crm/ajustes/correo/cuenta/{id}?aviso=Cuenta%20de%20Google%20conectada.%20Decide%20qui%C3%A9n%20la%20usa"
        ))
        .into_response(),
        Done::Connected(None) => {
            Redirect::to("/crm/ajustes/correo?aviso=Cuenta%20de%20Google%20conectada")
                .into_response()
        }
    }
}
