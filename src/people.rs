//! «Equipo y permisos»: usuarios, roles, equipos y departamentos, sesiones y
//! seguridad y registro de actividad. Aquí están las rutas y lo que no depende de una
//! pantalla: los avisos de un solo uso, qué permite la vista previa, el reparto de los
//! registros y las ventas de cada responsable. Toda modificación del directorio pasa por
//! `org::apply`, que es quien autoriza.
use super::*;
use org::{Action, Fields, Mask, Op, Org, Origin, Records, Status, User};
use perms::{A, Cells, Grant, M};
use std::collections::{BTreeMap, HashMap};
use std::sync::{LazyLock, Mutex};

pub mod assistant;
mod effects;
mod matrix;
mod pages;
mod store;
pub use crate::search::fold;
pub use matrix::summary;
pub use pages::{face, leave_preview, preview, preview_bar};

pub const BASE: &str = "/crm/ajustes/equipo";
pub const SCRIPT: &str = include_str!("people/app.js");

pub fn routes() -> Router<Db> {
    Router::new()
        .route("/ajustes/equipo", get(pages::users).post(pages::act))
        .route(
            "/ajustes/equipo/usuarios",
            get(pages::users).post(pages::act),
        )
        .route(
            "/ajustes/equipo/usuarios/nuevo",
            get(pages::wizard).post(pages::wizard_step),
        )
        .route(
            "/ajustes/equipo/usuarios/{id}",
            get(pages::user).post(pages::user_save),
        )
        .route(
            "/ajustes/equipo/usuarios/{id}/foto",
            post(pages::photo).layer(axum::extract::DefaultBodyLimit::max(
                org::AVATAR_MAX + 16384,
            )),
        )
        .route("/ajustes/equipo/roles", get(pages::roles).post(pages::act))
        .route(
            "/ajustes/equipo/roles/{id}",
            get(pages::role).post(pages::role_save),
        )
        .route(
            "/ajustes/equipo/grupos",
            get(pages::groups).post(pages::act),
        )
        .route("/ajustes/equipo/grupos/{id}", get(pages::group))
        .route(
            "/ajustes/equipo/seguridad",
            get(pages::security).post(pages::act),
        )
        .route(
            "/ajustes/equipo/dominios",
            get(pages::entry).post(pages::entry_save),
        )
        .route("/ajustes/equipo/registro", get(pages::audit))
        .route("/cuenta", get(pages::account).post(pages::act))
        .route(
            "/cuenta/foto",
            post(pages::my_photo).layer(axum::extract::DefaultBodyLimit::max(
                org::AVATAR_MAX + 16384,
            )),
        )
        .route("/avatar/{id}", get(pages::avatar))
        .route("/vista-previa", post(pages::preview_switch))
}

// ── Avisos de un solo uso ────────────────────────────────────────────────────

/// Mensaje que se enseña una vez tras una operación. Los enlaces de invitación
/// viajan aquí y no en la dirección de la página: no quedan en el historial.
#[derive(Clone, Default)]
pub struct Flash {
    pub message: String,
    pub links: Vec<(String, String)>,
    pub bad: bool,
    at: i64,
}
static FLASH: LazyLock<Mutex<HashMap<String, Flash>>> = LazyLock::new(Default::default);
pub fn flash(login: &str, message: &str, links: Vec<(String, String)>, bad: bool) {
    if let Ok(mut map) = FLASH.lock() {
        let now = org::now();
        map.retain(|_, f| f.at + 600 > now);
        map.insert(
            login.to_owned(),
            Flash {
                message: message.to_owned(),
                links,
                bad,
                at: now,
            },
        );
    }
}
fn take_flash(login: &str) -> Option<Flash> {
    FLASH
        .lock()
        .ok()?
        .remove(login)
        .filter(|f| f.at + 600 > org::now())
}

// ── Vista previa de un perfil ────────────────────────────────────────────────

fn preview_target(value: &str, own: &Grant) -> Option<Grant> {
    let live = org::live();
    let mut seen = if let Some(id) = value.strip_prefix('u') {
        if !own.can(M::Usuarios, A::Ver) {
            return None;
        }
        let user = live.org.user(id.parse().ok()?)?;
        if user.id == own.id {
            return None;
        }
        live.org.grant(user)
    } else if let Some(role) = value.strip_prefix("r.") {
        if !own.can(M::Roles, A::Ver) {
            return None;
        }
        let r = live.org.role(role)?;
        Grant {
            id: 0,
            login: own.login.clone(),
            name: format!("Perfil {}", r.name),
            role: r.id.clone(),
            role_name: r.name.clone(),
            owner: false,
            cells: live.org.role_cells(&r.id),
            hidden: live.org.role_hidden(&r.id),
            ..Default::default()
        }
    } else {
        return None;
    };
    // Nadie mira con más permisos de los que tiene.
    if !own.owner && (!own.cells.covers(&seen.cells) || own.hidden & !seen.hidden != 0) {
        return None;
    }
    seen.owner = false;
    seen.preview = Some(own.name.clone());
    seen.observer = Some(Box::new(own.clone()));
    Some(seen)
}
/// En vista previa solo se lee: ni escrituras, ni descargas, ni datos personales de la otra persona.
pub fn preview_allows(post: bool, path: &str, need: &perms::Need) -> bool {
    if post {
        return matches!(path, "/crm/vista-previa" | "/crm/apariencia" | "/crm/salir");
    }
    if matches!(
        path,
        "/crm/chat"
            | "/crm/cuenta"
            | "/crm/ajustes/iphone"
            | "/crm/acceso"
            // La dirección secreta de su agenda y su cuenta de Google.
            | "/crm/agenda/calendario"
            | "/crm/agenda/google"
    ) || path.starts_with("/crm/unirse")
        || path.ends_with("/registro")
    {
        return false;
    }
    let risky = |list: &[(M, A)]| {
        list.iter()
            .any(|(_, a)| matches!(a, A::Descargar | A::Exportar))
    };
    match need {
        perms::Need::Open => true,
        perms::Need::Any(list) | perms::Need::All(list) => !risky(list),
    }
}

