//! Páginas de «Equipo y permisos», una sección por archivo. Aquí, las piezas que comparten.
use super::*;
use axum::Extension;
use org::Kind;
use web::esc;

mod account;
mod act;
mod audit;
mod entry;
mod grid;
mod groups;
mod photo;
mod preview;
mod proposal;
mod roles;
mod security;
mod user;
mod users;
mod wizard;
pub use account::account;
pub use act::act;
use act::run;
pub use audit::audit;
pub use entry::{entry, entry_save};
pub use groups::{group, groups};
pub use photo::{avatar, my_photo, photo};
pub use preview::{leave_preview, preview, preview_bar, preview_switch};
pub use proposal::card;
use roles::{NOTE, note};
pub use roles::{role, role_save, roles};
pub use security::security;
pub use user::{user, user_save};
pub use users::users;
pub use wizard::{wizard, wizard_step};

/// Cuándo hay que demostrar quién se es al aprobar algo.
const RECENT: &str = "Solo hace falta si verificaste tu identidad hace más de 10 minutos.";
type Page = Result<Html<String>, StatusCode>;

/// Vista elegida dentro de una pantalla que tiene dos.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Show {
    ver: String,
}

// ── Formularios ──────────────────────────────────────────────────────────────

/// Botón que envía su formulario pidiendo esa operación.
fn button(op: Op, class: &str, label: &str) -> String {
    let class = if class.is_empty() {
        String::new()
    } else {
        format!(" class={class}")
    };
    format!("<button{class} name=op value={op}>{label}</button>")
}
fn option(value: impl std::fmt::Display, label: &str, on: bool) -> String {
    format!(
        "<option value='{value}'{}>{}</option>",
        if on { " selected" } else { "" },
        esc(label)
    )
}
fn post(path: &str) -> String {
    format!("<form method=post action='{BASE}{path}'>")
}
fn hidden(name: &str, value: impl std::fmt::Display) -> String {
    format!(
        "<input type=hidden name='{}' value='{}'>",
        esc(name),
        esc(&value.to_string())
    )
}
fn people_options(org: &Org, chosen: u64, skip: u64, none: &str) -> String {
    let mut s = option(0, none, chosen == 0);
    for u in org
        .users
        .iter()
        .filter(|u| u.status != Status::Archived && u.id != skip)
    {
        s += &option(u.id, &u.full(), u.id == chosen)
    }
    s
}
fn role_options(org: &Org, chosen: &str, g: &Grant) -> String {
    org.roles
        .iter()
        .filter(|r| !r.archived || r.id == chosen)
        .filter(|r| g.owner || r.id != perms::OWNER)
        .map(|r| option(&r.id, &r.name, r.id == chosen))
        .collect()
}
fn group_options(org: &Org, kind: Kind, chosen: u64, skip: u64, none: &str) -> String {
    let mut s = option(0, none, chosen == 0);
    for g in org.groups.iter().filter(|g| g.kind == kind && g.id != skip) {
        s += &option(g.id, &g.name, g.id == chosen)
    }
    s
}
fn team_boxes(org: &Org, user: u64, chosen: &[u64]) -> String {
    let teams: Vec<_> = org.groups.iter().filter(|g| g.kind == Kind::Team).collect();
    if teams.is_empty() {
        return "<p class=muted>Aún no hay equipos. Puedes crearlos en «Equipos y departamentos».</p>".into();
    }
    let mut s = String::from("<fieldset><legend>Equipos</legend><div class=chk>");
    for g in teams {
        let on = chosen.contains(&g.id) || (user != 0 && g.members.contains(&user));
        s += &format!(
            "<label><input type=checkbox name=equipo value={}{}> {}</label>",
            g.id,
            if on { " checked" } else { "" },
            esc(&g.name)
        )
    }
    s + "</div></fieldset>"
}

// ── Personas y permisos ──────────────────────────────────────────────────────

/// Retrato de una persona: su foto o su inicial.
pub fn face(u: &User, big: bool) -> String {
    let class = if big { "avatar big" } else { "avatar" };
    if u.avatar.is_empty() {
        format!(
            "<span class='{class}' aria-hidden=true>{}</span>",
            web::initial(&u.full())
        )
    } else {
        format!(
            "<span class='{class} photo' aria-hidden=true><img src='/crm/avatar/{}?v={}' alt='' loading=lazy></span>",
            u.id,
            esc(&u.avatar)
        )
    }
}
fn status_badge(s: Status) -> String {
    ui::badge(
        match s {
            Status::Active => "ok",
            Status::Pending => "warn",
            Status::Suspended => "danger",
            Status::Archived => "",
        },
        s.label(),
    )
}
/// Retrato y nombre de una persona, con un detalle debajo.
fn portrait(u: &User, detail: &str) -> String {
    format!(
        "{}<span><b>{}</b><small>{}</small></span>",
        face(u, false),
        esc(&u.full()),
        esc(detail)
    )
}
/// Enlace a la ficha de una persona dentro de una tabla.
fn person_link(u: &User, detail: &str) -> String {
    format!(
        "<a class=person href='{BASE}/usuarios/{}'>{}</a>",
        u.id,
        portrait(u, detail)
    )
}
/// Fila que enlaza con la ficha de una persona; `end` va al final.
fn person_row(u: &User, detail: &str, end: &str) -> String {
    format!(
        "<a class=row href='{BASE}/usuarios/{}'><span class=person>{}</span>{end}</a>",
        u.id,
        portrait(u, detail)
    )
}
/// Una sesión abierta de la persona, con el formulario para cerrarla si puede.
fn session_row(s: &auth::Open, close: &str) -> String {
    format!(
        "<div class=row><div><b>{}{}</b><small>Iniciada {} · inactiva {} min</small></div>{close}</div>",
        esc(&s.device),
        if s.current { " · esta sesión" } else { "" },
        when(s.started),
        s.idle / 60
    )
}
/// Lo que permite un perfil, en frases, como elementos de una lista.
fn abilities(cells: &Cells, hidden: u8) -> String {
    summary(cells, hidden)
        .iter()
        .map(|l| format!("<li>{}</li>", esc(&nivel::say(l))))
        .collect()
}
/// Pestañas de una pantalla con dos vistas: la normal y la de `?ver=`.
fn views(label: &str, path: &str, names: [&str; 2], key: &str, show: &Show) -> String {
    let on = |k: &str| {
        if show.ver == k {
            " aria-current=page"
        } else {
            ""
        }
    };
    format!(
        "<nav class='tabs sub' aria-label='{label}'><a href='{BASE}{path}'{}>{}</a><a href='{BASE}{path}?ver={key}'{}>{}</a></nav>",
        on(""),
        names[0],
        on(key),
        names[1]
    )
}

