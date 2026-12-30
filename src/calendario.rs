//! La agenda de cada persona, para verla en el calendario que ya usa: el de Google, el del iPhone, el de
//! Outlook. Se suscribe a una dirección secreta y lee de ella; desde fuera no se puede cambiar nada.
//!
//! La dirección no se guarda: sale de una clave del servidor y de una marca de la persona. Con otra marca
//! es otra, y la de antes deja de valer.
use super::*;
use crate::states::choices;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{Duration, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use hmac::{Hmac, Mac};
use perms::{A, M};
use sha2::Sha256;
use std::fmt::Write;

pub mod google;
mod pages;
pub use pages::{HERE, change, file, page};

/// Cuántos días hacia atrás se enseñan.
const BACK: i64 = 90;
/// Un calendario con más no hay quien lo mire, y los programas dejan de leerlo.
const MOST: usize = 2000;

/// Lo que ha elegido una persona para su calendario. Sin él, no tiene ninguno.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Feed {
    /// La marca de la que sale su dirección.
    mark: String,
    /// Todo lo que ve, y no solo lo que lleva.
    all: bool,
    /// Sin nombres ni textos: solo que hay algo y a qué hora.
    bare: bool,
}
impl Feed {
    fn new(all: bool, bare: bool) -> Res<Self> {
        let mut mark = [0u8; 16];
        getrandom::getrandom(&mut mark).map_err(err)?;
        Ok(Self {
            mark: URL_SAFE_NO_PAD.encode(mark),
            all,
            bare,
        })
    }
}
fn seal(user: u64, feed: &Feed) -> Option<Hmac<Sha256>> {
    let dir = std::path::PathBuf::from(env::var_os("CREDENTIALS_DIRECTORY")?);
    let key = std::fs::read(dir.join("pulsepyme-agents")).ok()?;
    sealed(&key, user, feed)
}
fn sealed(key: &[u8], user: u64, feed: &Feed) -> Option<Hmac<Sha256>> {
    if key.len() < 32 || feed.mark.is_empty() {
        return None;
    }
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(key).ok()?;
    mac.update(format!("calendario|{user}|{}", feed.mark).as_bytes());
    Some(mac)
}
/// El nombre del archivo de una persona, que es lo que hay de secreto en su dirección.
fn name(user: u64, feed: &Feed) -> Option<String> {
    let mac = seal(user, feed)?.finalize().into_bytes();
    Some(format!("{user}-{}.ics", URL_SAFE_NO_PAD.encode(mac)))
}
/// De quién es un archivo. Nadie, si la dirección no vale o si esa persona ya no entra en el CRM.
fn owner(file: &str) -> Option<(Arc<perms::Grant>, Feed)> {
    let (user, code) = file.strip_suffix(".ics")?.split_once('-')?;
    let code = URL_SAFE_NO_PAD.decode(code).ok()?;
    let live = org::live();
    let u = live.org.user(user.parse().ok()?)?;
    let feed = u.calendar.as_ref()?;
    seal(u.id, feed)?.verify_slice(&code).ok()?;
    (live.org.standing(u) == org::Status::Active).then_some(())?;
    Some((live.grant(&u.login)?, feed.clone()))
}
/// Quién pregunta y lo que tiene elegido.
fn mine() -> Option<(u64, Option<Feed>)> {
    let live = org::live();
    let u = live.org.by_login(&team::login())?;
    Some((u.id, u.calendar.clone()))
}
/// Si quien pregunta ya lo tiene, para el centro de integraciones.
pub fn on() -> bool {
    mine().is_some_and(|(_, feed)| feed.is_some())
}
choices! {
    enum FeedOp {
        Create = "crear",
        Adjust = "ajustar",
        /// Otra dirección, con lo mismo elegido.
        Renew = "cambiar",
        Remove = "quitar",
    }
}
fn apply(db: &Database, op: FeedOp, all: bool, bare: bool) -> Res<()> {
    let (_, now) = mine().ok_or("Usuario no encontrado")?;
    let (next, what) = match (op, now) {
        (FeedOp::Remove, Some(_)) => (None, "Ha quitado la dirección"),
        // Pulsar dos veces «Crear» no deja sin valor la que se acaba de copiar.
        (FeedOp::Create | FeedOp::Adjust, Some(now)) => {
            (Some(Feed { all, bare, ..now }), "Ha cambiado lo que se ve")
        }
        (FeedOp::Renew, Some(now)) => (
            Some(Feed::new(now.all, now.bare)?),
            "Ha cambiado la dirección",
        ),
        (FeedOp::Create, None) => (Some(Feed::new(all, bare)?), "Ha creado la dirección"),
        // Ya se ha quitado en otra pestaña.
        (_, None) | (FeedOp::Unknown, _) => return Ok(()),
    };
    let me = team::login();
    org::prefer(db, &me, |u| u.calendar = next)?;
    let draft = org::Draft::new(org::Action::Calendar, "Su agenda en su calendario");
    org::record(db, &me, org::Origin::Interface, draft.change("", what));
    Ok(())
}
/// Cuántas citas saldrían ahora: solo con lo suyo y con todo lo que ve.
fn counts(db: &Database) -> Res<(usize, usize)> {
    let who = org::live()
        .grant(&team::login())
        .ok_or("Usuario no encontrado")?;
    let count = |all| {
        let feed = Feed {
            all,
            ..Default::default()
        };
        Ok::<_, String>(events(db, who.clone(), &feed)?.len())
    };
    Ok((count(false)?, count(true)?))
}
/// El calendario de una persona, con lo que sus permisos le dejan ver en este momento.
fn text(db: &Database, who: Arc<perms::Grant>, feed: &Feed) -> Res<String> {
    Ok(calendar(&events(db, who, feed)?, Utc::now().naive_utc()))
}
fn events(db: &Database, who: Arc<perms::Grant>, feed: &Feed) -> Res<Vec<Event>> {
    let who = if feed.all {
        who
    } else {
        Arc::new(who.narrowed())
    };
    let today = Local::now().date_naive();
    let from = (today - Duration::days(BACK)).to_string();
    team::USER.sync_scope(team::Principal::User(who), || {
        let mut events = each(db, &from, |c, t| Event::of(c, t, feed.bare))?;
        // Si no caben, los más cercanos.
        events.sort_by_key(|e| (e.day - today).num_days().abs());
        events.truncate(MOST);
        events.sort_by_key(|e| (e.day, e.start));
        Ok(events)
    })
}
/// Recorre las actividades que ve quien pregunta, sin las canceladas ni las de antes de `from`.
fn each<T>(
    db: &Database,
    from: &str,
    mut make: impl FnMut(&Contact, &Task) -> Option<T>,
) -> Res<Vec<T>> {
    let mut out = vec![];
    if !team::can(M::Agenda, A::Ver) {
        return Ok(out);
    }
    // Solo se leen las fichas que tienen algo de esas fechas.
    for row in directory::visible(db)? {
        if row.stage == Stage::Archived
            || *row.until < *from
            || !team::reach(M::Seguimientos, A::Ver, &row.assigned, &row.shared)
        {
            continue;
        }
        let Ok(c) = contacts::find(db, row.id) else {
            continue;
        };
        let tasks = c.tasks.iter().filter(|t| !t.cancelled && *t.date >= *from);
        out.extend(tasks.filter_map(|t| make(&c, t)))
    }
    Ok(out)
}
/// Lo que va delante del texto de una actividad: qué es y con quién.
fn prefix(c: &Contact, t: &Task) -> String {
    format!("{} · {}: ", t.slot().kind, c.name)
}
/// Cómo se titula una actividad en un calendario. `bare`, sin decir de quién ni de qué va.
fn title(c: &Contact, t: &Task, bare: bool) -> String {
    if bare {
        t.slot().kind.to_string()
    } else {
        format!("{}{}", prefix(c, t), t.text)
    }
}
/// Lo que se lee al abrir la cita, para llamar sin tener que entrar en la ficha.
fn about(c: &Contact) -> String {
    let mut out = String::new();
    let company = if c.company == c.name { "" } else { &c.company };
    for (label, text) in [("Empresa", company), ("Teléfono", &c.phone)] {
        let text = text.trim();
        if !text.is_empty() {
            let _ = writeln!(out, "{label}: {text}");
        }
    }
    out
}
/// Cuándo empieza y cuándo acaba, en hora universal.
fn span(day: NaiveDate, time: NaiveTime, minutes: u16) -> Option<(NaiveDateTime, NaiveDateTime)> {
    let at = Local.from_local_datetime(&day.and_time(time)).earliest()?;
    let start = at.with_timezone(&Utc).naive_utc();
    Some((start, start + Duration::minutes(minutes.max(1).into())))
}
/// Un seguimiento, como lo entiende un calendario.
struct Event {
    uid: String,
    revision: u64,
    day: NaiveDate,
    /// Cuándo empieza y cuándo acaba, en hora universal. Sin hora, ocupa el día sin bloquearlo.
    start: Option<(NaiveDateTime, NaiveDateTime)>,
    title: String,
    place: String,
    link: String,
}
impl Event {
    fn of(c: &Contact, t: &Task, bare: bool) -> Option<Self> {
        let day = t.date.parse::<NaiveDate>().ok()?;
        let slot = t.slot();
        let start = slot.time.and_then(|time| span(day, time, slot.minutes));
        Some(Self {
            uid: t.uid.clone(),
            revision: t.revision,
            day,
            start,
            title: format!("{}{}", if t.done { "✓ " } else { "" }, title(c, t, bare)),
            place: if bare {
                String::new()
            } else {
                slot.place.into()
            },
            link: format!("{}/crm/f/{}", origin(), c.id),
        })
    }
}
fn origin() -> String {
    env::var("CRM_ORIGIN").unwrap_or_default()
}
/// El archivo iCalendar (RFC 5545). `now`, en hora universal.
fn calendar(events: &[Event], now: NaiveDateTime) -> String {
    let mut out = String::new();
    let stamp = |t: NaiveDateTime| t.format("%Y%m%dT%H%M%SZ").to_string();
    for (key, value) in [
        ("BEGIN", "VCALENDAR"),
        ("VERSION", "2.0"),
        ("PRODID", "-//PulsePyme//Agenda//ES"),
        ("CALSCALE", "GREGORIAN"),
        ("METHOD", "PUBLISH"),
        (
            "X-WR-CALNAME",
            &plain(&format!("Agenda · {}", control::brand())),
        ),
        // Cada cuánto conviene volver a leerlo. Google va a su ritmo y no hace caso.
        ("REFRESH-INTERVAL;VALUE=DURATION", "PT1H"),
        ("X-PUBLISHED-TTL", "PT1H"),
    ] {
        line(&mut out, key, value)
    }
    for e in events {
        line(&mut out, "BEGIN", "VEVENT");
        line(&mut out, "UID", &format!("{}@pulsepyme", plain(&e.uid)));
        line(&mut out, "DTSTAMP", &stamp(now));
        line(&mut out, "SEQUENCE", &e.revision.to_string());
        match e.start {
            Some((start, end)) => {
                line(&mut out, "DTSTART", &stamp(start));
                line(&mut out, "DTEND", &stamp(end));
            }
            None => {
                let next = e.day.succ_opt().unwrap_or(e.day);
                line(
                    &mut out,
                    "DTSTART;VALUE=DATE",
                    &e.day.format("%Y%m%d").to_string(),
                );
                line(
                    &mut out,
                    "DTEND;VALUE=DATE",
                    &next.format("%Y%m%d").to_string(),
                );
                line(&mut out, "TRANSP", "TRANSPARENT");
            }
        }
        line(&mut out, "SUMMARY", &plain(&e.title));
        if !e.place.is_empty() {
            line(&mut out, "LOCATION", &plain(&e.place))
        }
        line(
            &mut out,
            "DESCRIPTION",
            &plain(&format!("Se cambia en el CRM: {}", e.link)),
        );
        line(&mut out, "END", "VEVENT");
    }
    line(&mut out, "END", "VCALENDAR");
    out
}
/// Un texto sin nada que el formato pueda tomar por otra cosa.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | ';' | ',' => out.extend(['\\', c]),
            '\n' => out.push_str("\\n"),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}
