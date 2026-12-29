//! Directorio de la empresa: usuarios, roles, equipos, invitaciones, solicitudes
//! pendientes y registro de actividad. Toda modificación pasa por `apply`, que
//! autoriza con los permisos efectivos de quien la pide, impide la escalada de
//! privilegios y deja constancia en un registro encadenado.
use super::*;
use crate::nivel::Level;
use crate::states::{choices, states};
use perms::{A, ADMIN, Cells, Grant, M, NONE, OWNER, Template};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::{OnceLock, RwLock};

pub const STATE: TableDefinition<&str, &str> = TableDefinition::new("org_v1");
pub const AUDIT: TableDefinition<u64, &str> = TableDefinition::new("org_audit_v1");
pub const AVATARS: TableDefinition<u64, &[u8]> = TableDefinition::new("org_avatar_v1");
pub const VERSION: u32 = 1;
pub const AVATAR_MAX: usize = 100 * 1024;
const INVITE_DAYS: i64 = 7;
const REQUEST_HOURS: i64 = 24;

mod entry;
mod ops;
pub use entry::{Entry, Partner, Place, lendable, lent};
pub use ops::{About, BulkChange, Ctx, Effects, Op, Outcome, Records, plan, relinks};
use ops::{Change, rules::trimmed, step};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Active,
    Pending,
    Suspended,
    Archived,
}
impl Status {
    pub fn label(self) -> &'static str {
        match self {
            Status::Active => "Activo",
            Status::Pending => "Pendiente",
            Status::Suspended => "Suspendido",
            Status::Archived => "Archivado",
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Status::Active => "activo",
            Status::Pending => "pendiente",
            Status::Suspended => "suspendido",
            Status::Archived => "archivado",
        }
    }
}
states! {
    /// Desde dónde se pide un cambio o se hace algo que queda en el registro.
    pub enum Origin {
        Interface = "interfaz",
        /// El asistente del propio CRM.
        Ai = "ia",
        /// Un conector.
        Mcp = "mcp",
        Automation = "automatizacion",
        System = "sistema",
    }
}
impl Origin {
    pub fn label(self) -> &'static str {
        match self {
            Origin::Interface => "Interfaz",
            Origin::Ai => "Asistente de IA",
            Origin::Mcp => "Conector MCP",
            Origin::Automation => "Automatización",
            Origin::System => "Sistema",
            Origin::Other(t) => t.text(),
        }
    }
}
/// Permisos por módulo y acción con claves estables. En un rol, el alcance concedido.
/// En una persona, el ajuste personal: 0 es una denegación expresa.
pub type Custom = BTreeMap<String, BTreeMap<String, u8>>;

