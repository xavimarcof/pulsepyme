//! Lo que piden los formularios: aplicar una operación del directorio, confirmarla con un
//! código si es crítica y volver a donde toca con su aviso.
use super::*;
use org::{About, Fail};

fn back(f: &Fields, out: &org::Outcome) -> String {
    let wanted = f.get("volver");
    if wanted == "/crm/cuenta" || wanted == "/crm/chat" {
        return wanted.to_owned();
    }
    let live = org::live();
    let op = f.op();
    let section = match op.about() {
        _ if op == Op::Domains => format!("{BASE}/dominios"),
        About::Person => BASE.to_owned(),
        About::Role => format!("{BASE}/roles"),
        About::Group => format!("{BASE}/grupos"),
    };
    let removed = matches!(op, Op::GroupDelete | Op::RoleArchive | Op::Bulk);
    if wanted.starts_with(BASE)
        && wanted
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b))
    {
        wanted.to_owned()
    } else if removed {
        section
    } else if out.user != 0 && live.org.user(out.user).is_some() {
        format!("{BASE}/usuarios/{}", out.user)
    } else if !out.role.is_empty() && live.org.role(&out.role).is_some() {
        format!("{BASE}/roles/{}", out.role)
    } else if out.group != 0 && live.org.group(out.group).is_some() {
        format!("{BASE}/grupos/{}", out.group)
    } else {
        section
    }
}
/// Página para confirmar una operación crítica con un código.
fn verify_page(action: &str, f: &Fields, wrong: bool) -> String {
    let mut hidden = String::new();
    for (k, v) in f.0.iter().filter(|(k, _)| k != "codigo") {
        hidden += &format!("<input type=hidden name='{}' value='{}'>", esc(k), esc(v));
    }
    ui::plain(
        "Verificación",
        "Operación crítica",
        &format!(
            "<h1>Confirma que eres tú</h1><p>Este cambio afecta a permisos o accesos. Para continuar, demuestra que eres tú.</p>{}<form method=post action='{}'>{hidden}{}<button class=primary>Confirmar y aplicar</button></form><a href='{BASE}'>Cancelar</a>",
            if wrong {
                format!("<p class=fine role=alert>{}</p>", auth::unproven())
            } else {
                String::new()
            },
            esc(action),
            auth::proof("Código de seis cifras de tu aplicación autenticadora", "")
        ),
    )
}
/// Aplica una operación del directorio y decide a dónde volver.
pub(super) async fn run(
    db: &Db,
    access: &auth::Access,
    headers: &HeaderMap,
    path: &str,
    f: Fields,
) -> Response {
    let Some(g) = team::grant() else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let code = f.get("codigo").to_owned();
    let elevated = access.elevated(&g.login, headers, &code).await;
    // Comprobar una contraseña tarda: entre medias han podido cambiarle los permisos o cerrarle el acceso.
    let g = match org::lookup(&g.login) {
        Some((now, org::Status::Active)) if g.preview.is_none() => now,
        Some((_, org::Status::Active)) => g,
        _ => return StatusCode::FORBIDDEN.into_response(),
    };
    match org::apply(db, &g, Origin::Interface, &f, elevated, effects::run) {
        Ok(out) => {
            let mut message = out.message.clone();
            if !f.get(NOTE).is_empty() {
                message = format!("{message} {}", f.get(NOTE))
            }
            if f.get("enviar") == "si" && mail::house().is_some() {
                message += &send_invites(&out, &g).await;
            }
            flash(&g.login, &message, out.links.clone(), false);
            Redirect::to(&back(&f, &out)).into_response()
        }
        Err(Fail::Verify) => Html(verify_page(path, &f, !code.is_empty())).into_response(),
        Err(e @ Fail::Denied(_)) => (
            StatusCode::FORBIDDEN,
            Html(ui::notice(
                "Operación no permitida",
                &esc(&e.text()),
                &ui::current().from,
                "Volver",
            )),
        )
            .into_response(),
        Err(e) => web::wrong("", &e.text()).into_response(),
    }
}
async fn send_invites(out: &org::Outcome, g: &Grant) -> String {
    let origin = env::var("CRM_ORIGIN").unwrap_or_default();
    let live = org::live();
    let Some(user) = live.org.user(out.user) else {
        return String::new();
    };
    let links = out.links.first();
    let letter = links.and_then(|(_, link)| letter(link, &format!("{origin}{link}")));
    let Some((subject, text)) = letter else {
        return String::new();
    };
    let body = format!("{text}\n\n{}", g.name);
    // Por internet el enlace basta para entrar: va al correo con el que entra esa persona, que no
    // se puede cambiar, y no al de contacto, que lo cambia cualquiera que edite usuarios.
    let to = if org::private() {
        &user.email
    } else {
        &user.login
    };
    use mail::store::OutState;
    match mail::compose::invite(user.id, to, subject, &body).await {
        Some(OutState::Sent) => " Invitación enviada por correo.",
        Some(OutState::Scheduled | OutState::Sending) => {
            " La invitación está saliendo por correo. Si no sale, te avisaremos en Inicio."
        }
        Some(OutState::Unsure) => {
            " No sabemos si el correo ha llegado a salir: pregúntale si le ha llegado o comparte el enlace por otra vía."
        }
        _ => " No se ha podido enviar el correo: comparte el enlace por otra vía.",
    }
    .into()
}
pub async fn act(
    State(db): State<Db>,
    Extension(access): Extension<Arc<auth::Access>>,
    axum::extract::OriginalUri(uri): axum::extract::OriginalUri,
    headers: HeaderMap,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Response {
    let mut f = Fields(pairs);
    // Desde «Mi cuenta» solo se toca la cuenta propia.
    if uri.path() == "/crm/cuenta" {
        let Some(g) = team::grant() else {
            return StatusCode::FORBIDDEN.into_response();
        };
        if !matches!(f.op(), Op::Edit | Op::Session | Op::Sessions) {
            return StatusCode::FORBIDDEN.into_response();
        }
        f.0.retain(|(k, _)| {
            k != "id" && k != "volver" && k != "responsable" && k != "organizacion"
        });
        f.0.push(("id".into(), g.id.to_string()));
        f.0.push(("volver".into(), "/crm/cuenta".into()));
    }
    run(&db, &access, &headers, uri.path(), f).await
}
