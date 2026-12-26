//! Un correo que llega cuando la sesión ha caducado, el permiso ya no está o ha entrado otra persona. No
//! pasa, pero lo escrito vuelve a la pantalla de quien lo mandó: viene en la petición.
use super::*;

/// Formularios en los que se escribe un correo.
pub fn holds(path: &str) -> bool {
    matches!(path, "/crm/buzon/enviar" | "/crm/buzon/borrador")
}
/// Lo que se enseña en vez de un código. `code` es el que ha dado la puerta.
pub async fn rescue(req: Request, code: StatusCode) -> Response {
    let path = req.uri().path().to_owned();
    let json = wants_json(req.headers());
    let expired = code == StatusCode::UNAUTHORIZED;
    let (title, text) = if expired {
        (
            "Tu sesión ha caducado",
            "No se ha enviado, pero lo que has escrito sigue aquí.",
        )
    } else {
        (
            "Tu perfil ya no permite hacerlo",
            "No se ha enviado. Copia lo que has escrito antes de salir de esta página.",
        )
    };
    if json {
        let enter = if expired {
            " <a href='/crm/acceso' target=_blank>Entra otra vez</a> y vuelve a intentarlo desde aquí."
        } else {
            ""
        };
        return refused(code, title, text, enter, "sesion", expired);
    }
    let Ok(load) = payload::read(req, 0).await else {
        return code.into_response();
    };
    let enter = expired.then_some(("Entra otra vez", "Se abre en otra pestaña."));
    kept(&path, &load, code, title, text, enter)
}
/// Lo escribió una persona y en ese navegador ha entrado otra: ni se envía ni se guarda en su cuenta.
pub(super) fn stranger(path: &str, json: bool, load: &Load) -> Response {
    let (code, title) = (StatusCode::CONFLICT, "Este correo lo escribió otra persona");
    let text = "En este navegador ha entrado alguien distinto. No se ha enviado ni guardado; lo escrito sigue aquí.";
    if json {
        return refused(code, title, text, "", "persona", true);
    }
    let enter = Some((
        "Entra con la cuenta de quien lo escribió",
        "Se abre en otra pestaña. Si no eres tú, cierra esta página.",
    ));
    kept(path, load, code, title, text, enter)
}
/// Para quien no recarga la página: lo escrito sigue en ella. `mark` le dice al redactor qué ha pasado.
fn refused(
    code: StatusCode,
    title: &str,
    text: &str,
    more: &str,
    mark: &str,
    on: bool,
) -> Response {
    let html = format!(
        "<div class=cfail role=alert>{}<div><b>{title}.</b> {text}{more}</div></div>",
        ui::icon("triangle-alert")
    );
    let body = serde_json::json!({"ok": false, "error": format!("{title}. {text}"), "fallo": html, mark: on});
    (code, axum::Json(body)).into_response()
}
/// La página con lo escrito. `enter`: cómo entrar para poder mandarlo desde aquí.
fn kept(
    path: &str,
    load: &Load,
    code: StatusCode,
    title: &str,
    text: &str,
    enter: Option<(&str, &str)>,
) -> Response {
    let path = if path.starts_with("/crm") {
        path.to_owned()
    } else {
        format!("/crm{path}")
    };
    let of = |k: &str| load.of(k);
    let (to, subject) = (of("para"), of("asunto"));
    let body = match (of("html"), of("texto")) {
        (text, "1") => text.to_owned(),
        (html, _) => clean::html_text(html),
    };
    let row = |label: &str, v: &str| match v {
        "" => String::new(),
        v => format!("<dt>{label}<dd>{}", esc(v)),
    };
    let names: Vec<&str> = load.files.iter().map(|f| f.name.as_str()).collect();
    let mut page = format!(
        "<h1>{title}</h1><p>{text}</p>{}<dl class=kv>{}{}</dl><label>Mensaje<textarea rows=10 readonly>{}</textarea></label>",
        if names.is_empty() {
            String::new()
        } else {
            format!(
                "<p>Tendrás que volver a elegir los archivos: {}.</p>",
                esc(&names.join(", "))
            )
        },
        row("Para", to),
        row("Asunto", subject),
        esc(&body)
    );
    if let Some((how, where_)) = enter {
        let kept: String = load
            .pairs
            .iter()
            .map(|(k, v)| format!("<textarea name='{}' hidden>\n{}</textarea>", esc(k), esc(v)))
            .collect();
        let (what, label) = match (path.as_str(), of("op")) {
            ("/crm/buzon/borrador", _) => ("guárdalo", "Guardar lo escrito"),
            ("/crm/buzon/enviar", "programar") => ("prográmalo", "Programar el correo"),
            _ => ("envíalo", "Enviar el correo"),
        };
        page += &format!(
            "<h2>1. {how}</h2><p>{where_}</p><a class=btn href='/crm/acceso?otra=1' target=_blank>Entrar</a><h2>2. Vuelve aquí y {what}</h2><form method=post action='{}'>{kept}<button class=primary>{label}</button></form>",
            esc(&path)
        );
    }
    (code, Html(ui::plain(title, "CRM privado", &page))).into_response()
}
