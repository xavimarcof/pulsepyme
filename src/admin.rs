//! Lo que se le puede pedir al CRM desde el propio servidor: la copia de seguridad y el enlace con el que
//! se estrena o se recupera. Va por un socket que no ve nadie de fuera y además exige la clave de servicio:
//! los procesos que hablan con internet son del mismo usuario, pero no pueden leerla.
use super::*;
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    os::unix::net::UnixStream as Blocking,
    path::PathBuf,
    time::Duration,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{UnixListener, UnixStream},
};

const KEY: &str = "servicio.clave";
const SOCKET: &str = "admin";
/// El de las copias, que atiende el arranque.
pub(crate) const COPIES: &str = "copias";

/// Dónde están los sockets del programa mientras está en marcha.
pub(crate) fn run_dir() -> PathBuf {
    env::var_os("CRM_RUN")
        .unwrap_or("/run/pulsepyme".into())
        .into()
}
fn key_file() -> PathBuf {
    env::var_os("CREDENTIALS_DIRECTORY")
        .map_or_else(run_dir, PathBuf::from)
        .join(KEY)
}

// ── Quien pide ──

/// Manda una petición y deja leer la respuesta. El punto final lo recoge el CRM cuando ha terminado: si se
/// corta antes, la lectura acaba en error y no como si estuviera entera.
pub(crate) fn ask(op: Value) -> Res<Blocking> {
    ask_to(SOCKET, op)
}
fn ask_to(socket: &str, op: Value) -> Res<Blocking> {
    let key = std::fs::read_to_string(key_file()).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => {
            "PulsePyme no está en marcha, o está arrancando: espera unos segundos y repite"
        }
        _ => "No se puede leer la clave de servicio: hazlo con el usuario que ejecuta PulsePyme",
    })?;
    let mut stream = Blocking::connect(run_dir().join(format!("{socket}.sock")))
        .map_err(|_| "PulsePyme no está en marcha")?;
    let line = json!({"key":key.trim(),"op":op});
    stream
        .write_all(format!("{line}\n.").as_bytes())
        .map_err(err)?;
    Ok(stream)
}
/// Una petición que se contesta con un dato.
pub(crate) fn call(op: Value) -> Res<Value> {
    answer(ask(op)?, 20)
}
fn answer(mut stream: Blocking, seconds: u64) -> Res<Value> {
    let mut text = String::new();
    let wait = Some(Duration::from_secs(seconds));
    stream.set_read_timeout(wait).map_err(err)?;
    use std::io::ErrorKind::{TimedOut, WouldBlock};
    (stream.read_to_string(&mut text)).map_err(|e| match e.kind() {
        TimedOut | WouldBlock => "PulsePyme no contesta".into(),
        _ => err(e),
    })?;
    let v: Value = serde_json::from_str(&text).map_err(|_| "PulsePyme no ha contestado")?;
    match v["error"].as_str() {
        Some(why) => Err(why.into()),
        None => Ok(v),
    }
}
/// `pulsepyme snapshot`: vuelca en la salida los datos tal como están ahora.
pub(crate) fn snapshot(out: &mut dyn Write) -> Res<()> {
    let mut stream = ask("snapshot".into())?;
    if std::io::copy(&mut stream, out).map_err(err)? == 0 {
        return Err("Copia vacía".into());
    }
    Ok(())
}

// ── Las copias ──

/// Le pide algo al arranque sobre las copias. Hacer una puede llevar minutos.
pub(crate) fn copies(op: &str) -> Res<Value> {
    answer(ask_to(COPIES, op.into())?, 1800)
}
/// Una copia entera, para descargarla. No la abre: va cifrada de principio a fin.
pub(crate) fn copy(name: &str) -> Res<Blocking> {
    ask_to(COPIES, json!({"name":"get","copy":name}))
}

// ── El CRM ──

