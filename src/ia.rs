//! Proveedores de inteligencia artificial de la empresa: una clave por proveedor, guardada
//! cifrada, y qué proveedor atiende cada función.
//!
//! Las claves viven en `ia.enc`, cifradas con la credencial `pulsepyme-agents`, y nunca vuelven al
//! navegador. El CRM no tiene red: genera y comprueba a través del operario `provider-worker`.
use super::*;
use crate::states::{choices, states};
use bots::provider::{Api, KeyHeader, Kind, Listing, Probe, url_ok};
use chacha20poly1305::{ChaCha20Poly1305, KeyInit, Nonce, aead::Aead};
use perms::{A, M};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{LazyLock, Mutex, OnceLock};

mod alta;
mod direccion;
pub(crate) mod fallos;
mod pages;
mod precios;
mod relevo;
pub(crate) mod trabajos;
pub use alta::ready;
pub use pages::{attempt, connect_block, page, save, start, status, tools};
pub(crate) use precios::{Used, cost_at};
pub use relevo::{
    COMPANY, Fault, Pause, Reply, Source, alerts, answering, candidates, names, order_names, pause,
};
use relevo::{PLACES, Standing};
pub(crate) use relevo::{ask, usable};

const FILE: &str = "ia.enc";
type Check<T> = Result<T, &'static str>;
const FAIL: &str = "No se pudo guardar la configuración privada";

// ── Catálogo ──
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Provider {
    pub clave: String,
    pub nombre: String,
    pub logo: String,
    /// Para quién es, en una línea que se pueda comprobar en `fuentes`.
    pub para: String,
    /// Qué se puede usar sin pagar y hasta dónde. Vacío, nada.
    pub gratis: String,
    /// Un modelo sin coste para quien no tiene saldo.
    pub gratis_modelo: String,
    /// Un servidor propio, en este equipo o en su red. `url` es la dirección que se propone.
    pub local: bool,
    /// Dominio en el que cada cliente tiene su propia dirección, si la quiere usar.
    pub zona: String,
    pub formato: Kind,
    pub url: String,
    pub modelos_url: String,
    pub modelos_formato: Listing,
    pub cabecera: KeyHeader,
    pub sugeridos: Vec<String>,
    /// Lo que cobra cada modelo, en dólares por millón de tokens: los que lee y los que escribe.
    pub precios: BTreeMap<String, [f64; 2]>,
    /// Campos que se añaden a cada petición.
    pub extra: Value,
    pub consola: String,
    /// Dónde se recarga la cuenta.
    pub saldo: String,
    pub limites: String,
    pub consumo_url: String,
    pub validacion_url: String,
    pub ayuda: Vec<String>,
    pub avisos: Vec<String>,
}
impl Provider {
    /// OpenAI y los compatibles hablan el mismo formato, cada uno en su dirección.
    fn kind(&self) -> Kind {
        match self.formato {
            own @ (Kind::Anthropic | Kind::Gemini) => own,
            _ => Kind::Compatible,
        }
    }
}
#[derive(Deserialize)]
struct File {
    /// El día en que se miraron las tarifas en la web de cada proveedor.
    #[serde(default)]
    tarifas: String,
    proveedores: Vec<Provider>,
}
fn file() -> Option<File> {
    serde_json::from_str(include_str!("ia/proveedores.json")).ok()
}
pub static CATALOG: LazyLock<Vec<Provider>> =
    LazyLock::new(|| file().map(|f| f.proveedores).unwrap_or_default());
