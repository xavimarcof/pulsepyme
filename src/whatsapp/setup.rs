//! Conectar el número de la empresa, comprobar que va y desconectarlo.
use super::*;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use store::Desk;

/// El último fallo de la conexión, en `STATE`: que ha caducado la clave o que Meta no puede cobrar.
const FAULT: &str = "fallo";

choices! {
    pub enum SetupOp {
        Save = "guardar",
        /// Activar el número en Meta con un PIN.
        Register = "activar",
        /// Volver a preguntar cómo está y qué plantillas hay.
        Check = "comprobar",
        Remove = "quitar",
    }
}
/// Lo que se escribe para conectarlo.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Asked {
    pub op: SetupOp,
    pub phone: String,
    pub waba: String,
    pub token: String,
    pub secret: String,
    pub pin: String,
}
/// Cómo está el número, según Meta.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Standing {
    pub status: String,
    pub quality: String,
    /// Meta manda aquí lo que pasa en esta cuenta.
    pub linked: bool,
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Fault {
    pub at: i64,
    pub why: String,
}
pub(super) fn standing(db: &Database) -> Standing {
    store::state(db, "numero").unwrap_or_default()
}
pub(super) fn fault(db: &Database) -> Option<Fault> {
    let f: Fault = store::state(db, FAULT).unwrap_or_default();
    (f.at > 0).then_some(f)
}
/// Cuándo mandó Meta algo por última vez.
pub(super) fn heard(db: &Database) -> i64 {
    store::state(db, "aviso").unwrap_or_default()
}
/// ¿Está conectado, y va bien? Para el centro de integraciones.
pub fn going(db: &Database) -> Option<bool> {
    on().then(|| fault(db).is_none())
}
/// El número conectado, para enseñarlo.
pub fn state_line() -> String {
    let k = keys();
    match k.name.as_str() {
        "" => k.number,
        name => format!("{name} · {}", k.number),
    }
}
/// Ha salido uno: lo que fallaba ya no falla.
pub(super) fn well(d: &mut Desk) -> Res<()> {
    if d.state::<Fault>(FAULT)?.at > 0 {
        d.set(FAULT, &Fault::default())?
    }
    Ok(())
}
/// Apunta el fallo si es de la conexión y no de ese mensaje.
pub(super) fn ill(d: &mut Desk, answer: &Answer) -> Res<()> {
    let code = answer.fault();
    if matches!(
        code,
        190 | 10 | 200..=299 | 131042 | 131031 | 368 | 131045 | 133010
    ) {
        let f = Fault {
            at: org::now(),
            why: told(answer),
        };
        d.set(FAULT, &f)?
    }
    Ok(())
}
fn ask(way: Way, token: &str, path: String) -> Order {
    Order {
        way,
        token: token.into(),
        path,
        ..Default::default()
    }
}
fn number(text: &str) -> bool {
    (5..=25).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())
}
fn record(db: &Database, what: &str) -> Res<()> {
    store::change(db, |d| {
        let draft = org::Draft::new(org::Action::Whatsapp, "WhatsApp").change("", what);
        org::note(d.tx, &team::login(), org::Origin::Interface, draft)
    })
}
/// Pregunta a Meta por el número y, si es de esa cuenta, se queda con él. Lo que se deja en blanco sigue como
/// estaba.
pub(super) async fn connect(db: &Database, a: Asked) -> Result<(), Halt> {
    let was = keys();
    let keep = |new: &str, old: &str| {
        let new = new.trim();
        if new.is_empty() { old } else { new }.to_owned()
    };
    let mut k = Keys {
        phone: keep(&a.phone, &was.phone),
        waba: keep(&a.waba, &was.waba),
        token: keep(&a.token, &was.token),
        secret: keep(&a.secret, &was.secret),
        ..was.clone()
    };
    if !number(&k.phone) {
        return no(
            "phone",
            "Copia el identificador del número: son solo cifras, y no es el teléfono",
        );
    }
    if !number(&k.waba) {
        return no(
            "waba",
            "Copia el identificador de la cuenta de WhatsApp: son solo cifras",
        );
    }
    if !(20..=2000).contains(&k.token.len()) || !k.token.bytes().all(|b| b.is_ascii_graphic()) {
        return no("token", "Copia entera la clave de acceso");
    }
    if k.secret.len() != 32 || !k.secret.bytes().all(|b| b.is_ascii_hexdigit()) {
        return no(
            "secret",
            "Copia la clave secreta de la aplicación: son 32 letras y cifras",
        );
    }
    if k.verify.is_empty() {
        let mut bytes = [0u8; 24];
        getrandom::getrandom(&mut bytes).map_err(err)?;
        k.verify = URL_SAFE_NO_PAD.encode(bytes)
    }
    let state = look(&mut k).await?;
    // Sin esto Meta comprueba la dirección, pero puede no mandar nada.
    let path = format!("{}/subscribed_apps", k.waba);
    let linked = wire::call(&ask(Way::Post, &k.token, path), &[])
        .await
        .good();
    let known = Standing { linked, ..state };
    let vault = VAULT.get().ok_or(Halt::Broken)?;
    vault
        .edit(|own| {
            *own = k.clone();
            Ok(())
        })
        .map_err(|e| Halt::No("", e.into()))?;
    store::change(db, |d| {
        d.set("numero", &known)?;
        d.set(FAULT, &Fault::default())
    })?;
    record(
        db,
        if was.phone.is_empty() {
            "Conectado"
        } else {
            "Conexión cambiada"
        },
    )?;
    templates::refresh(db).await?;
    Ok(())
}
/// Lo que dice Meta del número. Aprende cómo se llama y cuál es.
async fn look(k: &mut Keys) -> Result<Standing, Halt> {
    let fields = "display_phone_number,verified_name,quality_rating,status";
    let path = format!("{}?fields={fields}", k.phone);
    let got = wire::call(&ask(Way::Get, &k.token, path), &[]).await;
    if !got.good() {
        return match (got.code, got.fault()) {
            (UNREACHED | UNKNOWN, _) => no("", told(&got)),
            (_, 190) => no("token", "Meta dice que esa clave no vale o ha caducado"),
            (_, 100) => no(
                "phone",
                "Con esa clave no se encuentra ese número. Comprueba el identificador y que la clave tenga acceso a la cuenta de WhatsApp",
            ),
            _ => no("", format!("Meta no lo ha aceptado. {}", told(&got))),
        };
    }
    let path = format!("{}/phone_numbers?fields=id&limit=100", k.waba);
    let own = wire::call(&ask(Way::Get, &k.token, path), &[]).await;
    if !own.good() {
        return match own.code {
            UNREACHED | UNKNOWN => no("", told(&own)),
            _ => no(
                "waba",
                "Con esa clave no se puede abrir esa cuenta de WhatsApp. Comprueba el identificador y los permisos de la clave",
            ),
        };
    }
    let list = own.body["data"].as_array().cloned().unwrap_or_default();
    if !list.iter().any(|n| n["id"].as_str() == Some(&k.phone)) {
        return no("waba", "Ese número no es de esa cuenta de WhatsApp");
    }
    let word = |key: &str| -> String {
        let text = got.body[key].as_str().unwrap_or_default();
        tidy(text).chars().take(80).collect()
    };
    k.number = word("display_phone_number");
    k.name = word("verified_name");
    Ok(Standing {
        status: word("status"),
        quality: word("quality_rating"),
        linked: false,
    })
}
pub(super) async fn check(db: &Database) -> Result<(), Halt> {
    let mut k = keys();
    if k.phone.is_empty() {
        return Err(Halt::Missing);
    }
    let state = look(&mut k).await?;
    let path = format!("{}/subscribed_apps", k.waba);
    let linked = wire::call(&ask(Way::Post, &k.token, path), &[])
        .await
        .good();
    let vault = VAULT.get().ok_or(Halt::Broken)?;
    vault
        .edit(|own| {
            // Mientras se preguntaba puede haberse cambiado.
            if own.phone == k.phone {
                (own.name, own.number) = (k.name.clone(), k.number.clone())
            }
            Ok(())
        })
        .map_err(|e| Halt::No("", e.into()))?;
    store::change(db, |d| {
        d.set("numero", &Standing { linked, ..state })?;
        d.set(FAULT, &Fault::default())
    })?;
    Ok(templates::refresh(db).await?)
}
/// Un número nuevo no manda nada hasta que se activa.
pub(super) async fn register(db: &Database, pin: &str) -> Result<(), Halt> {
    let pin = pin.trim();
    if pin.len() != 6 || !pin.bytes().all(|b| b.is_ascii_digit()) {
        return no("pin", "El PIN son 6 cifras");
    }
    let k = keys();
    if k.phone.is_empty() {
        return Err(Halt::Missing);
    }
    let order = Order {
        body: json!({"messaging_product": "whatsapp", "pin": pin}),
        ..ask(Way::Post, &k.token, format!("{}/register", k.phone))
    };
    let got = wire::call(&order, &[]).await;
    if !got.good() {
        return match got.fault() {
            133005 => no(
                "pin",
                "Ese no es el PIN de este número. Es el de la verificación en dos pasos",
            ),
            133006 => no(
                "",
                "Antes hay que verificar el número en Meta, con el código que manda por SMS o por llamada",
            ),
            133015 | 133016 => no(
                "",
                "Meta no deja probar más por ahora. Vuelve a intentarlo más tarde",
            ),
            _ => no("", told(&got)),
        };
    }
    record(db, "Número activado")?;
    check(db).await
}
/// Olvida las claves. Lo hablado se queda.
pub(super) async fn disconnect(db: &Database) -> Result<(), Halt> {
    let k = keys();
    if k.phone.is_empty() {
        return Ok(());
    }
    let vault = VAULT.get().ok_or(Halt::Broken)?;
    vault
        .edit(|own| {
            *own = Keys::default();
            Ok(())
        })
        .map_err(|e| Halt::No("", e.into()))?;
    store::change(db, |d| {
        d.set("numero", &Standing::default())?;
        d.set(FAULT, &Fault::default())?;
        d.set("aviso", &0)
    })?;
    record(db, "Desconectado")?;
    // Si no contesta, da igual: sin el secreto, lo que mande ya no entra.
    let path = format!("{}/subscribed_apps", k.waba);
    wire::call(&ask(Way::Delete, &k.token, path), &[]).await;
    Ok(())
}
pub(super) struct Hook {
    /// La dirección que se copia en Meta, y la clave con la que la comprueba.
    pub url: String,
    pub verify: String,
    /// Meta solo llama a una dirección de internet con https.
    pub reachable: bool,
}
pub(super) fn hook() -> Hook {
    let origin = env::var("CRM_ORIGIN").unwrap_or_default();
    Hook {
        reachable: origin.starts_with("https://") && !origin.ends_with(".ts.net"),
        url: origin + HERE_HOOK,
        verify: keys().verify,
    }
}
pub(super) const HERE_HOOK: &str = "/crm/hooks/whatsapp";
