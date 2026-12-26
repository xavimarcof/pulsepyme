//! Cómo se dice una fecha guardada. Dentro van en ISO, en UTC o con su zona; a una persona se le dicen
//! siempre de la misma manera, «24 dic · 21:52», y en la hora de la empresa, que es la del servicio.
use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, TimeZone, Utc};

pub const DAYS: [&str; 7] = [
    "lunes",
    "martes",
    "miércoles",
    "jueves",
    "viernes",
    "sábado",
    "domingo",
];
pub const MONTHS: [&str; 12] = [
    "enero",
    "febrero",
    "marzo",
    "abril",
    "mayo",
    "junio",
    "julio",
    "agosto",
    "septiembre",
    "octubre",
    "noviembre",
    "diciembre",
];
/// Las zonas horarias que se ofrecen, con el nombre del sitio. Vale cualquier otra que conozca el sistema.
pub const ZONES: [(&str, &str); 26] = [
    ("Europe/Madrid", "España, península y Baleares"),
    ("Atlantic/Canary", "España, Canarias"),
    ("Europe/Andorra", "Andorra"),
    ("America/Argentina/Buenos_Aires", "Argentina"),
    ("America/La_Paz", "Bolivia"),
    ("America/Santiago", "Chile"),
    ("America/Bogota", "Colombia"),
    ("America/Costa_Rica", "Costa Rica"),
    ("America/Havana", "Cuba"),
    ("America/Guayaquil", "Ecuador"),
    ("America/El_Salvador", "El Salvador"),
    ("America/New_York", "Estados Unidos, este"),
    ("America/Los_Angeles", "Estados Unidos, oeste"),
    ("America/Guatemala", "Guatemala"),
    ("America/Tegucigalpa", "Honduras"),
    ("America/Mexico_City", "México, centro"),
    ("America/Managua", "Nicaragua"),
    ("America/Panama", "Panamá"),
    ("America/Asuncion", "Paraguay"),
    ("America/Lima", "Perú"),
    ("Europe/Lisbon", "Portugal"),
    ("America/Puerto_Rico", "Puerto Rico"),
    ("Europe/London", "Reino Unido"),
    ("America/Santo_Domingo", "República Dominicana"),
    ("America/Montevideo", "Uruguay"),
    ("America/Caracas", "Venezuela"),
];
/// La que se propone cuando el servidor no dice ninguna.
const HOME: &str = "Europe/Madrid";
static GIVEN: std::sync::OnceLock<String> = std::sync::OnceLock::new();

