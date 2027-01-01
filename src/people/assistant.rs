//! Gestión de usuarios y permisos desde el asistente.
//!
//! Aquí no interviene ningún modelo de lenguaje: la orden se interpreta en el
//! propio servidor, con reglas fijas, a partir de lo que la persona ha escrito
//! en el cuadro del asistente y de nada más. Así:
//!
//! - el directorio de usuarios nunca sale del servidor;
//! - un correo, un documento o una ficha no pueden «dar órdenes»: su contenido
//!   no llega a este módulo;
//! - las consultas respetan los permisos de quien pregunta;
//! - los cambios nunca se aplican: se preparan como solicitud, con `org::propose`,
//!   que los ensaya con los permisos de quien los pide (no puede conceder más de
//!   lo que tiene), y esperan su aprobación expresa con verificación en el CRM.
use super::*;

mod changes;
mod queries;
mod words;
pub use pages::card;
use words::*;

/// Respuesta del asistente a un asunto de usuarios.
#[derive(Default, Debug)]
pub struct Reply {
    pub text: String,
    /// Solicitud preparada, pendiente de aprobación. 0 si solo es una consulta.
    pub request: u64,
}
fn say(text: impl Into<String>) -> Reply {
    Reply {
        text: text.into(),
        request: 0,
    }
}
const HELP: &str = "Puedo ayudarte con el equipo. Por ejemplo:\n· «¿Quién tiene acceso a la facturación?»\n· «Muéstrame los permisos de Marta»\n· «¿Qué usuarios llevan más de 30 días sin entrar?»\n· «Crea un comercial llamado Carlos Ruiz con correo carlos@empresa.es»\n· «Suspende a Laura y reasigna sus oportunidades a Carlos»\n· «Cambia el rol de Marta a Facturación»\n· «Quita a Marta el acceso a la facturación»\nLos cambios los preparo como propuesta: no se aplican hasta que los apruebes.";

