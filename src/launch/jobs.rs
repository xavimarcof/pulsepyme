//! Los trabajos de cada día. Cada uno es una orden de este mismo programa: también se pueden lanzar a mano.
use super::{Shared, board::Row, copies, news};
use crate::Res;
use chrono::{Duration as Days, Local, NaiveTime, TimeZone, Utc};
use std::{sync::Arc, time::Duration};
use tokio::sync::{mpsc, oneshot};

/// A quien pide una copia: cómo ha ido.
pub(super) type Done = oneshot::Sender<Res<()>>;

/// A qué hora se hace la copia si nadie dice otra.
const HOUR: &str = "03:15";
const DAYS: u64 = 30;
/// Pasado este tiempo sin copia, se avisa y se hace en cuanto se puede.
const LATE: i64 = 26 * 3600;

/// Cuántos días se guardan las copias.
pub(super) fn days() -> Res<u64> {
    match std::env::var("PULSEPYME_COPIAS_DIAS") {
        Ok(text) => (text.trim().parse().ok())
            .filter(|n| (1..=3650).contains(n))
            .ok_or("PULSEPYME_COPIAS_DIAS es un número de días, de 1 a 3650".into()),
        Err(_) => Ok(DAYS),
    }
}
fn hour() -> Res<NaiveTime> {
    let text = std::env::var("PULSEPYME_COPIAS_HORA").unwrap_or(HOUR.into());
    NaiveTime::parse_from_str(text.trim(), "%H:%M")
        .map_err(|_| "PULSEPYME_COPIAS_HORA es una hora, como 03:15".into())
}
/// La próxima vez que sean las `at`, después de `now`. Si ese día se cambia la hora y no existe, la siguiente.
fn next(at: NaiveTime, now: i64) -> i64 {
    let start = Local
        .timestamp_opt(now, 0)
        .single()
        .unwrap_or_else(Local::now);
    (0..3)
        .filter_map(|n| {
            let day = start.date_naive() + Days::days(n);
            Local.from_local_datetime(&day.and_time(at)).earliest()
        })
        .map(|t| t.timestamp())
        .find(|t| *t > now)
        .unwrap_or(now + 86400)
}
/// Comprueba lo escrito al arrancar, y no de madrugada.
pub(super) fn check() -> Res<()> {
    days().and(hour()).map(|_| ())
}
pub(super) async fn run(shared: Arc<Shared>, mut orders: mpsc::Receiver<Done>) {
    let mut stop = shared.stop.subscribe();
    let at = hour().unwrap_or_default();
    let began = Utc::now().timestamp();
    let last = newest(&shared);
    let mut copy = Row {
        name: "Copia de seguridad".into(),
        fine: true,
        last,
        ..Default::default()
    };
    // Con el servidor apagado de madrugada nunca llegaría la hora: la atrasada se hace al poco de arrancar.
    copy.next = if began - last > LATE {
        began + 600
    } else {
        next(at, began)
    };
    let mut look = began + 60;
    let mut asked: Option<Done> = None;
    let mut beat = 0;
    loop {
        let now = Utc::now().timestamp();
        if asked.is_some() || now >= copy.next {
            let result = beating(&shared, program(&shared, "copia")).await;
            copy.next = next(at, now);
            copy.fine = result.is_ok();
            if let Some(tell) = asked.take() {
                let _ = tell.send(result.as_ref().map(|_| ()).map_err(String::clone));
            }
            match result {
                Ok(_) => copy.note = String::new(),
                Err(why) => {
                    eprintln!("Copia de seguridad: {why}");
                    copy.note = why;
                    copy.next = copy.next.min(now + 3600)
                }
            }
        }
        // Cuenta la última que haya, también la que alguien haya hecho a mano.
        copy.last = newest(&shared);
        shared.board.set("copia", copy.clone());
        if news::wanted() && now >= look {
            look = now + 86400;
            if program(&shared, "novedades").await.is_err() {
                look = now + 6 * 3600
            }
        }
        certificate(&shared);
        let low = crate::disk::warning(&shared.settings.data);
        let disk = Row {
            name: "Disco".into(),
            fine: low.is_none(),
            note: low.unwrap_or_default(),
            ..Default::default()
        };
        shared.board.set("disco", disk);
        if now - beat >= 60 {
            beat = now;
            shared.board.write()
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(5)) => {}
            Some(tell) = orders.recv() => asked = Some(tell),
            _ = stop.changed() => return,
        }
    }
}
/// Cuándo se hizo la copia más reciente de las guardadas; cero si no hay ninguna.
fn newest(shared: &Shared) -> i64 {
    copies::list(&shared.settings)
        .first()
        .map_or(0, |c| chrono::DateTime::<Utc>::from(c.made).timestamp())
}
/// Un trabajo largo, sin que el tablón deje de latir mientras.
async fn beating<T>(shared: &Shared, work: impl Future<Output = T>) -> T {
    tokio::pin!(work);
    loop {
        tokio::select! {
            done = &mut work => return done,
            _ = tokio::time::sleep(Duration::from_secs(60)) => shared.board.write(),
        }
    }
}
/// Lo que ha dejado apuntado la puerta sobre su certificado.
fn certificate(shared: &Shared) {
    let path = shared.settings.data.join("https/estado.json");
    if let Some(row) = std::fs::read(path)
        .ok()
        .and_then(|raw| serde_json::from_slice(&raw).ok())
    {
        shared.board.set("https", row)
    }
}
/// Ejecuta una orden de este programa y devuelve lo que dice, bien o mal.
async fn program(shared: &Shared, name: &str) -> Res<String> {
    let exe = std::env::current_exe().map_err(crate::err)?;
    let s = &shared.settings;
    let run = tokio::process::Command::new(exe)
        .arg(name)
        .env("PULSEPYME_DATOS", &s.data)
        .env("PULSEPYME_EN_MARCHA", &s.run)
        .stdin(std::process::Stdio::null())
        .kill_on_drop(true)
        .output();
    let out = tokio::time::timeout(Duration::from_secs(3 * 3600), run)
        .await
        .map_err(|_| "Ha tardado demasiado")?
        .map_err(crate::err)?;
    let text = |b: &[u8]| String::from_utf8_lossy(b).trim().to_owned();
    if out.status.success() {
        Ok(text(&out.stdout))
    } else {
        Err(text(&out.stderr)
            .trim_start_matches("pulsepyme: ")
            .to_owned())
    }
}
#[test]
fn next_time() {
    let at = NaiveTime::from_hms_opt(3, 15, 0).unwrap();
    let day = |h, m| {
        Local
            .with_ymd_and_hms(2026, 6, 10, h, m, 0)
            .unwrap()
            .timestamp()
    };
    assert_eq!(next(at, day(3, 0)), day(3, 15));
    assert_eq!(next(at, day(3, 15)), day(3, 15) + 86400);
    assert_eq!(next(at, day(22, 0)), day(3, 15) + 86400);
}
