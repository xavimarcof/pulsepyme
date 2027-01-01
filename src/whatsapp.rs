//! WhatsApp de la empresa, por la conexión oficial de Meta (WhatsApp Business Platform).
//!
//! Lo que escribe un cliente llega firmado a una dirección del CRM (`inbox`) y se guarda en su conversación;
//! lo que se le contesta sale por un proceso aparte (`wire`), que tiene red y no ve la base.
//!
//! Meta solo deja escribir lo que se quiera durante las 24 horas que siguen al último mensaje del cliente.
//! Pasadas, hay que empezar con una plantilla que ella haya aprobado (`templates`).
//!
//! Una conversación es de quien lleva la ficha de ese contacto. Las de un teléfono que no está en el CRM las
//! ve solo quien alcanza las de toda la empresa, hasta que alguien dice de quién es.
use super::*;
use crate::states::{choices, states};
use crate::vault::Vault;
use contacts::Refusal;
use perms::{A, M};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Mutex, OnceLock},
};

mod inbox;
mod pages;
mod setup;
mod store;
mod templates;
mod wire;
pub use pages::{
    FILE_LIMIT, HERE, HOOK_LIMIT, SETUP, act, act_all, attach, card, change, file, hook, knock,
    list, page, setup_page,
};
pub use setup::{going, state_line};
pub use store::{
    FILES, INDEX, MESSAGES, STATE, THREADS, erase, lines as backup, restore, size, stale, talks,
};
pub use wire::worker;
use wire::{Answer, Order, UNKNOWN, UNREACHED, Way};

/// Lo que dura la conversación abierta desde el último mensaje del cliente.
const WINDOW: i64 = 24 * 3600;
/// Cuántas letras caben en un mensaje, y en lo que se pone con un archivo.
const LONG: usize = 4096;
const CAPTION: usize = 1024;
/// Un envío que lleva así más de esto se quedó a medias: el CRM se paró mientras salía.
const STUCK: i64 = 120;
/// Lo que falta por bajar, en `STATE`.
const LATE: &str = "bajar";
/// Lo que Meta guarda un archivo recibido.
const KEPT: i64 = 7 * 86400;
/// Lo que se espera tras cada fallo seguido al bajar un archivo, en segundos. Después, siempre lo último.
const WAITS: [i64; 5] = [60, 300, 1800, 7200, 21600];

// ── La conexión ──

/// Lo que hace falta para hablar con Meta. Vive cifrado en su archivo.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Keys {
    /// El identificador del número y el de la cuenta de WhatsApp. El de la aplicación no hace falta.
    phone: String,
    waba: String,
    token: String,
    /// Con lo que firma Meta lo que manda.
    secret: String,
    /// Lo que repite Meta al apuntar la dirección de los avisos, para saber que es la nuestra.
    verify: String,
    /// El número y el nombre, como los ve el cliente.
    number: String,
    name: String,
}
static VAULT: OnceLock<Vault<Keys>> = OnceLock::new();
/// Abre las claves al arrancar.
pub fn init() {
    if let Some(v) = Vault::at_start("whatsapp.enc") {
        let _ = VAULT.set(v);
    }
}
fn keys() -> Keys {
    VAULT.get().map(Vault::read).unwrap_or_default()
}
/// ¿Está conectado?
pub fn on() -> bool {
    !keys().phone.is_empty()
}
/// ¿Se enseña en el menú? También si se desconectó: lo hablado sigue ahí.
pub fn used(db: &Database) -> bool {
    on() || store::threads(db).is_ok_and(|l| !l.is_empty())
}

// ── Lo que se guarda ──

