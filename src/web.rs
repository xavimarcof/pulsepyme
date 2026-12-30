//! Las páginas del trabajo diario: inicio, contactos, agenda, ficha, presupuestos y catálogo.
//! Aquí, lo que comparten todas: el escapado, los importes, la búsqueda de fichas y el marco.
use super::*;
use crate::contacts::Refusal;

pub mod again;
mod agenda;
mod card;
mod catalog;
mod contacts;
pub mod markup;
pub mod once;
mod pdf;
mod quotes;
mod save;
mod start;
pub use again::wrong;
pub use agenda::{CHOICES, Sections, agenda, appoint, people};
pub use card::detail;
pub use catalog::catalog;
use contacts::Filter;
pub use contacts::{contacts, urlencode};
pub use pdf::pdf;
pub use quotes::print;
pub use save::save;

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
/// Importe para mostrar. Si la persona no puede consultar los importes del
/// módulo que se está pintando, se sustituye por una raya: tampoco se filtra
/// por totales, sumas ni contadores de dinero. Los de una sola ficha se pintan dentro de
/// `team::with_money_of`: el permiso puede llegar a unas y no a otras.
pub fn money(n: i64) -> String {
    if team::money_ok() {
        amount(n)
    } else {
        "—".into()
    }
}
/// Importe de otro módulo que el que se está pintando: hacen falta los dos permisos.
pub fn money_if(allowed: bool, n: i64) -> String {
    if allowed { money(n) } else { "—".into() }
}
/// Importe sin filtrar, para documentos que se emiten (PDF, registros fiscales): «1.452,00 €».
/// Quien llega aquí ya ha pasado el permiso de descargar o emitir el documento. Es la única
/// función que escribe un importe para leerlo; lo que va en un campo de formulario o en una
/// exportación no lleva separador de miles.
pub fn amount(n: i64) -> String {
    let (whole, sign) = (n.unsigned_abs() / 100, if n < 0 { "−" } else { "" });
    let whole = import::wizard::thousands(whole as usize);
    format!("{sign}{whole},{:02} €", n.unsigned_abs() % 100)
}
/// Un importe con lo que lo nombra, para que no se parta en dos líneas dentro de un texto.
pub fn kept(text: impl std::fmt::Display) -> String {
    format!("<span class=num>{text}</span>")
}
/// Una cookie del CRM. Va siempre con `Secure`, salvo en una instalación de prueba: allí se entra por http y
/// hay navegadores que no la guardarían.
pub fn cookie(name: &str, value: &str, site: &str, age: u64) -> String {
    let secure = if org::local() { "" } else { " Secure;" };
    format!("{name}={value}; Path=/crm;{secure} HttpOnly; SameSite={site}; Max-Age={age}")
}
pub fn page(body: &str) -> String {
    shell(body, false)
}
pub fn settings_page(body: &str) -> String {
    shell(body, true)
}
tokio::task_local! {pub static CURRENT_PATH:String;}
fn shell(body: &str, settings: bool) -> String {
    ui::shell(body, settings)
}
pub fn start(id: u64, op: Op) -> String {
    format!(
        "<form method=post action=/crm/guardar><input type=hidden name=id value={id}><input type=hidden name=op value={op}>"
    )
}
/// Lo mismo, para cambiar lo que la ficha ya tiene: lleva la huella de lo que se enseña.
pub fn edits(c: &Contact, op: Op) -> String {
    format!(
        "{}<input type=hidden name=seen value={}>",
        start(c.id, op),
        cards::seen(c, op)
    )
}
pub fn initial(name: &str) -> String {
    name.trim()
        .chars()
        .next()
        .map(|c| esc(&c.to_uppercase().to_string()))
        .unwrap_or_else(|| "·".into())
}
/// El mes en curso.
pub fn month_name() -> &'static str {
    use chrono::Datelike;
    dates::MONTHS[chrono::Local::now().month0() as usize]
}
pub fn greeting() -> (&'static str, String) {
    use chrono::{Datelike, Timelike};
    let now = chrono::Local::now();
    let hello = match now.hour() {
        6..=12 => "Buenos días",
        13..=20 => "Buenas tardes",
        _ => "Buenas noches",
    };
    let day = dates::DAYS[now.weekday().num_days_from_monday() as usize];
    (hello, format!("{day}, {} de {}", now.day(), month_name()))
}
pub async fn home(
    axum::Extension(h): axum::Extension<Arc<bots::Hub>>,
    State(db): State<Db>,
    Query(f): Query<Filter>,
) -> Result<Response, StatusCode> {
    use perms::{A, M};
    if team::can(M::Empresa, A::Configurar) && control::current().name.is_empty() {
        return Ok(Redirect::to("/crm/estreno").into_response());
    }
    if f.new == 1 {
        team::need(M::Leads, A::Crear)?;
        return Ok(Html(page(&contacts::new_lead())).into_response());
    }
    if f.stage.is_empty() && f.q.is_empty() && !team::can(M::Mando, A::Ver) {
        // Una sola lectura de las fichas para todo el panel de inicio.
        let projects = team::can(M::Proyectos, A::Ver);
        let linked = if projects {
            dashboard::read(&db)
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
                .projects()
                .values()
                .map(|p| p.client)
                .collect()
        } else {
            Default::default()
        };
        let pool = directory::panel(&db, &linked, projects)
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let body = estreno::starters(&db) + &start::panel(&db, pool.cards);
        return Ok(Html(page(&body)).into_response());
    }
    if !f.stage.is_empty() || !f.q.is_empty() {
        if !ui::allowed("/crm/contactos") {
            return Err(StatusCode::FORBIDDEN);
        }
        return Ok(contacts(State(db), Query(f)).await?.into_response());
    }
    let cs = directory::panel(&db, &Default::default(), false)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if team::can(M::Mando, A::Ver) {
        let banner = if team::can(M::Automatizaciones, A::Ver) {
            control::banner(&db, &h).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        } else {
            String::new()
        };
        let body = banner
            + &estreno::starters(&db)
            + &dashboard::render(&db, &cs, &h).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        return Ok(Html(page(&body)).into_response());
    }
    Err(StatusCode::FORBIDDEN)
}
impl From<Refusal> for StatusCode {
    /// Lo que no se alcanza no existe para quien pregunta: 404, no 403.
    fn from(why: Refusal) -> StatusCode {
        match why {
            Refusal::Missing => StatusCode::NOT_FOUND,
            Refusal::Broken => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}
/// `contacts::find`, para manejadores.
pub fn find(db: &Database, id: u64) -> Result<Contact, StatusCode> {
    Ok(crate::contacts::find(db, id)?)
}
/// `contacts::find_on`, para manejadores.
pub fn find_on(db: &Database, id: u64, m: perms::M, a: perms::A) -> Result<Contact, StatusCode> {
    Ok(crate::contacts::find_on(db, id, m, a)?)
}
#[cfg(test)]
mod tests;
