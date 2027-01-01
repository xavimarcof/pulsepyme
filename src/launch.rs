//! El arranque: `pulsepyme`, sin más. Prepara la carpeta de datos y las claves, pone en marcha los procesos
//! y los vigila, hace la copia de cada día y mira si hay una versión nueva. Todo sale de este programa: no
//! hace falta un servidor web, ni un programador de tareas, ni una base de datos aparte.
//!
//! El arranque no toca los datos ni atiende a nadie. Cada proceso se encierra solo al empezar (`jail.rs`).
use crate::{Res, admin, err};
mod age;
mod board;
mod command;
mod copies;
mod desk;
mod jail;
mod jobs;
mod keys;
mod news;
mod services;
mod settings;
pub(crate) use board::{OPEN, Row, board, lacking};
pub(crate) use command::run as command;
pub(crate) use jail::Jail;
pub(crate) use keys::{bind_socket, private_dir, tidy, write_private};
pub(crate) use news::latest;
pub(crate) use services::{confine, operator};
pub(crate) use settings::{Https, Settings};
use std::{sync::Arc, time::Duration};

/// La casa del proyecto: de aquí salen los avisos de versión nueva y los enlaces a la ayuda.
pub(crate) const PROJECT: &str = "https://github.com/xavimarcof/pulsepyme";

/// Lo que comparten los que vigilan.
struct Shared {
    settings: Settings,
    board: board::Board,
    /// Alguien quiere una copia ahora, y que se le diga cómo ha ido.
    copy: tokio::sync::mpsc::Sender<jobs::Done>,
    /// Se apaga: que nadie vuelva a levantar nada.
    stop: tokio::sync::watch::Sender<bool>,
}
pub(crate) async fn start() -> Res<()> {
    let settings = Settings::load()?;
    private_dir(&settings.data)?;
    // La carpeta de lo que está en marcha se vacía en cada arranque; la crea quien prepara el servidor.
    let _lock = copies::lock(
        &settings.data.join(".en-uso"),
        "PulsePyme ya está en marcha con esos datos",
    )?;
    prepare(&settings)?;
    jobs::check()?;
    copies::settle(&settings)?;
    whole(&settings)?;
    keys::ensure(&settings)?;
    eprintln!(
        "PulsePyme {} · {}",
        env!("CARGO_PKG_VERSION"),
        settings.origin
    );
    let (copy, orders) = tokio::sync::mpsc::channel(4);
    let shared = Arc::new(Shared {
        copy,
        board: board::Board::new(&settings),
        settings,
        stop: tokio::sync::watch::channel(false).0,
    });
    if !jail::available() {
        let note = "Este servidor no permite cerrar carpetas a cada proceso (landlock): un fallo en uno llegaría a más archivos. Hace falta Linux 5.13 o posterior con landlock activado; el núcleo de Raspberry Pi OS viene sin él.";
        shared.board.set(
            board::OPEN,
            Row {
                name: "Aislamiento a medias".into(),
                fine: true,
                note: note.into(),
                ..Row::default()
            },
        );
    }
    desk::open(&shared)?;
    let mut crew = services::start(&shared)?;
    tokio::spawn(jobs::run(shared.clone(), orders));
    tokio::spawn(greet(shared.clone()));
    let ended = tokio::select! {
        why = crew.wait() => Err(why),
        _ = signal() => {
            eprintln!("Parando…");
            Ok(())
        }
    };
    let _ = shared.stop.send(true);
    crew.close().await;
    ended
}
/// Con los accesos en su sitio y sin los datos no es una instalación nueva: arrancar crearía una vacía encima.
fn whole(s: &Settings) -> Res<()> {
    let size = |name: &str| std::fs::metadata(s.data.join("crm").join(name)).map_or(0, |m| m.len());
    if size("access.redb") > 0 && size("crm.redb") == 0 {
        return Err("Faltan los datos (crm/crm.redb) y no se crea nada encima. Recupera la última copia: «pulsepyme copias» dice cuáles hay y «pulsepyme restaurar NOMBRE» la pone".into());
    }
    Ok(())
}
fn prepare(s: &Settings) -> Res<()> {
    for name in ["crm", "buzones", "google", "https", "copias"] {
        private_dir(&s.data.join(name))?
    }
    private_dir(&s.run)?;
    for name in ["buzones", "google"] {
        let _ = std::fs::remove_dir_all(s.run.join(name));
        private_dir(&s.run.join(name))?
    }
    for old in std::fs::read_dir(&s.run).map_err(err)? {
        let path = old.map_err(err)?.path();
        if path.extension().is_some_and(|e| e == "sock") {
            std::fs::remove_file(path).map_err(err)?
        }
    }
    // Las rutas de los sockets tienen un tope de 107 letras.
    let longest = s.run.join("buzones/buzones.sock");
    if longest.as_os_str().len() > 107 {
        return Err(format!(
            "La ruta {} es demasiado larga. Elige una más corta con PULSEPYME_EN_MARCHA",
            s.run.display()
        ));
    }
    Ok(())
}
async fn signal() {
    use tokio::signal::unix::{SignalKind, signal};
    let (Ok(mut term), Ok(mut int)) = (
        signal(SignalKind::terminate()),
        signal(SignalKind::interrupt()),
    ) else {
        return std::future::pending().await;
    };
    tokio::select! { _ = term.recv() => {}, _ = int.recv() => {} }
}
/// En cuanto el CRM contesta, dice cómo se entra. Si nadie lo ha estrenado, da el enlace.
async fn greet(shared: Arc<Shared>) {
    let s = &shared.settings;
    for _ in 0..600 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        if !s.socket("admin").exists() {
            continue;
        }
        let Ok(Ok(v)) = tokio::task::spawn_blocking(|| admin::call("status".into())).await else {
            continue;
        };
        if v["claimed"] == true {
            return eprintln!("En marcha: {}/crm", s.origin);
        }
        let link = serde_json::json!({"name":"link"});
        match tokio::task::spawn_blocking(|| admin::call(link)).await {
            Ok(Ok(v)) => eprintln!(
                "{}",
                command::welcome(v["url"].as_str().unwrap_or_default())
            ),
            _ => eprintln!("Falta estrenarlo: pide el enlace con «pulsepyme enlace»"),
        }
        return;
    }
}
