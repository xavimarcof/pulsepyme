//! La conexión con Gmail. El conector, un proceso aparte, guarda las credenciales; aquí solo se conoce
//! la dirección de cada cuenta.
use super::store::{Account, AccountState, Operator};
use super::*;
use crate::states::choices;
use serde_json::{Value, json};

mod pages;
pub use pages::{action, callback, tools};

choices! {
    /// Pasos de la conexión de una cuenta de Google.
    pub(crate) enum GoogleOp {
        /// Ir a Google a autorizar la cuenta, o a ampliar el permiso.
        Start = "start",
        /// Canjear lo que Google ha devuelto.
        Finish = "finish",
    }
}
/// A dónde vuelve Google después de autorizar una cuenta.
pub const BACK: &str = "/crm/ajustes/correo/google/retorno";

async fn ask(request: Value) -> Result<Value, provider::Fail> {
    provider::call(Operator::Gmail, request, 60, 1 << 20).await
}
/// ¿Puede esta persona conectar cuentas de Google?
fn may() -> bool {
    connect::may()
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Action {
    op: GoogleOp,
    email: String,
    code: String,
    state: String,
    error: String,
    confirm: String,
    modify: String,
}
/// Lo que se ha conseguido.
enum Done {
    /// Hay que seguir en esta dirección, que es la del inicio de sesión de Google.
    Leave(String),
    /// La cuenta está conectada. Si es nueva, sin acceso para nadie; si ya existía, con el que
    /// tenía. Falta su número si no ha llegado a registrarse.
    Connected(Option<u64>),
}
/// Por qué no se ha hecho.
enum Halt {
    /// Lo que llega no vale.
    Invalid,
    /// Esa dirección no se puede conectar ahora: se explica con estas palabras.
    Taken(String),
    /// El conector no lo ha hecho.
    Failed(provider::Fail),
    /// La dirección que ha dado el conector no es la de Google.
    Untrusted,
}
/// Solo se sale del CRM hacia el inicio de sesión de Google (o hacia el propio CRM en las
/// pruebas, donde el conector es un simulador).
pub(crate) fn trusted(url: &str) -> bool {
    let origin = env::var("CRM_ORIGIN").unwrap_or_default();
    url.starts_with("https://accounts.google.com/o/oauth2/v2/auth?")
        || (!origin.is_empty() && url.starts_with(&format!("{origin}{BACK}?")))
}
/// Por qué no se puede conectar esta dirección con Google. Una que ya entra con Google sí: es
/// volver a autorizarla.
fn refused(address: &str) -> Option<String> {
    let known = store().account_by_address(address);
    connect::taken(address)
        .filter(|_| !known.is_some_and(|a| a.active() && a.provider == Operator::Gmail))
}
/// Conecta una cuenta de Google o amplía su permiso. `session` es la sesión de
/// quien lo pide: el conector solo canjea lo que empezó ella. Quien llama ya ha comprobado el
/// permiso.
async fn perform(db: &Database, session: String, a: Action) -> Result<Done, Halt> {
    match a.op {
        GoogleOp::Start => {
            let email = a.email.trim().to_ascii_lowercase();
            let wider = a.modify == "1";
            if !address_ok(&email) || (wider && a.confirm != "yes") {
                return Err(Halt::Invalid);
            }
            if let Some(why) = refused(&email) {
                return Err(Halt::Taken(why));
            }
            // El permiso de modificación solo se pide a propósito, cuenta a cuenta, y el
            // conector lo rechaza si la instalación no lo tiene autorizado.
            let extra: Vec<&str> = if wider { vec!["gmail.modify"] } else { vec![] };
            let v = ask(json!({"op":"start","email":email,"session":session,"extra":extra}))
                .await
                .map_err(Halt::Failed)?;
            match v["url"].as_str().filter(|u| trusted(u)) {
                Some(url) => Ok(Done::Leave(url.to_owned())),
                None => Err(Halt::Untrusted),
            }
        }
        GoogleOp::Finish => {
            let v = ask(json!({"op":"finish","code":a.code,"state":a.state,"session":session}))
                .await
                .map_err(Halt::Failed)?;
            let address = v["address"].as_str().unwrap_or_default();
            connected(db, &address.to_ascii_lowercase()).await
        }
        GoogleOp::Unknown => Err(Halt::Invalid),
    }
}
/// La cuenta recién autorizada se registra sin acceso para nadie; una que ya existía y estaba
/// desconectada vuelve a estar activa con su correo intacto.
async fn connected(db: &Database, address: &str) -> Result<Done, Halt> {
    if !address_ok(address) {
        return Err(Halt::Failed(provider::Fail::new("account")));
    }
    if let Some(why) = refused(address) {
        return Err(Halt::Taken(why));
    }
    // Si se eliminó del CRM en su día, alguien acaba de pedir que vuelva.
    let _ = store().retire(address, false);
    if let Some(old) = store().account_by_address(address) {
        // Entraba con contraseña: los mensajes guardados valen; su posición y sus números, no.
        let moved = old.provider != Operator::Gmail;
        let _ = store().edit_account(old.id, |x: &mut Account| {
            x.archive = false;
            x.state = AccountState::Ok;
            x.provider = Operator::Gmail;
            x.sync.error.clear();
            x.sync.fails = 0;
            if moved {
                x.proto = store::Proto::Usual;
                x.brand.clear();
                x.sync.cursor.clear();
                x.sync.ready = false;
                x.sync.done = 0;
                x.sync.cut = false;
            }
        });
        while moved && store().unseat_all(old.id).unwrap_or(0) > 0 {
            tokio::task::yield_now().await;
        }
    }
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(org::Action::MailAccount, address.to_owned())
            .change("", "conectada con Google"),
    );
    setup::discover().await;
    Ok(Done::Connected(
        store().account_by_address(address).map(|a| a.id),
    ))
}
