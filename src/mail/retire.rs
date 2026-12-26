//! Retirar una cuenta de correo del CRM: conservando lo descargado o eliminándolo de aquí.
//!
//! Nada de lo que hay en este archivo llega al proveedor como borrado: se retira la
//! credencial y, si se pide, se eliminan las copias locales. Los mensajes del buzón real no
//! se tocan. Los registros comerciales (fichas, tareas, presupuestos, documentos guardados en
//! el CRM) se conservan siempre.
use super::store::{ATT, Account, AccountState, Census, Operator};
use super::*;
use crate::states::choices;
use serde_json::json;

mod pages;
mod store;
pub use pages::{page, start};
use store::{jobs, save_jobs};

choices! {
    /// Qué se hace con lo ya descargado al desconectar una cuenta.
    enum RetireOp {
        Wipe = "eliminar",
        Keep = "conservar",
    }
}
/// Trabajo de borrado en curso: sobrevive a un reinicio.
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
struct Job {
    account: u64,
    address: String,
    /// Conservar los mensajes vinculados a una ficha.
    keep: bool,
    by: String,
    messages: u64,
    files: Vec<String>,
}
fn manage() -> bool {
    connect::may()
}
/// Borrar un buzón personal es decisión de su titular. Quien administra solo puede hacerlo
/// si el titular ya no está activo.
fn may_wipe(a: &Account) -> bool {
    if !a.personal {
        return manage();
    }
    let me = team::login();
    if a.owner == me {
        return !team::preview();
    }
    manage()
        && org::live()
            .org
            .by_login(&a.owner)
            .is_none_or(|u| u.status != org::Status::Active)
}
struct Facts {
    census: Census,
    files: u64,
    bytes: u64,
    drafts: usize,
    planned: usize,
    busy: usize,
}
fn facts(a: &Account) -> Facts {
    let mut f = Facts {
        census: store().census(a.id),
        files: 0,
        bytes: 0,
        drafts: 0,
        planned: 0,
        busy: 0,
    };
    let mut ids = vec![];
    store().scan(|r| {
        if r.account == a.id && r.is(ATT) {
            ids.push(r.id)
        }
        ids.len() < 20_000
    });
    for id in ids {
        for x in store().body(id).unwrap_or_default().atts {
            f.files += !x.inline as u64;
            if !x.sha.is_empty() {
                f.bytes += x.size as u64;
            }
        }
    }
    for o in store().outs().unwrap_or_default() {
        if o.account == a.id {
            match o.state {
                OutState::Scheduled => f.planned += 1,
                OutState::Sending => f.busy += 1,
                OutState::Draft | OutState::Failed | OutState::Held | OutState::Cancelled => {
                    f.drafts += 1
                }
                OutState::Sent | OutState::Unsure | OutState::Other(_) => {}
            }
        }
    }
    f
}
/// Retira la credencial en el operario. Un fallo no impide retirar la cuenta del CRM, pero
/// se dice: puede que haya que revocar el permiso a mano en el proveedor.
async fn revoke(a: &Account) -> Option<&'static str> {
    let r = match a.provider {
        Operator::Gmail => {
            provider::call(
                Operator::Gmail,
                json!({"op": "disconnect", "account": a.address}),
                30,
                1 << 16,
            )
            .await
        }
        Operator::Imap => provider::setup(json!({"op": "remove", "account": a.address}), 20).await,
        Operator::Other(_) => return None,
    };
    match r {
        Ok(_) => None,
        Err(f) if f.code == "account" => None,
        Err(_) if a.provider == Operator::Gmail => Some(
            "No se ha podido confirmar la retirada en Google: revísala en tu cuenta de Google, en Seguridad → Conexiones con aplicaciones de terceros",
        ),
        Err(_) => Some(
            "No se ha podido retirar la credencial: el servicio de correo no responde. Vuelve a intentarlo",
        ),
    }
}
/// Lo que se pide al retirar una cuenta.
struct Plan {
    /// Eliminar del CRM sus mensajes, y no solo desconectarla.
    wipe: bool,
    /// Al eliminar, conservar los vinculados a una ficha.
    keep: bool,
}
/// Por qué no ha terminado de retirarse.
enum Halt {
    /// Hay que esperar o repetir: se explica con estas palabras y la cuenta sigue como estaba.
    Again(&'static str),
    /// No se ha podido leer o guardar.
    Storage,
}
/// Desconecta la cuenta y, si se pide, deja en marcha el borrado de sus mensajes. Devuelve lo
/// que haya que advertir. Quien llama ya ha comprobado el permiso y la confirmación.
async fn disconnect(db: &Db, a: &Account, plan: Plan) -> Result<Option<&'static str>, Halt> {
    let (id, wipe) = (a.id, plan.wipe);
    let halt = |text| Err(Halt::Again(text));
    if sync::busy(id) {
        return halt("La cuenta se está sincronizando. Espera unos segundos y repite");
    }
    if store()
        .outs()
        .unwrap_or_default()
        .iter()
        .any(|o| o.account == id && o.state == OutState::Sending)
    {
        return halt("Hay un correo enviándose desde esta cuenta. Espera a que termine");
    }
    let bad = |_| Halt::Storage;
    let warn = revoke(a).await;
    if warn.is_some() && a.provider == Operator::Imap {
        // Sin retirar la credencial no se da por desconectada.
        return halt(warn.unwrap_or_default());
    }
    // Lo programado no puede salir desde una cuenta retirada.
    for o in store().outs().map_err(bad)? {
        if o.account == id && o.state == OutState::Scheduled {
            let _ = store().move_out(o.id, &[OutState::Scheduled], |o| {
                o.state = OutState::Held;
                o.error = "La cuenta desde la que salía se ha desconectado.".into();
            });
        }
    }
    let messages = store().census(id).messages;
    store()
        .edit_account(id, |x| {
            x.state = if wipe {
                AccountState::Wiping
            } else {
                AccountState::Off
            };
            x.archive = !wipe;
            x.sync.cursor.clear();
            x.sync.ready = false;
            x.sync.resume = false;
            x.sync.auto = false;
            x.sync.quota_until = 0;
            x.sync.error.clear();
        })
        .map_err(bad)?;
    let mut set = settings();
    if set.default_account == id {
        set.default_account = 0;
        let _ = save_settings(&set);
    }
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(org::Action::MailRetire, a.address.clone()).change(
            provider::label(a.mark()),
            if wipe {
                format!(
                    "desconectada · {} a eliminar del CRM (nada en el proveedor)",
                    count(messages as usize, "mensaje")
                )
            } else {
                format!(
                    "desconectada · se conserva su correo: {}",
                    count(messages as usize, "mensaje")
                )
            },
        ),
    );
    if wipe {
        let mut list = jobs();
        list.retain(|j| j.account != id);
        list.push(Job {
            account: id,
            address: a.address.clone(),
            keep: plan.keep,
            by: team::login(),
            messages,
            files: vec![],
        });
        save_jobs(&list).map_err(bad)?;
        tokio::spawn(resume(db.clone()));
    }
    Ok(warn)
}
static WORKING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
/// Continúa los borrados pendientes, por tramos y cediendo el paso: el CRM sigue
/// respondiendo aunque haya que quitar cien mil mensajes.
pub async fn resume(db: Db) {
    let _one = WORKING.lock().await;
    while let Some(job) = jobs().into_iter().next() {
        if let Err(e) = wipe(&db, job).await {
            // Se reintentará al arrancar o con la próxima retirada; la cuenta sigue oculta.
            eprintln!("correo: el borrado local de una cuenta no ha terminado: {e}");
            return;
        }
    }
}
async fn wipe(db: &Db, mut job: Job) -> Res<()> {
    let id = job.account;
    let rest = || tokio::time::sleep(std::time::Duration::from_millis(4));
    let mut seen: HashSet<String> = job.files.iter().cloned().collect();
    seen.extend(store().purge_outs(id)?);
    loop {
        let (n, shas) = store().purge(id, job.keep, 200)?;
        if n == 0 {
            break;
        }
        seen.extend(shas);
        // Si el proceso se para aquí, los adjuntos vistos no se pierden de vista.
        job.files = seen.iter().cloned().collect();
        let mut list = jobs();
        if let Some(j) = list.iter_mut().find(|j| j.account == id) {
            *j = job.clone();
        }
        save_jobs(&list)?;
        rest().await;
    }
    let left = store().census(id).messages;
    if left == 0 {
        while store().purge_keys(id, 2000)? {
            rest().await;
        }
    }
    files::discard(&store().orphans(seen)?);
    if left == 0 {
        // Aunque su operario la siga nombrando, no vuelve a aparecer sola.
        store().retire(&job.address, true)?;
        store().drop_account(id)?;
        bounce::sweep(db);
    } else {
        // Quedan los vinculados a fichas: la cuenta pasa a ser solo de consulta.
        store().edit_account(id, |a| {
            a.state = AccountState::Off;
            a.archive = true;
            a.sync.total = left;
        })?;
    }
    let mut list = jobs();
    list.retain(|j| j.account != id);
    save_jobs(&list)?;
    org::record(
        db,
        &job.by,
        org::Origin::Interface,
        org::Draft::new(org::Action::MailErase, job.address.clone()).change(
            count(job.messages as usize, "mensaje"),
            if left == 0 {
                "eliminados del CRM; nada se ha borrado en el proveedor".to_owned()
            } else {
                format!("{left} conservados por estar vinculados a fichas")
            },
        ),
    );
    Ok(())
}
