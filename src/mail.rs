//! El cliente de correo del CRM. Cómo funciona, en docs/interno/correo.md.
//!
//! El correo vive en su propia base (`mail.redb`), junto a la del CRM. Este archivo reúne lo
//! que comparten todas las pantallas: los ajustes de la empresa, quién puede ver qué (`Me`) y por
//! qué se rechaza lo que se pide (`Refusal`).
use super::*;
pub mod act;
pub mod address;
pub mod bounce;
pub mod catalog;
pub mod clean;
pub mod compose;
pub mod connect;
mod dates;
pub mod erase;
mod export;
pub mod files;
pub mod google;
mod intake;
pub mod link;
pub mod mime;
mod open;
pub mod pages;
pub mod provider;
pub mod retire;
pub mod review;
pub mod rules;
mod searches;
pub mod setup;
pub mod store;
pub mod sync;
pub use address::address_ok;
pub use compose::{Way, handed, missing, quote_note, quote_rows, way};
pub use dates::{day, parse_day, parse_local, when, when_at, when_full, when_input};
pub use intake::{Linker, take, take_as};
pub use pages::{card_links, cut_off, write_link, writes_to};
use perms::{A, M};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use store::{Account, Cards, Msg, OutState, Store, Vis};

static STORE: OnceLock<Store> = OnceLock::new();
pub const SCRIPT: &str = include_str!("mail/app.js");

/// Abre la base de correo junto a la del CRM y deja el estado coherente tras un reinicio.
pub fn init() -> Res<()> {
    let s = Store::open(std::path::Path::new("mail.redb"))?;
    STORE.set(s).map_err(|_| "Correo ya iniciado".to_string())?;
    // Un envío que estaba en curso al parar el servicio no se repite: queda por comprobar.
    for o in store().outs()? {
        if o.state == OutState::Sending {
            store().move_out(o.id, &[OutState::Sending], |o| {
                o.state = OutState::Unsure;
                o.error = "El CRM se reinició mientras salía y no sabemos si llegó a salir. Pulsa «Comprobar ahora» antes de repetirlo.".into();
            })?;
            if let Some(o) = store().out(o.id)? {
                compose::left(&o)
            }
        }
    }
    files::init();
    Ok(())
}
pub fn store() -> &'static Store {
    STORE.get().expect("correo sin iniciar")
}
pub fn ready() -> bool {
    STORE.get().is_some()
}
pub fn now() -> i64 {
    Utc::now().timestamp()
}
/// Por qué no se hace lo que se pide. Cada pantalla lo contesta con su código.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Refusal {
    /// La persona no puede hacerlo.
    Forbidden,
    /// No existe o no es suyo: nunca se distingue.
    Missing,
    /// La operación no existe, o no se puede hacer tal como está.
    Invalid,
    /// Lo que llega no se admite; el motivo se explica con palabras.
    Rejected,
    /// Ya se está haciendo o ya está hecho.
    Busy,
    /// La cuenta no está conectada.
    Offline,
    /// Falla la base.
    Broken,
}

