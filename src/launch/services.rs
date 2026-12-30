//! Los procesos: cuáles son, con qué arranca cada uno y qué se hace cuando uno se cae.
use super::{
    Shared,
    board::Row,
    jail::{self, Jail},
    keys,
    settings::{Https, Settings},
};
use crate::{Res, err, push};
use std::{
    os::fd::OwnedFd,
    path::PathBuf,
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::{
    process::{Child, Command},
    sync::{Semaphore, mpsc, watch},
    task::JoinHandle,
};

/// Los operarios de correo, dentro del programa: así no hay otra cosa que instalar que Python.
const SCRIPTS: [(&str, &str); 3] = [
    ("buzones.py", include_str!("../../buzones/conector.py")),
    (
        "proveedores.json",
        include_str!("../../buzones/proveedores.json"),
    ),
    ("google.py", include_str!("../../google/connector.py")),
];
/// Tres caídas seguidas sin llegar a este tiempo en marcha: no es mala suerte.
const STEADY: Duration = Duration::from_secs(20);

#[derive(Clone)]
struct Service {
    key: &'static str,
    name: &'static str,
    /// La orden de este mismo programa que lo ejecuta.
    command: &'static str,
    /// Sin él no hay CRM: si no se sostiene, se para todo y se dice por qué.
    vital: bool,
}
pub(super) struct Crew {
    /// En orden de cierre: primero lo que recibe gente, lo último los datos.
    tasks: Vec<JoinHandle<()>>,
    ends: mpsc::Receiver<String>,
}
impl Crew {
    /// Espera a que caiga algo sin lo que no se puede seguir.
    pub async fn wait(&mut self) -> String {
        match self.ends.recv().await {
            Some(why) => why,
            None => std::future::pending().await,
        }
    }
    pub async fn close(self) {
        for task in self.tasks {
            let _ = task.await;
        }
    }
}
pub(super) fn start(shared: &Arc<Shared>) -> Res<Crew> {
    let s = &shared.settings;
    // En los datos y no con los sockets: ahí escribe el CRM, y quien cambiara un guion ejecutaría lo suyo con
    // red y con la clave de los buzones.
    let scripts = s.data.join("operarios");
    super::private_dir(&scripts)?;
    for (name, text) in SCRIPTS {
        super::write_private(&scripts.join(name), text.as_bytes())?
    }
    let (tell, ends) = mpsc::channel(4);
    let mut tasks = vec![];
    // Los que atienden una petición por proceso esperan aquí, en su socket.
    for (name, command, most, patience) in [
        ("provider", "provider-worker", 6, 95),
        ("push", "push-worker", 4, 16),
        ("hooks", "hook-worker", 2, 16),
        ("whatsapp", "whatsapp-worker", 4, 60),
    ] {
        let listener = super::bind_socket(&s.socket(name)).map_err(err)?;
        tokio::spawn(hand_out(
            listener,
            shared.clone(),
            command,
            most,
            Duration::from_secs(patience),
        ));
    }
    let service = |key, name, command, vital| Service {
        key,
        name,
        command,
        vital,
    };
    let mut crew = vec![
        service("puerta", "Entrada", "puerta", true),
        service("buzones", "Buzones de correo", "operario-buzones", false),
    ];
    // Sin una aplicación de Google configurada también arranca: así se puede poner desde Ajustes.
    crew.push(service(
        "google",
        "Conexión con Google",
        "operario-google",
        false,
    ));
    crew.push(service("crm", "CRM", "serve", true));
    for one in crew {
        tasks.push(tokio::spawn(keep(one, shared.clone(), tell.clone())));
    }
    Ok(Crew { tasks, ends })
}
/// El entorno de un proceso: solo lo que le toca saber.
fn command(s: &Settings, name: &str) -> Res<Command> {
    let mut c = Command::new(std::env::current_exe().map_err(err)?);
    c.arg(name)
        .env_clear()
        .stdin(Stdio::null())
        .kill_on_drop(true);
    for keep in ["PATH", "TZ", "LANG", "HOME", "RUST_BACKTRACE"] {
        if let Some(value) = std::env::var_os(keep) {
            c.env(keep, value);
        }
    }
    // La configuración, tal como la ha escrito quien instala: cada proceso lee la parte que usa. La clave de
    // las copias solo le hace falta al arranque.
    for (name, value) in std::env::vars_os() {
        let named = name.to_string_lossy();
        if named.starts_with("PULSEPYME_") && named != "PULSEPYME_CLAVE_COPIA" {
            c.env(name, value);
        }
    }
    c.env("PULSEPYME_DATOS", &s.data)
        .env("PULSEPYME_EN_MARCHA", &s.run)
        .env("CREDENTIALS_DIRECTORY", keys::folder(s))
        .env("CRM_RUN", &s.run)
        .env("CRM_ORIGIN", &s.origin)
        .env("MALLOC_ARENA_MAX", "2");
    match name {
        "serve" => {
            c.current_dir(s.data.join("crm"))
                .env("CRM_ACCESS", s.access())
                .env("CRM_BUZONES_DIR", s.run.join("buzones"))
                .env("CRM_GOOGLE_DIR", s.run.join("google"))
                .env(
                    "CRM_PUSH_PUBLIC",
                    push::public(
                        &std::fs::read(keys::folder(s).join("pulsepyme-push")).map_err(err)?,
                    )?,
                );
            c.env("CRM_MCP_ORIGIN", &s.origin);
            // La firma la abre el cliente desde su casa: en una prueba en este equipo no llegaría.
            if s.https != Https::None {
                c.env("CRM_SIGNING", "1");
            }
            if let Some(value) = std::env::var_os("CRM_MAIL_CLAMD") {
                c.env("CRM_MAIL_CLAMD", value);
            }
        }
        "operario-buzones" | "operario-google" => {
            let own = name.trim_start_matches("operario-");
            c.env("CRM_SERVICIO", keys::folder(s).join(keys::SERVICE))
                .env("STATE_DIRECTORY", s.data.join(own))
                .env("RUNTIME_DIRECTORY", s.run.join(own));
        }
        _ => {}
    }
    Ok(c)
}
/// Cada cuánto se mira si ya han instalado Python.
const AGAIN: Duration = Duration::from_secs(60);
/// Mantiene en marcha un proceso: si se cae, vuelve a levantarlo, cada vez con más calma.
async fn keep(one: Service, shared: Arc<Shared>, tell: mpsc::Sender<String>) {
    let mut stop = shared.stop.subscribe();
    let mut falls = 0u32;
    let state = |fine: bool, lacks: bool, note: &str| {
        shared.board.set(
            one.key,
            Row {
                name: one.name.into(),
                fine,
                lacks,
                note: note.into(),
                ..Default::default()
            },
        )
    };
    let mut told = false;
    while !*stop.borrow() {
        if one.command.starts_with("operario-") && python().is_none() {
            let note = "Para conectar buzones falta instalar Python 3 y su módulo cryptography en el equipo. Lo demás funciona";
            state(false, true, note);
            if !told {
                eprintln!("{}: {note}", one.name);
                told = true
            }
            tokio::select! { _ = tokio::time::sleep(AGAIN) => {}, _ = stop.changed() => {} }
            continue;
        }
        let began = Instant::now();
        let child = command(&shared.settings, one.command).and_then(|mut c| c.spawn().map_err(err));
        let note = match child {
            Ok(mut child) => {
                // Después de una caída no se da por buena hasta que aguanta un rato.
                let pause = if falls == 0 { Duration::ZERO } else { STEADY };
                let alive = deaf(&shared, one.command == "serve");
                let watch = watch_over(&mut child, &mut stop, pause, alive, || {
                    state(true, false, "")
                });
                match watch.await {
                    None => return,
                    Some(note) => note,
                }
            }
            Err(e) => e,
        };
        falls = if began.elapsed() > STEADY {
            1
        } else {
            falls + 1
        };
        // Lo que ha dicho el sistema va al registro; al CRM, lo que le sirve a quien lo usa.
        state(
            false,
            false,
            "se ha parado y se está volviendo a poner en marcha",
        );
        eprintln!("{} se ha parado: {note}", one.name);
        if one.vital && falls >= 3 {
            let _ = tell
                .send(format!(
                    "{} no arranca. Mira los avisos de arriba",
                    one.name
                ))
                .await;
            return;
        }
        let pause = Duration::from_secs(1 << falls.min(8));
        tokio::select! { _ = tokio::time::sleep(pause) => {}, _ = stop.changed() => {} }
    }
}
/// Cada cuánto se le pregunta al CRM si sigue ahí, y cuántas veces seguidas puede no contestar.
const ASK: Duration = Duration::from_secs(30);
const DEAF: u32 = 10;
/// Acaba cuando el CRM lleva cinco minutos sin contestar: está en marcha, pero no atiende a nadie. Se cuentan
/// las veces y no el tiempo, para que un portátil que despierta no parezca colgado.
async fn deaf(shared: &Shared, asked: bool) {
    if !asked {
        return std::future::pending().await;
    }
    let mut missed = 0;
    while missed < DEAF {
        tokio::time::sleep(ASK).await;
        let settings = shared.settings.clone();
        let ask = tokio::task::spawn_blocking(move || super::command::answers(&settings));
        match tokio::time::timeout(ASK, ask).await {
            Ok(Ok(Ok(()))) => missed = 0,
            _ => missed += 1,
        }
    }
}
/// Espera a que acabe, y pasado `pause` avisa de que aguanta. Nada, si se ha parado porque se apaga todo.
async fn watch_over(
    child: &mut Child,
    stop: &mut watch::Receiver<bool>,
    pause: Duration,
    deaf: impl Future<Output = ()>,
    steady: impl Fn(),
) -> Option<String> {
    let mut waiting = true;
    let clock = tokio::time::sleep(pause);
    tokio::pin!(clock, deaf);
    loop {
        tokio::select! {
            _ = &mut deaf => {
                let _ = child.kill().await;
                return Some("no contestaba y se ha parado".into());
            }
            end = child.wait() => return Some(end.map_or_else(err, |s| s.to_string())),
            _ = &mut clock, if waiting => {
                waiting = false;
                steady()
            }
            _ = stop.changed() => break,
        }
    }
    if let Some(pid) = child
        .id()
        .and_then(|p| rustix::process::Pid::from_raw(p as i32))
    {
        let _ = rustix::process::kill_process(pid, rustix::process::Signal::TERM);
    }
    if tokio::time::timeout(Duration::from_secs(8), child.wait())
        .await
        .is_err()
    {
        let _ = child.kill().await;
    }
    None
}
/// Un proceso por petición: recibe el socket como entrada y salida, contesta y desaparece.
async fn hand_out(
    listener: tokio::net::UnixListener,
    shared: Arc<Shared>,
    name: &'static str,
    most: usize,
    patience: Duration,
) {
    let room = Arc::new(Semaphore::new(most));
    loop {
        // Sin sitio, la siguiente espera en la cola del socket.
        let Ok(permit) = room.clone().acquire_owned().await else {
            return;
        };
        let Ok((stream, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        let child = (|| -> Res<Child> {
            let stream = stream.into_std().map_err(err)?;
            stream.set_nonblocking(false).map_err(err)?;
            let input: OwnedFd = stream.try_clone().map_err(err)?.into();
            let output: OwnedFd = stream.into();
            let mut c = command(&shared.settings, name)?;
            c.stdin(input).stdout(output).stderr(Stdio::null());
            c.spawn().map_err(err)
        })();
        match child {
            Ok(mut child) => {
                tokio::spawn(async move {
                    if tokio::time::timeout(patience, child.wait()).await.is_err() {
                        let _ = child.kill().await;
                    }
                    drop(permit)
                });
            }
            Err(e) => eprintln!("No se puede atender una petición de {name}: {e}"),
        }
    }
}

// ── Dentro de cada proceso ──

fn path(name: &str) -> PathBuf {
    std::env::var_os(name).unwrap_or_default().into()
}
/// `pulsepyme operario-buzones` y `operario-google`: se encierra y pasa a ser el programa de Python.
pub(crate) fn operator(own: &str) -> Res<()> {
    use std::os::unix::process::CommandExt;
    jail::follow_parent();
    let python = python().ok_or(
        "Para conectar buzones hace falta Python 3 con el módulo cryptography (paquetes python3 y python3-cryptography)",
    )?;
    let (scripts, state) = (
        path("PULSEPYME_DATOS").join("operarios"),
        path("STATE_DIRECTORY"),
    );
    let key = if own == "google" {
        "vault.key"
    } else {
        "buzones.key"
    };
    let folder = path("CREDENTIALS_DIRECTORY");
    Jail {
        read: vec![scripts.clone(), folder.join(key), path("CRM_SERVICIO")],
        write: vec![state, path("RUNTIME_DIRECTORY")],
        call: vec![],
        network: true,
    }
    .close()?;
    let e = std::process::Command::new(python)
        .args(["-I", "-B"])
        .arg(scripts.join(format!("{own}.py")))
        .exec();
    Err(format!("No se ha podido ejecutar Python: {e}"))
}
fn python() -> Option<PathBuf> {
    let paths = std::env::var_os("PATH").unwrap_or("/usr/local/bin:/usr/bin:/bin".into());
    let found = std::env::split_paths(&paths)
        .map(|d| d.join("python3"))
        .find(|p| p.exists())?;
    let ready = std::process::Command::new(&found)
        .args(["-I", "-c", "import cryptography.fernet"])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    ready.then_some(found)
}
/// El encierro de los procesos que ejecuta este mismo programa.
pub(crate) fn confine(name: &str) -> Res<()> {
    let run = path("CRM_RUN");
    let keys = path("CREDENTIALS_DIRECTORY");
    let jail = match name {
        "serve" => Jail {
            read: ["pulsepyme-totp", "pulsepyme-agents"]
                .iter()
                .map(|k| keys.join(k))
                .chain([keys.join(keys::SERVICE)])
                .collect(),
            write: vec![std::env::current_dir().map_err(err)?, run, "/tmp".into()],
            call: std::env::var_os("CRM_MAIL_CLAMD")
                .map(PathBuf::from)
                .into_iter()
                .collect(),
            network: false,
        },
        "provider-worker" | "hook-worker" | "whatsapp-worker" => Jail {
            network: true,
            ..Default::default()
        },
        "push-worker" => Jail {
            read: vec![keys.join("pulsepyme-push")],
            network: true,
            ..Default::default()
        },
        _ => return Err("Proceso desconocido".into()),
    };
    jail::follow_parent();
    jail.close()
}
