//! Operaciones sobre el directorio. Cada una es una función que recibe el directorio, quién
//! la pide y los campos del formulario, y deja en `Change` lo que hay que anotar y hacer
//! después. Aquí no se guarda nada: `plan` calcula sobre una copia y `apply` la publica.
use super::*;

mod access;
mod entry;
mod groups;
mod requests;
mod roles;
pub(super) mod rules;
mod users;
pub use access::relinks;

choices! {
    /// Lo que se puede pedir al directorio, desde una pantalla o dentro de una solicitud.
    pub enum Op {
        Create = "crear",
        Edit = "editar",
        Role = "rol",
        /// Ajustes personales, al margen de su rol.
        Permissions = "permisos",
        /// Darle el rol y los ajustes de otra persona.
        Copy = "duplicar",
        /// Pasar sus registros a otra persona.
        Reassign = "reasignar",
        /// El mismo cambio sobre varias personas.
        Bulk = "masivo",
        Suspend = "suspender",
        Archive = "archivar",
        Reactivate = "reactivar",
        /// Un enlace nuevo para quien aún no ha entrado.
        Invite = "invitar",
        /// Anular un enlace.
        Revoke = "revocar",
        /// Restablecer el acceso: contraseña, aplicación, sesiones, conectores y enlace nuevos.
        Reset = "acceso",
        /// Un enlace para cambiar una contraseña olvidada.
        Password = "contrasena",
        /// Ceder a otra persona la propiedad de la instalación.
        Handover = "ceder",
        Sessions = "sesiones",
        /// Cerrar una sola sesión.
        Session = "sesion",
        RoleCreate = "rol_crear",
        RoleCopy = "rol_duplicar",
        RoleSave = "rol_guardar",
        /// Volver a los permisos con los que viene de serie.
        RoleFactory = "rol_fabrica",
        RoleArchive = "rol_archivar",
        RoleRestore = "rol_restaurar",
        GroupCreate = "grupo_crear",
        GroupSave = "grupo_guardar",
        GroupDelete = "grupo_borrar",
        Approve = "aprobar",
        Reject = "rechazar",
        /// Los dominios que pueden entrar.
        Domains = "dominios",
        /// Abrir unos módulos a una empresa de fuera.
        PartnerCreate = "externa_crear",
        PartnerSave = "externa_guardar",
        PartnerDelete = "externa_quitar",
    }
}
/// Sobre qué actúa una operación.
pub enum About {
    Person,
    Role,
    Group,
}
impl Op {
    /// ¿Exige haber verificado la identidad hace poco?
    fn critical(self) -> bool {
        matches!(
            self,
            Op::Role
                | Op::Permissions
                | Op::Copy
                | Op::RoleSave
                | Op::RoleFactory
                | Op::Reset
                | Op::Password
                | Op::Handover
                | Op::Reactivate
                | Op::Invite
                | Op::Approve
                | Op::Domains
                | Op::PartnerCreate
                | Op::PartnerSave
                | Op::PartnerDelete
        )
    }
    /// ¿Pueden dejarla preparada el asistente o un conector?
    pub(super) fn proposable(self) -> bool {
        matches!(
            self,
            Op::Sessions
                | Op::Create
                | Op::Edit
                | Op::Role
                | Op::Permissions
                | Op::Copy
                | Op::Suspend
                | Op::Reactivate
                | Op::Archive
                | Op::Invite
                | Op::Reassign
                | Op::GroupCreate
                | Op::GroupSave
        )
    }
    pub fn about(self) -> About {
        match self {
            Op::RoleCreate
            | Op::RoleCopy
            | Op::RoleSave
            | Op::RoleFactory
            | Op::RoleArchive
            | Op::RoleRestore => About::Role,
            Op::GroupCreate | Op::GroupSave | Op::GroupDelete => About::Group,
            Op::Create
            | Op::Edit
            | Op::Role
            | Op::Permissions
            | Op::Copy
            | Op::Reassign
            | Op::Bulk
            | Op::Suspend
            | Op::Archive
            | Op::Reactivate
            | Op::Invite
            | Op::Revoke
            | Op::Reset
            | Op::Password
            | Op::Handover
            | Op::Sessions
            | Op::Session
            | Op::Approve
            | Op::Reject
            | Op::Domains
            | Op::PartnerCreate
            | Op::PartnerSave
            | Op::PartnerDelete
            | Op::Unknown => About::Person,
        }
    }
    /// Cómo queda anotada en el registro al aplicarse.
    pub fn action(self) -> Option<Action> {
        Some(match self {
            Op::Create => Action::UserCreate,
            Op::Edit => Action::UserEdit,
            Op::Role => Action::UserRole,
            Op::Permissions | Op::Copy => Action::UserPermissions,
            Op::Reassign => Action::RecordsMove,
            Op::Bulk => Action::Bulk,
            Op::Suspend => Action::UserSuspend,
            Op::Archive => Action::UserArchive,
            Op::Reactivate => Action::UserReactivate,
            Op::Invite => Action::InviteCreate,
            Op::Revoke => Action::InviteRevoke,
            Op::Reset => Action::AccessReset,
            Op::Password => Action::Password,
            Op::Handover => Action::Owner,
            Op::Domains => Action::Domains,
            Op::PartnerCreate | Op::PartnerSave | Op::PartnerDelete => Action::Partner,
            Op::Sessions | Op::Session => Action::SessionsClose,
            Op::RoleCreate | Op::RoleCopy => Action::RoleCreate,
            Op::RoleSave | Op::RoleFactory => Action::RoleEdit,
            Op::RoleArchive => Action::RoleArchive,
            Op::RoleRestore => Action::RoleRestore,
            Op::GroupCreate => Action::GroupCreate,
            Op::GroupSave => Action::GroupEdit,
            Op::GroupDelete => Action::GroupDelete,
            Op::Approve => Action::RequestApprove,
            Op::Reject => Action::RequestReject,
            Op::Unknown => return None,
        })
    }
    /// El campo del formulario que la pide.
    pub fn field(self) -> (String, String) {
        ("op".to_owned(), self.text().to_owned())
    }
}
choices! {
    /// Lo que se puede hacer de una vez con varias personas.
    pub enum BulkChange {
        Suspend = "suspender",
        Reactivate = "reactivar",
        Archive = "archivar",
        Role = "rol",
        /// Añadirlas a un equipo.
        Team = "equipo",
    }
}
impl BulkChange {
    /// La operación que se repite con cada persona. Añadir a un equipo no tiene una propia.
    fn op(self) -> Option<Op> {
        match self {
            BulkChange::Suspend => Some(Op::Suspend),
            BulkChange::Reactivate => Some(Op::Reactivate),
            BulkChange::Archive => Some(Op::Archive),
            BulkChange::Role => Some(Op::Role),
            BulkChange::Team | BulkChange::Unknown => None,
        }
    }
}
choices! {
    /// Registros que se pueden pasar de una persona a otra.
    pub enum Records {
        Clients = "clientes",
        Leads = "leads",
        Deals = "oportunidades",
        Projects = "proyectos",
    }
}
impl Records {
    /// «clientes, leads»
    pub fn list(kinds: &[Records]) -> String {
        kinds
            .iter()
            .map(|k| k.text())
            .collect::<Vec<_>>()
            .join(", ")
    }
}
/// Quién pide la operación y en qué condiciones.
pub struct Ctx<'a> {
    pub g: &'a Grant,
    pub now: i64,
    /// Identidad verificada hace poco con un código.
    pub elevated: bool,
    /// ¿Se entra solo por la red privada? Si no, nadie entra por primera vez sin un enlace.
    pub private: bool,
}
/// Efectos fuera del directorio, que se aplican después de guardar.
#[derive(Default, Debug, Clone, PartialEq)]
pub struct Effects {
    /// Identidades cuyas sesiones se cierran.
    pub kill: BTreeSet<String>,
    /// Identidades cuya contraseña y aplicación autenticadora se olvidan.
    pub wipe: BTreeSet<String>,
    /// Identidades cuyos conectores y dispositivos se revocan.
    pub revoke: BTreeSet<String>,
    /// Sesiones sueltas que se cierran.
    pub sessions: Vec<String>,
    /// Reasignaciones de registros: origen, destino y tipos.
    pub reassign: Vec<(String, String, Vec<Records>)>,
}
#[derive(Default, Debug, Clone)]
pub struct Outcome {
    pub message: String,
    /// Enlaces de invitación recién creados. Solo se muestran esta vez.
    pub links: Vec<(String, String)>,
    pub user: u64,
    pub role: String,
    pub group: u64,
    pub request: u64,
}
#[derive(Default)]
pub struct Change {
    pub drafts: Vec<Draft>,
    pub effects: Effects,
    pub outcome: Outcome,
    pub(super) origin: Option<Origin>,
}
impl Change {
    /// Apunte para el registro de actividad.
    fn note(
        &mut self,
        action: Action,
        target: impl Into<String>,
        before: impl Into<String>,
        after: impl Into<String>,
    ) {
        self.drafts
            .push(Draft::new(action, target).change(before, after))
    }
    /// Resultado de una operación sobre una persona.
    fn user(&mut self, id: u64, message: impl Into<String>) -> Out<()> {
        self.outcome.user = id;
        self.outcome.message = message.into();
        Ok(())
    }
}
pub(super) fn step(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    let op = f.op();
    if op.critical() && !cx.elevated {
        return Err(Fail::Verify);
    }
    match op {
        Op::Create => users::create(org, cx, f, out),
        Op::Edit => users::edit(org, cx, f, out),
        Op::Role | Op::Permissions | Op::Copy => users::permissions(org, cx, f, out),
        Op::Reassign => users::reassign(org, cx, f, out),
        Op::Bulk => users::many(org, cx, f, out),
        Op::Suspend => access::close(org, cx, f, out, Status::Suspended),
        Op::Archive => access::close(org, cx, f, out, Status::Archived),
        Op::Reactivate => access::reopen(org, cx, f, out),
        Op::Invite => access::invite_again(org, cx, f, out),
        Op::Revoke => access::revoke_invite(org, cx, f, out),
        Op::Reset => access::reset(org, cx, f, out),
        Op::Password => access::password(org, cx, f, out),
        Op::Handover => access::hand_over(org, cx, f, out),
        Op::Sessions | Op::Session => access::end_sessions(org, cx, f, out),
        Op::RoleCreate => roles::create(org, cx, f, out, f.get("base")),
        Op::RoleCopy => roles::create(org, cx, f, out, f.get("id")),
        Op::RoleSave | Op::RoleFactory => roles::save(org, cx, f, out),
        Op::RoleArchive => roles::shelve(org, cx, f, out, true),
        Op::RoleRestore => roles::shelve(org, cx, f, out, false),
        Op::GroupCreate => groups::save(org, cx, f, out, true),
        Op::GroupSave => groups::save(org, cx, f, out, false),
        Op::GroupDelete => groups::delete(org, cx, f, out),
        Op::Approve => requests::decide(org, cx, f, out, true),
        Op::Reject => requests::decide(org, cx, f, out, false),
        Op::Domains => entry::domains(org, cx, f, out),
        Op::PartnerCreate => entry::create(org, cx, f, out),
        Op::PartnerSave => entry::save(org, cx, f, out),
        Op::PartnerDelete => entry::delete(org, cx, f, out),
        Op::Unknown => bad("Operación no reconocida."),
    }
}
/// Calcula el resultado de una operación sin guardarla.
pub fn plan(org: &Org, cx: &Ctx, f: &Fields) -> Out<(Org, Change)> {
    let mut next = org.clone();
    let mut out = Change::default();
    step(&mut next, cx, f, &mut out)?;
    rules::same_reach(org, &next, cx)?;
    Ok((next, out))
}
#[cfg(test)]
mod tests;