/// De cuándo son las tarifas del catálogo.
pub fn priced() -> Option<chrono::NaiveDate> {
    file()?.tarifas.parse().ok()
}
pub fn provider(key: &str) -> Option<&'static Provider> {
    CATALOG.iter().find(|p| p.clave == key)
}
/// Funciones que pueden usar un proveedor propio en vez de la lista de la empresa.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Use {
    Assistant,
    Agents,
    MailClass,
    MailText,
}
const USES: [(Use, &str, &str, &str); 4] = [
    (
        Use::Assistant,
        "asistente",
        "Asistente general",
        "El chat del CRM. Recibe tu pregunta y un resumen de las fichas que puedes ver.",
    ),
    (
        Use::Agents,
        "agentes",
        "Agentes",
        "Proveedor propuesto al crear un agente. Cada agente puede usar otro.",
    ),
    (
        Use::MailClass,
        "correo_clasificar",
        "Clasificación de correo",
        "Resumir y analizar un mensaje: intención, tareas y categoría sugerida.",
    ),
    (
        Use::MailText,
        "correo_redactar",
        "Redacción de correos",
        "Proponer respuestas, mejorar, corregir y traducir borradores.",
    ),
];
impl Use {
    fn key(self) -> &'static str {
        USES.iter().find(|u| u.0 == self).map_or("", |u| u.1)
    }
}

