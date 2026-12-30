//! Lo que guarda el almacén: cuentas, mensajes, cuerpos, envíos y cambios pendientes.
use super::*;
use crate::states::{choices, states};

#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Addr {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub n: String,
    pub a: String,
}
impl Addr {
    pub fn new(name: &str, addr: &str) -> Self {
        let a = addr.trim().to_ascii_lowercase();
        let n = name.trim().trim_matches('"').trim();
        Addr {
            n: if n.eq_ignore_ascii_case(&a) {
                String::new()
            } else {
                n.chars().take(120).collect()
            },
            a,
        }
    }
    pub fn label(&self) -> &str {
        if self.n.is_empty() { &self.a } else { &self.n }
    }
}

states! {
    /// Categoría de un mensaje, en el orden en que se ofrecen.
    pub enum Cat {
        Unset = "",
        Lead = "lead",
        Quote = "presupuesto",
        Client = "cliente",
        Deal = "oportunidad",
        Accepted = "aceptado",
        Rejected = "rechazado",
        Invoice = "factura",
        Payment = "cobro",
        Supplier = "proveedor",
        Meeting = "reunion",
        Issue = "incidencia",
        Urgent = "urgente",
        Newsletter = "newsletter",
        Promo = "promocion",
        Spam = "spam",
        /// Aviso automático de un programa.
        Notice = "notificacion",
        Personal = "personal",
    }
}
impl Cat {
    pub fn label(self) -> &'static str {
        match self {
            Cat::Unset | Cat::Other(_) => "Sin clasificar",
            Cat::Lead => "Nuevo cliente potencial",
            Cat::Quote => "Solicitud de presupuesto",
            Cat::Client => "Cliente existente",
            Cat::Deal => "Oportunidad comercial",
            Cat::Accepted => "Presupuesto aceptado",
            Cat::Rejected => "Presupuesto rechazado",
            Cat::Invoice => "Factura recibida",
            Cat::Payment => "Cobro",
            Cat::Supplier => "Proveedor",
            Cat::Meeting => "Reunión",
            Cat::Issue => "Incidencia",
            Cat::Urgent => "Urgente",
            Cat::Newsletter => "Newsletter",
            Cat::Promo => "Promoción",
            Cat::Spam => "Spam",
            Cat::Notice => "Notificación automática",
            Cat::Personal => "Personal",
        }
    }
    pub fn unset(&self) -> bool {
        *self == Cat::Unset
    }
    /// Nunca es una conversación comercial pendiente de respuesta.
    pub fn automatic(self) -> bool {
        matches!(self, Cat::Newsletter | Cat::Promo | Cat::Spam | Cat::Notice)
    }
    /// Lo que ocupa en el índice en memoria: su posición. Las desconocidas, como «sin clasificar».
    pub fn code(self) -> u8 {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(0) as u8
    }
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Msg {
    pub id: u64,
    pub account: u64,
    /// Identificador del mensaje en el proveedor.
    pub pid: String,
    pub thread: u64,
    pub folder: u8,
    pub flags: u8,
    pub date: i64,
    pub from: Addr,
    pub to: Vec<Addr>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cc: Vec<Addr>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bcc: Vec<Addr>,
    pub subject: String,
    pub snippet: String,
    pub size: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub mid: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub irt: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub refs: Vec<String>,
    /// Ficha del CRM a la que está vinculado.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub contact: Option<u64>,
    /// 0 sin vincular · 1 por coincidencia exacta de dirección · 2 a mano · 3 desvinculado a mano
    pub link: u8,
    #[serde(skip_serializing_if = "Cat::unset")]
    pub cat: Cat,
    /// La categoría la ha confirmado una persona (o una regla autorizada).
    pub cat_ok: bool,
    /// Persona a la que se ha asignado la conversación.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub assigned: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// Hilo en el proveedor, para responder dentro de él.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub pthread: String,
    /// Carpeta del proveedor en la que está.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub path: String,
    /// Estado fijado en el CRM que el proveedor aún no refleja (o no puede reflejar):
    /// 1 leído/no leído · 2 destacado · 4 carpeta. Mientras dure, la sincronización no lo pisa.
    #[serde(skip_serializing_if = "is_zero")]
    pub hold: u8,
    /// En un enviado, los destinatarios a los que no ha llegado o a los que tarda en llegar. En un aviso
    /// de devolución, aquellos de los que habla.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub returns: Vec<Return>,
    /// En un aviso de devolución, el enviado del que habla. 0 en los demás.
    #[serde(skip_serializing_if = "is_none")]
    pub about: u64,
    /// Quien lo escribió, si salió del redactor.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub by: String,
    /// Lo que ha dicho la IA al revisarlo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub review: Option<review::Reviewed>,
}
fn is_zero(v: &u8) -> bool {
    *v == 0
}
fn is_never(at: &i64) -> bool {
    *at == 0
}
fn is_none(id: &u64) -> bool {
    *id == 0
}
pub const HOLD_READ: u8 = 1;
pub const HOLD_STAR: u8 = 2;
pub const HOLD_FOLDER: u8 = 4;
impl Msg {
    pub fn is(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
    pub fn outbound(&self) -> bool {
        self.is(OUTBOUND)
    }
}

states! {
    /// Qué ha sido de un correo para uno de sus destinatarios, según quien tenía que entregarlo.
    pub enum Fate {
        /// No le ha llegado ni le va a llegar.
        Bounced = "rebotado",
        /// Todavía no le ha llegado: el servidor lo sigue intentando.
        Delayed = "retrasado",
        /// Se retrasó, pero ya le ha llegado.
        Delivered = "entregado",
    }
}
states! {
    /// Por qué no se ha podido entregar.
    pub enum Why {
        NoAddress = "direccion",
        NoDomain = "dominio",
        Full = "lleno",
        Content = "contenido",
        Reputation = "reputacion",
        Large = "grande",
        /// A ella sí le llegó, y la reenvía a otra que falla.
        Onward = "reenvio",
        Unknown = "otro",
    }
}
impl Why {
    /// El motivo en palabras de la calle, para seguir una frase («ana@x.es: la dirección no existe»).
    pub fn label(self) -> &'static str {
        match self {
            Why::NoAddress => "la dirección no existe",
            Why::NoDomain => "no existe lo que va detrás de la arroba",
            Why::Full => "su buzón está lleno",
            Why::Content => "su servidor ha rechazado el contenido del mensaje",
            Why::Reputation => "su servidor no se fía del nuestro y no acepta sus correos",
            Why::Large => "el mensaje es demasiado grande para su buzón",
            Why::Onward => "lo reenvía a otra dirección que falla",
            Why::Unknown | Why::Other(_) => "el servidor de correo no lo ha aceptado",
        }
    }
    /// Lo mismo, cuando la dirección ya se ha dicho («No ha llegado a ana@x.es: esa dirección no existe»).
    pub fn told(self) -> &'static str {
        match self {
            Why::NoAddress => "esa dirección no existe",
            _ => self.label(),
        }
    }
    /// Qué conviene hacer.
    pub fn advice(self) -> &'static str {
        match self {
            Why::NoAddress => "Mira si está bien escrita o pídesela de otra manera.",
            Why::NoDomain => "Suele ser una errata: mira lo que va después de la @.",
            Why::Full => "Prueba dentro de unos días o avísale de otra manera.",
            Why::Content => "Quita enlaces o adjuntos, cambia el texto y prueba otra vez.",
            Why::Reputation => {
                "La dirección puede estar bien. Díselo a quien administra vuestro correo."
            }
            Why::Large => "Quita adjuntos o repártelos en varios correos.",
            Why::Onward => {
                "La dirección existe y puede que sí lo haya leído: pregúntaselo de otra manera."
            }
            Why::Unknown | Why::Other(_) => "Mira el detalle técnico o prueba más tarde.",
        }
    }
    /// `told`, de varias direcciones («No ha llegado a 12 personas: esas direcciones no existen»).
    pub fn told_all(self) -> &'static str {
        match self {
            Why::NoAddress => "esas direcciones no existen",
            Why::Full => "sus buzones están llenos",
            Why::Content => "sus servidores han rechazado el contenido del mensaje",
            Why::Reputation => "sus servidores no se fían del nuestro y no aceptan sus correos",
            Why::Large => "el mensaje es demasiado grande para sus buzones",
            Why::Onward => "lo reenvían a otras direcciones que fallan",
            Why::NoDomain | Why::Unknown | Why::Other(_) => self.label(),
        }
    }
    /// `advice`, de varias direcciones.
    pub fn advice_all(self) -> &'static str {
        match self {
            Why::NoAddress => "Mira si están bien escritas o pídeselas de otra manera.",
            Why::Full => "Prueba dentro de unos días o avísales de otra manera.",
            Why::Reputation => {
                "Las direcciones pueden estar bien. Díselo a quien administra vuestro correo."
            }
            Why::Onward => {
                "Las direcciones existen y puede que sí lo hayan leído: pregúntaselo de otra manera."
            }
            Why::NoDomain | Why::Content | Why::Large | Why::Unknown | Why::Other(_) => {
                self.advice()
            }
        }
    }
    /// Escribir otra vez a esa dirección no sirve de nada.
    pub fn dead(self) -> bool {
        matches!(self, Why::NoAddress | Why::NoDomain)
    }
    /// Qué hay que cambiar en el correo para que llegue.
    pub fn mend(self) -> Mend {
        match self {
            Why::NoAddress | Why::NoDomain | Why::Unknown | Why::Other(_) => Mend::Address,
            Why::Content => Mend::Text,
            Why::Large => Mend::Files,
            Why::Full | Why::Reputation | Why::Onward => Mend::Nothing,
        }
    }
}
/// Lo que se corrige en un correo que no ha llegado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mend {
    Address,
    Text,
    Files,
    /// Nada: basta con volver a enviarlo más tarde.
    Nothing,
}
/// Lo que ha pasado con un correo para uno de sus destinatarios.
#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Return {
    /// La dirección, tal como está entre los destinatarios.
    pub a: String,
    pub fate: Fate,
    pub why: Why,
    /// Cuándo se supo.
    pub at: i64,
    /// En un retraso, hasta cuándo lo seguirá intentando el servidor.
    #[serde(skip_serializing_if = "contacts::zero")]
    pub until: i64,
    /// Código del rechazo («5.1.1», «550»).
    #[serde(skip_serializing_if = "String::is_empty")]
    pub code: String,
    /// Lo que contestó el servidor, recortado. Lo escribe un desconocido.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub detail: String,
    /// Mensaje con el que se le ha vuelto a enviar; `NO_COPY` si no se sabe cuál es.
    #[serde(skip_serializing_if = "is_none")]
    pub again: u64,
}
/// Un envío que salió sin dejar aquí su copia.
pub const NO_COPY: u64 = u64::MAX;
impl Return {
    /// No le ha llegado y nadie lo ha arreglado todavía.
    pub fn open(&self) -> bool {
        self.fate == Fate::Bounced && self.again == 0
    }
    /// Todavía puede llegarle.
    pub fn late(&self) -> bool {
        self.fate == Fate::Delayed && self.until > Utc::now().timestamp()
    }
    /// Lo que se sabe de un destinatario cambia con cada aviso, pero un rebote es definitivo.
    /// Devuelve si hay algo nuevo que contar.
    pub fn merge(list: &mut Vec<Return>, new: Return) -> bool {
        let Some(old) = list.iter_mut().find(|r| r.a == new.a) else {
            // Que haya llegado solo es noticia si antes tardaba.
            let news = new.fate != Fate::Delivered;
            if news {
                list.push(new)
            }
            return news;
        };
        // Un aviso atrasado no desdice a otro posterior, salvo que sea el definitivo.
        if old.fate == Fate::Bounced || (new.fate != Fate::Bounced && new.at < old.at) {
            return false;
        }
        let news = old.fate != new.fate;
        *old = new;
        news
    }
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Att {
    /// Identificador del adjunto en el proveedor.
    pub pid: String,
    pub name: String,
    pub mime: String,
    pub size: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cid: String,
    pub inline: bool,
    /// Huella del contenido cuando ya está descargado en el servidor.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub sha: String,
    /// Motivo de la cuarentena, si el contenido real o el tipo lo aconsejan.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub risk: String,
    /// Antivirus: 0 sin analizar · 1 analizado sin amenazas · 2 amenaza detectada.
    pub scan: u8,
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Body {
    pub text: String,
    /// HTML original, tal como llegó. Se sanea cada vez que se muestra.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub html: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub atts: Vec<Att>,
    /// El proveedor entregó el contenido recortado por tamaño.
    pub cut: bool,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub reply_to: String,
    /// Notas internas de la conversación (no forman parte del correo).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Sync {
    /// Minutos entre sincronizaciones. 0 = manual.
    pub every: u16,
    pub paused: bool,
    /// Días que abarca la primera sincronización. 0 = todo el historial.
    pub window: u16,
    /// Posición en el proveedor (historyId de Gmail, último UID por carpeta en IMAP).
    pub cursor: String,
    /// La primera sincronización ha terminado.
    pub ready: bool,
    /// Límite del proveedor, también para los intentos manuales.
    pub quota_until: i64,
    pub last_ok: i64,
    pub last_try: i64,
    pub next: i64,
    pub error: String,
    pub fails: u8,
    /// Mensajes nuevos en la última sincronización correcta.
    pub fresh: u32,
    pub total: u64,
    /// La persona ha pedido que esta cuenta se sincronice sola según `every`. Sin esta
    /// marca, una frecuencia guardada antes de existir la opción no activa nada.
    pub auto: bool,
    /// Continuar en segundo plano la primera lectura ya iniciada.
    pub resume: bool,
    /// Mensajes por lote (0 = el valor del proveedor) y segundos entre lotes.
    pub lot: u16,
    pub gap: u16,
    /// Mensajes de la ventana según el proveedor y cuántos se han recibido. Solo se enseña
    /// un porcentaje si el proveedor garantiza el total (`exact`).
    pub target: u64,
    pub done: u64,
    pub exact: bool,
    /// Tope de mensajes de la primera lectura. 0 = sin tope.
    pub cap: u32,
    /// Motivo técnico breve del último fallo de conexión (dns, tls, timeout…).
    pub why: String,
    /// La primera lectura se dio por terminada antes de tiempo, a petición o por el tope.
    pub cut: bool,
    /// Cuándo rechazó el proveedor la credencial por última vez, si la cuenta está por reconectar.
    #[serde(skip_serializing_if = "contacts::zero")]
    pub down: i64,
}
#[derive(Default, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Caps {
    /// Marcar leído o destacado en el proveedor.
    pub flags: bool,
    /// Archivar y mover entre carpetas en el proveedor.
    pub moves: bool,
    /// Mover a la papelera del proveedor.
    pub trash: bool,
    pub spam: bool,
    pub archive: bool,
    /// Descargar el mensaje original (.eml).
    pub raw: bool,
    pub attachments: bool,
    pub html: bool,
    pub send_attachments: bool,
    /// El proveedor confirma el envío con un identificador.
    pub receipt: bool,
    /// Texto para el usuario cuando falta un permiso (p. ej. gmail.modify).
    pub note: String,
    pub scopes: Vec<String>,
    /// El buzón tiene carpetas propias entre las que se puede mover (IMAP).
    pub folders: bool,
    /// Recepción por POP3: solo la entrada, sin estados ni carpetas.
    pub pop3: bool,
    /// `false` si la cuenta solo recibe. Los operarios que no lo dicen, envían.
    pub send: Option<bool>,
}
impl Caps {
    pub fn sends(&self) -> bool {
        self.send != Some(false)
    }
}
choices! {
    /// Función de una carpeta, con el nombre que le dan los operarios. En el CRM es un número
    /// (`INBOX`, `SENT`…); el papel solo viaja en las conversaciones con ellos.
    pub enum Role {
        Inbox = "inbox",
        Sent = "sent",
        Drafts = "drafts",
        Archive = "archive",
        Spam = "spam",
        Trash = "trash",
        /// Carpeta propia del buzón, sin función conocida.
        Own = "folder",
    }
}
impl Role {
    /// Número con el que se guarda. Lo que no se reconoce entra en la bandeja.
    pub fn code(self) -> u8 {
        match self {
            Role::Sent => SENT,
            Role::Drafts => DRAFTS,
            Role::Archive => ARCHIVE,
            Role::Spam => SPAM,
            Role::Trash => TRASH,
            Role::Own => OTHER,
            Role::Inbox | Role::Unknown => INBOX,
        }
    }
    pub fn of(code: u8) -> Role {
        match code {
            SENT => Role::Sent,
            DRAFTS => Role::Drafts,
            ARCHIVE => Role::Archive,
            SPAM => Role::Spam,
            TRASH => Role::Trash,
            OTHER => Role::Own,
            _ => Role::Inbox,
        }
    }
    /// Adónde se pide al proveedor que mueva un mensaje que aquí queda en esa carpeta.
    pub fn destination(code: u8) -> Role {
        match Role::of(code) {
            to @ (Role::Archive | Role::Trash | Role::Spam) => to,
            _ => Role::Inbox,
        }
    }
    /// Lo que hay dentro lo ha escrito alguien de la casa.
    pub fn outbound(self) -> bool {
        matches!(self, Role::Sent | Role::Drafts)
    }
}
/// Carpeta real de un buzón, tal como la presenta el operario.
#[derive(Default, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Folder {
    pub path: String,
    pub name: String,
    /// Un `Role`, o vacío en las carpetas propias del buzón. Se guarda como lo da el operario.
    pub role: String,
    pub count: u64,
}
impl Folder {
    /// Número con el que se guarda en un mensaje la carpeta en la que está.
    pub fn code(&self) -> u8 {
        if self.role.is_empty() {
            OTHER
        } else {
            Role::parse(&self.role).code()
        }
    }
}
states! {
    /// Situación de una cuenta de correo.
    pub enum AccountState {
        Ok = "ok",
        /// Falló la última sincronización; se reintenta sola.
        Failing = "error",
        /// El proveedor ha rechazado la credencial.
        Reconnect = "reconectar",
        /// Retirada: ni recibe ni envía.
        Off = "desconectada",
        /// Se están borrando del CRM los mensajes que había descargado.
        Wiping = "borrando",
    }
}
states! {
    /// Operario que atiende una cuenta.
    pub enum Operator {
        Gmail = "gmail",
        /// IMAP, POP3 y SMTP, con contraseña o con OAuth.
        Imap = "imap",
    }
}
states! {
    /// Protocolo de recepción de una cuenta, cuando no es el normal de su operario.
    pub enum Proto {
        Usual = "",
        Pop3 = "pop3",
    }
}
states! {
    /// Cuándo se guardan en el CRM los adjuntos de una cuenta.
    pub enum Download {
        OnOpen = "",
        Auto = "auto",
        Never = "no",
    }
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Account {
    pub id: u64,
    pub address: String,
    pub name: String,
    pub provider: Operator,
    /// Proveedor que ve la persona cuando el operario es `imap`: outlook, icloud, zoho…
    pub brand: String,
    pub proto: Proto,
    /// Color identificativo (#rrggbb). Vacío = el que sale de la dirección.
    pub color: String,
    /// Direcciones alternativas desde las que puede escribir (autorizadas en el proveedor).
    pub aliases: Vec<String>,
    /// Carpetas del buzón y cuáles se sincronizan (vacío = todas).
    pub known: Vec<Folder>,
    pub folders: Vec<String>,
    pub files: Download,
    /// Último mensaje revisado por la descarga automática de adjuntos.
    pub files_mark: u64,
    /// Cuenta retirada cuyo correo ya descargado se sigue consultando.
    pub archive: bool,
    /// Buzón personal: privado de su titular salvo delegación expresa.
    pub personal: bool,
    pub owner: String,
    /// Buzón compartido abierto a todas las personas con permiso de bandeja.
    pub everyone: bool,
    /// Personas autorizadas (en un buzón personal, delegados).
    pub users: Vec<String>,
    pub groups: Vec<u64>,
    pub signature: String,
    pub sync: Sync,
    pub state: AccountState,
    pub caps: Caps,
    /// La IA puede leer el correo de esta cuenta.
    pub ai: bool,
    /// Desde cuándo revisa la IA lo que llega (`review`). 0 = no lo hace.
    pub review: i64,
    pub created: i64,
}
impl Account {
    pub fn active(&self) -> bool {
        match self.state {
            AccountState::Off | AccountState::Wiping => false,
            AccountState::Ok
            | AccountState::Failing
            | AccountState::Reconnect
            | AccountState::Other(_) => true,
        }
    }
    /// Su correo aparece en la bandeja: está en uso o se retiró conservándolo.
    pub fn readable(&self) -> bool {
        self.active() || (self.archive && self.state == AccountState::Off)
    }
    /// Nombre legible de una carpeta propia del buzón; sin él, su ruta.
    pub fn dir_name<'a>(&'a self, path: &'a str) -> &'a str {
        self.known
            .iter()
            .find(|f| f.path == path && !f.name.is_empty())
            .map_or(path, |f| f.name.as_str())
    }
    /// Es una cuenta de Google, entre con su conector o con una contraseña de aplicación.
    pub fn google(&self) -> bool {
        self.provider == Operator::Gmail || matches!(self.brand.as_str(), "gmail" | "workspace")
    }
    /// Clave de marca para su logotipo y su nombre.
    pub fn mark(&self) -> &str {
        match self.provider {
            Operator::Imap if !self.brand.is_empty() => &self.brand,
            p => p.text(),
        }
    }
    /// Alguien puede leerlo: tiene titular, está abierto al equipo o tiene personas o grupos.
    /// Un buzón recién detectado no lo cumple y no se sincroniza hasta que se decida.
    pub fn assigned(&self) -> bool {
        if self.personal {
            !self.owner.is_empty()
        } else {
            self.everyone || !self.users.is_empty() || !self.groups.is_empty()
        }
    }
}

states! {
    /// Estado de un correo de la bandeja de salida. Decide si sale o no: solo sale el que está
    /// programado, y solo una vez (`Store::move_out`).
    pub enum OutState {
        Draft = "borrador",
        /// A la espera de su hora, o del margen para deshacer.
        Scheduled = "programado",
        Sending = "enviando",
        Sent = "enviado",
        /// No se sabe si llegó a salir: lo decide una persona.
        Unsure = "comprobar",
        /// Consta que no salió.
        Failed = "fallido",
        /// Apartado para que no salga solo: viene de una copia o de una cuenta retirada.
        Held = "retenido",
        Cancelled = "cancelado",
    }
}
impl OutState {
    /// Los que vuelven al redactor: se pueden cambiar, enviar y descartar.
    pub const EDITABLE: [OutState; 4] = [
        OutState::Draft,
        OutState::Failed,
        OutState::Held,
        OutState::Cancelled,
    ];
    pub fn editable(self) -> bool {
        Self::EDITABLE.contains(&self)
    }
}
states! {
    /// Relación de un correo que se escribe con el mensaje del que parte.
    pub enum Answer {
        /// Correo nuevo, sin mensaje de partida.
        New = "",
        Reply = "respuesta",
        All = "todos",
        Forward = "reenvio",
    }
}
/// Mensaje en la bandeja de salida: borrador, programado, enviándose o resuelto.
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Out {
    pub id: u64,
    pub account: u64,
    pub author: String,
    pub to: Vec<Addr>,
    pub cc: Vec<Addr>,
    pub bcc: Vec<Addr>,
    pub subject: String,
    pub html: String,
    pub text: String,
    pub atts: Vec<Att>,
    /// Mensaje al que responde o que reenvía.
    pub origin: u64,
    pub kind: Answer,
    pub contact: Option<u64>,
    pub state: OutState,
    pub due: i64,
    pub created: i64,
    pub updated: i64,
    pub error: String,
    /// Identificador que devolvió el proveedor al aceptar el envío.
    pub receipt: String,
    /// Message-ID con el que sale (lo fija el CRM cuando el proveedor lo permite).
    pub mid: String,
    /// La persona eligió día y hora (frente al margen para deshacer).
    pub planned: bool,
    /// Desde cuándo se vuelve a intentar porque no hay conexión con el servidor. 0, si no hace falta.
    #[serde(skip_serializing_if = "is_never")]
    pub stalled: i64,
    /// Mensaje del almacén que recoge el envío ya hecho.
    pub sent: u64,
    /// Ficha de un solo uso del formulario que lo creó: una recarga o un doble clic del
    /// mismo formulario vuelve a este correo en lugar de crear otro.
    pub token: String,
    /// Alias desde el que sale; vacío = la dirección de la cuenta.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub alias: String,
    /// Veces que una persona ha decidido reenviarlo tras un resultado dudoso. Cada vuelta
    /// usa una clave de envío nueva; dentro de una vuelta la clave no cambia nunca.
    pub round: u32,
    /// Destinatarios que el servidor ha rechazado al enviarlo: por ellos no ha salido.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub returns: Vec<Return>,
    /// Lo escrito en Para, CC y CCO cuando algo de ello no es una dirección: así no se pierde.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub typed: Vec<String>,
    /// Enviado que rebotó y que este vuelve a enviar. 0 en los demás.
    #[serde(skip_serializing_if = "is_none")]
    pub again: u64,
    /// De los que no recibieron aquel, a quiénes les llega con este, con su dirección de entonces.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub instead: Vec<String>,
    /// Presupuesto de la ficha (`contact`) que lleva este correo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<Carried>,
    /// Propuesta de la IA, en esa misma ficha, a la que da salida. 0 si no hay o ya está resuelta.
    #[serde(skip_serializing_if = "is_none")]
    pub proposal: u64,
    /// La persona del equipo a la que invita, si es una invitación. 0 en los demás.
    #[serde(skip_serializing_if = "is_none")]
    pub invites: u64,
}
/// El presupuesto que lleva un correo. Todo lo que hay que recordar está aquí: en el presupuesto no se
/// apunta nada, porque la huella de su contrato lo cubre entero.
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Carried {
    /// Su sitio en la ficha.
    pub index: usize,
    pub number: String,
    /// Cómo estaba el presupuesto cuando se escribió el correo.
    pub seen: String,
    /// Huella de su PDF, que está entre los adjuntos. Se hace al enviar: un borrador no lo tiene.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub file: String,
    /// Este correo es el que lo marcó como «Enviado».
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub marks: bool,
}

states! {
    /// Cambio que falta aplicar en el proveedor.
    pub enum Pending {
        Read = "leido",
        Unread = "noleido",
        Star = "destacar",
        Unstar = "nodestacar",
        /// A la carpeta de `Op::target`.
        Move = "mover",
    }
}
/// Operación pendiente de aplicar en el proveedor.
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Op {
    pub id: u64,
    pub account: u64,
    pub msg: u64,
    pub what: Pending,
    pub target: u8,
    pub tries: u8,
    pub after: i64,
    pub error: String,
}
