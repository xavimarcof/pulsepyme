//! Las copias, vistas desde el CRM. El proceso que atiende a la gente no puede leer la carpeta de las copias
//! ni su clave: se las pide al arranque por `copias.sock`, con la clave de servicio. Quién puede pedirlas y
//! con qué comprobaciones lo decide el CRM (`copias.rs`).
use super::{Shared, copies, jobs, keys};
use crate::{Res, admin, err};
use serde_json::{Value, json};
use std::sync::Arc;
use tokio::{
    io::AsyncWriteExt,
    net::{UnixListener, UnixStream},
    sync::oneshot,
};

pub(super) fn open(shared: &Arc<Shared>) -> Res<()> {
    let listener = super::bind_socket(&shared.settings.socket(admin::COPIES)).map_err(err)?;
    let key = keys::text(&shared.settings, keys::SERVICE)?;
    tokio::spawn(serve(listener, shared.clone(), key));
    Ok(())
}
async fn serve(listener: UnixListener, shared: Arc<Shared>, key: String) {
    loop {
        let Ok((mut stream, _)) = listener.accept().await else {
            tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            continue;
        };
        let (shared, key) = (shared.clone(), key.clone());
        tokio::spawn(async move {
            let Some(op) = admin::asked(&mut stream, &key).await else {
                return;
            };
            let done = match op["name"].as_str().or(op.as_str()) {
                Some("get") => {
                    send(
                        &shared,
                        op["copy"].as_str().unwrap_or_default(),
                        &mut stream,
                    )
                    .await
                }
                Some(name) => {
                    let v = reply(&shared, name)
                        .await
                        .unwrap_or_else(|e| json!({"error":e}));
                    stream.write_all(v.to_string().as_bytes()).await.is_ok()
                }
                None => false,
            };
            if done {
                admin::farewell(&mut stream).await
            }
        });
    }
}
async fn reply(shared: &Shared, name: &str) -> Res<Value> {
    let s = &shared.settings;
    match name {
        "list" => {
            let all: Vec<_> = (copies::list(s).iter())
                .filter_map(|c| {
                    let made = c.made.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
                    Some(json!({"name":c.path.file_name()?.to_str()?,"size":c.size,"made":made}))
                })
                .collect();
            Ok(json!({"copies":all,"days":jobs::days()?,"folder":copies::folder(s)}))
        }
        "key" => Ok(json!({"key":keys::text(s, keys::COPIES)?})),
        // La hace el mismo que la de cada noche: así no hay dos a la vez y el tablón se entera.
        "make" => {
            let (tell, done) = oneshot::channel();
            shared.copy.send(tell).await.map_err(err)?;
            done.await.map_err(err)??;
            Ok(json!({}))
        }
        _ => Err("Orden desconocida".into()),
    }
}
async fn send(shared: &Shared, name: &str, stream: &mut UnixStream) -> bool {
    let found = (copies::list(&shared.settings).into_iter())
        .find(|c| c.path.file_name().and_then(|n| n.to_str()) == Some(name));
    let Some(found) = found else { return false };
    match tokio::fs::File::open(found.path).await {
        Ok(mut file) => tokio::io::copy(&mut file, stream).await.is_ok(),
        Err(_) => false,
    }
}