// ── Ajustes de la empresa ──
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Settings {
    /// La empresa permite usar la IA sobre el correo (además hay que activarla por cuenta y por persona).
    pub ai: bool,
    /// La empresa ha autorizado expresamente enviar contenido de Gmail a la IA configurada.
    pub ai_gmail: bool,
    /// Segundos para deshacer un envío.
    pub undo: u8,
    /// Tamaño máximo de los adjuntos de un envío, en MB.
    pub max_send_mb: u16,
    /// Tamaño máximo de un adjunto que se descarga o guarda, en MB.
    pub max_att_mb: u16,
    /// Espacio máximo de la caché de adjuntos en disco, en MB.
    pub cache_mb: u32,
    /// Firma de la empresa (HTML saneado).
    pub signature: String,
    /// Avisos activados, por clave.
    pub notify: Vec<String>,
    /// Cuenta desde la que se escribe si no se elige otra. 0 = la primera disponible.
    pub default_account: u64,
    /// Proveedor de IA para el que la empresa dio esas autorizaciones. Si después se elige
    /// otro para el correo, hay que volver a autorizarlo. Vacío = el del servidor.
    pub ai_for: String,
    /// Los avisos muestran remitente y asunto (si no, solo «Tienes correo nuevo»).
    pub notify_detail: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Settings {
            ai: false,
            ai_gmail: false,
            undo: 10,
            max_send_mb: 15,
            max_att_mb: 20,
            cache_mb: 512,
            signature: String::new(),
            notify: vec![],
            default_account: 0,
            ai_for: String::new(),
            notify_detail: false,
        }
    }
}
/// Con esto empieza en el historial de la ficha un correo importado a mano (.eml), con su texto detrás.
pub const IMPORTED: &str = "Correo recibido · ";
/// ¿Lleva este apunte algo sacado de un correo? A la IA solo le llega si puede leer el correo.
pub fn from_mail(history_line: &str) -> bool {
    history_line.starts_with(review::SUMMARY) || history_line.contains(IMPORTED)
}
pub fn settings() -> Settings {
    store()
        .meta("ajustes")
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
pub fn save_settings(s: &Settings) -> Res<()> {
    store().set_meta("ajustes", &serde_json::to_string(s).map_err(err)?)
}

// ── Quién ve qué ──
/// Lo que se puede hacer con un mensaje. Cada acción tiene su permiso.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Do {
    /// Verlo en la bandeja.
    See,
    /// Abrir su contenido.
    Read,
    /// Marcar, destacar, etiquetar, clasificar y vincular.
    Mark,
    Archive,
    Trash,
    Restore,
    Assign,
    /// Crear contactos, leads, tareas… a partir de él.
    Create,
    /// Exportarlo o descargar el original.
    Export,
    /// Descargar adjuntos.
    Download,
    /// Guardar adjuntos como documentos del CRM.
    Save,
    Ai,
}
/// Ficha del CRM vista desde el correo: solo lo que la persona puede ver.
#[derive(Clone, Default)]
pub struct Card {
    pub name: String,
    pub company: String,
    pub stage: Stage,
    pub assigned: String,
    pub shared: Vec<String>,
    pub email: String,
}
/// La persona que hace la petición, vista desde el correo.
#[derive(Default)]
pub struct Me {
    pub login: String,
    pub vis: Vis,
    pub cards: Cards,
    /// Cuentas que puede consultar.
    pub accounts: Vec<Account>,
    /// Cuentas desde las que puede escribir.
    pub senders: Vec<Account>,
    /// Fichas que ve, por identificador.
    pub people: HashMap<u64, Card>,
    /// Hay buzones personales ocultos porque se está en vista previa de otro perfil.
    pub veiled: bool,
}
/// ¿Está la persona en la lista de acceso de la cuenta? No mira permisos de rol.
fn listed(a: &Account, login: &str, groups: &[u64]) -> bool {
    if a.personal {
        return a.owner == login || a.users.iter().any(|u| u == login);
    }
    a.everyone || a.users.iter().any(|u| u == login) || a.groups.iter().any(|g| groups.contains(g))
}
/// ¿Puede la persona escribir desde esta cuenta? Desde una personal, solo su titular y nunca
/// mientras alguien mira el CRM con sus ojos; desde una compartida, quien esté en su lista.
fn writes(a: &Account, login: &str, groups: &[u64], preview: bool) -> bool {
    a.active()
        && a.caps.sends()
        && listed(a, login, groups)
        && (!a.personal || (a.owner == login && !preview))
}
/// Personas que ven esta cuenta en su bandeja: a las demás no se les puede asignar un correo de ella.
pub(crate) fn readers(a: &Account) -> Vec<(String, String)> {
    let live = org::live();
    let mut list = org::assignable();
    list.retain(|(login, _)| {
        let Some(g) = live.grant(login) else {
            return false;
        };
        let role = if a.personal {
            g.can(M::BuzonPersonal, A::Ver)
        } else {
            g.scope(M::Buzon, A::Ver) > perms::NONE
        };
        role && listed(a, login, &groups_of(&live, g.id))
    });
    list
}
/// Correos que ha dejado programados y aún no han salido.
pub fn scheduled_by(login: &str) -> usize {
    if !ready() {
        return 0;
    }
    let outs = store().outs().unwrap_or_default();
    let waits = |o: &&store::Out| o.author == login && o.state == store::OutState::Scheduled;
    outs.iter().filter(waits).count()
}
fn groups_of(live: &org::Live, id: u64) -> Vec<u64> {
    live.org
        .groups
        .iter()
        .filter(|x| x.members.contains(&id))
        .map(|x| x.id)
        .collect()
}
/// Cuentas desde las que puede escribir la persona de esta petición. Es la misma regla que
/// aplica `me`, sin cargar las fichas.
pub fn writers() -> Vec<Account> {
    let Some(g) = team::grant().filter(|g| !g.login.is_empty() && !team::agent()) else {
        return vec![];
    };
    let groups = groups_of(&org::live(), g.id);
    store()
        .accounts()
        .into_iter()
        .filter(|a| writes(a, &g.login, &groups, g.preview.is_some()))
        .collect()
}
/// Las cuentas desde las que puede escribir la empresa: las compartidas. Una personal solo la elige su
/// titular, y se respeta si ya era la elegida.
pub fn senders() -> Vec<Account> {
    if !ready() {
        return vec![];
    }
    let (chosen, me) = (control::current().sender, team::login());
    let mut list = store().accounts();
    list.retain(|a| a.active() && a.caps.sends());
    list.retain(|a| !a.personal || a.address == chosen || (!me.is_empty() && a.owner == me));
    list
}
/// La cuenta desde la que escribe la empresa: la que ha elegido, la predeterminada o la primera compartida.
pub fn house() -> Option<Account> {
    if !ready() {
        return None;
    }
    let (chosen, usual) = (control::current().sender, settings().default_account);
    let mut list = senders();
    list.retain(|a| !a.personal || a.address == chosen);
    let at = |fits: &dyn Fn(&Account) -> bool| list.iter().find(|a| fits(a)).cloned();
    at(&|a| a.address == chosen)
        .or_else(|| at(&|a| a.id == usual))
        .or_else(|| at(&|_| true))
}
pub fn me(db: &Database) -> Me {
    let mut me = Me::default();
    let Some(g) = team::grant() else {
        // Los agentes locales no tienen bandeja: el correo no se expone a automatizaciones.
        return me;
    };
    if g.login.is_empty() || team::agent() {
        return me;
    }
    me.login = g.login.clone();
    let live = org::live();
    let groups = groups_of(&live, g.id);
    let observer = g.observer.as_ref().map(|o| (o, groups_of(&live, o.id)));
    let preview = g.preview.is_some();
    let shared = g.scope(M::Buzon, A::Ver);
    let personal = g.can(M::BuzonPersonal, A::Ver);
    let contacts = directory::visible(db).unwrap_or_default();
    let every = [M::Leads, M::Contactos]
        .iter()
        .all(|m| g.scope(*m, A::Ver) == perms::ALL);
    me.cards.known = (!every).then(|| contacts.iter().map(|c| c.id).collect());
    for c in &contacts {
        if c.stage == Stage::Lead {
            me.cards.leads.insert(c.id);
        }
        if c.stage == Stage::Deal {
            me.cards.deals.insert(c.id);
        }
        me.people.insert(
            c.id,
            Card {
                name: c.name.clone(),
                company: c.company.clone(),
                stage: c.stage,
                assigned: c.assigned.clone(),
                shared: c.shared.clone(),
                email: c.email.clone(),
            },
        );
    }
    for a in store().accounts() {
        if !a.readable()
            || !listed(&a, &g.login, &groups)
            || observer
                .as_ref()
                .is_some_and(|(o, gs)| !listed(&a, &o.login, gs))
        {
            continue;
        }
        if writes(&a, &g.login, &groups, preview) {
            me.senders.push(a.clone());
        }
        if a.personal {
            // Un buzón personal no se enseña mientras se mira el CRM con los ojos de otro.
            if preview {
                me.veiled = true;
                continue;
            }
            if personal {
                me.vis.accounts.insert(a.id);
                me.vis.full.insert(a.id);
                me.vis.read.insert(a.id);
                me.accounts.push(a);
            }
        } else {
            if shared > perms::NONE {
                me.vis.accounts.insert(a.id);
                if shared == perms::ALL {
                    me.vis.full.insert(a.id);
                }
                if team::can(M::BuzonLectura, A::Ver) {
                    me.vis.read.insert(a.id);
                }
                me.accounts.push(a);
            }
        }
    }
    if shared > perms::NONE && shared < perms::ALL {
        // Alcance parcial: solo las conversaciones asignadas a quien alcanza y el correo de sus fichas.
        for u in &live.org.users {
            if g.reaches(M::Buzon, A::Ver, &u.login, &[]) {
                me.vis.people.insert(u.login.clone());
            }
        }
        for c in &contacts {
            if g.reaches(M::Buzon, A::Ver, &c.assigned, &c.shared) {
                me.vis.contacts.insert(c.id);
            }
        }
    }
    me.accounts
        .sort_by(|a, b| (a.personal, &a.address).cmp(&(b.personal, &b.address)));
    me.senders
        .sort_by(|a, b| (a.personal, &a.address).cmp(&(b.personal, &b.address)));
    me
}
impl Me {
    pub fn account(&self, id: u64) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }
    pub fn sender(&self, id: u64) -> Option<&Account> {
        self.senders.iter().find(|a| a.id == id)
    }
    /// ¿Puede hacer `what` con este mensaje? Comprueba la cuenta, el mensaje y el permiso.
    pub fn may(&self, what: Do, m: &Msg) -> bool {
        let Some(a) = self.account(m.account) else {
            return false;
        };
        if !self.vis.sees_msg(m) {
            return false;
        }
        if team::preview() && !matches!(what, Do::See | Do::Read) {
            return false;
        }
        if !a.active() && matches!(what, Do::Archive | Do::Trash | Do::Restore | Do::Ai) {
            // Cuenta retirada: su correo se consulta, no se mueve.
            return false;
        }
        if a.personal {
            // En su buzón la persona decide; lo que toca al CRM o a la IA sigue pidiendo permiso.
            return match what {
                Do::Assign => false,
                Do::Create => team::can(M::Buzon, A::Crear) || team::can(M::Leads, A::Crear),
                Do::Save => {
                    team::can(M::BuzonLectura, A::Importar) || team::can(M::Documentos, A::Crear)
                }
                Do::Ai => a.ai && team::can(M::BuzonLectura, A::Ejecutar),
                _ => true,
            };
        }
        let cell = match what {
            Do::See => A::Ver,
            Do::Mark => A::Editar,
            Do::Archive => A::Archivar,
            Do::Trash => A::Eliminar,
            Do::Restore => A::Restaurar,
            Do::Assign => A::Asignar,
            Do::Create => A::Crear,
            Do::Export => A::Exportar,
            Do::Read => return team::can(M::BuzonLectura, A::Ver),
            Do::Download => return team::can(M::BuzonLectura, A::Descargar),
            Do::Save => return team::can(M::BuzonLectura, A::Importar),
            Do::Ai => return a.ai && team::can(M::BuzonLectura, A::Ejecutar),
        };
        match team::scope(M::Buzon, cell) {
            perms::NONE => false,
            perms::ALL => true,
            _ => {
                (!m.assigned.is_empty() && team::reach(M::Buzon, cell, &m.assigned, &[]))
                    || m.contact
                        .and_then(|c| self.people.get(&c))
                        .is_some_and(|c| team::reach(M::Buzon, cell, &c.assigned, &c.shared))
            }
        }
    }
    /// Mensaje que la persona puede ver, o nada: nunca se distingue «no existe» de «no es tuyo».
    pub fn msg(&self, id: u64) -> Option<Msg> {
        let m = store().msg(id).ok().flatten()?;
        self.may(Do::See, &m).then_some(m)
    }
    /// Ficha vinculada, si la persona la puede ver.
    pub fn card(&self, m: &Msg) -> Option<(u64, &Card)> {
        let id = m.contact?;
        self.people.get(&id).map(|c| (id, c))
    }
    pub fn counts(&self, account: u64) -> store::Counts {
        store().counts(&self.vis, &self.cards, &self.login, account)
    }
}
/// ¿Hay algún buzón conectado?
pub fn connected() -> bool {
    ready() && store().accounts().iter().any(store::Account::active)
}
/// Correos sin leer en la bandeja de entrada, para el menú, y los propios que no han llegado y la persona
/// no ha abierto todavía.
pub fn unread(db: &Database) -> usize {
    if !ready() || store().accounts().is_empty() {
        return 0;
    }
    let me = me(db);
    if me.accounts.is_empty() {
        return 0;
    }
    store().unread(&me.vis) as usize + bounce::unseen(&me)
}

