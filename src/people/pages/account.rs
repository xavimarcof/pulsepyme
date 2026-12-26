//! La cuenta propia: datos, contraseña y sesiones.
use super::*;

pub async fn account(Extension(access): Extension<Arc<auth::Access>>, headers: HeaderMap) -> Page {
    let g = team::grant().ok_or(StatusCode::FORBIDDEN)?;
    let live = org::live();
    let org = &live.org;
    let u = org.user(g.id).ok_or(StatusCode::NOT_FOUND)?;
    let list = format!("<ul>{}</ul>", abilities(&g.cells, g.hidden));
    let mut body = format!(
        "{}{}{}<div class=cols>{}<article><h2>Mi perfil · {}</h2>{}<small>Tu rol y tus permisos los decide quien administra el CRM.</small></article></div>",
        ui::header(
            "Cuenta",
            "Mi cuenta",
            "Tus datos, tu contraseña y tus sesiones abiertas.",
            &format!(
                "<a class=btn href='/crm/ajustes/iphone'>{}App y avisos</a>",
                ui::icon("smartphone")
            )
        ),
        notice(&g.login),
        format!(
            "<div class=userhead>{}<div><h2>{}</h2><p>{}</p><div class=badges>{}</div></div></div>",
            face(u, true),
            esc(&u.full()),
            esc(&u.login),
            ui::badge("", &esc(&g.role_name))
        ),
        my_data(u),
        esc(&g.role_name),
        if nivel::simple() {
            format!("<details><summary>Ver qué puedo hacer</summary>{list}</details>")
        } else {
            list
        },
    );
    let (recent, alone) = (access.recent(&u.login, &headers), access.alone(&u.login));
    body += &credentials(&u.login, recent, alone);
    body += &nivel::card();
    body += "<article><h2>Mis sesiones</h2>";
    for s in access
        .sessions(&headers)
        .iter()
        .filter(|s| s.user == u.login)
    {
        body += &session_row(
            s,
            &format!(
                "<form method=post action='/crm/cuenta'>{}{}</form>",
                hidden("sesion", &s.id),
                button(Op::Session, "sm", "Cerrar")
            ),
        );
    }
    body += &format!(
        "<form method=post action='/crm/cuenta'>{}</form></article>",
        button(Op::Sessions, "", "Cerrar todas mis sesiones")
    );
    Ok(Html(web::settings_page(&format!(
        "{body}<script>{SCRIPT}</script>"
    ))))
}
/// Cambiar la contraseña, y la aplicación del móvil: pedir otros códigos de recuperación o, si se dejó para
/// luego, vincularla. `recent`: acaba de demostrar quién es y no hay que volver a pedírselo.
fn credentials(login: &str, recent: bool, alone: bool) -> String {
    let code = if recent || alone {
        String::new()
    } else {
        auth::proof("Código que enseña ahora tu aplicación", "")
    };
    let (intro, second) = if alone {
        (
            "Ahora mismo entras con tu correo y tu contraseña. Te falta la doble protección: un código que enseña tu móvil y que cambia cada 30 segundos.",
            "<p><a class='btn primary' href='/crm/cuenta/movil'>Proteger mi cuenta con el móvil</a></p>".to_owned(),
        )
    } else {
        (
            "Para entrar te pedimos siempre tu correo, tu contraseña y el código de tu aplicación autenticadora.",
            format!(
                "<details><summary>Códigos de recuperación nuevos</summary><p>Son los que te dejan entrar si pierdes el móvil o si olvidas la contraseña. Al pedir otros, los que tengas guardados dejan de valer.</p><form method=post action='/crm/cuenta/acceso'>{code}<button name=que value=codigos>Crear códigos nuevos</button></form></details>"
            ),
        )
    };
    format!(
        "<article><h2>Contraseña y verificación</h2><p>{intro}</p><details><summary>Cambiar la contraseña</summary><form method=post action='/crm/cuenta/acceso'><input type=hidden name=usuario autocomplete=username value='{}'><label>Contraseña actual<input type=password name=actual required autocomplete=current-password></label><label>Contraseña nueva<input type=password name=clave required minlength=10 maxlength=128 autocomplete=new-password></label><label>Repite la nueva<input type=password name=clave2 required minlength=10 maxlength=128 autocomplete=new-password></label>{code}<small>Al menos 10 caracteres. Tres o cuatro palabras seguidas valen. Se cerrarán tus otras sesiones.</small><button class=primary>Cambiar la contraseña</button></form></details>{second}</article>",
        esc(login)
    )
}
fn my_data(u: &User) -> String {
    format!(
        "<article><h2>Mis datos</h2><form method=post action='/crm/cuenta'><label>Nombre<input name=nombre required maxlength=80 value='{}'></label><label>Apellidos<input name=apellidos maxlength=120 value='{}'></label><label>Correo de contacto<input type=email name=correo maxlength=254 value='{}'></label><label>Teléfono<input name=telefono maxlength=40 value='{}'></label>{}{}{}</form><details><summary>Foto</summary><form method=post enctype='multipart/form-data' action='/crm/cuenta/foto'><label class=wide>JPEG, PNG o WebP de hasta 100 KB<input type=file name=foto accept='.jpg,.jpeg,.png,.webp'></label><button>Guardar foto</button></form></details></article>",
        esc(&u.name),
        esc(&u.surname),
        esc(&u.email),
        esc(&u.phone),
        hidden("cargo", &u.title),
        hidden("inicio", &u.start),
        button(Op::Edit, "primary", "Guardar")
    )
}