// ── Cofre ──
states! {
    /// Resultado de la última comprobación de una clave: bien, o qué ha fallado.
    pub enum KeyState {
        Unchecked = "",
        Ok = "ok",
        Auth = "auth",
        Credit = "credit",
        Limit = "limit",
        Model = "model",
        Format = "format",
        Network = "network",
    }
}
impl KeyState {
    /// Dicho para una persona, con lo que hay que mirar si algo falla.
    fn explain(self) -> &'static str {
        match self {
            KeyState::Ok => "Clave comprobada",
            KeyState::Unchecked => "Sin comprobar",
            KeyState::Auth => {
                "El proveedor rechaza la clave. Puede estar mal copiada, caducada o sin permisos"
            }
            KeyState::Credit => "La cuenta del proveedor no tiene saldo",
            KeyState::Limit => "El proveedor ha alcanzado su límite de uso. Prueba más tarde",
            KeyState::Model => "El proveedor no reconoce la petición. Revisa la dirección",
            KeyState::Format => "La respuesta del proveedor no se entiende. Revisa la dirección",
            KeyState::Network | KeyState::Other(_) => "No se pudo conectar con el proveedor",
        }
    }
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Key {
    secret: String,
    /// La dirección que ha escrito quien administra. Vacía = la del catálogo.
    url: String,
    /// Quien administra dice que no puede cobrar: la cuenta es gratuita, o el servidor es suyo.
    free: bool,
    model: String,
    models: Vec<String>,
    checked: i64,
    state: KeyState,
    usage: String,
    saved: i64,
    by: String,
}
/// Un proveedor y el modelo que se le pide. Sin modelo, el predeterminado de su clave.
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pick {
    pub provider: String,
    pub model: String,
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Data {
    keys: BTreeMap<String, Key>,
    /// Las funciones que no siguen la lista de la empresa.
    uses: BTreeMap<String, Pick>,
    /// La lista de la empresa: sus proveedores, del principal a la última reserva.
    order: Vec<Pick>,
    pauses: BTreeMap<String, Pause>,
    /// Quién está contestando en lugar de quién.
    covering: BTreeMap<String, String>,
    /// Últimos relevos: cuándo y qué pasó.
    log: Vec<(i64, String)>,
}
impl Data {
    fn note(&mut self, now: i64, text: String) {
        self.log.insert(0, (now, text));
        self.log.truncate(30)
    }
}
struct Vault {
    cipher: ChaCha20Poly1305,
    data: Mutex<Data>,
}
static VAULT: OnceLock<Vault> = OnceLock::new();
impl Vault {
    fn open(key: &[u8]) -> Check<Vault> {
        let cipher = ChaCha20Poly1305::new_from_slice(key).map_err(|_| FAIL)?;
        let data = match std::fs::read(FILE) {
            Ok(bytes) => {
                let (nonce, body) = bytes.split_at_checked(12).ok_or(FAIL)?;
                let raw = cipher
                    .decrypt(Nonce::from_slice(nonce), body)
                    .map_err(|_| FAIL)?;
                serde_json::from_slice(&raw).map_err(|_| FAIL)?
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Data::default(),
            Err(_) => return Err(FAIL),
        };
        Ok(Vault {
            cipher,
            data: Mutex::new(data),
        })
    }
    fn edit(&self, f: impl FnOnce(&mut Data) -> Check<()>) -> Check<()> {
        let mut guard = self.data.lock().map_err(|_| FAIL)?;
        let mut data = guard.clone();
        f(&mut data)?;
        let mut nonce = [0u8; 12];
        getrandom::getrandom(&mut nonce).map_err(|_| FAIL)?;
        let raw = serde_json::to_vec(&data).map_err(|_| FAIL)?;
        let mut bytes = nonce.to_vec();
        bytes.extend(
            self.cipher
                .encrypt(Nonce::from_slice(&nonce), raw.as_slice())
                .map_err(|_| FAIL)?,
        );
        std::fs::write("ia.tmp", bytes).map_err(|_| FAIL)?;
        std::fs::rename("ia.tmp", FILE).map_err(|_| FAIL)?;
        *guard = data;
        Ok(())
    }
}
/// Abre el cofre al arrancar. Si el archivo no se puede leer con la clave actual (se ha
/// restaurado en otro servidor), el CRM arranca igual y las claves hay que volver a ponerlas.
pub fn init() {
    let Some(key) = env::var_os("CREDENTIALS_DIRECTORY")
        .and_then(|d| std::fs::read(std::path::PathBuf::from(d).join("pulsepyme-agents")).ok())
    else {
        return;
    };
    match Vault::open(&key) {
        Ok(v) => {
            let _ = VAULT.set(v);
        }
        Err(_) => {
            eprintln!("ia: no se pueden leer las claves guardadas; se apartan en ia.enc.ilegible");
            let _ = std::fs::rename(FILE, "ia.enc.ilegible");
            if let Ok(v) = Vault::open(&key) {
                let _ = VAULT.set(v);
            }
        }
    }
}
fn data() -> Data {
    VAULT
        .get()
        .and_then(|v| v.data.lock().ok().map(|d| d.clone()))
        .unwrap_or_default()
}
fn edit(f: impl FnOnce(&mut Data) -> Check<()>) -> Check<()> {
    VAULT.get().ok_or(FAIL)?.edit(f)
}

// ── Uso ──
/// El proveedor elegido para una función. Nada, si sigue la lista de la empresa.
pub fn own(u: Use) -> Option<String> {
    data().own(u).map(|p| p.provider)
}
pub fn name_of(key: &str) -> &'static str {
    match key {
        COMPANY => "Lista de la empresa",
        k => provider(k).map_or("Proveedor retirado", |p| p.nombre.as_str()),
    }
}
pub fn logo_of(key: &str) -> &'static str {
    provider(key).map_or("", |p| p.logo.as_str())
}
/// Proveedores con clave guardada: (clave, nombre).
pub fn connected() -> Vec<(String, &'static str)> {
    data()
        .keys
        .keys()
        .filter_map(|k| provider(k).map(|p| (k.clone(), p.nombre.as_str())))
        .collect()
}
/// Estado resumido para el centro de integraciones: (resultado, última comprobación, modelo).
pub fn state(key: &str) -> Option<(KeyState, i64, String)> {
    data()
        .keys
        .get(key)
        .map(|k| (k.state, k.checked, k.model.clone()))
}
/// Datos completos de un proveedor para una petición. La clave solo sale hacia el operario.
pub(crate) fn resolve(key: &str, model: &str) -> Check<Api> {
    let p = provider(key).ok_or("El proveedor de IA ya no está disponible")?;
    let d = data();
    let k = d
        .keys
        .get(key)
        .ok_or("Falta la clave de este proveedor. Añádela en Ajustes → Inteligencia artificial")?;
    let model = if model.is_empty() { &k.model } else { model };
    if model.is_empty() {
        return Err("Elige un modelo para este proveedor en Ajustes → Inteligencia artificial");
    }
    let place = p.place(&k.url);
    let api = Api {
        kind: p.kind(),
        url: place.write,
        model: model.into(),
        secret: k.secret.clone(),
        home: place.home,
        extra: p.extra.clone(),
        ..Default::default()
    };
    api.validate()?;
    Ok(api)
}
/// Genera un texto para una función, con el proveedor que pueda darlo. `mail`: la petición lleva algo
/// sacado de un correo.
pub async fn complete(db: &Database, u: Use, prompt: String, mail: bool) -> Result<String, String> {
    let name = match u {
        Use::Assistant => "Asistente",
        Use::Agents => "Agentes",
        Use::MailClass | Use::MailText => "Asistente de correo",
    };
    let source = Source {
        name,
        waits: true,
        mail,
    };
    let own = data().own(u);
    ask(db, source, own, &prompt).await.map(|r| r.text)
}
/// Proveedores que pueden recibir contenido de correos, en orden estable. Se compara con lo que la
/// empresa autorizó: cambiar de proveedor, o añadir uno de reserva, exige autorizar de nuevo.
///
/// Uno con servidor propio cuenta con su dirección: llevar los correos a otro sitio es otra decisión.
pub fn mail_providers() -> String {
    let d = data();
    let place = |k: String| match d.keys.get(&k) {
        Some(key) if !key.url.is_empty() => format!("{k}@{}", key.url),
        _ => k,
    };
    let mut v: Vec<String> = mail_chain().into_iter().map(place).collect();
    v.sort();
    v.dedup();
    v.join("+")
}
/// ¿Están autorizados para el correo todos los que pueden contestar a esta función? Solo entonces puede
/// llevar lo que se ha sacado de un correo.
pub fn may_know_mail(u: Use) -> bool {
    let mail = mail_chain();
    mail::ready()
        && mail::rules::ai_open()
        && relevo::candidates(u).iter().all(|k| mail.contains(k))
}
fn mail_chain() -> Vec<String> {
    let d = data();
    [Use::MailClass, Use::MailText]
        .iter()
        .flat_map(|u| d.chain(d.own(*u)))
        .map(|p| p.provider)
        .collect()
}
/// Sus nombres. Con servidor propio, también cuál: es lo que se autoriza.
pub fn mail_names() -> String {
    let d = data();
    relevo::phrase(mail_chain().into_iter().map(|k| {
        let url = d.keys.get(&k).map_or("", |key| &key.url);
        match url.split("://").nth(1).and_then(|v| v.split('/').next()) {
            Some(host) => format!("{} ({host})", name_of(&k)),
            None => name_of(&k).to_owned(),
        }
    }))
}