/// ¿Conoce el sistema esa zona? Sin nada, vale la del servidor.
pub fn zoned(zone: &str) -> bool {
    let plain = |b: u8| b.is_ascii_alphanumeric() || b"/_-+".contains(&b);
    zone.is_empty()
        || zone.len() < 64
            && zone.bytes().all(plain)
            && !zone.starts_with('/')
            && std::path::Path::new("/usr/share/zoneinfo")
                .join(zone)
                .is_file()
}
/// La zona con la que se ha arrancado, si la dice quien instala.
fn given() -> &'static str {
    GIVEN.get_or_init(|| std::env::var("TZ").unwrap_or_default())
}
/// La que se ofrece ya elegida a quien no ha dicho otra.
pub fn likely() -> &'static str {
    match given() {
        "" if zoned(HOME) => HOME,
        zone => zone,
    }
}
/// La que se está usando.
pub fn zone() -> String {
    let now = std::env::var("TZ").unwrap_or_default();
    if now == SERVER { String::new() } else { now }
}
/// Cómo se llama una zona para una persona.
pub fn place(zone: &str) -> String {
    if zone.is_empty() {
        return "La del servidor".into();
    }
    let known = ZONES.iter().find(|(z, _)| *z == zone);
    known.map_or_else(|| zone.replace('_', " "), |(_, name)| (*name).to_owned())
}
/// Con este nombre se usa la hora que tenga puesta el servidor.
const SERVER: &str = "localtime";
/// La hora de la empresa. Es la de todo el programa: agenda, avisos y fechas guardadas.
pub fn settle(zone: &str) {
    let zone = if zone.is_empty() { given() } else { zone };
    let zone = if zone.is_empty() || !zoned(zone) {
        SERVER
    } else {
        zone
    };
    if std::env::var("TZ").is_ok_and(|now| now == zone) {
        return;
    }
    // SAFETY: desde aquí el entorno solo se lee con `std::env`, que se turna con esta escritura. La primera vez es
    // al arrancar, antes de que haya otros hilos; después la variable ya existe y solo cambia su valor, así que la
    // tabla que una biblioteca de C podría estar recorriendo no se mueve de sitio.
    unsafe { std::env::set_var("TZ", zone) }
}
/// «24 dic» o, si no es de este año, «24 dic 2025».
pub fn short(d: NaiveDate) -> String {
    let month = &MONTHS[d.month0() as usize][..3];
    if d.year() == Local::now().year() {
        format!("{} {month}", d.day())
    } else {
        format!("{} {month} {}", d.day(), d.year())
    }
}
/// «24 de diciembre de 2026», para un documento.
pub fn long(d: NaiveDate) -> String {
    let month = MONTHS[d.month0() as usize];
    format!("{} de {month} de {}", d.day(), d.year())
}
/// «24 dic · 21:52».
pub fn moment(t: DateTime<Local>) -> String {
    format!("{} · {}", short(t.date_naive()), t.format("%H:%M"))
}
/// Lo mismo, a partir de los segundos desde 1970.
pub fn at(t: i64) -> String {
    let t = Local.timestamp_opt(t, 0).single();
    t.map(moment).unwrap_or_default()
}
/// Dentro de una frase: «28 dic a las 21:52».
pub fn said(t: i64) -> String {
    at(t).replace(" · ", " a las ")
}
/// Con el año siempre, para lo que se guarda como justificante: «24 dic 2026 · 21:52».
pub fn dated(t: DateTime<Local>) -> String {
    let month = &MONTHS[t.month0() as usize][..3];
    format!("{} {month} {} · {}", t.day(), t.year(), t.format("%H:%M"))
}
/// «diciembre de 2026», a partir de «2026-12».
pub fn month(key: &str) -> String {
    match format!("{key}-01").parse::<NaiveDate>() {
        Ok(d) => format!("{} de {}", MONTHS[d.month0() as usize], d.year()),
        Err(_) => key.to_owned(),
    }
}
/// Una marca de tiempo guardada: con su zona (RFC 3339), en UTC si lo dice, o en la hora de la empresa.
pub fn instant(stamp: &str) -> Option<DateTime<Local>> {
    if let Ok(t) = DateTime::parse_from_rfc3339(stamp) {
        return Some(t.with_timezone(&Local));
    }
    let utc = stamp.strip_suffix(" UTC");
    let t = ["%d/%m/%Y %H:%M", "%Y-%m-%d %H:%M:%S%.f"]
        .iter()
        .find_map(|f| NaiveDateTime::parse_from_str(utc.unwrap_or(stamp), f).ok())?;
    match utc {
        Some(_) => Some(Utc.from_utc_datetime(&t).with_timezone(&Local)),
        None => Local.from_local_datetime(&t).earliest(),
    }
}
/// La marca con la que empieza un apunte y lo que sigue.
pub fn split(line: &str) -> Option<(DateTime<Local>, &str)> {
    let (stamp, rest) = line.split_once(" · ")?;
    Some((instant(stamp)?, rest))
}
/// Un apunte guardado, tal como se le dice a una persona, y las huellas que llevaba, aparte. Solo se tocan
/// las marcas que dicen su zona, que ninguna persona escribe así.
pub fn spoken(text: &str) -> (String, Vec<&str>) {
    let mut marks = vec![];
    let parts: Vec<String> = text
        .split(" · ")
        .filter_map(|part| {
            // Como las apunta el programa: un texto que acaba igual lo ha escrito una persona.
            let mark = ["Huella SHA-256 ", "Versión "]
                .iter()
                .find_map(|said| part.strip_prefix(said))
                .unwrap_or(part);
            if mark.len() == 64 && mark.bytes().all(|b| b.is_ascii_hexdigit()) {
                marks.push(mark);
                return None;
            }
            let zoned = part.ends_with(" UTC") || part.contains('T');
            let said = instant(part).filter(|_| zoned).map(moment);
            Some(said.unwrap_or_else(|| part.to_owned()))
        })
        .collect();
    (parts.join(" · "), marks)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn dicho(stamp: &str) -> String {
        moment(instant(stamp).expect(stamp))
    }
    #[test]
    fn cada_marca_guardada_se_dice_igual() {
        let utc = Utc.with_ymd_and_hms(2019, 12, 24, 20, 52, 0).unwrap();
        let bien = moment(utc.with_timezone(&Local));
        for stamp in [
            "2019-12-24T20:52:13.482277792+00:00",
            "2019-12-24T21:52:13+01:00",
            "2019-12-24 20:52:13.482277792 UTC",
            "2019-12-24 20:52:13 UTC",
            "24/12/2019 20:52 UTC",
        ] {
            assert_eq!(dicho(stamp), bien, "{stamp}");
        }
        // Sin zona ya está en la hora de la empresa.
        assert_eq!(dicho("24/12/2019 20:52"), "24 dic 2019 · 20:52");
        assert_eq!(dicho("2019-12-24 20:52:13"), "24 dic 2019 · 20:52");
        assert!(instant("Ana").is_none() && instant("2019-12-24").is_none());
    }
    #[test]
    fn el_anio_solo_si_no_es_el_actual() {
        let hoy = Local::now().date_naive();
        assert!(!short(hoy).contains(&hoy.year().to_string()));
        let d = NaiveDate::from_ymd_opt(2019, 9, 3).unwrap();
        assert_eq!(short(d), "3 sep 2019");
        assert_eq!(long(d), "3 de septiembre de 2019");
        assert_eq!(month("2019-09"), "septiembre de 2019");
        assert_eq!(month("otra cosa"), "otra cosa");
    }
    #[test]
    fn un_apunte_pierde_la_huella_y_la_marca_de_maquina_y_nada_mas() {
        let huella = "ab".repeat(32);
        let firma = format!(
            "Aceptación presencial · Ana · 2019-06-03T10:00:00+02:00 · Huella SHA-256 {huella}"
        );
        let (texto, huellas) = spoken(&firma);
        assert_eq!(huellas, [huella.as_str()]);
        assert_eq!(
            texto,
            format!(
                "Aceptación presencial · Ana · {}",
                dicho("2019-06-03T10:00:00+02:00")
            )
        );
        // Lo que escribe una persona se queda como está.
        let nota = "Nota · Reunión el 2026-12-24 · llamar a las 10:00";
        assert_eq!(spoken(nota), (nota.to_owned(), vec![]));
        let nota = format!("Nota · No pagamos la factura {huella}");
        assert_eq!(spoken(&nota), (nota.clone(), vec![]));
        let version = format!("Contrato P-1 · Versión {huella}");
        assert_eq!(spoken(&version), ("Contrato P-1".into(), vec![&*huella]));
    }
}