#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct User {
    pub id: u64,
    /// El correo con el que entra. Es la clave estable de la persona.
    pub login: String,
    pub name: String,
    pub surname: String,
    pub email: String,
    pub phone: String,
    pub title: String,
    pub manager: u64,
    pub avatar: String,
    pub role: String,
    pub custom: Custom,
    /// Campos sensibles ajustados para esta persona: `true` los oculta, `false` los muestra.
    pub fields: BTreeMap<String, bool>,
    pub status: Status,
    pub start: String,
    /// Cuánto quiere que el programa le explique. Nada: lo que se eligió para la instalación.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<Level>,
    /// Las explicaciones que ha cerrado para siempre, por la dirección de su pantalla.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    pub closed: BTreeSet<String>,
    /// La dirección con la que su calendario lee su agenda.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub calendar: Option<calendario::Feed>,
    /// Lo que ha elegido para tener su agenda en su Google Calendar.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub google: Option<calendario::google::Choice>,
    pub last_seen: i64,
    pub created: i64,
    pub created_by: String,
}
impl User {
    pub fn full(&self) -> String {
        let n = format!("{} {}", self.name, self.surname);
        let n = n.trim();
        if n.is_empty() {
            self.login.clone()
        } else {
            n.to_owned()
        }
    }
    pub fn tag(&self) -> String {
        format!("{} ({})", self.full(), self.login)
    }
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Role {
    pub id: String,
    pub name: String,
    pub description: String,
    /// Plantilla de la que procede.
    pub base: String,
    pub system: bool,
    pub archived: bool,
    pub cells: Custom,
    pub hidden: Vec<String>,
    pub home: String,
}
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Team,
    Dept,
}
impl Kind {
    /// Cómo se llama en el formulario de alta.
    pub fn key(self) -> &'static str {
        match self {
            Kind::Team => "equipo",
            Kind::Dept => "departamento",
        }
    }
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Group {
    pub id: u64,
    pub kind: Kind,
    pub name: String,
    pub description: String,
    pub lead: u64,
    pub members: Vec<u64>,
    pub color: String,
    pub parent: u64,
    /// Objetivo mensual de ventas aceptadas, en céntimos. Cero si no tiene.
    pub goal: i64,
}
/// ¿Ve la persona los objetivos de los grupos? Se miden en presupuestos aceptados de toda la
/// empresa y se enseñan con los importes del centro de mando.
pub fn sees_goals(g: &Grant) -> bool {
    g.scope(M::Presupuestos, A::Importes) == perms::ALL && g.can(M::Mando, A::Importes)
}
states! {
    /// Para qué sirve un enlace de acceso.
    pub enum InviteKind {
        /// Entrar por primera vez.
        Join = "invitacion",
        /// Volver a entrar tras restablecer el acceso o reactivar la cuenta.
        Reset = "restablecer",
        /// Cambiar una contraseña olvidada. Pide además un código de su aplicación.
        Password = "contrasena",
        /// Recuperar el acceso de quien tiene la propiedad, creado desde el servidor: contraseña y
        /// aplicación nuevas.
        Root = "propietario",
        /// Estrenar una instalación en la que todavía no hay nadie, creado desde el servidor. Quien lo
        /// usa se queda con la propiedad.
        Found = "estreno",
    }
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Invite {
    pub id: u64,
    pub user: u64,
    /// SHA-256 del enlace. El enlace no se guarda.
    pub hash: String,
    pub created: i64,
    pub expires: i64,
    pub by: String,
    pub used: i64,
    pub revoked: i64,
    pub kind: InviteKind,
}
impl Invite {
    pub fn open(&self, now: i64) -> bool {
        self.used == 0 && self.revoked == 0 && now < self.expires
    }
}
states! {
    /// En qué ha quedado una solicitud. La que caduca sin decidirse sigue pendiente.
    pub enum RequestStatus {
        Pending = "pendiente",
        Approved = "aprobada",
        Rejected = "rechazada",
    }
}
/// Cambio preparado por el asistente o por un conector. No tiene efecto hasta
/// que una persona con permiso lo aprueba desde el CRM.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Request {
    pub id: u64,
    pub at: i64,
    pub by: String,
    pub origin: Origin,
    pub title: String,
    pub detail: Vec<String>,
    /// Los campos de cada cambio, tal como los recibe `Fields`. Se guardan como texto: una
    /// operación que ya no exista se sigue leyendo y se rechaza al aprobarla.
    pub steps: Vec<Vec<(String, String)>>,
    pub status: RequestStatus,
    pub decided_by: String,
    pub decided_at: i64,
}
impl Request {
    pub fn open(&self, now: i64) -> bool {
        self.status == RequestStatus::Pending && now < self.at + REQUEST_HOURS * 3600
    }
    /// ¿Lo pidió esta persona a su propio asistente? Entonces lo decide ella misma, sin el
    /// permiso para aprobar lo que preparan otros.
    pub fn own(&self, login: &str) -> bool {
        self.by == login && self.origin == Origin::Ai
    }
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Org {
    pub version: u32,
    /// El correo de quien tiene la propiedad de la instalación: quien la estrenó o a quien se la
    /// cedieron. Vacío mientras no la ha estrenado nadie.
    pub root: String,
    pub users: Vec<User>,
    pub roles: Vec<Role>,
    pub groups: Vec<Group>,
    pub invites: Vec<Invite>,
    pub requests: Vec<Request>,
    pub next: u64,
    /// Los dominios que pueden entrar y las empresas de fuera.
    #[serde(skip_serializing_if = "Entry::is_empty")]
    pub entry: Entry,
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Event {
    pub seq: u64,
    pub at: i64,
    pub actor: String,
    pub origin: Origin,
    /// Una `Action`, la operación que se denegó o un nombre propio del módulo que anota.
    pub action: String,
    pub target: String,
    pub before: String,
    pub after: String,
    /// `DONE` o, con sus palabras, qué ha fallado.
    pub result: String,
    pub prev: String,
    pub hash: String,
}
const DONE: &str = "correcto";
impl Event {
    pub fn done(&self) -> bool {
        self.result == DONE
    }
    fn seal(&self) -> String {
        let body = [
            self.prev.as_str(),
            &self.seq.to_string(),
            &self.at.to_string(),
            &self.actor,
            self.origin.text(),
            &self.action,
            &self.target,
            &self.before,
            &self.after,
            &self.result,
        ]
        .join("\u{1f}");
        format!("{:x}", Sha256::digest(body.as_bytes()))
    }
}
/// Apunte del registro antes de numerarlo y encadenarlo.
#[derive(Clone, Default, Debug)]
pub struct Draft {
    pub action: String,
    pub target: String,
    pub before: String,
    pub after: String,
    pub result: String,
}
impl Draft {
    pub fn new(action: Action, target: impl Into<String>) -> Self {
        Draft {
            action: action.text().into(),
            target: target.into(),
            result: DONE.into(),
            ..Default::default()
        }
    }
    /// Un cambio que no se ha permitido, con el nombre de la operación que se pidió.
    pub fn refused(op: Op, target: impl Into<String>) -> Self {
        Draft {
            action: op.text().into(),
            ..Draft::new(Action::Denied, target)
        }
    }
    pub fn change(mut self, before: impl Into<String>, after: impl Into<String>) -> Self {
        self.before = before.into();
        self.after = after.into();
        self
    }
    pub fn result(mut self, result: impl Into<String>) -> Self {
        self.result = result.into();
        self
    }
}
#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    /// Operación crítica: hace falta verificar la identidad con un código.
    Verify,
    Denied(String),
    Invalid(String),
}
impl Fail {
    pub fn text(&self) -> String {
        match self {
            Fail::Verify => {
                "Esta operación es crítica: confirma que eres tú con un código de tu aplicación autenticadora o con tu contraseña."
                    .into()
            }
            Fail::Denied(m) | Fail::Invalid(m) => m.clone(),
        }
    }
}
type Out<T> = Result<T, Fail>;
fn deny<T>(msg: impl Into<String>) -> Out<T> {
    Err(Fail::Denied(msg.into()))
}
fn bad<T>(msg: impl Into<String>) -> Out<T> {
    Err(Fail::Invalid(msg.into()))
}
choices! {
    /// Qué hace un formulario con un campo sensible (`c.<campo>`). Sin valor, decide el rol.
    pub enum Mask {
        Hide = "ocultar",
        Show = "mostrar",
    }
}
/// Campos de un formulario, en el orden recibido.
#[derive(Clone, Default, Debug)]
pub struct Fields(pub Vec<(String, String)>);
impl Fields {
    pub fn get(&self, key: &str) -> &str {
        self.0
            .iter()
            .find(|(k, _)| k == key)
            .map_or("", |(_, v)| v.trim())
    }
    /// La operación que se pide.
    pub fn op(&self) -> Op {
        Op::parse(self.get("op"))
    }
    /// Qué se pide hacer con un campo sensible.
    pub fn mask(&self, field: perms::Field) -> Mask {
        Mask::parse(self.get(&format!("c.{}", field.key())))
    }
    pub fn has(&self, key: &str) -> bool {
        self.0.iter().any(|(k, _)| k == key)
    }
    pub fn list(&self, key: &str) -> Vec<&str> {
        self.0
            .iter()
            .filter(|(k, v)| k == key && !v.trim().is_empty())
            .map(|(_, v)| v.trim())
            .collect()
    }
    pub fn id(&self, key: &str) -> u64 {
        self.get(key).parse().unwrap_or(0)
    }
    pub fn ids(&self, key: &str) -> Vec<u64> {
        let mut v: Vec<u64> = self
            .list(key)
            .iter()
            .filter_map(|s| s.parse().ok())
            .filter(|n| *n > 0)
            .collect();
        v.sort_unstable();
        v.dedup();
        v
    }
    /// Matriz enviada como campos `p.<módulo>.<acción>`. Con `keep_zero`, el valor 0
    /// se conserva como denegación expresa; un campo vacío hereda del rol.
    pub fn cells(&self, keep_zero: bool) -> Custom {
        let mut out = Custom::new();
        for (k, v) in &self.0 {
            let Some(rest) = k.strip_prefix("p.") else {
                continue;
            };
            let Some((mk, ak)) = rest.split_once('.') else {
                continue;
            };
            let (Some(m), Some(a)) = (M::parse(mk), A::parse(ak)) else {
                continue;
            };
            let Ok(scope) = v.trim().parse::<u8>() else {
                continue;
            };
            if !m.has(a) || scope > perms::ALL || (scope == NONE && !keep_zero) {
                continue;
            }
            let scope = if scope > NONE && !m.info().scoped {
                perms::ALL
            } else {
                scope
            };
            out.entry(mk.to_owned())
                .or_default()
                .insert(ak.to_owned(), scope);
        }
        out
    }
}
pub fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}
pub fn now() -> i64 {
    Utc::now().timestamp()
}
fn clean(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_owned()
}
pub fn valid_login(user: &str) -> bool {
    let Some((name, domain)) = user.split_once('@') else {
        return false;
    };
    user.len() <= 254
        && !name.is_empty()
        && domain.contains('.')
        && !domain.contains('@')
        && user
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-@".contains(&b))
}
fn valid_date(s: &str) -> bool {
    s.is_empty() || NaiveDate::parse_from_str(s, "%Y-%m-%d").is_ok()
}
const COLORS: [&str; 8] = [
    "azul", "verde", "ambar", "rojo", "violeta", "turquesa", "rosa", "gris",
];
pub fn colors() -> &'static [&'static str] {
    &COLORS
}