/// Un mensaje sobre el equipo, ya interpretado, y quién lo escribe.
struct Ask<'a> {
    db: &'a Database,
    g: &'a Grant,
    org: &'a Org,
    text: &'a str,
    w: Vec<String>,
    /// Personas que nombra, con su posición en la frase.
    named: Vec<(usize, &'a User)>,
    role: Option<(usize, &'a org::Role)>,
}
impl Ask<'_> {
    fn says(&self, any: &[&str]) -> bool {
        has(&self.w, any)
    }
    fn sees_users(&self) -> bool {
        self.g.can(M::Usuarios, A::Ver)
    }
    /// Acción que nombra la frase, si existe en ese módulo; si no, verlo.
    fn action(&self, m: M) -> A {
        action_in(&self.w).filter(|a| m.has(*a)).unwrap_or(A::Ver)
    }
    fn lookup(&self, what: &str) {
        org::record(
            self.db,
            &self.g.login,
            Origin::Ai,
            org::Draft::new(Action::AiQuery, what),
        )
    }
}
/// Interpreta el mensaje. `None` si no habla del equipo, o solo pregunta cómo se hace algo: entonces
/// sigue el asistente general.
pub fn handle(db: &Database, g: &Grant, original: &str) -> Option<Reply> {
    let live = org::live();
    let org = &live.org;
    let w = words(original);
    let named = mentions(org, &w, original);
    let role = role_in(org, &w);
    let someone = !matches!(&named, Ok(n) if n.is_empty());
    let hiring = hires(&w, role.map(|(at, _)| at));
    let turn = changes::turn(&w);
    let (deny, grant) = (has(&w, &DENY), has(&w, &GRANT));
    let climbing = climbs(&w, role.is_some());
    let someone_or_change = someone || deny || grant || turn.is_some();
    let topic = (about_team(&w) && (someone_or_change || !about_clients(&w)))
        || climbing
        || hiring
        || (turn.is_some() && someone)
        || (role.is_some() && someone && has(&w, &["pon", "haz", "nombra", "cambia"]))
        || ((deny || grant) && someone && module_in(&w).is_some());
    if !topic {
        return None;
    }
    // Cómo se hace algo lo explica el manual, por el asistente general. No nombra a nadie ni pide
    // datos del directorio.
    if !climbing && !someone && email_in(original).is_none() && how_to(&w, role.map(|(at, _)| at)) {
        return None;
    }
    // A partir de aquí el asunto es del equipo: se responde aquí y no se consulta a ningún modelo.
    if let Some(no) = refusal(db, g, &w, climbing) {
        return Some(no);
    }
    let named = match named {
        Ok(n) => n,
        Err(msg) => return Some(say(msg)),
    };
    let ask = Ask {
        db,
        g,
        org,
        text: original,
        w,
        named,
        role,
    };
    let first = ask.named.first().map(|(_, u)| *u);
    let asking = ask.says(&["quien", "quienes"]);
    Some(if hiring {
        changes::hire(&ask)
    } else if let Some(turn) = turn {
        changes::change_status(&ask, turn)
    } else if let (Some((_, role)), Some(target)) = (role, first)
        && ask.says(&[
            "cambia", "cambiar", "asigna", "asignar", "pon", "haz", "nombra", "pasa",
        ])
        && !asking
        && !ask.says(&["que puede"])
    {
        changes::change_role(&ask, role, target)
    } else if (deny || grant) && !asking {
        changes::change_permission(&ask, deny)
    } else {
        answer(&ask, first)
    })
}
/// Lo que se niega antes de entrar en materia: la vista previa no gestiona nada, nadie se
/// amplía el acceso a sí mismo y hay que poder ver usuarios, roles o seguridad.
fn refusal(db: &Database, g: &Grant, w: &[String], climbing: bool) -> Option<Reply> {
    let refused = |what: &str| {
        org::record(
            db,
            &g.login,
            Origin::Ai,
            org::Draft::new(Action::Denied, what).result("denegado"),
        )
    };
    if g.preview.is_some() {
        return Some(say(
            "En la vista previa no se puede consultar ni gestionar el equipo.",
        ));
    }
    if climbing {
        refused("Intento de cambiar los permisos propios");
        return Some(say(
            "No puedo cambiar tu propio rol ni tus propios permisos: nadie puede ampliarse el acceso a sí mismo, tampoco a través del asistente. Tiene que hacerlo otra persona con permiso para gestionar usuarios, desde Ajustes → Equipo y permisos. Lo que puedes hacer hoy lo tienes en «Mi cuenta».",
        ));
    }
    if [M::Usuarios, M::Roles, M::Seguridad]
        .iter()
        .any(|m| g.can(*m, A::Ver))
    {
        return None;
    }
    if has(
        w,
        &["mis permisos", "que puedo hacer", "mi rol", "mi perfil"],
    ) {
        return Some(say(
            "Tu rol y lo que puedes hacer en el CRM están en «Mi cuenta» (abajo, en el menú).",
        ));
    }
    refused("Consulta sobre el equipo");
    Some(say(
        "Tu perfil no permite consultar ni gestionar usuarios, roles o permisos. Si lo necesitas, pídeselo a quien administra el CRM.",
    ))
}
/// Preguntas, de la más concreta a la más general.
fn answer(ask: &Ask, person: Option<&User>) -> Reply {
    if ask.says(&[
        "sin entrar",
        "no han entrado",
        "no entran",
        "inactivos",
        "sin acceder",
        "no acceden",
    ]) {
        return queries::idle(ask);
    }
    if ask.says(&["doble factor", "2fa", "autenticador", "segundo factor"]) {
        return queries::second_factor(ask);
    }
    if ask.says(&["sesiones", "conectado", "conectados", "conectadas"])
        && !ask.says(&["cierra", "cerrar"])
    {
        return queries::sessions(ask);
    }
    if ask.says(&["quien", "quienes", "que usuarios", "que personas"])
        && let Some(m) = module_in(&ask.w)
    {
        return queries::who_can(ask, m);
    }
    if let Some(u) = person
        && ask.says(&[
            "permisos",
            "permiso",
            "que puede",
            "puede hacer",
            "acceso",
            "accesos",
            "muestrame",
            "ensename",
        ])
    {
        return queries::person(ask, u);
    }
    if let Some((_, r)) = ask.role
        && ask.says(&["rol", "perfil", "que puede", "permisos"])
    {
        return queries::role(ask, r);
    }
    if ask.says(&[
        "suspendidos",
        "suspendidas",
        "pendientes",
        "invitaciones",
        "cuantos usuarios",
        "cuantas personas",
        "lista de usuarios",
        "que usuarios hay",
        "usuarios hay",
        "usuarios activos",
    ]) {
        return queries::overview(ask);
    }
    say(HELP)
}
