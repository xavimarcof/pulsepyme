//! Piezas comunes de las páginas del asistente: avisos, pasos, marco y controles, y la vuelta a
//! comprobar los datos tras un cambio.
use super::*;
use web::{esc, page};

pub(super) fn size(bytes: usize) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / 1048576.0)
            .replace(".0 ", " ")
            .replace('.', ",")
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}
pub(super) fn letter(mut i: usize) -> String {
    let mut out = String::new();
    loop {
        out.insert(0, (b'A' + (i % 26) as u8) as char);
        if i < 26 {
            return out;
        }
        i = i / 26 - 1
    }
}
pub fn note(tone: &str, html: &str) -> String {
    let glyph = match tone {
        "ok" => "circle-check",
        "bad" => "circle-alert",
        "warn" => "triangle-alert",
        _ => "info",
    };
    format!(
        "<div class='note {tone}' role={}>{}<div>{html}</div></div>",
        if tone == "bad" { "alert" } else { "status" },
        ui::icon(glyph)
    )
}
pub fn forbidden() -> Response {
    (
        StatusCode::FORBIDDEN,
        Html(ui::notice(
            "Sin permiso",
            "Tu perfil no tiene permiso para hacer esto con estos datos. Si lo necesitas, pídeselo a la persona que administra el CRM.",
            "/crm",
            "Volver al inicio",
        )),
    )
        .into_response()
}
/// Página de aviso dentro de la aplicación, con una salida clara.
pub fn sorry(status: StatusCode, title: &str, text: &str, href: &str, label: &str) -> Response {
    (
        status,
        Html(page(&format!(
            "{}{}<article>{}<div class=acts><a class='btn primary' href='{href}'>{label}</a></div></article>",
            ui::back(BASE, "Importar y exportar"),
            ui::header("Importar", title, "", ""),
            note("bad", &format!("<p>{text}</p>")),
        ))),
    )
        .into_response()
}
pub(super) fn gone() -> Response {
    sorry(
        StatusCode::NOT_FOUND,
        "Importación no disponible",
        "Esta importación ya se ha completado, se ha cancelado o ha caducado por inactividad. Los archivos temporales se borran al terminar.",
        BASE,
        "Volver a Importar y exportar",
    )
}
const STEPS: [&str; 7] = [
    "Tipo de datos",
    "Archivo",
    "Configurar",
    "Columnas",
    "Revisar",
    "Confirmar",
    "Resultado",
];
/// Barra de pasos. `links` son los destinos de los pasos ya superados.
pub fn steps(current: usize, links: &[(usize, String)]) -> String {
    let mut s = String::from("<ol class=wz aria-label='Pasos de la importación'>");
    for (i, name) in STEPS.iter().enumerate() {
        let n = i + 1;
        let inner = format!(
            "<b>{}</b><span>{name}</span>",
            if n < current {
                ui::icon("check")
            } else {
                n.to_string()
            }
        );
        let link = links.iter().find(|l| l.0 == n).filter(|_| n < current);
        s += &match (n == current, link) {
            (true, _) => format!("<li aria-current=step>{inner}</li>"),
            (_, Some((_, href))) => format!("<li class=done><a href='{href}'>{inner}</a></li>"),
            _ if n < current => format!("<li class=done>{inner}</li>"),
            _ => format!("<li>{inner}</li>"),
        }
    }
    s + "</ol>"
}
pub(super) fn frame(
    d: &mut Draft,
    step: usize,
    title: &str,
    sub: &str,
    body: &str,
) -> Html<String> {
    let base = format!("{BASE}/i/{}", d.id);
    let mut links = vec![
        (1, format!("{BASE}/importar")),
        (3, format!("{base}/archivo")),
    ];
    if d.mapped {
        links.push((4, format!("{base}/columnas")))
    }
    if d.analysis.is_some() {
        links.push((5, format!("{base}/revisar")))
    }
    let cancel = format!(
        "<form method=post action='{base}/cancelar'><button class='ghost danger'>{}Cancelar importación</button></form>",
        ui::icon("x")
    );
    let flash = match d.notice.take() {
        Some((ok, text)) => note(
            if ok { "ok" } else { "bad" },
            &format!("<p>{}</p>", esc(&text)),
        ),
        None => String::new(),
    };
    Html(page(&format!(
        "{}{}{}{flash}{body}",
        ui::back(BASE, "Importar y exportar"),
        ui::header(
            &format!("Importar · {}", d.kind.label()),
            title,
            sub,
            &cancel
        ),
        steps(step, &links),
    )))
}
pub(super) fn option(value: &str, label: &str, selected: bool) -> String {
    format!(
        "<option value='{}'{}>{}</option>",
        esc(value),
        if selected { " selected" } else { "" },
        esc(label)
    )
}
pub(super) fn check(name: &str, value: &str, checked: bool, label: &str) -> String {
    format!(
        "<label><input type=checkbox name='{name}' value='{}'{}>{label}</label>",
        esc(value),
        if checked { " checked" } else { "" }
    )
}
/// Vuelve a comprobar los datos y lleva a `back`, o a la pantalla de progreso si se alarga.
pub(super) async fn after_change(db: &Db, id: &str, back: &str) -> Response {
    if with(id, |d| launch(db, d)).is_none() {
        return gone();
    }
    if wait(id).await {
        Redirect::to(back).into_response()
    } else {
        Redirect::to(&format!("{BASE}/i/{id}/progreso")).into_response()
    }
}