impl Org {
    pub fn user(&self, id: u64) -> Option<&User> {
        self.users.iter().find(|u| u.id == id)
    }
    /// Un correo es el mismo con mayúsculas que sin ellas.
    pub fn by_login(&self, login: &str) -> Option<&User> {
        (self.users.iter()).find(|u| u.login.eq_ignore_ascii_case(login))
    }
    pub fn role(&self, id: &str) -> Option<&Role> {
        self.roles.iter().find(|r| r.id == id)
    }
    pub fn group(&self, id: u64) -> Option<&Group> {
        self.groups.iter().find(|g| g.id == id)
    }
    pub fn role_name(&self, id: &str) -> String {
        self.role(id)
            .map_or_else(|| id.to_owned(), |r| r.name.clone())
    }
    /// Departamento de la persona. Solo puede pertenecer a uno.
    pub fn dept(&self, user: u64) -> Option<&Group> {
        self.groups
            .iter()
            .find(|g| g.kind == Kind::Dept && g.members.contains(&user))
    }
    pub fn teams(&self, user: u64) -> Vec<&Group> {
        self.groups
            .iter()
            .filter(|g| g.kind == Kind::Team && g.members.contains(&user))
            .collect()
    }
    pub fn role_cells(&self, id: &str) -> Cells {
        if id == OWNER || id == ADMIN {
            return Cells::full();
        }
        self.role(id)
            .map(|r| Cells::from_map(&r.cells).normalized())
            .unwrap_or_default()
    }
    pub fn role_hidden(&self, id: &str) -> u8 {
        if id == OWNER || id == ADMIN {
            return 0;
        }
        self.role(id).map_or(0, |r| {
            perms::FIELDS
                .iter()
                .filter(|f| r.hidden.iter().any(|h| h == f.key()))
                .fold(0, |acc, f| acc | f.bit())
        })
    }
    /// Permisos efectivos. Orden de precedencia: el propietario no se puede
    /// recortar; la denegación personal gana; después el permiso personal; después
    /// el rol; lo demás queda denegado. Al final se aplican las dependencias. A quien viene de una
    /// empresa de fuera se le aplica además el tope de esa empresa.
    pub fn effective(&self, u: &User) -> (Cells, u8) {
        let mut hidden = self.role_hidden(&u.role);
        if u.role != OWNER {
            for f in perms::FIELDS {
                match u.fields.get(f.key()) {
                    Some(true) => hidden |= f.bit(),
                    Some(false) => hidden &= !f.bit(),
                    None => {}
                }
            }
        }
        match self.ceiling(u) {
            Some((top, secret)) => (self.asked(u).meet(&top).normalized(), hidden | secret),
            None => (self.asked(u).normalized(), hidden),
        }
    }
    /// Los del rol con los ajustes personales encima, sin aplicar todavía las dependencias.
    fn asked(&self, u: &User) -> Cells {
        let mut c = self.role_cells(&u.role);
        if u.role == OWNER {
            return c;
        }
        for (mk, row) in &u.custom {
            for (ak, scope) in row {
                if let (Some(m), Some(a)) = (M::parse(mk), A::parse(ak)) {
                    c.set(m, a, *scope)
                }
            }
        }
        c
    }
    /// Lo que las reglas de hoy quitan o rebajan de lo guardado en un rol, con el motivo.
    pub fn role_trimmed(&self, id: &str) -> String {
        let saved = self.role(id).filter(|r| r.id != OWNER && r.id != ADMIN);
        saved.map_or_else(String::new, |r| trimmed(&Cells::from_map(&r.cells)))
    }
    /// Lo mismo de los permisos de una persona: los del rol con sus ajustes.
    pub fn user_trimmed(&self, u: &User) -> String {
        trimmed(&self.asked(u))
    }
    /// De dónde sale cada permiso de una persona, en lenguaje llano.
    pub fn explain(&self, u: &User, m: M, a: A) -> (u8, String) {
        let role = self.role_cells(&u.role).get(m, a);
        let cells = self.effective(u).0;
        let eff = cells.get(m, a);
        let name = self.role_name(&u.role);
        // Lo que no recorta «Ver» lo recorta el permiso de ver los importes.
        let by = if cells.get(m, A::Ver) > eff {
            "Consultar importes"
        } else {
            "Ver"
        };
        let personal = (u.role != OWNER)
            .then(|| u.custom.get(m.key()).and_then(|r| r.get(a.key())).copied())
            .flatten();
        let top = self.ceiling(u).map(|(c, _)| c.get(m, a));
        if top.is_some_and(|top| self.asked(u).get(m, a) > top) {
            let who = match self.place(&u.login) {
                Place::Partner(p) => p.name.as_str(),
                _ => "",
            };
            return (
                eff,
                format!("Limitado a lo que se le ha abierto a «{who}», empresa de fuera"),
            );
        }
        let why = match personal {
            Some(NONE) => "Denegado expresamente a esta persona".to_owned(),
            Some(v) if eff == v.min(if m.info().scoped { v } else { perms::ALL }) || eff > NONE => {
                if role == eff {
                    format!("Rol {name} y ajuste personal")
                } else {
                    "Permiso personal".to_owned()
                }
            }
            Some(_) => format!(
                "Permiso personal sin efecto: le falta «{by}» en este módulo o en uno del que depende"
            ),
            None if eff > NONE && eff == role => format!("Rol {name}"),
            None if eff > NONE => format!("Rol {name}, limitado al alcance de «{by}»"),
            None if role > NONE => {
                format!(
                    "El rol lo concede, pero queda sin efecto: le falta «{by}» en este módulo o en uno del que depende"
                )
            }
            None => "No concedido".to_owned(),
        };
        (eff, why)
    }
    /// Personas por debajo de `user` en la jerarquía de responsables.
    fn reports(&self, user: u64) -> BTreeSet<u64> {
        let mut out = BTreeSet::new();
        let mut frontier = vec![user];
        while let Some(boss) = frontier.pop() {
            for u in self.users.iter().filter(|u| u.manager == boss) {
                if u.id != user && out.insert(u.id) {
                    frontier.push(u.id)
                }
            }
        }
        out
    }
    fn subgroups(&self, root: u64) -> BTreeSet<u64> {
        let mut out = BTreeSet::from([root]);
        loop {
            let more: Vec<u64> = self
                .groups
                .iter()
                .filter(|g| g.parent != 0 && out.contains(&g.parent) && !out.contains(&g.id))
                .map(|g| g.id)
                .collect();
            if more.is_empty() {
                return out;
            }
            out.extend(more)
        }
    }
    pub fn grant(&self, u: &User) -> Grant {
        let (cells, hidden) = self.effective(u);
        let login = |id: &u64| self.user(*id).map(|u| u.login.clone());
        let mut team: BTreeSet<String> = self.reports(u.id).iter().filter_map(login).collect();
        let mut dept = BTreeSet::new();
        for g in &self.groups {
            if !(g.members.contains(&u.id) || g.lead == u.id) {
                continue;
            }
            match g.kind {
                Kind::Team => team.extend(g.members.iter().filter_map(login)),
                Kind::Dept => {
                    for id in self.subgroups(g.id) {
                        if let Some(sub) = self.group(id) {
                            dept.extend(sub.members.iter().filter_map(login))
                        }
                    }
                }
            }
        }
        team.remove(&u.login);
        dept.remove(&u.login);
        Grant {
            id: u.id,
            login: u.login.clone(),
            name: u.full(),
            role: u.role.clone(),
            role_name: self.role_name(&u.role),
            owner: u.role == OWNER && self.place(&u.login) == Place::House,
            cells,
            hidden,
            team,
            dept,
            preview: None,
            observer: None,
        }
    }
    fn owners(&self) -> usize {
        self.users
            .iter()
            .filter(|u| u.role == OWNER && self.standing(u) == Status::Active)
            .count()
    }
    fn fresh_id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
    /// Quién puede hacer algo, con su alcance.
    pub fn who_can(&self, m: M, a: A) -> Vec<(&User, u8)> {
        self.users
            .iter()
            .filter(|u| u.status == Status::Active)
            .map(|u| (u, self.effective(u).0.get(m, a)))
            .filter(|(_, s)| *s > NONE)
            .collect()
    }
}
fn seed(t: &Template) -> Role {
    Role {
        id: t.id.into(),
        name: t.name.into(),
        description: t.hint.into(),
        base: t.id.into(),
        system: true,
        archived: false,
        cells: t.cells().normalized().to_map(),
        hidden: perms::FIELDS
            .iter()
            .filter(|f| t.hidden() & f.bit() != 0)
            .map(|f| f.key().to_owned())
            .collect(),
        home: t.home.into(),
    }
}
/// Quien estrena la instalación, con lo que ha dicho de sí.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Founder {
    pub name: String,
    pub level: Option<Level>,
}
impl Org {
    /// Da de alta a quien estrena la instalación, en activo y con la propiedad.
    pub fn found(&mut self, login: &str, who: &Founder, at: i64) {
        if self.by_login(login).is_none() {
            let id = self.fresh_id();
            self.users.push(User {
                id,
                login: login.into(),
                email: if login.contains('@') {
                    login.into()
                } else {
                    String::new()
                },
                created: at,
                created_by: "estreno".into(),
                ..Default::default()
            });
        }
        let Some(u) = (self.users.iter_mut()).find(|u| u.login.eq_ignore_ascii_case(login)) else {
            return;
        };
        let name = clean(&who.name, 80);
        u.name = if name.is_empty() {
            login.split('@').next().unwrap_or(login).into()
        } else {
            name
        };
        u.level = who.level;
        u.role = OWNER.into();
        u.status = Status::Active;
        u.custom.clear();
        u.fields.clear();
        self.root = u.login.clone();
    }
}
/// Estado inicial: los perfiles de fábrica y nadie todavía.
pub fn fresh() -> Org {
    Org {
        version: VERSION,
        roles: perms::TEMPLATES.iter().map(seed).collect(),
        ..Default::default()
    }
}