// ── Reasignación de registros ────────────────────────────────────────────────

/// Pasa los registros de una persona a otra. No borra nada: cada ficha anota el cambio.
pub fn reassign(db: &Database, from: &str, to: &str, kinds: &[Records]) -> Res<usize> {
    let has = |k: Records| kinds.contains(&k);
    let mut count = 0;
    let dest = if to.is_empty() {
        "Sin asignar".to_owned()
    } else {
        org::name_of(to)
    };
    let stamp = Utc::now().format("%d/%m/%Y %H:%M").to_string();
    let who = team::actor();
    store::edit_contacts(db, |c| {
        let mut touched = false;
        let lead = c.stage == Stage::Lead;
        let mine = c.assigned == from;
        let moves = mine && (lead && has(Records::Leads) || !lead && has(Records::Clients));
        if has(Records::Deals) {
            // Una oportunidad sin responsable propio es de quien lleva la ficha. Tras el
            // cambio debe ser del destino: hereda de la ficha si esta también pasa a él y,
            // si no, queda a su nombre.
            let after = if moves { to } else { c.assigned.as_str() };
            for d in c.deals.iter_mut() {
                let explicit = d.owner == from;
                if !explicit && !(d.owner.is_empty() && mine) {
                    continue;
                }
                let next = if after == to { "" } else { to };
                if next.is_empty() && after == from {
                    // Sin destino y con la ficha en las mismas manos no hay a quién pasarla.
                    continue;
                }
                d.owner = next.to_owned();
                touched = true;
                count += 1;
            }
        }
        if moves {
            c.assigned = to.to_owned();
            c.shared.retain(|s| s != to);
            c.history
                .push(format!("{stamp} UTC · {who} · Responsable · {dest}"));
            touched = true;
            count += 1;
        }
        touched
    })?;
    if has(Records::Projects) {
        count += kanban::reassign(db, from, to)?;
    }
    Ok(count)
}
/// Registros que tiene asignados cada persona: clientes, leads, oportunidades y proyectos.
pub fn workload(db: &Database) -> BTreeMap<String, [usize; 4]> {
    let mut out: BTreeMap<String, [usize; 4]> = BTreeMap::new();
    let cards = stored_contacts(db).unwrap_or_default();
    for c in cards.iter().filter(|c| !c.erased) {
        if !c.assigned.is_empty() {
            out.entry(c.assigned.clone()).or_default()[usize::from(c.stage == Stage::Lead)] += 1
        }
        for d in &c.deals {
            // Sin responsable propio, la oportunidad es de quien lleva la ficha.
            let owner = if d.owner.is_empty() {
                &c.assigned
            } else {
                &d.owner
            };
            if !owner.is_empty() {
                out.entry(owner.clone()).or_default()[2] += 1
            }
        }
    }
    for (login, n) in kanban::assigned(db) {
        out.entry(login).or_default()[3] += n
    }
    out
}
/// Ventas aceptadas este mes por el responsable de cada ficha, en céntimos. Cuenta las de toda la
/// empresa: quien llama comprueba antes que la persona ve todos los importes.
fn sold(db: &Database) -> BTreeMap<String, i64> {
    let month = chrono::Local::now().format("%Y-%m").to_string();
    let mut sold: BTreeMap<String, i64> = BTreeMap::new();
    for c in stored_contacts(db).unwrap_or_default() {
        let sum: i64 = c
            .quotes
            .iter()
            .filter(|q| {
                q.status == QuoteStatus::Accepted
                    && contacts::accepted_on(&c, q).starts_with(&month)
            })
            .map(|q| q.total)
            .sum();
        if sum > 0 {
            *sold.entry(c.assigned.clone()).or_default() += sum
        }
    }
    sold
}

// ── Consultas para el asistente y los conectores ─────────────────────────────

/// Personas activas que llevan `days` días o más sin entrar.
pub fn inactive(org: &Org, days: i64) -> Vec<&User> {
    let limit = org::now() - days * 86400;
    org.users
        .iter()
        .filter(|u| u.status == Status::Active && u.last_seen < limit)
        .collect()
}
/// Fecha y hora local legibles de una marca de tiempo.
pub fn when(at: i64) -> String {
    if at <= 0 {
        return "Nunca".into();
    }
    dates::at(at)
}
