//! «Ver como»: entrar y salir de la vista previa de un perfil y la franja que lo recuerda.
use super::*;

const COOKIE: &str = "pul_vista";
/// Permisos con los que se pinta la página si hay una vista previa en curso.
pub fn preview(headers: &HeaderMap, own: &Arc<Grant>) -> Option<Arc<Grant>> {
    let value = headers
        .get_all("cookie")
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|s| s.split(';'))
        .find_map(|s| s.trim().strip_prefix("pul_vista="))?;
    preview_target(value, own).map(Arc::new)
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Switch {
    ver: String,
}
/// Al salir se deja también de mirar como otra persona.
pub fn leave_preview(r: &mut Response) {
    if let Ok(text) = HeaderValue::from_str(&web::cookie(COOKIE, "", "Strict", 0)) {
        r.headers_mut().append("set-cookie", text);
    }
}
pub async fn preview_switch(State(db): State<Db>, Form(f): Form<Switch>) -> Response {
    let clear = web::cookie(COOKIE, "", "Strict", 0);
    let mut r = Redirect::to("/crm").into_response();
    let mut cookie = clear;
    if !f.ver.is_empty() {
        // Quien pide la vista previa es siempre la persona real, no el perfil que mira.
        let own = team::grant().map(|g| match &g.observer {
            Some(real) => real.login.clone(),
            None => g.login.clone(),
        });
        let login = own.unwrap_or_default();
        let Some((own, Status::Active)) = org::lookup(&login) else {
            return StatusCode::FORBIDDEN.into_response();
        };
        let valid = f.ver.len() <= 80
            && f.ver
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b));
        let Some(target) = preview_target(&f.ver, &own).filter(|_| valid) else {
            return (
                StatusCode::FORBIDDEN,
                Html(ui::notice(
                    "Vista previa no disponible",
                    "Solo puedes ver el CRM como perfiles que no tengan más permisos que tú.",
                    BASE,
                    "Volver",
                )),
            )
                .into_response();
        };
        org::record(
            &db,
            &own.login,
            Origin::Interface,
            org::Draft::new(Action::Preview, target.name.clone())
                .change("", format!("Solo lectura · {}", target.role_name)),
        );
        cookie = web::cookie(COOKIE, &f.ver, "Strict", 1800);
    } else {
        r = Redirect::to(BASE).into_response();
    }
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        r.headers_mut().insert("set-cookie", v);
    }
    r
}
/// Franja que recuerda que se está mirando como otro perfil.
pub fn preview_bar() -> String {
    let Some(g) = team::grant().filter(|g| g.preview.is_some()) else {
        return String::new();
    };
    format!(
        "<div class=previewbar role=status>{}<span>Vista previa · ves el CRM como <b>{}</b> ({}). No se puede guardar, enviar ni descargar nada.</span><form method=post action='/crm/vista-previa'><button class=sm>Salir de la vista previa</button></form></div>",
        ui::icon("eye"),
        esc(&g.name),
        esc(&g.role_name)
    )
}