states! {
    enum Kind {
        Text = "texto",
        Image = "imagen",
        Audio = "audio",
        Video = "video",
        Document = "documento",
        Sticker = "pegatina",
        Place = "lugar",
        Person = "contacto",
        Template = "plantilla",
        /// Algo que Meta no deja ver desde fuera de su aplicación.
        Hidden = "sin_ver",
        /// Lo dice WhatsApp, no la persona: que ha cambiado de número.
        Notice = "aviso",
    }
}
states! {
    enum Trip {
        Received = "recibido",
        Sending = "enviando",
        Sent = "enviado",
        Delivered = "entregado",
        Read = "leido",
        Failed = "fallido",
        /// Salió, y no se sabe qué pasó.
        Unsure = "dudoso",
    }
}
impl Trip {
    /// Un aviso atrasado no devuelve un mensaje a un estado anterior.
    fn step(self) -> u8 {
        match self {
            Trip::Sending | Trip::Unsure | Trip::Failed => 0,
            Trip::Sent => 1,
            Trip::Delivered => 2,
            Trip::Read => 3,
            Trip::Received | Trip::Other(_) => 9,
        }
    }
}
/// Una conversación: una persona y lo que se ha hablado con ella.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Thread {
    id: u64,
    /// Su teléfono, con prefijo y solo cifras. Puede faltar: hay quien no lo enseña.
    wa: String,
    /// El identificador que le da Meta para esta empresa.
    user: String,
    /// Como se llama en WhatsApp.
    name: String,
    /// Su ficha. Cero, si no se sabe de quién es.
    card: u64,
    /// El número del último mensaje.
    seq: u64,
    /// Cuándo fue, y cuándo escribió la persona por última vez.
    last: i64,
    heard: i64,
    unread: u32,
    hint: String,
    /// El último lo ha escrito la empresa.
    ours: bool,
    /// El último de la persona que no se le ha marcado como leído.
    pending: String,
}
impl Thread {
    /// ¿Se le puede escribir lo que se quiera?
    fn open(&self, now: i64) -> bool {
        now < self.heard + WINDOW
    }
    fn number(&self) -> String {
        spell(&self.wa)
    }
    fn title(&self) -> String {
        [&self.name, &self.number(), &"Sin nombre".to_owned()]
            .into_iter()
            .find(|t| !t.is_empty())
            .cloned()
            .unwrap_or_default()
    }
    /// Apunta que el mensaje `seq` es el último.
    fn follow(&mut self, m: &Message) {
        self.last = self.last.max(m.at);
        self.hint = m.summary();
        self.ours = m.out;
    }
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Media {
    /// Con lo que se le pide a Meta. Vacío, cuando ya está aquí o no va a llegar.
    id: String,
    mime: String,
    name: String,
    size: u64,
    /// Por qué no está.
    lost: String,
}
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Message {
    /// El que le da Meta.
    id: String,
    at: i64,
    /// Lo escribe la empresa, y quién.
    out: bool,
    by: String,
    kind: Kind,
    text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<Media>,
    /// A cuál contesta.
    quote: String,
    state: Trip,
    /// Por qué no ha llegado.
    why: String,
    reaction: String,
    /// De una plantilla: lo que se le mandó a Meta, para repetirlo.
    body: Value,
    /// Uno por formulario: pulsar dos veces no manda dos.
    key: String,
}
impl Message {
    fn waits(&self) -> bool {
        !self.out && self.file.as_ref().is_some_and(|f| !f.id.is_empty())
    }
    /// En una línea, para la lista.
    fn summary(&self) -> String {
        let what = match self.kind {
            Kind::Image => "Foto",
            Kind::Audio => "Audio",
            Kind::Video => "Vídeo",
            Kind::Document => "Documento",
            Kind::Sticker => "Pegatina",
            Kind::Place => "Ubicación",
            Kind::Person => "Contacto",
            _ => "",
        };
        let text = tidy(&self.text);
        let text: String = text.chars().take(120).collect();
        match (what, text.as_str()) {
            ("", _) => text,
            (_, "") => what.into(),
            _ => format!("{what} · {text}"),
        }
    }
    /// Cómo va ahora mismo.
    fn now(&self, now: i64) -> Trip {
        match self.state {
            Trip::Sending if self.at + STUCK < now => Trip::Unsure,
            s => s,
        }
    }
}
/// Un archivo que falta por bajar.
#[derive(Clone, Default, Serialize, Deserialize)]
struct Late {
    thread: u64,
    seq: u64,
    fails: usize,
    next: i64,
}
impl Late {
    fn new(thread: u64, seq: u64) -> Self {
        Late {
            thread,
            seq,
            ..Default::default()
        }
    }
}
fn tidy(text: &str) -> String {
    let clean: String = (text.chars())
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}
/// Un teléfono como se lee: «+34 600 111 222».
fn spell(wa: &str) -> String {
    if wa.is_empty() {
        return String::new();
    }
    match wa.strip_prefix("34").filter(|r| r.len() == 9) {
        Some(r) => format!("+34 {} {} {}", &r[..3], &r[3..6], &r[6..]),
        None => format!("+{wa}"),
    }
}
/// Las cifras de un teléfono con su prefijo. Sin él, solo se entiende uno de España.
fn dial(text: &str) -> Option<String> {
    let first = text.split(['/', ',', ';', '|']).next()?;
    let digits: String = first.chars().filter(char::is_ascii_digit).collect();
    let abroad = first.trim_start().trim_start_matches('(').starts_with('+');
    let whole = match digits.strip_prefix("00") {
        Some(rest) if !abroad => rest.to_owned(),
        _ if abroad => digits,
        _ if digits.len() == 9 && digits.starts_with(['6', '7', '8', '9']) => format!("34{digits}"),
        _ if digits.len() == 11 && digits.starts_with("34") => digits,
        _ => return None,
    };
    (8..=15).contains(&whole.len()).then_some(whole)
}

// ── Quién puede ──

/// ¿Llega el permiso a esta conversación? `c`: su ficha, si la tiene.
fn may(a: A, c: Option<&Contact>) -> bool {
    !(team::preview() && a != A::Ver)
        && match c {
            Some(c) => team::on(M::Whatsapp, a, c),
            None => team::scope(M::Whatsapp, a) == perms::ALL,
        }
}
/// Por qué no se hace.
#[derive(Debug)]
pub enum Halt {
    /// No existe, o quien pregunta no la alcanza.
    Missing,
    Denied,
    /// Se explica con estas palabras. Delante, el campo.
    No(&'static str, String),
    Broken,
}
impl From<String> for Halt {
    fn from(_: String) -> Self {
        Halt::Broken
    }
}
impl From<Refusal> for Halt {
    fn from(why: Refusal) -> Self {
        match why {
            Refusal::Missing => Halt::Missing,
            Refusal::Broken => Halt::Broken,
        }
    }
}
fn no<T>(field: &'static str, why: impl Into<String>) -> Result<T, Halt> {
    Err(Halt::No(field, why.into()))
}
/// Una conversación que la persona alcanza, con su ficha.
fn open(db: &Database, id: u64) -> Result<(Thread, Option<Contact>), Halt> {
    let t = store::thread(db, id)?.ok_or(Halt::Missing)?;
    let c = match t.card {
        0 => None,
        card => Some(contacts::find_on(db, card, M::Whatsapp, A::Ver)?),
    };
    if may(A::Ver, c.as_ref()) {
        Ok((t, c))
    } else {
        Err(Halt::Missing)
    }
}
/// Una conversación en la lista, con el nombre de su ficha.
struct Entry {
    t: Thread,
    who: String,
    company: String,
}
/// Las que la persona ve, de la más reciente a la más antigua.
fn entries(db: &Database, pick: impl Fn(&Thread) -> bool) -> Res<Vec<Entry>> {
    if !team::can(M::Whatsapp, A::Ver) {
        return Ok(vec![]);
    }
    let threads = store::threads(db)?;
    let list: Vec<&Thread> = threads.iter().filter(|t| t.seq > 0 && pick(t)).collect();
    if list.is_empty() {
        return Ok(vec![]);
    }
    let rows: BTreeMap<u64, _> = (directory::visible(db)?.into_iter())
        .map(|r| (r.id, r))
        .collect();
    let mut out: Vec<Entry> = (list.into_iter())
        .filter_map(|t| {
            let (who, company) = match rows.get(&t.card) {
                Some(r) if team::reach(M::Whatsapp, A::Ver, &r.assigned, &r.shared) => {
                    (r.name.clone(), r.company.clone())
                }
                None if t.card == 0 && may(A::Ver, None) => (t.title(), String::new()),
                _ => return None,
            };
            Some(Entry {
                t: t.clone(),
                who,
                company,
            })
        })
        .collect();
    out.sort_by_key(|e| std::cmp::Reverse((e.t.last, e.t.id)));
    Ok(out)
}
/// Cuántas conversaciones tienen algo sin leer, para el menú.
pub fn unread(db: &Database) -> usize {
    entries(db, |t| t.unread > 0).map_or(0, |l| l.len())
}
/// Cuántos mensajes se han cruzado con una ficha, para decirlo antes de borrarla.
pub fn spoken(db: &Database, card: u64) -> Res<usize> {
    let list = store::threads(db)?;
    let own = list.iter().filter(|t| t.card == card);
    Ok(own.map(|t| t.seq as usize).sum())
}
/// Lo que hay que avisar en el móvil: una clave por cada mensaje que ha llegado y no se ha leído.
pub fn news(db: &Database) -> Res<Vec<String>> {
    let list = entries(db, |t| t.unread > 0)?;
    Ok((list.iter())
        .map(|e| format!("{}-{}", e.t.id, e.t.heard))
        .collect())
}
fn note(tx: &redb::WriteTransaction, t: &Thread, what: &str) -> Res<()> {
    let who = match t.card {
        0 => format!("Conversación {}", t.id),
        card => format!("Ficha {card}"),
    };
    let draft = org::Draft::new(org::Action::Whatsapp, who).change("", what);
    org::note(tx, &team::login(), org::Origin::Interface, draft)
}

// ── La conversación ──

/// Ya se ha visto lo que había sin leer.
fn seen(db: &Database, t: &Thread) -> Res<()> {
    if t.unread == 0 || team::preview() {
        return Ok(());
    }
    store::change(db, |d| {
        if let Some(mut now) = d.thread(t.id)?
            && now.seq == t.seq
        {
            now.unread = 0;
            d.put(&now)?
        }
        Ok(())
    })
}
fn unsee(db: &Database, id: u64) -> Result<(), Halt> {
    open(db, id)?;
    store::change(db, |d| {
        let mut t = d.thread(id)?.ok_or(Halt::Missing)?;
        t.unread = t.unread.max(1);
        Ok(d.put(&t)?)
    })
}
/// Los números de una ficha a los que se puede escribir.
fn numbers(c: &Contact) -> Vec<String> {
    let phones = [&c.phone, &c.profile.phone2];
    phones.iter().filter_map(|p| dial(p)).collect()
}
/// La conversación con una ficha, para escribirle. Si no la hay, se empieza una vacía. `now`: con el número que
/// tiene hoy, aunque ya se hablara con ella en otro.
fn begin(db: &Database, card: u64, now: bool) -> Result<u64, Halt> {
    let c = contacts::find_on(db, card, M::Whatsapp, A::Enviar)?;
    if !may(A::Enviar, Some(&c)) {
        return Err(Halt::Denied);
    }
    // La última que haya con ella. En un número que ya no es el suyo, solo si desde él ha contestado.
    let own = store::threads(db)?;
    let own = own.iter().filter(|t| t.card == card);
    let phones = [&c.phone, &c.profile.phone2];
    let numbers = numbers(&c);
    let own =
        own.filter(|t| numbers.is_empty() || numbers.contains(&t.wa) || (!now && t.heard > 0));
    if let Some(t) = own.max_by_key(|t| (numbers.contains(&t.wa), t.last)) {
        return Ok(t.id);
    }
    if phones.iter().all(|p| p.trim().is_empty()) {
        return no(
            "",
            "Esta ficha no tiene teléfono. Ponlo primero en sus datos",
        );
    }
    let Some(wa) = numbers.into_iter().next() else {
        return no(
            "",
            "El teléfono de esta ficha no lleva prefijo. Escríbelo entero, como +34 600 111 222",
        );
    };
    store::change(db, |d| {
        if let Some((id, _)) = d.at(&format!("wa:{wa}"))?
            && let Some(mut t) = d.thread(id)?
        {
            if t.card != 0 {
                return no(
                    "",
                    "Con ese teléfono ya se habla desde la ficha de otro contacto",
                );
            }
            t.card = card;
            d.put(&t)?;
            return Ok(id);
        }
        let t = Thread {
            wa,
            card,
            ..d.begin()?
        };
        d.put(&t)?;
        Ok(t.id)
    })
}
/// Dice de quién es una conversación, o que no es de quien ponía.
fn link(db: &Database, id: u64, card: u64) -> Result<(), Halt> {
    let (_, c) = open(db, id)?;
    if !may(A::Enviar, c.as_ref()) {
        return Err(Halt::Denied);
    }
    if card > 0 {
        contacts::find_on(db, card, M::Whatsapp, A::Enviar)?;
    }
    store::change(db, |d| {
        let mut t = d.thread(id)?.ok_or(Halt::Missing)?;
        t.card = card;
        d.put(&t)?;
        let what = match card {
            0 => "La conversación deja de estar en su ficha".to_owned(),
            _ => format!("La conversación {id} es de esta ficha"),
        };
        Ok(note(d.tx, &t, &what)?)
    })
}
/// Hace una ficha con quien ha escrito.
fn enroll(db: &Database, id: u64, name: &str) -> Result<(), Halt> {
    let (t, c) = open(db, id)?;
    if c.is_some() {
        return Ok(());
    }
    let name = tidy(name);
    if name.is_empty() {
        return no("name", "Escribe su nombre");
    }
    let new = Action {
        op: Op::Create,
        name,
        phone: t.number(),
        via: " · Desde WhatsApp",
        ..Default::default()
    };
    let card = cards::change(db, new).map_err(|e| Halt::No("name", e))?;
    link(db, id, card)
}
fn remove(db: &Database, id: u64) -> Result<(), Halt> {
    let (t, c) = open(db, id)?;
    if !may(A::Eliminar, c.as_ref()) {
        return Err(Halt::Denied);
    }
    store::change(db, |d| {
        d.drop(id)?;
        Ok(note(d.tx, &t, "Conversación borrada")?)
    })
}

// ── Escribir ──

/// Lo que se quiere mandar.
enum Say {
    Text(String),
    File {
        name: String,
        bytes: Vec<u8>,
        caption: String,
    },
    Template {
        mark: String,
        holes: Vec<String>,
    },
}
/// De qué clase es un archivo que se manda, por su extensión: lo que admite Meta y nada más.
fn admitted(name: &str) -> Option<(Kind, &'static str, usize)> {
    let big = wire::LARGEST;
    Some(match mail::files::ext(name).as_str() {
        "jpg" | "jpeg" => (Kind::Image, "image/jpeg", 5 << 20),
        "png" => (Kind::Image, "image/png", 5 << 20),
        "mp3" => (Kind::Audio, "audio/mpeg", big),
        "m4a" => (Kind::Audio, "audio/mp4", big),
        "aac" => (Kind::Audio, "audio/aac", big),
        "amr" => (Kind::Audio, "audio/amr", big),
        "ogg" | "opus" => (Kind::Audio, "audio/ogg", big),
        "mp4" => (Kind::Video, "video/mp4", big),
        "3gp" => (Kind::Video, "video/3gpp", big),
        "pdf" => (Kind::Document, "application/pdf", big),
        "txt" => (Kind::Document, "text/plain", big),
        "doc" => (Kind::Document, "application/msword", big),
        "xls" => (Kind::Document, "application/vnd.ms-excel", big),
        "ppt" => (Kind::Document, "application/vnd.ms-powerpoint", big),
        "docx" => (
            Kind::Document,
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            big,
        ),
        "xlsx" => (
            Kind::Document,
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            big,
        ),
        "pptx" => (
            Kind::Document,
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            big,
        ),
        _ => return None,
    })
}
/// Prepara el mensaje y comprueba que se puede mandar.
fn draft(
    db: &Database,
    t: &Thread,
    c: Option<&Contact>,
    say: Say,
) -> Result<(Message, Vec<u8>), Halt> {
    let now = org::now();
    let mut m = Message {
        at: now,
        out: true,
        by: team::login(),
        state: Trip::Sending,
        ..Default::default()
    };
    let shut = || {
        no(
            "text",
            "Han pasado más de 24 horas desde su último mensaje. Para volver a escribirle hay que empezar con una plantilla",
        )
    };
    let mut file = vec![];
    match say {
        Say::Text(text) => {
            let text = text.replace("\r\n", "\n").trim().to_owned();
            if text.is_empty() {
                return no("text", "Escribe el mensaje");
            }
            if text.chars().count() > LONG {
                return no("text", "El mensaje es demasiado largo: caben 4096 letras");
            }
            if !t.open(now) {
                return shut();
            }
            m.kind = Kind::Text;
            m.text = text
        }
        Say::File {
            name,
            bytes,
            caption,
        } => {
            if !t.open(now) {
                return shut();
            }
            let name = mail::files::safe_name(&name);
            let Some((kind, mime, most)) = admitted(&name) else {
                return no(
                    "",
                    "WhatsApp no admite ese archivo. Valen fotos JPG y PNG, PDF, Word, Excel, PowerPoint, texto, audio y vídeo MP4",
                );
            };
            if bytes.is_empty() {
                return no("", "El archivo está vacío");
            }
            if bytes.len() > most {
                let most = most >> 20;
                return no("", format!("El archivo pesa demasiado: caben {most} MB"));
            }
            let risk = mail::files::inspect(&name, &bytes).risk;
            if !risk.is_empty() {
                return no("", risk);
            }
            let caption = caption.trim().to_owned();
            if caption.chars().count() > CAPTION {
                return no(
                    "",
                    "El texto es demasiado largo: con un archivo caben 1024 letras",
                );
            }
            if kind == Kind::Audio && !caption.is_empty() {
                return no("", "Un audio va sin texto. Mándalo aparte");
            }
            m.kind = kind;
            m.text = caption;
            m.file = Some(Media {
                mime: mime.into(),
                name,
                size: bytes.len() as u64,
                ..Default::default()
            });
            file = bytes
        }
        Say::Template { mark, holes } => {
            let (text, body) = templates::fill(db, &mark, &holes, c)?;
            m.kind = Kind::Template;
            m.text = text;
            m.body = body
        }
    }
    Ok((m, file))
}
/// Manda un mensaje. `key` es una por formulario: si ya se usó, no se manda otra vez.
async fn send(db: &Db, id: u64, key: &str, say: Say) -> Result<(), Halt> {
    let (t, c) = open(db, id)?;
    if !may(A::Enviar, c.as_ref()) {
        return Err(Halt::Denied);
    }
    if !on() {
        return no("", "WhatsApp no está conectado");
    }
    let (mut m, bytes) = draft(db, &t, c.as_ref(), say)?;
    m.key = key.chars().take(40).collect();
    let mark = format!("k:{}", m.key);
    let seq = store::change(db, |d| {
        if !m.key.is_empty() && d.at(&mark)?.is_some() {
            return Ok::<_, Halt>(None);
        }
        let mut t = d.thread(id)?.ok_or(Halt::Missing)?;
        t.seq += 1;
        t.follow(&m);
        d.put(&t)?;
        d.say(id, t.seq, &m)?;
        if !bytes.is_empty() {
            d.keep(id, t.seq, &bytes)?
        }
        let what = match m.kind {
            Kind::Template => "Mensaje enviado con una plantilla",
            Kind::Text => "Mensaje enviado",
            _ => "Archivo enviado",
        };
        note(d.tx, &t, what)?;
        Ok(Some(t.seq))
    })?;
    match seq {
        Some(seq) => Ok(apart(db, id, seq, bytes).await?),
        None => Ok(()),
    }
}
/// Repite uno que no llegó a salir.
async fn again(db: &Db, id: u64, seq: u64) -> Result<(), Halt> {
    let (t, c) = open(db, id)?;
    if !may(A::Enviar, c.as_ref()) {
        return Err(Halt::Denied);
    }
    if !on() {
        return no("", "WhatsApp no está conectado");
    }
    let now = org::now();
    let bytes = store::change(db, |d| {
        let mut m = d.message(id, seq)?.ok_or(Halt::Missing)?;
        if !m.out || m.state != Trip::Failed {
            return Ok(None);
        }
        if m.kind != Kind::Template && !t.open(now) {
            return no(
                "",
                "Han pasado más de 24 horas desde su último mensaje. Para volver a escribirle hay que empezar con una plantilla",
            );
        }
        (m.state, m.at) = (Trip::Sending, now);
        m.id.clear();
        m.why.clear();
        d.say(id, seq, &m)?;
        Ok(Some(m.file.is_some()))
    })?;
    let bytes = match bytes {
        None => return Ok(()),
        Some(true) => store::file(db, id, seq)?.unwrap_or_default(),
        Some(false) => vec![],
    };
    Ok(apart(db, id, seq, bytes).await?)
}
/// Lo manda por su cuenta: si el navegador se va a mitad, el mensaje ya ha salido y hay que apuntarlo igual.
async fn apart(db: &Db, id: u64, seq: u64, bytes: Vec<u8>) -> Res<()> {
    let db = db.clone();
    tokio::spawn(async move { post(&db, id, seq, bytes).await })
        .await
        .map_err(err)?
}
/// Se lo da a Meta y apunta cómo ha ido.
async fn post(db: &Db, id: u64, seq: u64, bytes: Vec<u8>) -> Res<()> {
    let keys = keys();
    let (Some(t), Some(m)) = (store::thread(db, id)?, store::message(db, id, seq)?) else {
        return Ok(());
    };
    let mut body = json!({"messaging_product": "whatsapp", "recipient_type": "individual"});
    if t.wa.is_empty() {
        body["recipient"] = t.user.clone().into()
    } else {
        body["to"] = format!("+{}", t.wa).into()
    }
    let order = |way, path: String, body| Order {
        way,
        token: keys.token.clone(),
        path,
        body,
        ..Default::default()
    };
    match (&m.file, m.kind) {
        (Some(f), kind) => {
            let up = Order {
                name: f.name.clone(),
                mime: f.mime.clone(),
                ..order(Way::Upload, format!("{}/media", keys.phone), Value::Null)
            };
            let up = wire::call(&up, &bytes).await;
            let Some(media) = up.body["id"].as_str().filter(|_| up.good()) else {
                // El mensaje ni se ha intentado: aquí no hay duda.
                return settle(db, &t, seq, &up, true);
            };
            let what = match kind {
                Kind::Image => "image",
                Kind::Audio => "audio",
                Kind::Video => "video",
                _ => "document",
            };
            body["type"] = what.into();
            body[what] = json!({"id": media});
            if !m.text.is_empty() {
                body[what]["caption"] = m.text.clone().into()
            }
            if what == "document" {
                body[what]["filename"] = f.name.clone().into()
            }
        }
        (None, Kind::Template) => {
            body["type"] = "template".into();
            body["template"] = m.body.clone()
        }
        (None, _) => {
            body["type"] = "text".into();
            body["text"] = json!({"body": m.text, "preview_url": m.text.contains("https://")})
        }
    }
    let path = format!("{}/messages", keys.phone);
    let answer = wire::call(&order(Way::Post, path.clone(), body), &[]).await;
    settle(db, &t, seq, &answer, false)?;
    // Quien contesta ha leído: es cuando la persona ve las dos marcas azules.
    if answer.good() && !t.pending.is_empty() {
        let read =
            json!({"messaging_product": "whatsapp", "status": "read", "message_id": t.pending});
        let order = order(Way::Post, path, read);
        tokio::spawn(async move { wire::call(&order, &[]).await });
    }
    Ok(())
}
/// Los estados que llegan antes de saber de qué mensaje son: Meta puede avisar antes de contestar.
static EARLY: Mutex<VecDeque<(String, Trip, String)>> = Mutex::new(VecDeque::new());
fn early(id: &str, state: Trip, why: &str) {
    if let Ok(mut list) = EARLY.lock() {
        list.push_back((id.into(), state, why.into()));
        while list.len() > 200 {
            list.pop_front();
        }
    }
}
/// Apunta cómo ha ido. `sure`: si no se ha podido, seguro que no ha salido.
fn settle(db: &Database, was: &Thread, seq: u64, answer: &Answer, sure: bool) -> Res<()> {
    let wamid = answer.body["messages"][0]["id"].as_str();
    let wamid = wamid.unwrap_or_default().to_owned();
    let done = answer.good() && !wamid.is_empty();
    store::change(db, |d| {
        let Some(mut m) = d.message(was.id, seq)? else {
            return Ok(());
        };
        if done {
            m.id = wamid.clone();
            m.state = Trip::Sent;
            let known = EARLY.lock().ok().map(|l| l.clone()).unwrap_or_default();
            for (_, state, why) in known.iter().filter(|e| e.0 == wamid) {
                m.advance(*state, why)
            }
            setup::well(d)?;
            // Meta puede conocer a la persona por otro número: en algunos países cambia una cifra.
            let who = &answer.body["contacts"][0];
            if let Some(mut t) = d.thread(was.id)? {
                let learn = |key: &str, mark: &str, own: &mut String| -> Res<()> {
                    let v = who[key].as_str().unwrap_or_default();
                    if inbox::plain(v) && v != own && d.at(&format!("{mark}:{v}"))?.is_none() {
                        *own = v.into()
                    }
                    Ok(())
                };
                learn("wa_id", "wa", &mut t.wa)?;
                learn("user_id", "id", &mut t.user)?;
                if t.pending == was.pending {
                    t.pending.clear()
                }
                d.put(&t)?
            }
        } else if (answer.code == UNKNOWN || answer.code >= 500 || answer.good()) && !sure {
            m.state = Trip::Unsure
        } else {
            m.state = Trip::Failed;
            m.why = told(answer);
            setup::ill(d, answer)?
        }
        d.say(was.id, seq, &m)
    })
}
impl Message {
    fn advance(&mut self, state: Trip, why: &str) {
        if state == Trip::Failed {
            if self.state.step() < Trip::Delivered.step() {
                self.state = state;
                self.why = why.into()
            }
        } else if state.step() > self.state.step() && self.state != Trip::Failed {
            self.state = state;
            self.why.clear()
        }
    }
}
/// Por qué no ha salido, dicho para que se sepa qué hacer.
fn told(answer: &Answer) -> String {
    match answer.code {
        UNREACHED => {
            "No se ha podido llegar a WhatsApp. Comprueba la conexión a internet del servidor"
                .into()
        }
        UNKNOWN => "WhatsApp no ha contestado".into(),
        _ => reason(&answer.body["error"]),
    }
}
/// Lo que significa un fallo de Meta. Los que no se conocen se enseñan como los cuenta ella.
fn reason(e: &Value) -> String {
    let code = e["code"].as_i64().unwrap_or_default();
    let known = match code {
        131047 => {
            "Han pasado más de 24 horas desde su último mensaje: hay que empezar con una plantilla"
        }
        131026 => {
            "No se le puede entregar: ese número no tiene WhatsApp, o no ha aceptado sus condiciones"
        }
        131030 => {
            "Con el número de prueba de Meta solo se puede escribir a los teléfonos que hayas apuntado allí"
        }
        131021 => "Ese teléfono es el mismo desde el que se escribe",
        131042 => {
            "Meta no puede cobrar los mensajes. Revisa la forma de pago de la cuenta de WhatsApp"
        }
        131048 | 130429 | 80007 => {
            "Meta ha frenado los envíos por un rato. Vuelve a intentarlo más tarde"
        }
        131056 => "Son demasiados mensajes seguidos a la misma persona. Espera un momento",
        131050 => "Esta persona ha pedido no recibir publicidad por WhatsApp",
        130403 => "Esta persona ha bloqueado a la empresa",
        130472 | 131049 => {
            "Meta no ha entregado este mensaje de publicidad: limita los que recibe cada persona"
        }
        131031 | 368 => {
            "Meta ha bloqueado la cuenta de WhatsApp. Mira el motivo en su administrador"
        }
        131045 | 133010 => "El número no está activado. Actívalo en los ajustes de WhatsApp",
        132000 | 132012 | 132018 => "Lo escrito en los huecos no encaja con la plantilla",
        132001 => "Esa plantilla ya no existe, o Meta todavía no la ha aprobado",
        132015 | 132016 => "Meta ha parado esa plantilla. Usa otra",
        131051 | 131052 | 131053 => "WhatsApp no admite ese archivo",
        190 => {
            "La clave de Meta ha caducado o se ha retirado. Pon una nueva en los ajustes de WhatsApp"
        }
        10 | 200..=299 => {
            "La clave de Meta no tiene permiso para esto. Revísala en los ajustes de WhatsApp"
        }
        _ => "",
    };
    if !known.is_empty() {
        return known.into();
    }
    let said = [&e["error_data"]["details"], &e["message"], &e["title"]];
    let said = said.iter().find_map(|v| v.as_str()).unwrap_or_default();
    let said: String = tidy(said).chars().take(200).collect();
    match said.as_str() {
        "" => "WhatsApp no ha querido mandarlo".into(),
        _ => format!("WhatsApp no ha querido mandarlo: «{said}»"),
    }
}

// ── Lo que se hace solo ──

/// Cada cuánto se mira, en segundos.
const EVERY: u64 = 15;
pub async fn monitor(db: Db) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(EVERY)).await;
        if !on() || disk::tight() {
            continue;
        }
        if let Err(e) = collect(&db).await {
            eprintln!("WhatsApp: {e}")
        }
        if templates::old(&db) {
            let _ = templates::refresh(&db).await;
        }
    }
}
/// Baja los archivos que han mandado: Meta los borra a los siete días.
async fn collect(db: &Database) -> Res<()> {
    let now = org::now();
    let late: Vec<Late> = store::state(db, LATE)?;
    for l in late.into_iter().filter(|l| l.next <= now) {
        let m = store::message(db, l.thread, l.seq)?;
        let Some(m) = m.filter(Message::waits) else {
            settle_file(db, &l, Bring::Gone)?;
            continue;
        };
        let got = if m.at + KEPT < now {
            Bring::Lost("WhatsApp ya lo ha borrado")
        } else {
            bring(&m).await
        };
        settle_file(db, &l, got)?
    }
    Ok(())
}
enum Bring {
    Here(Vec<u8>),
    Lost(&'static str),
    /// Se vuelve a probar.
    Later,
    /// Ya no hace falta.
    Gone,
}
async fn bring(m: &Message) -> Bring {
    let keys = keys();
    let id = m.file.as_ref().map(|f| f.id.clone()).unwrap_or_default();
    let ask = |way, path| Order {
        way,
        path,
        token: keys.token.clone(),
        ..Default::default()
    };
    let path = format!("{id}?phone_number_id={}", keys.phone);
    let at = wire::call(&ask(Way::Get, path), &[]).await;
    if at.code == 404 || at.code == 400 && at.fault() == 100 {
        return Bring::Lost("WhatsApp ya no lo tiene");
    }
    let Some(url) = at.body["url"].as_str().filter(|_| at.good()) else {
        return Bring::Later;
    };
    let size = &at.body["file_size"];
    let size = size.as_u64().or_else(|| size.as_str()?.parse().ok());
    const HEAVY: &str = "Pesa más de 16 MB: ábrelo en el móvil";
    if size.is_some_and(|n| n > wire::LARGEST as u64) {
        return Bring::Lost(HEAVY);
    }
    let got = wire::call(&ask(Way::Fetch, url.to_owned()), &[]).await;
    if got.large {
        return Bring::Lost(HEAVY);
    }
    if !got.good() || got.bytes.is_empty() {
        return Bring::Later;
    }
    match mail::files::scan(&got.bytes).await {
        Some(false) => Bring::Lost("El antivirus ha encontrado algo malo en él"),
        _ => Bring::Here(got.bytes),
    }
}
fn settle_file(db: &Database, l: &Late, got: Bring) -> Res<()> {
    store::change(db, |d| {
        let mut late: Vec<Late> = d.state(LATE)?;
        let own = |x: &Late| (x.thread, x.seq) == (l.thread, l.seq);
        if let Bring::Later = got {
            if let Some(x) = late.iter_mut().find(|x| own(x)) {
                x.next = org::now() + WAITS[x.fails.min(WAITS.len() - 1)];
                x.fails += 1
            }
            return d.set(LATE, &late);
        }
        late.retain(|x| !own(x));
        d.set(LATE, &late)?;
        let Some(mut m) = d.message(l.thread, l.seq)? else {
            return Ok(());
        };
        let Some(f) = m.file.as_mut() else {
            return Ok(());
        };
        match got {
            Bring::Here(bytes) => {
                f.id.clear();
                f.size = bytes.len() as u64;
                d.keep(l.thread, l.seq, &bytes)?
            }
            Bring::Lost(why) => {
                f.id.clear();
                f.lost = why.into()
            }
            Bring::Later | Bring::Gone => return Ok(()),
        }
        d.say(l.thread, l.seq, &m)
    })
}
#[cfg(test)]
mod tests;