// ── Marco de las secciones ───────────────────────────────────────────────────

/// Cabecera común de las secciones.
fn tabs(here: &str) -> String {
    let mut s = String::from("<nav class='tabs wrap' aria-label='Secciones de equipo y permisos'>");
    for (path, label, glyph, m) in [
        ("", "Usuarios", "users", M::Usuarios),
        ("/roles", "Roles y permisos", "shield-check", M::Roles),
        (
            "/grupos",
            "Equipos y departamentos",
            "users-round",
            M::Equipos,
        ),
        (
            "/seguridad",
            "Sesiones y seguridad",
            "key-round",
            M::Seguridad,
        ),
        ("/dominios", "Quién puede entrar", "at-sign", M::Seguridad),
        (
            "/registro",
            "Registro de actividad",
            "scroll-text",
            M::Auditoria,
        ),
    ] {
        if !team::can(m, A::Ver) {
            continue;
        }
        s += &format!(
            "<a href='{BASE}{path}'{}>{}{label}</a>",
            if here == path {
                " aria-current=page"
            } else {
                ""
            },
            ui::icon(glyph)
        );
    }
    s + "</nav>"
}
fn page(here: &str, title: &str, sub: &str, actions: &str, body: &str) -> Html<String> {
    let login = team::grant().map(|g| {
        if g.preview.is_some() {
            String::new()
        } else {
            g.login.clone()
        }
    });
    Html(web::settings_page(&format!(
        "{}{}{}<div class=people>{body}</div><script>{SCRIPT}</script>",
        ui::header("Equipo y permisos", title, sub, actions),
        tabs(here),
        login.map(|l| notice(&l)).unwrap_or_default()
    )))
}
/// Aviso pendiente, ya pintado.
fn notice(login: &str) -> String {
    let Some(f) = take_flash(login) else {
        return String::new();
    };
    let origin = env::var("CRM_ORIGIN").unwrap_or_default();
    let mut s = format!(
        "<div class='note {}' role=status>{}<div><p>{}</p>",
        if f.bad { "bad" } else { "ok" },
        ui::icon(if f.bad {
            "circle-alert"
        } else {
            "circle-check"
        }),
        esc(&f.message)
    );
    for (name, link) in &f.links {
        let url = format!("{origin}{link}");
        let letter = letter(link, &url);
        let mail = letter.map(|(subject, text)| {
            let to = format!("mailto:?subject={}&body={}", pct(subject), pct(&text));
            format!(
                "<a class='btn sm' href='{}'>Escribirle un correo</a>",
                esc(&to)
            )
        });
        s += &format!(
            "<label class=wide>Enlace de un solo uso para {}<input readonly value='{}' data-copy></label><div class=acts><button type=button class=sm data-copy-from>Copiar enlace</button>{}</div><small>Solo se muestra ahora. Caduca en 7 días y solo sirve a esa persona. Si lo pierdes, genera otro: el anterior deja de valer.</small>",
            esc(name),
            esc(&url),
            mail.unwrap_or_default()
        );
    }
    s + "</div></div>"
}
/// Lo que se le escribe a una persona con su enlace, según para qué es. Nada si ya no sirve.
fn letter(link: &str, url: &str) -> Option<(&'static str, String)> {
    let token = link.rsplit('/').next().unwrap_or_default();
    let (u, kind) = org::invitation(token)?;
    let own = match org::private() {
        true => format!(
            " en un dispositivo conectado a Tailscale con tu cuenta, {}",
            u.login
        ),
        false => String::new(),
    };
    let after = "Después entrarás siempre con tres cosas: tu correo, tu contraseña y el código de la aplicación.";
    let (subject, why, what) = match kind {
        org::InviteKind::Password => (
            "Tu contraseña del CRM",
            "Con este enlace puedes elegir otra contraseña para el CRM".to_owned(),
            "Ten a mano el móvil: te pedirá el código de tu aplicación autenticadora.",
        ),
        org::InviteKind::Join => (
            "Invitación al CRM",
            format!("Tienes acceso al CRM de {}", control::brand()),
            "Elegirás una contraseña y vincularás una aplicación autenticadora en tu móvil.",
        ),
        _ => (
            "Vuelve a entrar en el CRM",
            format!(
                "Hay que preparar de nuevo tu acceso al CRM de {}",
                control::brand()
            ),
            "Elegirás otra contraseña y vincularás de nuevo tu aplicación autenticadora.",
        ),
    };
    let text = format!(
        "Hola {}:\n\n{why}. Abre este enlace{own}. Es de un solo uso y caduca en 7 días:\n\n{url}\n\n{what} {after}\n\nTu correo para entrar es {}.",
        u.name, u.login
    );
    Some((subject, text))
}
fn pct(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
#[cfg(test)]
mod tests;
