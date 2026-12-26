//! Los datos de empresa: identidad fiscal, sitio web y remitente.
use super::*;
use control::{Company, current, set_company};

pub async fn company() -> Result<Html<String>, StatusCode> {
    if !team::can(perms::M::Empresa, perms::A::Ver) {
        return Err(StatusCode::FORBIDDEN);
    }
    let c = current();
    let mut html = format!(
        "{}<article><form method=post action='/crm/ajustes/empresa'>",
        ui::header(
            "Ajustes",
            if c.name.is_empty() {
                "Configura tu empresa"
            } else {
                "Empresa"
            },
            "Lo que sale en tus presupuestos, contratos y correos. Los importes van en euros.",
            ""
        )
    );
    if c.name.is_empty() {
        html = html.replacen(
            "<article>",
            &format!(
                "<div class='note info' role=status>{}<div><p><b>Completa estos datos para empezar.</b> Hasta que la empresa tenga nombre, cualquier opción del menú trae aquí. Con el nombre comercial basta; lo demás puedes añadirlo después.</p><p>De momento se puede dar de alta a personas con un correo de cualquier dominio. Cuando termines aquí podrás limitarlo a los de tu empresa en Ajustes → Equipo y permisos → Quién puede entrar.</p></div></div><article>",
                ui::icon("info")
            ),
            1,
        )
    }
    let line = |(k, l, v): (&str, &str, &String)| {
        let (max, need) = match k {
            "name" => (48, " required"),
            _ => (160, ""),
        };
        format!(
            "<label>{}<input name={k} maxlength={max} value='{}'{need}></label>",
            nivel::say(l),
            esc(v)
        )
    };
    html += &[
        ("name", "Nombre comercial", &c.name),
        ("activity", "A qué se dedica", &c.activity),
        ("legal", "Razón social", &c.legal),
        ("tax", "NIF", &c.tax),
        ("address", "Domicilio fiscal", &c.address),
    ]
    .map(line)
    .concat();
    let mut rest = line(("site", "Sitio web", &c.site)) + &sender(&c.sender);
    rest += &format!(
        "<label>Zona horaria<select name=zone>{}</select></label>",
        estreno::zones(&c.zone)
    );
    let used = [&c.site, &c.sender].iter().any(|v| !v.is_empty());
    html += &format!(
        "{}<button class=primary>Guardar empresa</button></form></article>",
        ui::more(&rest, used)
    );
    Ok(Html(web::settings_page(&html)))
}
/// Desde dónde escribe la empresa lo que no manda nadie en particular, como las invitaciones al equipo.
fn sender(chosen: &str) -> String {
    let usual = mail::senders();
    let known = usual.iter().any(|a| a.address == chosen);
    let mut s = format!(
        "<label class=wide>Correo de la empresa<select name=sender><option value=''>{}</option>",
        match mail::house() {
            Some(a) if chosen.is_empty() => format!("Automático · ahora, {}", esc(&a.address)),
            _ if usual.is_empty() => "Todavía no hay ninguno conectado".into(),
            _ => "Automático".into(),
        }
    );
    for a in &usual {
        s += &format!(
            "<option{}>{}</option>",
            if a.address == chosen { " selected" } else { "" },
            esc(&a.address)
        )
    }
    let note = if chosen.is_empty() || known {
        "El que elijas sale en presupuestos y contratos, y desde él se envían las invitaciones al equipo.".to_owned()
    } else {
        format!(
            "{} ya no está conectado. Vuelve a conectarlo en Integraciones o elige otro.",
            esc(chosen)
        )
    };
    s + &format!("</select><small>{note}</small></label>")
}
pub async fn setup(State(db): State<Db>, Form(c): Form<Company>) -> Response {
    if !team::can(perms::M::Empresa, perms::A::Configurar) {
        return StatusCode::FORBIDDEN.into_response();
    }
    match set_company(&db, c) {
        Ok(()) => Redirect::to("/crm").into_response(),
        Err(Refusal::Invalid) => web::wrong(
            "",
            "Falta el nombre comercial, algún dato es demasiado largo o ese remitente ya no está conectado",
        )
        .into_response(),
        Err(e) => StatusCode::from(e).into_response(),
    }
}
