//! Conectores MCP: aplicaciones externas que usan el CRM con una clave propia, en nombre de quien la
//! creó. Aquí, qué puede hacer cada clave y cómo se crean, se cambian y se retiran.
use super::*;
use crate::states::choices;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use perms::{A, Grant, M};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub(crate) mod consultas;
mod equipo;
mod pages;
mod replies;
mod store;
mod tools;
pub use pages::{edit, page};
pub use store::KEYS;
pub(crate) use tools::start;

choices! {
    /// Lo que se puede hacer con una conexión, o con lo que ha dejado esperando.
    enum KeyOp {
        Create = "create",
        /// Guardar los permisos.
        Save = "save",
        /// Regenerar la clave.
        Rotate = "rotate",
        Revoke = "revoke",
        /// Autorizar una sola vez la petición que espera.
        Allow = "allow_once",
        Deny = "deny_once",
    }
}
/// Conexiones activas, para el centro de integraciones.
pub(crate) fn count(access: &auth::Access) -> usize {
    Registry::load(access).map_or(0, |r| r.keys.len())
}
/// Permisos de administración. Nunca vienen marcados.
const ADMIN: [&str; 2] = ["team_read", "team_prepare"];
const SCOPES: &[(&str, &str, &[&str])] = &[
    ("metrics", "Informe comercial agregado", &["informe"]),
    (
        "contacts",
        "Contactos y fase comercial",
        &["buscar", "ficha"],
    ),
    (
        "projects",
        "Proyectos · títulos, tareas, plazos y estado de todo el tablero",
        &["listar_proyectos"],
    ),
    ("tasks", "Agenda y nombres de contactos", &["agenda"]),
    (
        "history",
        "Seguimientos pendientes, completados y cancelados, con nombre del contacto",
        &["listar_seguimientos"],
    ),
    (
        "payments",
        "Vencimientos, importes, saldos y movimientos de cobro por factura",
        &["listar_vencimientos", "listar_cobros"],
    ),
    ("products", "Catálogo y tarifas", &["catalogo"]),
    ("quotes", "Presupuestos e importes", &["presupuestos"]),
    (
        "finance",
        "Objetivo y facturación del mes",
        &["facturacion"],
    ),
    (
        "agents",
        "Agentes · listado, estado y horarios",
        &["listar_agentes", "estado_agente"],
    ),
    (
        "results",
        "Agentes · leer resultados de todos los agentes, incluso si contienen datos personales o financieros de otros módulos",
        &["resultado_agente"],
    ),
    ("create", "Crear leads", &["alta"]),
    (
        "project_edit",
        "Proyectos · mover tarjetas y añadir tareas",
        &["mover_proyecto", "agregar_tarea_proyecto"],
    ),
    (
        "run_agents",
        "Ejecutar agentes activos con sus permisos y proveedor actuales. Puede consumir cuota.",
        &["ejecutar_agente"],
    ),
    (
        "reschedule",
        "Reprogramar seguimientos pendientes",
        &["reprogramar_seguimiento"],
    ),
    (
        "cancel_task",
        "Cancelar seguimientos pendientes con confirmación",
        &["cancelar_seguimiento"],
    ),
    ("follow", "Añadir notas y tareas", &["nota", "tarea"]),
    (
        "draft",
        "Preparar borradores de presupuesto, sin aprobarlos ni enviarlos",
        &[
            "presupuesto",
            "desde_catalogo",
            "linea",
            "linea_catalogo",
            "condiciones",
        ],
    ),
    (
        "team_read",
        "Equipo · consultar usuarios, roles y permisos efectivos",
        &["equipo_usuarios", "equipo_permisos"],
    ),
    (
        "team_prepare",
        "Equipo · dejar preparados cambios de usuarios y permisos. Nunca se aplican solos: una persona tiene que aprobarlos en el CRM con su segundo factor",
        &["equipo_preparar_cambio"],
    ),
];
/// Permiso del CRM que cada herramienta exige a la persona dueña de la clave.
/// La autorización efectiva es siempre la intersección de cuatro cosas: lo que
/// puede esa persona, el alcance de sus registros, lo que se marcó en el conector
/// y la herramienta concreta. Lo que no está en esta lista queda denegado.
fn permitted(g: &Grant, name: &str) -> bool {
    let can = |m, a| g.can(m, a);
    match name {
        "informe" => can(M::Informes, A::Ver),
        "buscar" | "ficha" => can(M::Contactos, A::Ver) || can(M::Leads, A::Ver),
        "listar_proyectos" => can(M::Proyectos, A::Ver),
        "mover_proyecto" => can(M::Proyectos, A::Editar),
        "agregar_tarea_proyecto" => can(M::Proyectos, A::Ver) && can(M::Tareas, A::Crear),
        "agenda" => can(M::Agenda, A::Ver) && can(M::Seguimientos, A::Ver),
        "listar_seguimientos" => can(M::Seguimientos, A::Ver),
        "listar_vencimientos" => {
            can(M::Vencimientos, A::Ver) && can(M::Cobros, A::Ver) && can(M::Cobros, A::Importes)
        }
        "listar_cobros" => can(M::Cobros, A::Ver) && can(M::Cobros, A::Importes),
        "catalogo" => can(M::Catalogo, A::Ver) && can(M::Tarifas, A::Ver),
        "presupuestos" => can(M::Presupuestos, A::Ver) && can(M::Presupuestos, A::Importes),
        // Totales de toda la empresa: solo para quien ve toda la facturación, con sus importes.
        "facturacion" => {
            g.scope(M::Facturacion, A::Ver) == perms::ALL
                && g.scope(M::Facturacion, A::Importes) == perms::ALL
                && can(M::Informes, A::Ver)
        }
        "listar_agentes" | "estado_agente" => can(M::Agentes, A::Ver),
        "resultado_agente" => {
            g.company_reports() && can(M::Agentes, A::Ver) && can(M::Agentes, A::Informes)
        }
        "ejecutar_agente" => g.company_reports() && can(M::Agentes, A::Ejecutar),
        "alta" => can(M::Leads, A::Crear),
        "nota" => can(M::Contactos, A::Editar) || can(M::Leads, A::Editar),
        "tarea" => can(M::Seguimientos, A::Crear),
        "reprogramar_seguimiento" => can(M::Seguimientos, A::Editar),
        "cancelar_seguimiento" => can(M::Seguimientos, A::Eliminar),
        "presupuesto" => can(M::Presupuestos, A::Crear),
        "desde_catalogo" => can(M::Presupuestos, A::Crear) && can(M::Tarifas, A::Ver),
        "linea" | "condiciones" => can(M::Presupuestos, A::Editar),
        "linea_catalogo" => can(M::Presupuestos, A::Editar) && can(M::Tarifas, A::Ver),
        "equipo_usuarios" => can(M::Usuarios, A::Ver),
        "equipo_permisos" => can(M::Usuarios, A::Ver) && can(M::Roles, A::Ver),
        "equipo_preparar_cambio" => can(M::Usuarios, A::Ver),
        _ => false,
    }
}
/// Permisos vigentes de la persona dueña de una clave. `None` si ya no puede usar conectores:
/// cuenta suspendida o archivada, o sin permiso para gestionar integraciones.
fn holder(key: &Key) -> Option<Arc<Grant>> {
    if key.expired() {
        return None;
    }
    let (g, status) = org::lookup(&key.owner)?;
    (status == org::Status::Active && g.can(M::Mcp, A::Configurar)).then_some(g)
}
#[derive(Serialize, Deserialize)]
struct Key {
    id: String,
    label: String,
    hash: [u8; 32],
    scopes: Vec<String>,
    created: String,
    expires: i64,
    #[serde(default)]
    pending: Vec<Pending>,
    /// Persona en cuyo nombre actúa la clave.
    owner: String,
}
#[derive(Serialize, Deserialize)]
struct Pending {
    id: String,
    name: String,
    args: Value,
    until: i64,
    approved: bool,
}
fn expiry() -> i64 {
    Utc::now().timestamp() + 90 * 86400
}
impl Key {
    fn expired(&self) -> bool {
        self.expires <= Utc::now().timestamp()
    }
    // El permiso confirma una operación concreta. No lo puede conceder la llamada remota.
    fn consume_or_queue(&mut self, name: &str, args: &Value) -> ResultM<bool> {
        let now = Utc::now().timestamp();
        self.pending.retain(|p| p.until > now);
        if let Some(i) = self
            .pending
            .iter()
            .position(|p| p.name == name && p.args == *args)
        {
            if self.pending[i].approved {
                self.pending.remove(i);
                return Ok(true);
            }
        } else if self.pending.len() < 12 && args.to_string().len() <= 2048 {
            self.pending.push(Pending {
                id: random::<16>()?,
                name: name.into(),
                args: args.clone(),
                until: now + 600,
                approved: false,
            });
        }
        Ok(false)
    }
    fn allows(&self, name: &str) -> bool {
        SCOPES
            .iter()
            .any(|(s, _, tools)| self.scopes.iter().any(|x| x == s) && tools.contains(&name))
    }
}
#[derive(Default, Serialize, Deserialize)]
struct Registry {
    keys: Vec<Key>,
    log: Vec<String>,
}
/// Revoca las claves de una persona. Devuelve cuántas se han retirado.
pub fn revoke_for(access: &auth::Access, login: &str) -> usize {
    let Ok(mut reg) = Registry::load(access) else {
        return 0;
    };
    let before = reg.keys.len();
    reg.keys.retain(|k| k.owner != login);
    let n = before - reg.keys.len();
    if n > 0 {
        let _ = reg.record(
            access,
            format!(
                "{} · acceso retirado",
                import::wizard::plural(n, "clave revocada", "claves revocadas")
            ),
        );
    }
    n
}
/// Por qué no se hace lo que se pide.
enum Refusal {
    /// No hay ninguna petición esperando con ese número, o ya ha vencido.
    Missing,
    /// La clave o su titular ya no pueden usar esa herramienta.
    Forbidden,
    /// La conexión ya no es la que se veía en la pantalla.
    Changed,
    /// La operación no existe o falta confirmarla.
    Invalid,
    /// No se ha podido leer, guardar o generar la clave.
    Failed,
}
type ResultM<T> = Result<T, Refusal>;
fn fail<T>(_: T) -> Refusal {
    Refusal::Failed
}
fn stamp() -> String {
    Utc::now().format("%d/%m/%Y %H:%M UTC").to_string()
}
impl Registry {
    fn record(&mut self, access: &auth::Access, entry: String) -> ResultM<()> {
        self.log.insert(0, format!("{} · {entry}", stamp()));
        self.log.truncate(100);
        self.save(access)
    }
}
fn random<const N: usize>() -> ResultM<String> {
    let mut buf = [0; N];
    getrandom::getrandom(&mut buf).map_err(fail)?;
    Ok(URL_SAFE_NO_PAD.encode(buf))
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Edit {
    op: KeyOp,
    id: String,
    label: String,
    confirm: String,
    codigo: String,
    #[serde(flatten)]
    flags: std::collections::HashMap<String, String>,
}
/// Lo que ha pasado con una conexión: su nombre, qué se anota y, si es nueva o se ha
/// regenerado, la clave, que solo se enseña esta vez.
struct Done {
    label: String,
    action: &'static str,
    secret: Option<String>,
}
/// Por qué no se ha cambiado una conexión.
enum Halt {
    Refused(Refusal),
    /// Hay que corregir algo: se explica con estas palabras.
    Again(&'static str),
}
impl From<Refusal> for Halt {
    fn from(why: Refusal) -> Self {
        Halt::Refused(why)
    }
}
impl Edit {
    /// Los permisos marcados en el formulario.
    fn scopes(&self) -> Vec<String> {
        SCOPES
            .iter()
            .filter(|(k, _, _)| self.flags.get(*k).is_some_and(|x| x == "on"))
            .map(|(k, _, _)| k.to_string())
            .collect()
    }
}
/// Autorizar una vez, o descartar, lo que un conector ha dejado esperando.
fn decide(
    db: &Database,
    access: &auth::Access,
    mut reg: Registry,
    me: &str,
    f: &Edit,
) -> ResultM<()> {
    let now = Utc::now().timestamp();
    let k = reg
        .keys
        .iter_mut()
        .find(|k| {
            k.owner == me && !k.expired() && k.pending.iter().any(|p| p.id == f.id && p.until > now)
        })
        .ok_or(Refusal::Missing)?;
    let pos = k
        .pending
        .iter()
        .position(|p| p.id == f.id)
        .ok_or(Refusal::Missing)?;
    let name = k.pending[pos].name.clone();
    let label = k.label.clone();
    let event = if f.op == KeyOp::Allow {
        if !k.allows(&name) || !holder(k).is_some_and(|g| permitted(&g, &name)) {
            return Err(Refusal::Forbidden);
        }
        k.pending[pos].approved = true;
        "Autorización única"
    } else {
        k.pending.remove(pos);
        "Descartada"
    };
    reg.record(access, format!("{label} · {event} · {name}"))?;
    org::record(
        db,
        me,
        org::Origin::Interface,
        org::Draft::new(org::Action::Connector, label).change("", format!("{event} · {name}")),
    );
    Ok(())
}
/// Crear, regenerar, revocar o cambiar los permisos de una conexión: lo comprueba, lo guarda y lo
/// anota. `proven` dice si la sesión de quien lo pide acaba de demostrar su identidad, y solo hace
/// falta cuando lo pide `needs_proof`. Quien llama ya ha comprobado que puede gestionar conectores.
fn apply(
    db: &Database,
    access: &auth::Access,
    mut reg: Registry,
    me: &str,
    f: &Edit,
    proven: bool,
) -> Result<Done, Halt> {
    let scopes = f.scopes();
    let widening = widens(&reg, f, &scopes);
    if widening {
        if !team::can(M::Usuarios, A::Ver) {
            return Err(Refusal::Forbidden.into());
        }
        if !proven {
            return Err(Halt::Again(
                "Para dar a un conector permisos de administración demuestra que eres tú: con el código de tu aplicación autenticadora o, si aún no la tienes, con tu contraseña.",
            ));
        }
    }
    if let Some(why) = objection(&reg, f, &scopes, me) {
        return Err(Halt::Again(why));
    }
    let done = if f.op == KeyOp::Create {
        let Some(done) = create(&mut reg, &f.label, scopes)? else {
            return Err(Halt::Again(
                "Usa un nombre único. Se admiten hasta 16 conexiones.",
            ));
        };
        done
    } else {
        change_key(&mut reg, f, scopes)?
    };
    let (label, action) = (&done.label, done.action);
    reg.record(access, format!("{label} · {action}"))?;
    org::record(
        db,
        me,
        org::Origin::Interface,
        org::Draft::new(org::Action::Connector, label.clone()).change(
            "",
            if widening {
                format!("{action} · con permisos de administración del equipo")
            } else {
                action.to_string()
            },
        ),
    );
    Ok(done)
}
/// ¿Hay que demostrar la identidad para hacer lo que se pide? No, si a la persona le falta el permiso:
/// se va a denegar de todos modos, y el código del autenticador solo vale una vez.
fn needs_proof(reg: &Registry, f: &Edit) -> bool {
    widens(reg, f, &f.scopes()) && team::can(M::Usuarios, A::Ver)
}
/// ¿Se le da algún permiso de administración que no tenía? No se heredan ni se marcan solos:
/// hay que poder consultar el equipo y demostrar la identidad con el segundo factor.
fn widens(reg: &Registry, f: &Edit, scopes: &[String]) -> bool {
    let had = reg.keys.iter().find(|k| k.id == f.id).map(|k| &k.scopes);
    matches!(f.op, KeyOp::Create | KeyOp::Save)
        && scopes
            .iter()
            .any(|k| ADMIN.contains(&k.as_str()) && !had.is_some_and(|had| had.contains(k)))
}
/// Por qué no se puede hacer lo que pide el formulario, si no se puede.
fn objection(reg: &Registry, f: &Edit, scopes: &[String], me: &str) -> Option<&'static str> {
    let has = |scope: &str| scopes.iter().any(|k| k == scope);
    // Cambiar permisos o regenerar la clave equivale a actuar como su titular.
    if matches!(f.op, KeyOp::Save | KeyOp::Rotate)
        && reg.keys.iter().any(|k| k.id == f.id && k.owner != me)
    {
        return Some(
            "Solo la persona titular de la conexión puede cambiar sus permisos o regenerar la clave. Puedes revocarla.",
        );
    }
    if matches!(f.op, KeyOp::Create | KeyOp::Save) && scopes.is_empty() {
        return Some("Selecciona al menos un permiso.");
    }
    if (has("run_agents") || has("results")) && !has("agents") {
        return Some("Activa también el listado de agentes para poder identificarlos.");
    }
    if has("project_edit") && !has("projects") {
        return Some("Activa la lectura de proyectos para modificarlos.");
    }
    None
}
fn new_secret() -> ResultM<(String, [u8; 32])> {
    let secret = format!("pul_{}", random::<32>()?);
    let hash = Sha256::digest(secret.as_bytes()).into();
    Ok((secret, hash))
}
/// Añade una conexión, sin guardarla: eso lo hace `apply`. `None` si el nombre no vale o ya no caben
/// más.
fn create(reg: &mut Registry, label: &str, scopes: Vec<String>) -> ResultM<Option<Done>> {
    let label = label.trim();
    if label.is_empty()
        || label.len() > 150
        || label.chars().any(char::is_control)
        || reg.keys.len() >= 16
        || reg.keys.iter().any(|k| k.label.eq_ignore_ascii_case(label))
    {
        return Ok(None);
    }
    let (secret, hash) = new_secret()?;
    reg.keys.push(Key {
        id: random::<16>()?,
        label: label.into(),
        hash,
        scopes,
        created: stamp(),
        expires: expiry(),
        pending: vec![],
        owner: team::login(),
    });
    Ok(Some(Done {
        label: label.into(),
        action: "Creada",
        secret: Some(secret),
    }))
}
/// Regenera, revoca o cambia los permisos de una conexión que ya existe, sin guardarlo: eso lo hace
/// `apply`.
fn change_key(reg: &mut Registry, f: &Edit, scopes: Vec<String>) -> ResultM<Done> {
    let pos = reg
        .keys
        .iter()
        .position(|k| k.id == f.id)
        .ok_or(Refusal::Changed)?;
    let k = &mut reg.keys[pos];
    let label = k.label.clone();
    let mut once = None;
    let action = match f.op {
        KeyOp::Rotate if f.confirm == "on" => {
            let (secret, hash) = new_secret()?;
            k.hash = hash;
            k.id = random::<16>()?;
            k.created = stamp();
            k.expires = expiry();
            k.pending.clear();
            once = Some(secret);
            "Regenerada"
        }
        KeyOp::Revoke if f.confirm == "on" => {
            reg.keys.remove(pos);
            "Revocada"
        }
        KeyOp::Save => {
            k.scopes = scopes;
            k.pending.clear();
            "Permisos actualizados"
        }
        _ => return Err(Refusal::Invalid),
    };
    Ok(Done {
        label,
        action,
        secret: once,
    })
}
pub fn router(db: Db, access: Arc<auth::Access>, hub: Arc<bots::Hub>) -> Router {
    Router::new()
        .route("/mcp", post(pages::endpoint))
        .layer(axum::extract::DefaultBodyLimit::max(32768))
        .with_state((db, access, hub))
}