pub struct Live {
    pub org: Org,
    grants: HashMap<String, Arc<Grant>>,
}
impl Live {
    fn of(org: Org) -> Self {
        let grants = org
            .users
            .iter()
            .map(|u| (u.login.clone(), Arc::new(org.grant(u))))
            .collect();
        Live { org, grants }
    }
    pub fn grant(&self, login: &str) -> Option<Arc<Grant>> {
        self.grants.get(login).cloned()
    }
}
/// Por dónde se llega al CRM. Lo fija el arranque y no cambia.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Net {
    /// Solo por la red privada: además de la contraseña y el código, la red dice quién es cada uno.
    Private,
    /// Por internet: identifican la contraseña y el código.
    Public,
    /// Solo desde este ordenador, por http y para probarlo: como por internet, salvo que el código se
    /// puede dejar para luego. Lleva el puerto, que distingue una instalación de otra en el mismo equipo.
    Local(u16),
}
static NET: OnceLock<Net> = OnceLock::new();
pub fn set_net(net: Net) {
    let _ = NET.set(net);
}
/// ¿Se entra solo por la red privada?
pub fn private() -> bool {
    NET.get().is_none_or(|n| *n == Net::Private)
}
/// ¿Es una instalación de prueba, a la que solo se llega desde este ordenador?
pub fn local() -> bool {
    port().is_some()
}
/// En qué puerto está la instalación de prueba. Nada si no lo es.
pub fn port() -> Option<u16> {
    match NET.get() {
        Some(Net::Local(port)) => Some(*port),
        _ => None,
    }
}
static LIVE: RwLock<Option<Arc<Live>>> = RwLock::new(None);
/// Con qué correo entra quien tiene la propiedad de la instalación. Vacío si aún no la tiene nadie.
pub fn root() -> String {
    live().org.root.clone()
}
/// ¿Ha terminado alguien de darse de alta como propietario? Hasta entonces la instalación está sin
/// estrenar y solo la abre un enlace creado desde el servidor.
pub fn claimed() -> bool {
    !live().org.root.is_empty()
}
pub fn live() -> Arc<Live> {
    LIVE.read()
        .ok()
        .and_then(|l| l.clone())
        .unwrap_or_else(|| Arc::new(Live::of(Org::default())))
}
fn publish(org: Org) {
    if let Ok(mut l) = LIVE.write() {
        *l = Some(Arc::new(Live::of(org)))
    }
}
/// Permisos y estado de una identidad. `None` si no pertenece a la empresa. Quien es de un dominio
/// que ya no se admite figura como suspendido.
pub fn lookup(login: &str) -> Option<(Arc<Grant>, Status)> {
    let live = live();
    let user = live.org.by_login(login)?;
    Some((live.grant(&user.login)?, live.org.standing(user)))
}
/// Nombre para mostrar de una identidad: el de la persona o, si no existe, la identidad.
pub fn name_of(login: &str) -> String {
    if login.is_empty() {
        return String::new();
    }
    live()
        .org
        .by_login(login)
        .map_or_else(|| login.to_owned(), User::full)
}
/// Personas a las que se puede asignar un registro.
pub fn assignable() -> Vec<(String, String)> {
    live()
        .org
        .users
        .iter()
        .filter(|u| u.status == Status::Active || u.status == Status::Pending)
        .map(|u| (u.login.clone(), u.full()))
        .collect()
}
/// Qué consigue compartir una ficha con cada persona.
#[derive(Clone, Copy, PartialEq)]
pub enum Share {
    /// Su perfil admite fichas compartidas: la verá.
    Useful,
    /// Ya ve todas las fichas de la empresa.
    Already,
    /// Su perfil solo alcanza a sus propios registros (o a ninguno): no la vería.
    Own,
}
/// Personas con las que se puede compartir una ficha y qué efecto tendría.
pub fn shareable() -> Vec<(String, String, Share)> {
    let live = live();
    live.org
        .users
        .iter()
        .filter(|u| u.status == Status::Active || u.status == Status::Pending)
        .map(|u| {
            let (login, name) = (u.login.clone(), u.full());
            let cells = live.org.grant(u).cells;
            let levels = [M::Leads, M::Contactos].map(|m| cells.get(m, A::Ver));
            let effect = if levels.iter().all(|l| *l == perms::ALL) {
                Share::Already
            } else if levels
                .iter()
                .any(|l| (perms::SHARED..perms::ALL).contains(l))
            {
                Share::Useful
            } else {
                Share::Own
            };
            (login, name, effect)
        })
        .collect()
}
fn read(db: &Database) -> Res<Option<Org>> {
    let tx = db.begin_read().map_err(err)?;
    let Ok(t) = tx.open_table(STATE) else {
        return Ok(None);
    };
    let Some(v) = t.get("estado").map_err(err)? else {
        return Ok(None);
    };
    serde_json::from_str(v.value()).map(Some).map_err(err)
}
fn append(
    table: &mut redb::Table<u64, &str>,
    actor: &str,
    origin: Origin,
    drafts: &[Draft],
) -> Res<()> {
    let (mut seq, mut prev) = match table.last().map_err(err)? {
        Some((k, v)) => (
            k.value(),
            serde_json::from_str::<Event>(v.value()).map_err(err)?.hash,
        ),
        None => (0, String::new()),
    };
    let at = now();
    for d in drafts {
        seq += 1;
        let mut e = Event {
            seq,
            at,
            actor: clean(actor, 254),
            origin,
            action: d.action.clone(),
            target: clean(&d.target, 300),
            before: clean(&d.before, 2000),
            after: clean(&d.after, 2000),
            result: clean(&d.result, 300),
            prev,
            hash: String::new(),
        };
        e.hash = e.seal();
        table
            .insert(seq, serde_json::to_string(&e).map_err(err)?.as_str())
            .map_err(err)?;
        prev = e.hash;
    }
    Ok(())
}
fn commit(db: &Database, org: &Org, actor: &str, origin: Origin, drafts: &[Draft]) -> Res<()> {
    let tx = db.begin_write().map_err(err)?;
    {
        tx.open_table(STATE)
            .map_err(err)?
            .insert("estado", serde_json::to_string(org).map_err(err)?.as_str())
            .map_err(err)?;
        let mut audit = tx.open_table(AUDIT).map_err(err)?;
        append(&mut audit, actor, origin, drafts)?;
    }
    tx.commit().map_err(err)?;
    publish(org.clone());
    Ok(())
}
/// Deja constancia de un hecho que no cambia el directorio: accesos, exportaciones,
/// claves de conectores o intentos denegados.
pub fn record(db: &Database, actor: &str, origin: Origin, draft: Draft) {
    let write = || -> Res<()> {
        let tx = db.begin_write().map_err(err)?;
        note(&tx, actor, origin, draft)?;
        tx.commit().map_err(err)
    };
    if write().is_err() {
        eprintln!("Registro de actividad no disponible")
    }
}
/// Añade un apunte dentro de una escritura ya abierta: se guarda con ella, o no se guarda ninguno.
pub fn note(tx: &redb::WriteTransaction, actor: &str, origin: Origin, draft: Draft) -> Res<()> {
    let mut audit = tx.open_table(AUDIT).map_err(err)?;
    append(&mut audit, actor, origin, &[draft])
}
/// Carga el directorio. La primera vez lo crea sin nadie: la propiedad la toma quien lo estrena.
pub fn init(db: &Database) -> Res<()> {
    let tx = db.begin_write().map_err(err)?;
    tx.open_table(STATE).map_err(err)?;
    tx.open_table(AUDIT).map_err(err)?;
    tx.open_table(AVATARS).map_err(err)?;
    tx.commit().map_err(err)?;
    let Some(mut org) = read(db)? else {
        let org = fresh();
        let draft = Draft::new(Action::Owner, "Directorio de la empresa")
            .change("", "Creado sin nadie: falta estrenar la instalación");
        return commit(db, &org, "sistema", Origin::System, &[draft]);
    };
    if org.version > VERSION {
        return Err("El directorio de usuarios es de una versión posterior".into());
    }
    let mut drafts = vec![];
    // Quien tiene la propiedad de la instalación siempre conserva el control.
    let root = org.root.clone();
    if let Some(u) = org.users.iter_mut().find(|u| u.login == root)
        && (u.role != OWNER || u.status != Status::Active)
    {
        u.role = OWNER.into();
        u.status = Status::Active;
        u.custom.clear();
        u.fields.clear();
        drafts.push(
            Draft::new(Action::Owner, root)
                .change("", "Propietario de la instalación restablecido"),
        )
    }
    // Los perfiles de fábrica que falten.
    for t in &perms::TEMPLATES {
        if org.role(t.id).is_none() {
            org.roles.push(seed(t));
            drafts.push(Draft::new(Action::RoleCreate, t.name).change("", "Plantilla nueva"))
        }
    }
    if drafts.is_empty() {
        publish(org);
        Ok(())
    } else {
        commit(db, &org, "sistema", Origin::System, &drafts)
    }
}