/// Una línea, partida si pasa de 75 bytes: la que sigue empieza por un espacio.
fn line(out: &mut String, key: &str, value: &str) {
    let mut room = 75;
    for c in key.chars().chain([':']).chain(value.chars()) {
        if c.len_utf8() > room {
            out.push_str("\r\n ");
            room = 74
        }
        room -= c.len_utf8();
        let _ = out.write_char(c);
    }
    out.push_str("\r\n")
}
#[cfg(test)]
mod tests {
    use super::*;
    fn event(title: &str) -> Event {
        Event {
            uid: "seg-1".into(),
            revision: 3,
            day: NaiveDate::from_ymd_opt(2026, 12, 31).expect("fecha"),
            start: None,
            title: title.into(),
            place: String::new(),
            link: "https://crm.example/crm/f/1".into(),
        }
    }
    #[test]
    fn nada_de_lo_escrito_se_sale_de_su_linea() {
        let malo = "Marta, S.L.; c:\\x\r\nEND:VEVENT\nBEGIN:VALARM\u{7}";
        let t = calendar(&[event(malo)], NaiveDateTime::default());
        let entero = t.replace("\r\n ", "");
        assert!(
            entero.contains("SUMMARY:Marta\\, S.L.\\; c:\\\\x\\nEND:VEVENT\\nBEGIN:VALARM\r\n"),
            "{entero}"
        );
        assert_eq!(entero.matches("\r\nEND:VEVENT").count(), 1);
        assert!(!entero.contains("\r\nBEGIN:VALARM"));
        // El último día del año acaba en el siguiente.
        assert!(entero.contains("DTSTART;VALUE=DATE:20261231\r\nDTEND;VALUE=DATE:20270101\r\n"));
    }
    #[test]
    fn las_lineas_largas_se_parten_sin_romper_una_letra() {
        let largo = "ñandú ".repeat(60);
        let t = calendar(&[event(&largo)], NaiveDateTime::default());
        assert!(t.split("\r\n").all(|l| l.len() <= 75));
        assert!(t.replace("\r\n ", "").contains(&largo));
    }
    #[test]
    fn cada_direccion_es_de_una_persona_y_de_una_marca() {
        let code = |key: &[u8], user, mark: &str| {
            let feed = Feed {
                mark: mark.into(),
                ..Default::default()
            };
            sealed(key, user, &feed).map(|m| m.finalize().into_bytes())
        };
        let (a, b) = ([1u8; 32], [2u8; 32]);
        let one = code(&a, 7, "x");
        assert!(one.is_some() && one == code(&a, 7, "x"));
        for otra in [code(&b, 7, "x"), code(&a, 8, "x"), code(&a, 7, "y")] {
            assert_ne!(one, otra);
        }
        // Sin clave o sin marca no hay dirección que valga.
        assert!(code(&[], 7, "x").is_none() && code(&a, 7, "").is_none());
    }
}
