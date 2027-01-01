//! Quién está pidiendo y qué puede hacer. Cualquier función del programa puede preguntarlo: la persona
//! viaja con la tarea que atiende su petición.
use super::*;
use perms::{A, Field, Grant, M};

mod pages;
pub use pages::{assign, board, need, report, share};

/// Quién hace la petición. Una persona actúa con sus permisos efectivos. Un agente
/// local (automatizaciones y puente MCP del servidor) tiene su propia lista cerrada
/// de operaciones; un conector remoto actúa además en nombre de una persona y
/// nunca puede más que ella.
#[derive(Clone, Debug)]
pub enum Principal {
    User(Arc<Grant>),
    Agent(Option<Arc<Grant>>),
}
impl Principal {
    #[cfg(test)]
    fn template(login: &str, role: &str) -> Arc<Grant> {
        let t = perms::Template::find(role);
        Arc::new(Grant {
            id: 0,
            login: login.into(),
            name: login.into(),
            role: role.into(),
            role_name: t.map_or(role, |t| t.name).into(),
            owner: role == perms::OWNER && !login.is_empty(),
            cells: if login.is_empty() {
                perms::Cells::default()
            } else {
                t.map(|t| t.cells().normalized()).unwrap_or_default()
            },
            hidden: t.map_or(0, perms::Template::hidden),
            ..Default::default()
        })
    }
    /// Identidad con un rol predefinido, sin pasar por el directorio.
    #[cfg(test)]
    pub fn role(login: &str, role: &str) -> Self {
        Principal::User(Self::template(login, role))
    }
    #[cfg(test)]
    pub fn owner(login: &str) -> Self {
        Self::role(login, perms::OWNER)
    }
    #[cfg(test)]
    pub fn sales(login: &str) -> Self {
        Self::role(login, perms::SALES)
    }
    /// Agente local del servidor.
    pub fn agent() -> Self {
        Principal::Agent(None)
    }
}
tokio::task_local! {pub static USER:Principal;}
/// Qué importes se enseñan en lo que se está pintando. El permiso de verlos también tiene alcance, y
/// puede ser menor que el de ver los registros. De menos a más.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Money {
    Hidden,
    /// Los de unas fichas sí y los de otras no: hay que mirar cada una con `with_money_of`. Lo que no lo
    /// haga, y las sumas, salen sin importe.
    Partly,
    Shown,
}
impl Money {
    /// Los del módulo `m`, para quien hace la petición. En la vista previa, los que vean los dos: la
    /// persona mirada y quien mira, que puede ver sus registros y no sus importes.
    pub fn of(m: M) -> Self {
        let level = |importes, ver| match importes {
            _ if !m.has(A::Importes) => Money::Shown,
            perms::NONE => Money::Hidden,
            _ if importes < ver => Money::Partly,
            _ => Money::Shown,
        };
        let own = level(scope(m, A::Importes), scope(m, A::Ver));
        match grant().as_ref().and_then(|g| g.observer.as_ref()) {
            Some(o) => own.min(level(o.scope(m, A::Importes), o.scope(m, A::Ver))),
            None => own,
        }
    }
    /// Los de lo que se está pintando.
    fn here() -> Self {
        MONEY.try_with(|m| *m).unwrap_or_else(|_| {
            // Fuera de una petición (tareas programadas, pruebas) no hay a quién ocultar.
            if USER.try_with(|_| ()).is_err() {
                Money::Shown
            } else {
                Money::of(M::Presupuestos)
            }
        })
    }
}
tokio::task_local! {pub static MONEY: Money;}
/// Permisos de la persona que hace la petición, o de la persona en cuyo nombre actúa un conector.
pub fn grant() -> Option<Arc<Grant>> {
    USER.try_with(|u| match u {
        Principal::User(g) | Principal::Agent(Some(g)) => Some(g.clone()),
        Principal::Agent(None) => None,
    })
    .ok()
    .flatten()
}
/// Nombre con el que se firma en el historial.
pub fn actor() -> String {
    USER.try_with(|u| match u {
        Principal::User(g) => g.login.clone(),
        Principal::Agent(Some(g)) => format!("MCP · {}", g.name),
        Principal::Agent(None) => "MCP".into(),
    })
    .unwrap_or_default()
}
/// Identidad de la persona responsable de la petición, también detrás de un conector.
pub fn login() -> String {
    grant().map(|g| g.login.clone()).unwrap_or_default()
}
pub fn owner() -> bool {
    USER.try_with(|u| matches!(u, Principal::User(g) if g.owner && !g.login.is_empty()))
        .unwrap_or(false)
}
pub fn agent() -> bool {
    USER.try_with(|u| matches!(u, Principal::Agent(_)))
        .unwrap_or(false)
}
/// Verdadero mientras se mira el CRM con los ojos de otro perfil: no hay escrituras.
pub fn preview() -> bool {
    grant().is_some_and(|g| g.preview.is_some())
}
/// Alcance de un permiso: de `perms::NONE` a `perms::ALL`. Sin identidad, nada.
pub fn scope(m: M, a: A) -> u8 {
    USER.try_with(|u| match u {
        Principal::User(g) | Principal::Agent(Some(g)) => {
            if g.login.is_empty() {
                perms::NONE
            } else {
                g.scope(m, a)
            }
        }
        Principal::Agent(None) => perms::ALL,
    })
    .unwrap_or(perms::NONE)
}
pub fn can(m: M, a: A) -> bool {
    scope(m, a) > perms::NONE
}
/// ¿Alcanza el permiso a un registro de `person`, compartido con `shared`?
pub fn reach(m: M, a: A, person: &str, shared: &[String]) -> bool {
    USER.try_with(|u| match u {
        Principal::User(g) | Principal::Agent(Some(g)) => {
            !g.login.is_empty() && g.reaches(m, a, person, shared)
        }
        Principal::Agent(None) => true,
    })
    .unwrap_or(false)
}
/// Módulo al que pertenece una ficha según su fase.
pub fn home(c: &Contact) -> M {
    module(c.stage)
}
pub fn module(stage: Stage) -> M {
    if stage == Stage::Lead {
        M::Leads
    } else {
        M::Contactos
    }
}
pub fn sees(c: &Contact) -> bool {
    !c.erased && reach(home(c), A::Ver, &c.assigned, &c.shared)
}
/// Permiso sobre las facturas de una ficha. Las de un contacto borrado siguen ahí, aunque él ya no.
pub fn bills(m: M, a: A, c: &Contact) -> bool {
    (c.erased || sees(c)) && reach(m, a, &c.assigned, &c.shared)
}
/// Permiso sobre algo que vive dentro de una ficha: hay que ver la ficha y,
/// además, que el permiso del módulo alcance a su responsable.
pub fn on(m: M, a: A, c: &Contact) -> bool {
    sees(c) && reach(m, a, &c.assigned, &c.shared)
}
/// Permiso sobre la propia ficha (editar, archivar, asignar…).
pub fn card(a: A, c: &Contact) -> bool {
    sees(c) && reach(home(c), a, &c.assigned, &c.shared)
}
/// Acción de `m` con la que se mide hasta dónde llega un permiso sin alcance propio (Tareas, Vencimientos,
/// Por revisar) cuando cambia uno de sus registros: hasta donde llegue «Editar» o, para quien no puede
/// editar ninguno, hasta donde llegue «Ver».
pub fn measure(m: M) -> A {
    if can(m, A::Editar) { A::Editar } else { A::Ver }
}
/// ¿Llega hasta esta ficha un permiso sin alcance propio?
pub fn touches(c: &Contact) -> bool {
    card(measure(home(c)), c)
}
pub fn shows(f: Field) -> bool {
    USER.try_with(|u| match u {
        Principal::User(g) | Principal::Agent(Some(g)) => g.shows(f),
        Principal::Agent(None) => true,
    })
    .unwrap_or(false)
}
/// ¿Se pueden mostrar los importes de lo que se está pintando?
pub fn money_ok() -> bool {
    Money::here() == Money::Shown
}
/// ¿Y al menos los de algunas fichas?
pub fn money_some() -> bool {
    Money::here() != Money::Hidden
}
/// ¿Ve la persona el importe de todo lo que ve en el módulo? Si no, tampoco su suma. Para quien ve
/// toda la empresa son todos los importes de la empresa.
pub fn sums(m: M) -> bool {
    Money::of(m) == Money::Shown
}
/// ¿Llega el permiso de ver los importes del módulo a esta ficha?
pub fn priced(m: M, c: &Contact) -> bool {
    reach(m, A::Importes, &c.assigned, &c.shared)
}
/// Pinta algo con sus importes o sin ellos.
pub fn with_money_if<T>(shown: bool, f: impl FnOnce() -> T) -> T {
    MONEY.sync_scope(if shown { Money::Shown } else { Money::Hidden }, f)
}
/// Pinta una sección con los importes gobernados por otro módulo.
pub fn with_money<T>(m: M, f: impl FnOnce() -> T) -> T {
    MONEY.sync_scope(Money::of(m), f)
}
/// Pinta algo de la ficha `c`. Sus importes salen si llega a ella el permiso de verlos en `m`, además de
/// tener los de la pantalla.
pub fn with_money_of<T>(m: M, c: &Contact, f: impl FnOnce() -> T) -> T {
    with_money_if(money_some() && priced(m, c), f)
}
/// Operaciones que puede hacer un agente. No depende de la persona: es una lista cerrada.
pub fn may_change(op: Op) -> bool {
    USER.try_with(|u| match u {
        Principal::Agent(_) => matches!(
            op,
            Op::Create
                | Op::Note
                | Op::Stage
                | Op::Task
                | Op::Done
                | Op::Reschedule
                | Op::Cancel
                | Op::Quote
                | Op::Line
                | Op::Terms
                | Op::Contract
        ),
        Principal::User(g) => !g.login.is_empty() && g.preview.is_none(),
    })
    .unwrap_or(false)
}
/// Unas métricas sin las sumas de los presupuestos, para quien no ve todos sus importes.
pub fn without_sums(mut m: serde_json::Value) -> serde_json::Value {
    m["pendiente_centimos"] = serde_json::Value::Null;
    m["aceptado_centimos"] = serde_json::Value::Null;
    m
}
pub fn metrics(cs: &[Contact]) -> serde_json::Value {
    let today = chrono::Local::now().date_naive().to_string();
    let quotes = || cs.iter().flat_map(|c| &c.quotes);
    let sum = |state: QuoteStatus| {
        quotes()
            .filter(|q| q.status == state)
            .map(|q| q.total as i128)
            .sum::<i128>()
    };
    serde_json::json!({"fecha":today,"leads":cs.iter().filter(|c|c.stage==Stage::Lead).count(),"oportunidades":cs.iter().filter(|c|c.stage==Stage::Deal).count(),"clientes":cs.iter().filter(|c|c.stage==Stage::Client).count(),"pendiente_centimos":sum(QuoteStatus::Sent),"aceptado_centimos":sum(QuoteStatus::Accepted),"borradores":quotes().filter(|q|q.status==QuoteStatus::Draft).count(),"tareas_hasta_hoy":cs.iter().filter(|c|c.stage!=Stage::Archived).flat_map(|c|&c.tasks).filter(|t|t.pending()&&t.date<=today).count()})
}
