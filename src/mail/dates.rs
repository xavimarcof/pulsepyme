//! Cómo se escriben y se leen las fechas del correo, en la zona horaria de la instalación.
use super::now;
use crate::dates::{DAYS, MONTHS};

fn local(ts: i64) -> chrono::DateTime<chrono::Local> {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(ts, 0)
        .single()
        .unwrap_or_else(chrono::Local::now)
}
/// Fecha breve para el listado, en la zona horaria de la instalación:
/// Hoy 14:35 · Ayer · viernes · 15 dic · 15 dic 2025.
pub fn when_at(ts: i64, now: i64) -> String {
    use chrono::Datelike;
    let (d, n) = (local(ts), local(now));
    let days = (n.date_naive() - d.date_naive()).num_days();
    let month = &MONTHS[d.month0() as usize][..3];
    match days {
        0 => format!("Hoy {}", d.format("%H:%M")),
        1 => "Ayer".into(),
        2..=6 => DAYS[d.weekday().num_days_from_monday() as usize].into(),
        _ if d.year() == n.year() || days < 0 => format!("{} {month}", d.day()),
        _ => format!("{} {month} {}", d.day(), d.year()),
    }
}
/// Solo el día, dentro de una frase: «24 dic».
pub fn day(ts: i64) -> String {
    crate::dates::short(local(ts).date_naive())
}
pub fn when(ts: i64) -> String {
    when_at(ts, now())
}
/// Fecha completa: «lunes, 15 de diciembre de 2025, 14:35».
pub fn when_full(ts: i64) -> String {
    use chrono::Datelike;
    let d = local(ts);
    format!(
        "{}, {} de {} de {}, {}",
        DAYS[d.weekday().num_days_from_monday() as usize],
        d.day(),
        MONTHS[d.month0() as usize],
        d.year(),
        d.format("%H:%M")
    )
}
/// Fecha y hora para campos `datetime-local`.
pub fn when_input(ts: i64) -> String {
    local(ts).format("%Y-%m-%dT%H:%M").to_string()
}
/// Interpreta un `datetime-local` en la zona horaria de la instalación.
pub fn parse_local(s: &str) -> Option<i64> {
    use chrono::TimeZone;
    let naive = chrono::NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M").ok()?;
    chrono::Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|d| d.timestamp())
}
/// Día (AAAA-MM-DD) como inicio de jornada local.
pub fn parse_day(s: &str) -> Option<i64> {
    parse_local(&format!("{s}T00:00"))
}