/// La clave de servicio. Si no la ha creado el arranque, la crea quien guarda los datos.
pub(crate) fn key() -> Res<String> {
    let path = key_file();
    if let Ok(key) = std::fs::read_to_string(&path)
        && key.trim().len() >= 32
    {
        return Ok(key.trim().to_owned());
    }
    let mut buf = [0u8; 32];
    getrandom::getrandom(&mut buf).map_err(err)?;
    let key: String = buf.iter().map(|b| format!("{b:02x}")).collect();
    use std::os::unix::fs::OpenOptionsExt;
    let _ = std::fs::remove_file(&path);
    (std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600))
    .open(&path)
    .and_then(|mut f| f.write_all(key.as_bytes()))
    .map_err(err)?;
    Ok(key)
}
pub(crate) async fn serve(listener: UnixListener, db: Db) {
    let key = match key() {
        Ok(key) => key,
        Err(e) => return eprintln!("Sin órdenes de administración: {e}"),
    };
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            tokio::time::sleep(Duration::from_millis(200)).await;
            continue;
        };
        tokio::spawn(attend(stream, db.clone(), key.clone()));
    }
}
/// La primera línea, sin tocar lo que venga detrás.
async fn line(stream: &mut UnixStream) -> Option<Vec<u8>> {
    let mut out = vec![];
    while out.len() < 4096 {
        match stream.read_u8().await.ok()? {
            b'\n' => return Some(out),
            b => out.push(b),
        }
    }
    None
}
/// Lo que se pide, si quien lo pide trae la clave.
pub(crate) async fn asked(stream: &mut UnixStream, key: &str) -> Option<Value> {
    let wait = Duration::from_secs(5);
    let raw = tokio::time::timeout(wait, line(stream)).await.ok()??;
    let mut ask: Value = serde_json::from_slice(&raw).unwrap_or_default();
    let given = ask["key"].as_str().unwrap_or_default();
    use subtle::ConstantTimeEq;
    if !bool::from(given.as_bytes().ct_eq(key.as_bytes())) {
        eprintln!("Orden de administración sin la clave de servicio");
        return None;
    }
    Some(ask["op"].take())
}
/// Recoger el punto final le dice a quien pide que ha llegado todo. Quien no lo manda, no espera.
pub(crate) async fn farewell(stream: &mut UnixStream) {
    let _ = tokio::time::timeout(Duration::from_secs(1), stream.read_u8()).await;
}
async fn attend(mut stream: UnixStream, db: Db, key: String) {
    let Some(op) = asked(&mut stream, &key).await else {
        return;
    };
    let done = match op.as_str().or(op["name"].as_str()) {
        Some("snapshot") => {
            let ok = backup::send(&db, &mut stream).await.is_ok();
            import::relax();
            eprintln!(
                "Copia de los datos: {}",
                if ok { "completa" } else { "interrumpida" }
            );
            ok
        }
        Some("access") => {
            // De una vez y sin soltar el hilo: nadie escribe a la vez.
            let bytes = std::fs::read("access.redb").unwrap_or_default();
            !bytes.is_empty() && stream.write_all(&bytes).await.is_ok()
        }
        Some(name) => {
            let v = reply(&db, name, &op).unwrap_or_else(|e| json!({"error":e}));
            stream.write_all(v.to_string().as_bytes()).await.is_ok()
        }
        None => false,
    };
    if done {
        farewell(&mut stream).await
    }
}
fn reply(db: &Db, name: &str, op: &Value) -> Res<Value> {
    match name {
        "status" => Ok(
            json!({"claimed":org::claimed(),"company":control::current().name,"mail":mail::connected()}),
        ),
        "link" => link(db, op["login"].as_str()),
        _ => Err("Orden desconocida".into()),
    }
}
/// Un enlace para estrenar la instalación o para recuperar el acceso de quien la tiene. Vale una vez y
/// caduca en 24 horas. Aquí solo se guarda su huella.
fn link(db: &Db, login: Option<&str>) -> Res<Value> {
    use sha2::{Digest, Sha256};
    let mut buf = [0u8; 32];
    getrandom::getrandom(&mut buf).map_err(err)?;
    let hex = |b: &[u8]| b.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let token = hex(&buf);
    let hash = hex(&Sha256::digest(token.as_bytes()));
    let who = match org::setup_link(db, &hash, Utc::now().timestamp() + 86400, login)? {
        org::Setup::Found => None,
        org::Setup::Recover(login) => Some(login),
    };
    let origin = env::var("CRM_ORIGIN").unwrap_or_default();
    Ok(json!({"url":format!("{origin}/crm/unirse/{token}"),"who":who}))
}