/// Lo que aplica las consecuencias de un cambio fuera del directorio. Devuelve cuántos registros
/// se han reasignado, si se pidió alguna reasignación.
pub type Aftermath = fn(&Database, &Effects, &Grant, Origin) -> Option<Result<usize, ()>>;
/// Punto único de modificación del directorio. `effects` se ejecuta justo después de guardar:
/// lo pone quien pide el cambio, porque el directorio no conoce los módulos a los que afecta.
pub fn apply(
    db: &Database,
    g: &Grant,
    origin: Origin,
    f: &Fields,
    elevated: bool,
    effects: Aftermath,
) -> Out<Outcome> {
    let live = live();
    let cx = Ctx {
        g,
        now: now(),
        elevated,
        private: private(),
    };
    let (org, change) = match plan(&live.org, &cx, f) {
        Ok(v) => v,
        Err(e) => {
            if let Fail::Denied(msg) = &e {
                record(
                    db,
                    &g.login,
                    origin,
                    Draft::refused(f.op(), target_of(&live.org, f))
                        .result(format!("denegado: {msg}")),
                )
            }
            return Err(e);
        }
    };
    let origin = change.origin.unwrap_or(origin);
    commit(db, &org, &g.login, origin, &change.drafts).map_err(Fail::Invalid)?;
    let mut outcome = change.outcome;
    if let Some(moved) = effects(db, &change.effects, g, origin) {
        // El aviso dice lo que ha pasado de verdad, no lo que se pidió.
        let tail = match moved {
            Ok(0) => " No tenía registros de esos tipos: no se ha movido ninguno.".to_owned(),
            Ok(1) => " Se ha movido 1 registro.".to_owned(),
            Ok(n) => format!(" Se han movido {n} registros."),
            Err(()) => " No se han podido reasignar sus registros: inténtalo de nuevo.".to_owned(),
        };
        outcome.message += &tail;
    }
    Ok(outcome)
}
fn target_of(org: &Org, f: &Fields) -> String {
    match f.op().about() {
        About::Role => org.role_name(f.get("id")),
        About::Group => org
            .group(f.id("id"))
            .map(|g| g.name.clone())
            .unwrap_or_default(),
        About::Person => org
            .user(f.id("id"))
            .map(User::tag)
            .unwrap_or_else(|| clean(f.get("login"), 254)),
    }
}
/// Deja preparado un cambio para que una persona lo apruebe. Se comprueba antes
/// que quien lo pide podría hacerlo: un conector nunca prepara más de lo que puede su dueño.
pub fn propose(
    db: &Database,
    g: &Grant,
    origin: Origin,
    title: &str,
    steps: Vec<Vec<(String, String)>>,
) -> Out<(u64, Vec<String>)> {
    let live = live();
    let cx = Ctx {
        g,
        now: now(),
        elevated: true,
        private: private(),
    };
    if steps.is_empty() || steps.len() > 6 {
        return bad("La solicitud tiene que incluir entre uno y seis cambios.");
    }
    let mut trial = live.org.clone();
    let mut out = Change::default();
    for fields in &steps {
        let fields = Fields(fields.clone());
        if !fields.op().proposable() {
            return deny("Esa operación no se puede preparar: hazla desde Equipo y permisos.");
        }
        step(&mut trial, &cx, &fields, &mut out)?;
    }
    let detail: Vec<String> = out
        .drafts
        .iter()
        .map(|d| {
            let mut line = format!("{} — {}", action_label(&d.action), d.target);
            if !d.before.is_empty() {
                line += &format!(". Antes: {}", shortened(&d.before))
            }
            if !d.after.is_empty() {
                line += &format!(". Después: {}", shortened(&d.after))
            }
            line
        })
        .collect();
    let mut org = live.org.clone();
    let id = org.fresh_id();
    let at = now();
    org.requests.retain(|r| r.at + 30 * 86400 > at);
    org.requests.push(Request {
        id,
        at,
        by: g.login.clone(),
        origin,
        title: clean(title, 160),
        detail: detail.clone(),
        steps,
        status: RequestStatus::Pending,
        ..Default::default()
    });
    commit(
        db,
        &org,
        &g.login,
        origin,
        &[Draft::new(Action::RequestCreate, clean(title, 160))
            .change("", "Pendiente de aprobación humana en el CRM")],
    )
    .map_err(Fail::Invalid)?;
    Ok((id, detail))
}
/// Une un resumen y su lista de cambios sin dejar puntos sueltos.
fn joined(summary: &str, changes: &str) -> String {
    if changes.is_empty() {
        summary.to_string()
    } else {
        format!("{summary}. {changes}")
    }
}
/// Recorta una lista larga de permisos para enseñarla en una propuesta.
/// El registro de actividad conserva siempre la lista completa.
fn shortened(text: &str) -> String {
    let parts: Vec<&str> = text.split("; ").collect();
    if parts.len() <= 6 {
        return text.to_string();
    }
    format!(
        "{}; y {} (la lista completa queda en el registro)",
        parts[..6].join("; "),
        crate::import::wizard::plural(parts.len() - 6, "permiso más", "permisos más")
    )
}
/// La persona a la que sirve un enlace en vigor y para qué. Mirarlo no lo gasta. El de estrenar no es
/// de nadie todavía: trae una persona en blanco.
pub fn invitation(text: &str) -> Option<(User, InviteKind)> {
    let live = live();
    let hash = digest(text);
    let i = live.org.invites.iter().find(|i| i.hash == hash)?;
    if !i.open(now()) {
        return None;
    }
    if i.kind == InviteKind::Found {
        return live.org.root.is_empty().then(|| (User::default(), i.kind));
    }
    let u = live.org.user(i.user)?;
    let status = match i.kind {
        InviteKind::Join | InviteKind::Reset => Status::Pending,
        InviteKind::Password | InviteKind::Root => Status::Active,
        InviteKind::Found | InviteKind::Other(_) => return None,
    };
    (live.org.standing(u) == status).then(|| (u.clone(), i.kind))
}
/// Gasta un enlace en vigor. Quien estaba pendiente queda en activo. Con el de estrenar, `new` es
/// quien se queda con la instalación.
pub fn redeem(db: &Database, text: &str, new: Option<(&str, &Founder)>) -> bool {
    let Some((mut user, kind)) = invitation(text) else {
        return false;
    };
    let (hash, at) = (digest(text), now());
    let mut org = live().org.clone();
    if kind == InviteKind::Found {
        let Some((login, who)) = new else {
            return false;
        };
        org.found(login, who, at);
        let Some(u) = org.by_login(login) else {
            return false;
        };
        user = u.clone();
    }
    for i in org.invites.iter_mut().filter(|i| i.hash == hash) {
        i.used = at
    }
    for u in org.users.iter_mut().filter(|u| u.id == user.id) {
        u.status = Status::Active
    }
    let draft = match kind {
        InviteKind::Password => Draft::new(Action::Password, user.tag())
            .change("", "Contraseña nueva con el enlace que se le dio"),
        InviteKind::Root => Draft::new(Action::Password, user.tag())
            .change("", "Contraseña nueva con el enlace del servidor"),
        InviteKind::Found => Draft::new(Action::Owner, user.tag()).change(
            "Sin estrenar",
            "Estrena la instalación y se queda con la propiedad",
        ),
        _ => Draft::new(Action::InviteAccept, user.tag()).change("Pendiente", "Activo"),
    };
    commit(db, &org, &user.login, Origin::Interface, &[draft]).is_ok()
}
/// Para qué ha quedado un enlace creado desde el servidor.
#[derive(Clone, PartialEq, Debug)]
pub enum Setup {
    /// No hay nadie todavía: quien lo abra estrena la instalación.
    Found,
    /// Recupera el acceso de esta persona, que tiene la propiedad.
    Recover(String),
}
/// ¿Es la huella de un enlace, tal como la escribe quien lo crea?
pub fn fingerprint(hash: &str) -> Res<()> {
    let hex = |b: u8| b.is_ascii_digit() || (b'a'..=b'f').contains(&b);
    if hash.len() != 64 || !hash.bytes().all(hex) {
        return Err("La huella del enlace no es válida".into());
    }
    Ok(())
}
/// Admite un enlace de un solo uso creado desde el servidor. Llega su huella, nunca el enlace, y
/// hasta cuándo vale, que no pasa de un día. Sin nadie todavía, es para estrenar la instalación; si no,
/// para recuperar el acceso de quien tiene la propiedad o del propietario que diga `login`. El
/// anterior del mismo tipo deja de valer, y el mismo no se admite dos veces.
pub fn setup_link(db: &Database, hash: &str, expires: i64, login: Option<&str>) -> Res<Setup> {
    fingerprint(hash)?;
    let live = live();
    let mut org = live.org.clone();
    let (setup, kind, user, tag) = if org.root.is_empty() {
        (Setup::Found, InviteKind::Found, 0, "La instalación".into())
    } else {
        let who = login.map_or(org.root.as_str(), str::trim);
        let u = org.by_login(who).filter(|u| u.role == OWNER);
        let u = u.ok_or("Esa persona no tiene la propiedad del CRM")?;
        if org.standing(u) != Status::Active {
            return Err("La cuenta de esa persona no está activa".into());
        }
        let setup = Setup::Recover(u.login.clone());
        (setup, InviteKind::Root, u.id, u.tag())
    };
    if org.invites.iter().any(|i| i.hash == hash) {
        return Ok(setup);
    }
    let at = now();
    if expires <= at {
        return Err("El enlace ya ha caducado".into());
    }
    let same = |i: &&mut Invite| i.kind == kind && i.user == user && i.open(at);
    for i in org.invites.iter_mut().filter(same) {
        i.revoked = at
    }
    let id = org.fresh_id();
    org.invites.push(Invite {
        id,
        user,
        hash: hash.into(),
        created: at,
        expires: expires.min(at + 86400),
        by: "servidor".into(),
        kind,
        ..Default::default()
    });
    let what = match kind {
        InviteKind::Found => "Enlace para estrenarla, creado en el servidor y de un solo uso",
        _ => "Enlace para recuperar el acceso, creado en el servidor y de un solo uso",
    };
    let draft = Draft::new(Action::InviteCreate, tag).change("", what);
    commit(db, &org, "sistema", Origin::System, &[draft])?;
    Ok(setup)
}
/// Anota el último acceso de una persona. `how`: con qué ha demostrado quién es.
pub fn touch(db: &Database, login: &str, how: &str) {
    let live = live();
    let mut org = live.org.clone();
    let Some(u) = org.users.iter_mut().find(|u| u.login == login) else {
        return;
    };
    u.last_seen = now();
    let tag = u.tag();
    let _ = commit(
        db,
        &org,
        login,
        Origin::Interface,
        &[Draft::new(Action::Login, tag).change("", format!("Sesión iniciada con {how}"))],
    );
}
/// Cambia cómo quiere ver el programa una persona. No es un permiso ni afecta a nadie más: no se anota.
pub fn prefer(db: &Database, login: &str, change: impl FnOnce(&mut User)) -> Res<()> {
    let mut org = live().org.clone();
    let u = org.users.iter_mut().find(|u| u.login == login);
    let u = u.ok_or("Usuario no encontrado")?;
    let mut mine = u.clone();
    change(&mut mine);
    (u.level, u.closed) = (mine.level, mine.closed);
    (u.calendar, u.google) = (mine.calendar, mine.google);
    commit(db, &org, login, Origin::Interface, &[])
}
pub fn set_avatar(db: &Database, g: &Grant, user: u64, bytes: Option<&[u8]>) -> Out<()> {
    let live = live();
    let mut org = live.org.clone();
    if g.preview.is_some() {
        return deny("La vista previa es de solo lectura.");
    }
    if user != g.id && !g.can(M::Usuarios, A::Editar) {
        return deny("No tienes permiso para cambiar la foto de otra persona.");
    }
    let Some(u) = org.users.iter_mut().find(|u| u.id == user) else {
        return bad("Usuario no encontrado.");
    };
    if u.role == OWNER && user != g.id && !g.owner {
        return deny("Solo un propietario puede cambiar la cuenta de otro propietario.");
    }
    if let Some(b) = bytes {
        let image = b.starts_with(&[0xff, 0xd8, 0xff])
            || b.starts_with(b"\x89PNG\r\n\x1a\n")
            || (b.len() > 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP");
        if !image || b.len() > AVATAR_MAX {
            return bad("La foto tiene que ser JPEG, PNG o WebP de hasta 100 KB.");
        }
        u.avatar = digest(&format!("{}{}", b.len(), now()))[..12].to_owned();
    } else {
        u.avatar.clear()
    }
    let tag = u.tag();
    let save = || -> Res<()> {
        let tx = db.begin_write().map_err(err)?;
        {
            let mut t = tx.open_table(AVATARS).map_err(err)?;
            match bytes {
                Some(b) => {
                    t.insert(user, b).map_err(err)?;
                }
                None => {
                    t.remove(user).map_err(err)?;
                }
            }
        }
        tx.commit().map_err(err)
    };
    save().map_err(Fail::Invalid)?;
    commit(
        db,
        &org,
        &g.login,
        Origin::Interface,
        &[Draft::new(Action::UserEdit, tag).change("", "Foto actualizada")],
    )
    .map_err(Fail::Invalid)
}
pub fn avatar(db: &Database, user: u64) -> Option<Vec<u8>> {
    let tx = db.begin_read().ok()?;
    let t = tx.open_table(AVATARS).ok()?;
    t.get(user).ok()?.map(|v| v.value().to_vec())
}
states! {
    /// Lo que se anota en el registro de actividad, con su nombre visible.
    pub enum Action {
        Owner = "propietario",
        UserCreate = "usuario_crear",
        UserEdit = "usuario_editar",
        UserRole = "usuario_rol",
        UserPermissions = "usuario_permisos",
        UserSuspend = "usuario_suspender",
        UserArchive = "usuario_archivar",
        UserReactivate = "usuario_reactivar",
        InviteCreate = "invitacion_crear",
        InviteRevoke = "invitacion_revocar",
        InviteAccept = "invitacion_aceptar",
        AccessReset = "acceso_restablecer",
        /// Contraseña nueva o códigos de recuperación nuevos.
        Password = "contrasena",
        Domains = "dominios",
        Partner = "empresa_externa",
        Login = "acceso",
        LoginFailed = "acceso_fallido",
        SessionsClose = "sesiones_cerrar",
        RecordsMove = "registros_reasignar",
        /// Lo anterior, ya hecho: cuántos registros han cambiado de manos.
        RecordsMoved = "registros_reasignados",
        /// Un contacto borrado para siempre.
        ContactErase = "contacto_borrar",
        /// Solo se anota si se deniega entero: lo aplicado se anota persona a persona.
        Bulk = "masivo",
        RoleCreate = "rol_crear",
        RoleEdit = "rol_editar",
        RoleArchive = "rol_archivar",
        RoleRestore = "rol_restaurar",
        GroupCreate = "grupo_crear",
        GroupEdit = "grupo_editar",
        GroupDelete = "grupo_eliminar",
        RequestCreate = "solicitud_preparar",
        RequestApprove = "solicitud_aprobar",
        RequestReject = "solicitud_rechazar",
        AiQuery = "consulta_ia",
        McpQuery = "consulta_mcp",
        Export = "exportacion",
        Import = "importacion",
        Preview = "vista_previa",
        Connector = "conector",
        /// Los programas a los que se avisa de lo que pasa en el CRM.
        Hook = "avisar",
        /// El formulario de contacto de la web de la empresa.
        WebForm = "formulario",
        /// La conexión con WhatsApp, y lo que se manda, se reparte y se borra.
        Whatsapp = "whatsapp",
        /// La dirección con la que el calendario de una persona lee su agenda.
        Calendar = "calendario",
        Denied = "acceso_denegado",
        LogExport = "registro_exportar",
        Backup = "copia",
        MailSend = "correo_enviar",
        MailSchedule = "correo_programar",
        MailCancel = "correo_cancelar",
        MailRetry = "correo_reintentar",
        MailTrash = "correo_papelera",
        MailSpam = "correo_spam",
        MailAssign = "correo_asignar",
        MailCategory = "correo_categoria",
        MailLink = "correo_vincular",
        MailUnlink = "correo_desvincular",
        MailLead = "correo_lead",
        MailTask = "correo_tarea",
        MailDeal = "correo_oportunidad",
        MailNote = "correo_nota",
        MailKeep = "correo_guardar",
        MailBlocked = "correo_adjunto",
        MailOriginal = "correo_original",
        MailExport = "correo_exportar",
        MailAccount = "correo_cuenta",
        MailTest = "correo_prueba",
        MailSync = "correo_sincronizacion",
        MailShare = "correo_compartir",
        MailDelegate = "correo_delegar",
        MailRestart = "correo_reiniciar",
        MailRetire = "correo_retirar",
        MailErase = "correo_eliminado",
        MailSettings = "correo_ajustes",
        MailSignature = "correo_firma",
        MailRules = "correo_reglas",
        MailAi = "correo_ia",
        AiKey = "ia_clave",
        AiModel = "ia_modelo",
        AiUses = "ia_usos",
        InvoiceFile = "descarga_fiscal",
    }
}
impl Action {
    pub fn label(self) -> &'static str {
        match self {
            Action::Owner => "Propietario de la instalación",
            Action::UserCreate => "Usuario creado",
            Action::UserEdit => "Datos de usuario",
            Action::UserRole => "Cambio de rol",
            Action::UserPermissions => "Cambio de permisos",
            Action::UserSuspend => "Suspensión",
            Action::UserArchive => "Archivado",
            Action::UserReactivate => "Reactivación",
            Action::InviteCreate => "Invitación",
            Action::InviteRevoke => "Invitación revocada",
            Action::InviteAccept => "Invitación aceptada",
            Action::AccessReset => "Acceso restablecido",
            Action::Password => "Contraseña de acceso",
            Action::Domains => "Dominios que pueden entrar",
            Action::Partner => "Empresa de fuera",
            Action::Login => "Acceso",
            Action::LoginFailed => "Intentos de acceso fallidos",
            Action::SessionsClose => "Cierre de sesiones",
            Action::RecordsMove => "Reasignación de registros",
            Action::RecordsMoved => "Registros reasignados",
            Action::ContactErase => "Contacto borrado",
            Action::Bulk => "Operación masiva",
            Action::RoleCreate => "Rol creado",
            Action::RoleEdit => "Permisos de rol",
            Action::RoleArchive => "Rol archivado",
            Action::RoleRestore => "Rol recuperado",
            Action::GroupCreate => "Equipo creado",
            Action::GroupEdit => "Equipo modificado",
            Action::GroupDelete => "Equipo eliminado",
            Action::RequestCreate => "Cambio preparado",
            Action::RequestApprove => "Solicitud aprobada",
            Action::RequestReject => "Solicitud rechazada",
            Action::AiQuery => "Consulta del asistente",
            Action::McpQuery => "Consulta desde un conector",
            Action::Export => "Exportación",
            Action::Import => "Importación",
            Action::Preview => "Vista previa de perfil",
            Action::Connector => "Conector MCP",
            Action::Hook => "Avisos a otro programa",
            Action::WebForm => "Formulario de la web",
            Action::Whatsapp => "WhatsApp",
            Action::Calendar => "Agenda en otro calendario",
            Action::Denied => "Acceso denegado",
            Action::LogExport => "Descarga del registro",
            Action::Backup => "Copia de seguridad",
            Action::MailSend => "Envío de correo",
            Action::MailSchedule => "Envío de correo programado",
            Action::MailCancel => "Envío de correo cancelado",
            Action::MailRetry => "Envío de correo devuelto a borrador",
            Action::MailTrash => "Correo a la papelera",
            Action::MailSpam => "Correo marcado como spam",
            Action::MailAssign => "Correo asignado",
            Action::MailCategory => "Categoría de un correo",
            Action::MailLink => "Correo vinculado a una ficha",
            Action::MailUnlink => "Correo desvinculado de una ficha",
            Action::MailLead => "Lead creado desde un correo",
            Action::MailTask => "Seguimiento creado desde un correo",
            Action::MailDeal => "Oportunidad creada desde un correo",
            Action::MailNote => "Nota creada desde un correo",
            Action::MailKeep => "Adjunto guardado en un proyecto",
            Action::MailBlocked => "Adjunto en cuarentena",
            Action::MailOriginal => "Descarga de un correo original",
            Action::MailExport => "Exportación de correo",
            Action::MailAccount => "Cuenta de correo",
            Action::MailTest => "Correo de prueba",
            Action::MailSync => "Sincronización de correo",
            Action::MailShare => "Buzón personal convertido en compartido",
            Action::MailDelegate => "Delegación de un buzón",
            Action::MailRestart => "Relectura completa de un buzón",
            Action::MailRetire => "Cuenta de correo retirada",
            Action::MailErase => "Correo eliminado del CRM",
            Action::MailSettings => "Ajustes de correo",
            Action::MailSignature => "Firma de correo",
            Action::MailRules => "Reglas de correo",
            Action::MailAi => "IA sobre un correo",
            Action::AiKey => "Clave de IA",
            Action::AiModel => "Modelo de IA",
            Action::AiUses => "Usos de la IA",
            Action::InvoiceFile => "Descarga de una factura",
            Action::Other(_) => "Otra acción",
        }
    }
}
/// Nombre visible de lo anotado en un apunte. Un cambio denegado se anota con la operación que
/// se pidió: se enseña como la acción que habría sido.
pub fn action_label(action: &str) -> &'static str {
    Action::parse(action)
        .or_else(|| Op::parse(action).action())
        .unwrap_or_default()
        .label()
}
/// Apuntes del registro, del más reciente al más antiguo.
pub fn events(
    db: &Database,
    skip: usize,
    take: usize,
    pick: impl Fn(&Event) -> bool,
) -> Vec<Event> {
    let Ok(tx) = db.begin_read() else {
        return vec![];
    };
    let Ok(t) = tx.open_table(AUDIT) else {
        return vec![];
    };
    let Ok(iter) = t.iter() else {
        return vec![];
    };
    iter.rev()
        .filter_map(|x| serde_json::from_str::<Event>(x.ok()?.1.value()).ok())
        .filter(|e| pick(e))
        .skip(skip)
        .take(take)
        .collect()
}
pub fn dump(db: &Database) -> Res<Vec<(u64, String)>> {
    let tx = db.begin_read().map_err(err)?;
    let Ok(t) = tx.open_table(AUDIT) else {
        return Ok(vec![]);
    };
    t.iter()
        .map_err(err)?
        .map(|x| {
            let (k, v) = x.map_err(err)?;
            Ok((k.value(), v.value().to_owned()))
        })
        .collect()
}
/// Comprueba la cadena del registro. Devuelve el número de apuntes y, si la hay,
/// la posición del primero que no encaja.
pub fn verify(db: &Database) -> Res<(u64, Option<u64>)> {
    let mut prev = String::new();
    let mut count = 0;
    let mut expected = 1;
    for (key, json) in dump(db)? {
        let e: Event = serde_json::from_str(&json).map_err(err)?;
        if key != expected || e.seq != key || e.prev != prev || e.seal() != e.hash {
            return Ok((count, Some(key)));
        }
        prev = e.hash;
        count += 1;
        expected += 1;
    }
    Ok((count, None))
}
/// Datos para la copia de seguridad: el directorio, las fotos que hay y cuántas
/// entradas tiene el registro. Las fotos y el registro se envían aparte, una por línea.
pub fn stored(db: &Database) -> Res<(Org, Vec<u64>, u64)> {
    let org = read(db)?.ok_or("No hay directorio de usuarios")?;
    let tx = db.begin_read().map_err(err)?;
    let mut avatars = vec![];
    if let Ok(t) = tx.open_table(AVATARS) {
        for x in t.iter().map_err(err)? {
            avatars.push(x.map_err(err)?.0.value())
        }
    }
    let audit = match tx.open_table(AUDIT) {
        Ok(t) => redb::ReadableTableMetadata::len(&t).map_err(err)?,
        Err(_) => 0,
    };
    Ok((org, avatars, audit))
}
/// Una copia puede ser anterior a una revocación: al restaurarla, ningún enlace de
/// acceso ni cambio preparado sigue vivo. Hay que volver a emitirlos.
pub fn settle(org: &mut Org) {
    let at = now();
    for i in org
        .invites
        .iter_mut()
        .filter(|i| i.used == 0 && i.revoked == 0)
    {
        i.revoked = at
    }
    for r in org
        .requests
        .iter_mut()
        .filter(|r| r.status == RequestStatus::Pending)
    {
        r.status = RequestStatus::Rejected;
        r.decided_by = "sistema".into();
        r.decided_at = at
    }
}
pub fn restore(tx: &redb::WriteTransaction, org: &Org) -> Res<()> {
    tx.open_table(STATE)
        .map_err(err)?
        .insert("estado", serde_json::to_string(org).map_err(err)?.as_str())
        .map_err(err)?;
    Ok(())
}