// ── Pantalla ──
choices! {
    /// Lo que se puede pedir en la pantalla de proveedores.
    enum IaOp {
        /// Guardar o sustituir la clave de un proveedor.
        Key = "clave",
        Test = "probar",
        Model = "modelo",
        Remove = "retirar",
        /// Qué proveedor usa cada función.
        Uses = "usos",
        /// Los proveedores de la empresa, por orden.
        Order = "orden",
        /// Quitar la pausa de un proveedor.
        Release = "reanudar",
    }
}
fn may() -> bool {
    team::can(M::Agentes, A::Configurar) && !team::preview() && !team::agent()
}
/// Saldo o límites, si el proveedor los da con la propia clave.
fn usage(v: &Value) -> String {
    // DeepSeek: {"balance_infos":[{"currency":"USD","total_balance":"1.20"}]}
    if let Some(b) = v["balance_infos"].as_array().and_then(|a| a.first()) {
        return format!(
            "Saldo: {} {}",
            b["total_balance"].as_str().unwrap_or("?"),
            b["currency"].as_str().unwrap_or_default()
        );
    }
    // Ollama: {"included":{"balance_usd":1.5},"purchased":{"balance_usd":0}}
    let money = |v: &Value| v.as_f64().or_else(|| v.as_str()?.parse().ok());
    if let Some(a) = money(&v["included"]["balance_usd"]) {
        let b = money(&v["purchased"]["balance_usd"]).unwrap_or(0.0);
        return format!("Saldo: {:.2} USD", a + b);
    }
    let d = &v["data"];
    // Kimi: {"data":{"available_balance":49.58,"cash_balance":3.0}}
    if let Some(a) = d["available_balance"].as_f64() {
        return format!("Saldo: {a:.2} USD");
    }
    // OpenRouter: {"data":{"usage":0.5,"limit":10,"limit_remaining":9.5}}
    if let Some(u) = d["usage"].as_f64() {
        return match d["limit_remaining"].as_f64() {
            Some(r) => format!("Consumido: {u:.2} USD · Disponible: {r:.2} USD"),
            None => format!("Consumido: {u:.2} USD · Sin límite en la clave"),
        };
    }
    String::new()
}
async fn probe(key: &str) -> Check<()> {
    let p = provider(key).ok_or("Proveedor desconocido")?;
    let k = data().keys.get(key).cloned().ok_or("Falta la clave")?;
    let place = p.place(&k.url);
    let ask = Probe {
        // Lo que la clave sola no demuestra se pregunta en la dirección del catálogo, no en otra.
        check_url: if p.validacion_url == p.modelos_url {
            place.models.clone()
        } else {
            p.validacion_url.clone()
        },
        models_url: place.models,
        format: p.modelos_formato,
        header: p.cabecera,
        usage_url: p.consumo_url.clone(),
        secret: k.secret.clone(),
        home: place.home,
    };
    let payload = serde_json::to_vec(&json!({"probe": ask})).map_err(|_| FAIL)?;
    let v = bots::worker_call(payload, 262_144)
        .await
        .unwrap_or_else(|| json!({"error": "network"}));
    edit(|d| {
        // Puede haberse sustituido mientras se comprobaba: el resultado ya no vale.
        let same = |x: &&mut Key| x.secret == k.secret && x.url == k.url;
        let Some(k) = d.keys.get_mut(key).filter(same) else {
            return Ok(());
        };
        k.checked = Utc::now().timestamp();
        match v["error"].as_str() {
            // Los códigos son los del operario; con otro, no consta que haya habido conexión.
            Some(e) => k.state = KeyState::parse(e).unwrap_or(KeyState::Network),
            None => {
                // Alguien la acaba de probar o de cambiar: se le vuelve a preguntar.
                d.pauses.remove(key);
                k.state = KeyState::Ok;
                k.models = v["models"]
                    .as_array()
                    .map(|l| {
                        l.iter()
                            .filter_map(|x| x.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                k.usage = usage(&v["usage"]);
                if k.model.is_empty() {
                    k.model = p.first_model(&k.models)
                }
            }
        }
        Ok(())
    })
}
impl Provider {
    /// El primero sugerido que la clave puede usar de verdad. En un servidor propio están los que haya
    /// instalado cada uno: vale cualquiera que escriba.
    fn first_model(&self, models: &[String]) -> String {
        let known = self.sugeridos.iter().find(|m| models.contains(m));
        let own = || models.iter().find(|m| self.local && !m.contains("embed"));
        known.or_else(own).cloned().unwrap_or_default()
    }
}
fn model_ok(m: &str) -> bool {
    m.len() <= 160
        && !m.contains("..")
        && m.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-:/@".contains(&b))
}
/// Guarda la clave de un proveedor y, si es un servidor propio, su dirección. Todavía sin comprobar.
fn keep_key(p: &str, secret: &str, address: &str, free: bool) -> Check<()> {
    let known = provider(p).ok_or("Proveedor desconocido")?;
    let none = known.local && secret.is_empty();
    if !none
        && (!(8..=4096).contains(&secret.len()) || !secret.bytes().all(|b| b.is_ascii_graphic()))
    {
        return Err("Esa clave no es válida: cópiala entera, sin espacios");
    }
    let url = known.address(address)?;
    edit(|d| {
        let old = d.keys.remove(p).unwrap_or_default();
        d.keys.insert(
            p.to_owned(),
            Key {
                secret: secret.to_owned(),
                // En otro servidor los modelos son otros.
                model: if old.url == url {
                    old.model
                } else {
                    String::new()
                },
                url,
                free: free && known.may_be_free(),
                saved: Utc::now().timestamp(),
                by: team::login(),
                ..Default::default()
            },
        );
        // La pausa era de la clave anterior.
        d.pauses.remove(p);
        d.settle();
        Ok(())
    })
}
/// Hace lo que se pide con las claves y los usos, y devuelve lo que se le dice a la persona. `None`
/// si la operación o el proveedor no existen.
async fn change(db: &Database, p: &str, f: &org::Fields) -> Option<String> {
    let back = |text: &str| Some(text.to_owned());
    let log = |action: org::Action, target: &str, text: String| {
        org::record(
            db,
            &team::login(),
            org::Origin::Interface,
            org::Draft::new(action, target.to_owned()).change("", text),
        )
    };
    let op = IaOp::parse(f.get("op"));
    let known = match op {
        IaOp::Uses | IaOp::Order => true,
        _ => provider(p).is_some(),
    };
    if !known {
        return None;
    }
    let name = name_of(p);
    match op {
        IaOp::Key => {
            if let Err(e) = keep_key(p, f.get("clave"), f.get("url"), f.get("gratis") == "si") {
                return back(e);
            }
            log(org::Action::AiKey, name, "clave guardada".into());
            let _ = probe(p).await;
            back(&format!(
                "{name}: {}",
                state(p).unwrap_or_default().0.explain()
            ))
        }
        IaOp::Test => {
            let _ = probe(p).await;
            back(&format!(
                "{name}: {}",
                state(p).unwrap_or_default().0.explain()
            ))
        }
        IaOp::Model => {
            let m = f.get("modelo").to_owned();
            if !model_ok(&m) {
                return back("Revisa el nombre del modelo");
            }
            let r = edit(|d| {
                d.keys.get_mut(p).ok_or("Falta la clave")?.model = m.clone();
                d.remodel();
                Ok(())
            });
            log(org::Action::AiModel, name, m);
            back(r.err().unwrap_or("Modelo guardado"))
        }
        IaOp::Remove => {
            if f.get("confirmar") != "si" {
                return back("Marca la casilla de confirmación");
            }
            let r = edit(|d| {
                d.keys.remove(p);
                d.settle();
                d.pauses.remove(p);
                d.covering.retain(|k, by| k != p && by != p);
                Ok(())
            });
            log(org::Action::AiKey, name, "clave retirada".into());
            back(r.err().unwrap_or("Clave retirada"))
        }
        IaOp::Uses => {
            let mut said = vec![];
            for (_, key, label, _) in USES {
                let (who, model) = (f.get(&format!("u.{key}")), f.get(&format!("m.{key}")));
                if !who.is_empty() && !data().has(who) {
                    return back("Conecta primero ese proveedor");
                }
                if !model_ok(model) {
                    return back("Revisa el nombre del modelo");
                }
                said.push(format!(
                    "{label}: {}",
                    if who.is_empty() {
                        "la lista de la empresa"
                    } else {
                        name_of(who)
                    }
                ));
            }
            let r = edit(|d| {
                for (_, key, _, _) in USES {
                    let (who, model) = (f.get(&format!("u.{key}")), f.get(&format!("m.{key}")));
                    d.uses.remove(key);
                    if !who.is_empty() {
                        let pick = Pick {
                            provider: who.into(),
                            model: model.into(),
                        };
                        d.uses.insert(key.into(), pick);
                    }
                }
                d.remodel();
                Ok(())
            });
            log(
                org::Action::AiUses,
                "Inteligencia artificial",
                said.join(" · "),
            );
            back(r.err().unwrap_or("Guardado"))
        }
        IaOp::Order => {
            let mut order: Vec<Pick> = vec![];
            for n in 1..=PLACES {
                let (who, model) = (f.get(&format!("p{n}")), f.get(&format!("m{n}")));
                if who.is_empty() {
                    continue;
                }
                if !data().has(who) {
                    return back("Conecta primero ese proveedor");
                }
                if !model_ok(model) {
                    return back("Revisa el nombre del modelo");
                }
                let pick = Pick {
                    provider: who.to_owned(),
                    model: model.to_owned(),
                };
                if !order.contains(&pick) {
                    order.push(pick)
                }
            }
            if order.is_empty() {
                return back("Deja al menos un proveedor en la lista");
            }
            let said: Vec<&str> = order.iter().map(|p| name_of(&p.provider)).collect();
            let said = said.join(" → ");
            let r = edit(|d| {
                d.order = order;
                d.covering.clear();
                d.remodel();
                Ok(())
            });
            log(org::Action::AiUses, "Orden de los proveedores", said);
            back(r.err().unwrap_or("Orden guardado"))
        }
        IaOp::Release => {
            let r = relevo::release(p);
            log(org::Action::AiUses, name, "pausa quitada".into());
            back(
                r.err()
                    .unwrap_or("Se le volverá a preguntar desde la próxima petición"),
            )
        }
        IaOp::Unknown => None,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn catalogo_valido() {
        let raw: File = serde_json::from_str(include_str!("ia/proveedores.json")).unwrap();
        for k in "openai anthropic gemini deepseek mistral xai openrouter ollama groq qwen kimi zai cohere perplexity together huggingface cerebras minimax ollama-local lmstudio llamacpp compatible".split(' ')
        {
            assert!(raw.proveedores.iter().any(|p| p.clave == k), "falta {k}");
        }
        for p in &raw.proveedores {
            // Una errata en el catálogo se trataría como un proveedor compatible con OpenAI.
            assert!(!matches!(p.formato, Kind::Other(_)), "{}", p.clave);
            assert!(!matches!(p.modelos_formato, Listing::Other(_)));
            assert!(!matches!(p.cabecera, KeyHeader::Other(_)));
            assert!(!p.para.is_empty() && !p.ayuda.is_empty(), "{}", p.clave);
            let own = if p.local { "http://localhost:1/v1" } else { "" };
            if !p.local {
                assert!(url_ok(&p.modelos_url), "{}", p.clave);
                assert!(p.consola.starts_with("https://") && p.saldo.starts_with("https://"));
            }
            assert!(p.consumo_url.is_empty() || url_ok(&p.consumo_url));
            assert!(p.validacion_url.is_empty() || url_ok(&p.validacion_url));
            let place = p.place(own);
            let api = Api {
                kind: p.kind(),
                url: place.write,
                home: place.home,
                model: "modelo-1".into(),
                secret: "clave-ficticia".into(),
                extra: p.extra.clone(),
                ..Default::default()
            };
            assert!(api.validate().is_ok(), "{}", p.clave);
            assert!(brand::find(&p.logo).is_some(), "logo {}", p.logo);
        }
    }
    #[test]
    fn cofre_cifrado_y_atado_a_su_clave() {
        let v = Vault {
            cipher: ChaCha20Poly1305::new_from_slice(&[7; 32]).unwrap(),
            data: Mutex::default(),
        };
        let dir = std::env::temp_dir().join(format!("ia-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let body = serde_json::to_vec(&Data {
            keys: BTreeMap::from([(
                "openai".to_owned(),
                Key {
                    secret: "clave-CENTINELA".into(),
                    ..Default::default()
                },
            )]),
            ..Default::default()
        })
        .unwrap();
        let sealed = v
            .cipher
            .encrypt(Nonce::from_slice(&[1; 12]), body.as_slice())
            .unwrap();
        assert!(!String::from_utf8_lossy(&sealed).contains("CENTINELA"));
        let other = ChaCha20Poly1305::new_from_slice(&[8; 32]).unwrap();
        assert!(
            other
                .decrypt(Nonce::from_slice(&[1; 12]), sealed.as_slice())
                .is_err()
        );
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn saldos() {
        assert_eq!(
            usage(&json!({"balance_infos":[{"currency":"USD","total_balance":"1.20"}]})),
            "Saldo: 1.20 USD"
        );
        assert!(usage(&json!({"data":{"usage":0.5,"limit_remaining":9.5}})).contains("9.50"));
        assert_eq!(
            usage(&json!({"code":0,"data":{"available_balance":49.588,"cash_balance":3.0}})),
            "Saldo: 49.59 USD"
        );
        assert_eq!(usage(&Value::Null), "");
    }
}