pub fn size(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1_048_575 => format!("{} KB", bytes.div_ceil(1024)),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0).replace('.', ","),
    }
}

/// «1 adjunto», «3 adjuntos», «1.250 mensajes».
pub fn count(n: usize, one: &str) -> String {
    let many = if n == 1 {
        ""
    } else if one.ends_with(['a', 'e', 'i', 'o', 'u']) {
        "s"
    } else {
        "es"
    };
    format!("{} {one}{many}", sync::thousands(n as u64))
}
/// Conjunto de identificadores a partir de «1,2,3».
pub fn ids(s: &str) -> Vec<u64> {
    let mut seen = HashSet::new();
    s.split(',')
        .filter_map(|x| x.trim().parse().ok())
        .filter(|x| seen.insert(*x))
        .take(500)
        .collect()
}
fn free(r: axum::routing::MethodRouter<Db>) -> axum::routing::MethodRouter<Db> {
    r.layer(axum::extract::DefaultBodyLimit::disable())
}
pub fn routes() -> Router<Db> {
    Router::new()
        .route("/buzon", get(pages::inbox))
        .route("/buzon/lista", get(pages::list))
        .route("/buzon/estado", get(pages::state))
        .route("/buzon/m/{id}", get(pages::message))
        .route("/buzon/m/{id}/marco", get(pages::frame))
        .route("/buzon/m/{id}/imprimir", get(pages::print))
        .route("/buzon/m/{id}/a/{i}", get(files::attachment))
        .route("/buzon/m/{id}/i/{i}", get(files::inline))
        .route("/buzon/m/{id}/original", get(files::original))
        .route("/buzon/exportar", get(pages::export))
        .route("/buzon/accion", post(act::run))
        .route("/buzon/preferencias", get(setup::mine).post(pages::prefs))
        .route("/buzon/sincronizar", post(sync::manual))
        .route("/buzon/crm", post(link::run))
        .route("/buzon/busqueda", post(pages::search_save))
        .route("/buzon/ia", post(rules::assist))
        .route("/buzon/redactar", get(compose::page))
        .route("/buzon/salida", get(compose::outbox))
        .route("/buzon/salida/{id}/a/{i}", get(compose::attachment))
        .route("/buzon/destinatarios", get(compose::people))
        // Traen archivos: cada uno cuenta lo que lee (`compose::pages::payload`).
        .route("/buzon/borrador", free(post(compose::save)))
        .route("/buzon/borrador/adjunto", free(post(compose::attach)))
        .route("/buzon/enviar", free(post(compose::send)))
        .route("/buzon/salida/{id}", post(compose::outbox_act))
        .route("/buzon/devueltos", post(compose::forget))
        .route("/ajustes/correo", get(setup::page).post(setup::save))
        .route("/ajustes/correo/progreso", get(setup::progress))
        .route(
            "/ajustes/correo/conectar",
            get(connect::page).post(connect::save),
        )
        .route(
            "/ajustes/correo/retirar/{id}",
            get(retire::page).post(retire::start),
        )
        .route("/ajustes/correo/cuenta/{id}", get(setup::account))
        .route("/ajustes/correo/reglas", get(rules::page).post(rules::save))
}
