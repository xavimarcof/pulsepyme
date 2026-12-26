//! Acceso al CRM: correo, contraseña y código de la aplicación autenticadora, siempre los tres.
//!
//! La única excepción es una instalación de prueba (`org::local`), a la que solo se llega desde el
//! propio ordenador: ahí la aplicación se puede dejar para luego. La cuenta queda sin semilla, y en
//! cualquier otra instalación una cuenta sin semilla no abre ninguna sesión hasta que vincula la suya.
//!
//! Aquí están las sesiones, el límite de intentos y lo que comparten los pasos de `steps`, que son
//! los que se dan para entrar. Las sesiones, los pasos a medias y los intentos viven solo en la
//! memoria del proceso. La contraseña y el segundo factor de cada persona se guardan cifrados en
//! una base propia (`store`), y de la contraseña, solo su huella (`secret`).
use super::*;
use crate::states::choices;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use chacha20poly1305::ChaCha20Poly1305;
use sha2::{Digest, Sha256};
use std::{collections::HashMap, sync::Mutex, time::Instant};
use totp_rs::{Algorithm, TOTP};

mod pages;
mod secret;
mod steps;
mod store;
pub(crate) use pages::{Net, cookie};
pub use pages::{
    accept, invitation, login, logout, own, pending, proof, protect, unproven, verify,
};
use steps::Door;

const TTL: u64 = 8 * 3600;
const IDLE: u64 = 30 * 60;
/// Lo que se tiene para terminar de entrar o de vincular la aplicación.
const STEP: u64 = 10 * 60;
/// Fallos que se admiten, y durante cuánto tiempo cuentan.
const TRIES: usize = 5;
const PAUSE: u64 = 5 * 60;
/// Lo que se espera para anotar un bloqueo, ya contestada la petición.
const LATER: std::time::Duration = std::time::Duration::from_secs(1);
/// Correos distintos con fallos recientes que se llevan a la vez. Más es un ataque.
const CROWD: usize = 5000;
/// Lo que un navegador en el que se ha entrado sigue siendo conocido.
const KNOWN: i64 = 180 * 86400;
/// Con qué se cifra esa señal, para que no valga como otra cosa.
const SIGNAL: &str = "navegador conocido";
/// No se puede atender: falla la base, el cifrado o el generador de azar.
#[derive(Debug)]
struct Unavailable;
type Answer<T> = Result<T, Unavailable>;
#[derive(Serialize, Deserialize, Clone)]
struct Account {
    /// La clave de su aplicación autenticadora. Vacía en quien la ha dejado para luego.
    seed: Vec<u8>,
    last: u64,
    recovery: Vec<String>,
    /// Huella de la contraseña.
    password: String,
    /// Cuándo se puso la contraseña.
    changed: i64,
}
impl Account {
    /// ¿Tiene vinculada una aplicación autenticadora?
    fn linked(&self) -> bool {
        !self.seed.is_empty()
    }
}
struct Session {
    user: String,
    born: Instant,
    seen: Instant,
    /// Identificador público de la sesión, para poder cerrarla a distancia.
    id: String,
    started: i64,
    device: String,
    /// Última vez que demostró su identidad con un código.
    proved: Instant,
}
/// Sesión abierta, tal como se enseña en «Sesiones y seguridad».
pub struct Open {
    pub user: String,
    pub id: String,
    pub started: i64,
    pub idle: u64,
    pub device: String,
    pub current: bool,
}
/// Minutos durante los que una verificación reciente vale para operaciones críticas.
pub const PROOF: u64 = 10 * 60;
static HANDLE: std::sync::OnceLock<Arc<Access>> = std::sync::OnceLock::new();
/// Acceso al almacén de sesiones desde el directorio de usuarios.
pub fn handle() -> Option<Arc<Access>> {
    HANDLE.get().cloned()
}
/// Alguien a mitad de entrar.
struct Pending {
    user: String,
    issued: Instant,
    stage: Stage,
}
impl Pending {
    fn fresh(&self) -> bool {
        self.issued.elapsed().as_secs() < STEP
    }
}
#[derive(Clone)]
enum Stage {
    /// La contraseña es buena: falta el código.
    Code,
    /// Una aplicación por vincular: falta comprobar su primer código. Hasta entonces no se guarda nada.
    Link {
        seed: Vec<u8>,
        /// Huella de la contraseña con la que se quedará.
        password: String,
        /// Cómo estaba la cuenta al empezar, para no pisar otro cambio.
        prior: Option<u64>,
        /// El enlace con el que ha llegado, que se gasta al terminar.
        invite: Option<Invited>,
    },
}
/// Con qué enlace se llega a preparar una cuenta.
#[derive(Clone)]
struct Invited {
    link: String,
    /// Lo que ha dicho de sí quien estrena la instalación. Solo si es para eso.
    founder: Option<org::Founder>,
}
#[derive(Default)]
struct StateData {
    sessions: HashMap<String, Session>,
    pending: HashMap<String, Pending>,
    attempts: HashMap<String, Vec<Instant>>,
}
impl StateData {
    /// Quita lo que queda a medias de una persona y cierra sus sesiones, salvo la que se diga.
    fn close(&mut self, user: &str, keep: Option<&str>) {
        self.sessions
            .retain(|k, s| s.user != user || keep == Some(k.as_str()));
        self.pending.retain(|_, p| p.user != user);
    }
}
pub struct Access {
    pub(crate) db: Database,
    cipher: ChaCha20Poly1305,
    data: Mutex<StateData>,
}
/// Los fallos de quién se cuentan. Los de un navegador conocido van aparte: así, quien prueba
/// contraseñas desde fuera no deja en pausa a la persona de verdad.
struct Bucket {
    key: String,
    /// La persona, si existe: solo entonces se anota el bloqueo.
    user: Option<String>,
}
impl Bucket {
    /// Los de quien ya ha entrado, o llega con un enlace suyo, van aparte: no cuentan con los de fuera.
    fn inside(user: &str, session: &str) -> Self {
        Bucket {
            key: format!("{session}\n"),
            user: Some(user.to_owned()),
        }
    }
}
fn random<const N: usize>() -> Answer<[u8; N]> {
    let mut r = [0; N];
    getrandom::getrandom(&mut r).map_err(|_| Unavailable)?;
    Ok(r)
}
fn digest(s: &str) -> String {
    B64.encode(Sha256::digest(s.as_bytes()))
}
fn totp(user: &str, seed: &[u8]) -> Answer<TOTP> {
    TOTP::new(
        Algorithm::SHA1,
        6,
        0,
        30,
        seed.to_vec(),
        Some(control::product()),
        user.replace(':', "-"),
    )
    .map_err(|_| Unavailable)
}
fn step(user: &str, seed: &[u8], last: u64, code: &str, now: u64) -> Answer<Option<u64>> {
    // Sin aplicación no hay código que valga: ni uno vacío ni el de una clave en blanco.
    if seed.is_empty() {
        return Ok(None);
    }
    let t = totp(user, seed)?;
    let n = now / 30;
    Ok([n, n.saturating_sub(1), n + 1]
        .into_iter()
        .find(|i| *i > last && t.check(code, *i * 30)))
}
impl Access {
    /// Cierra las sesiones de una persona, o solo una si se indica.
    pub fn kill(&self, user: &str, only: Option<&str>) {
        let Ok(mut data) = self.data.lock() else {
            return;
        };
        data.sessions
            .retain(|_, s| s.user != user || only.is_some_and(|id| s.id != id));
        if only.is_none() {
            data.pending.retain(|_, s| s.user != user);
        }
    }
    /// Olvida la contraseña y la aplicación autenticadora de una persona.
    pub fn forget(&self, user: &str) {
        if self.erase(user).is_err() {
            eprintln!("No se ha podido olvidar el acceso de una persona")
        }
        if let Ok(mut data) = self.data.lock() {
            data.pending.retain(|_, s| s.user != user);
            data.attempts.remove(&digest(&user.to_lowercase()));
        }
    }
    /// Sesiones abiertas. `mine` es la de quien pregunta.
    pub fn list(&self, mine: Option<String>) -> Vec<Open> {
        let Ok(mut d) = self.data.lock() else {
            return vec![];
        };
        d.sessions
            .retain(|_, s| s.born.elapsed().as_secs() < TTL && s.seen.elapsed().as_secs() < IDLE);
        let mut out: Vec<Open> = d
            .sessions
            .iter()
            .map(|(key, s)| Open {
                user: s.user.clone(),
                id: s.id.clone(),
                started: s.started,
                idle: s.seen.elapsed().as_secs(),
                device: s.device.clone(),
                current: mine.as_deref() == Some(key.as_str()),
            })
            .collect();
        out.sort_by(|a, b| b.started.cmp(&a.started));
        out
    }
    /// Lo que hay detrás de `elevated`, con la sesión ya identificada.
    fn prove(&self, user: &str, key: &str, code: &str) -> bool {
        let Ok(mut d) = self.data.lock() else {
            return false;
        };
        match d.sessions.get(key) {
            Some(s) if s.user == user => {
                if s.proved.elapsed().as_secs() < PROOF {
                    return true;
                }
            }
            _ => return false,
        }
        let code = code.trim();
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        let bucket = Bucket::inside(user, key);
        if !self.attempt(&mut d, &bucket) {
            return false;
        }
        let Ok(Some(mut acc)) = self.account(user) else {
            return false;
        };
        let now = Utc::now().timestamp() as u64;
        let Ok(Some(last)) = step(user, &acc.seed, acc.last, code, now) else {
            return false;
        };
        acc.last = last;
        if self.store(user, &acc).is_err() {
            return false;
        }
        d.attempts.remove(&bucket.key);
        if let Some(s) = d.sessions.get_mut(key) {
            s.proved = Instant::now()
        }
        true
    }
    /// ¿Entra esta persona sin aplicación? Solo puede ser en una instalación de prueba.
    pub fn alone(&self, user: &str) -> bool {
        org::local() && self.without(user)
    }
    /// ¿Tiene contraseña y le falta la aplicación?
    fn without(&self, user: &str) -> bool {
        matches!(self.account(user), Ok(Some(a)) if !a.linked() && !a.password.is_empty())
    }
    /// Lo mismo que `prove` para quien entra sin aplicación: demuestra quién es con su contraseña.
    async fn vouch(&self, user: &str, key: &str, word: &str) -> bool {
        if self.proved(user, key) {
            return true;
        }
        let bucket = Bucket::inside(user, key);
        let open = |d: &StateData| d.sessions.get(key).is_some_and(|s| s.user == user);
        let stored = {
            let Ok(mut d) = self.data.lock() else {
                return false;
            };
            let Ok(Some(a)) = self.account(user) else {
                return false;
            };
            if word.is_empty() || a.linked() || !open(&d) || !self.attempt(&mut d, &bucket) {
                return false;
            }
            a.password
        };
        let good = secret::verify(word.to_owned(), stored.clone()).await;
        let Ok(mut d) = self.data.lock() else {
            return false;
        };
        // Mientras se comprobaba ha podido cambiar la contraseña, vincular su aplicación o cerrarse la
        // sesión.
        let same = matches!(self.account(user), Ok(Some(a)) if a.password == stored && !a.linked());
        if !matches!(good, Ok(true)) || !same || !open(&d) {
            return false;
        }
        d.attempts.remove(&bucket.key);
        if let Some(s) = d.sessions.get_mut(key) {
            s.proved = Instant::now()
        }
        true
    }
    /// ¿Ha demostrado su identidad con un código hace poco?
    fn proved(&self, user: &str, key: &str) -> bool {
        self.data.lock().is_ok_and(|d| {
            d.sessions
                .get(key)
                .is_some_and(|s| s.user == user && s.proved.elapsed().as_secs() < PROOF)
        })
    }
    /// De quién es una sesión que sigue abierta. Preguntarlo no cuenta como actividad.
    fn whose(&self, key: &str) -> Option<String> {
        let d = self.data.lock().ok()?;
        let s = d.sessions.get(key)?;
        let open = s.born.elapsed().as_secs() < TTL && s.seen.elapsed().as_secs() < IDLE;
        open.then(|| s.user.clone())
    }
    /// ¿Es de esta persona la sesión y sigue abierta? Si lo es, cuenta como actividad.
    fn seen(&self, user: &str, token: &str) -> bool {
        let Ok(mut d) = self.data.lock() else {
            return false;
        };
        d.sessions
            .retain(|_, s| s.born.elapsed().as_secs() < TTL && s.seen.elapsed().as_secs() < IDLE);
        if let Some(s) = d.sessions.get_mut(&digest(token)) {
            if s.user == user {
                s.seen = Instant::now();
                return true;
            }
        }
        false
    }
    /// La señal que se deja en el navegador de quien acaba de entrar: solo dice que aquí se ha
    /// entrado antes con esa cuenta, y no sirve para entrar.
    fn sign(&self, user: &str) -> Answer<String> {
        let id = B64.encode(random::<9>()?);
        let changed = self.account(user)?.map_or(0, |a| a.changed);
        let text = format!("{}\n{changed}\n{id}\n{user}", org::now());
        Ok(B64.encode(self.seal(SIGNAL, text.as_bytes())?))
    }
    /// Quién ha entrado en ese navegador con la contraseña que tiene ahora, y qué navegador es.
    fn whichever(&self, seen: &str) -> Option<(String, String)> {
        let bytes = B64.decode(seen).ok().filter(|b| b.len() < 1024)?;
        let text = String::from_utf8(self.open_sealed(SIGNAL, &bytes).ok()?).ok()?;
        let mut parts = text.splitn(4, '\n');
        let (at, changed) = (parts.next()?.parse::<i64>().ok()?, parts.next()?);
        let (id, user) = (parts.next()?, parts.next()?);
        let same = self.account(user).ok()??.changed.to_string() == changed;
        (same && at + KNOWN > org::now()).then(|| (user.to_owned(), id.to_owned()))
    }
    /// Qué navegador es, si en él ha entrado esta persona.
    fn recognise(&self, user: &str, seen: &str) -> Option<String> {
        self.whichever(seen)
            .filter(|(who, _)| who == user)
            .map(|(_, id)| id)
    }
    /// Dónde se cuentan los fallos de quien dice ser `email`. En la red privada ya se sabe quién
    /// es, escriba el correo que escriba: los fallos son suyos y no de la persona que ha puesto.
    fn bucket(&self, email: &str, user: Option<&str>, door: &Door) -> Bucket {
        let name = door.net.as_deref().unwrap_or(email);
        let name = digest(&name.trim().to_lowercase());
        let known = user.and_then(|u| self.recognise(u, &door.seen));
        Bucket {
            key: known.map_or(name.clone(), |id| format!("{name}\n{id}")),
            user: user.map(str::to_owned),
        }
    }
    /// Aparta un intento antes de comprobar nada: así, varios a la vez no pasan del límite. No, si
    /// ya se han gastado.
    fn attempt(&self, d: &mut StateData, b: &Bucket) -> bool {
        if d.attempts.len() >= CROWD && !d.attempts.contains_key(&b.key) {
            d.attempts
                .retain(|_, v| v.last().is_some_and(|i| i.elapsed().as_secs() < PAUSE));
            // Se olvida el más antiguo, y no se deja fuera al que llega: si no, probar con miles de
            // correos inventados cerraría la entrada a todos.
            let old = d.attempts.iter().min_by_key(|(_, v)| v.last().copied());
            if let Some(key) = old
                .map(|(k, _)| k.clone())
                .filter(|_| d.attempts.len() >= CROWD)
            {
                d.attempts.remove(&key);
            }
        }
        let attempts = d.attempts.entry(b.key.clone()).or_default();
        attempts.retain(|i| i.elapsed().as_secs() < PAUSE);
        if attempts.len() < TRIES {
            attempts.push(Instant::now());
            return true;
        }
        if attempts.len() == TRIES {
            // Se anota una sola vez por bloqueo.
            attempts.push(Instant::now());
            if let (Some(db), Some(user)) = (crate::store::DB.get(), b.user.clone()) {
                // Después de contestar: guardarlo tarda, y esa espera diría qué correos existen.
                tokio::spawn(async move {
                    tokio::time::sleep(LATER).await;
                    let draft = org::Draft::new(org::Action::LoginFailed, user.clone())
                        .result("bloqueado cinco minutos tras cinco intentos");
                    org::record(db, &user, org::Origin::Interface, draft)
                });
            }
        }
        false
    }
    /// Cierra todas sus sesiones y olvida sus conversaciones y lo que estuviera vinculando.
    fn leave(&self, u: &str) -> Answer<()> {
        self.data.lock().map_err(|_| Unavailable)?.close(u, None);
        chat::forget(u);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use chacha20poly1305::KeyInit;
    #[test]
    fn accepts_once_in_window() {
        let key = [42; 20];
        let t = totp("demo", &key).unwrap();
        let now = 1800000000;
        let code = t.generate(now);
        assert_eq!(step("demo", &key, 0, &code, now).unwrap(), Some(now / 30));
        assert_eq!(step("demo", &key, now / 30, &code, now).unwrap(), None);
        assert_eq!(step("demo", &key, 0, &code, now + 90).unwrap(), None);
    }
    fn access() -> Access {
        let a = Access {
            db: Database::builder()
                .create_with_backend(redb::backends::InMemoryBackend::new())
                .unwrap(),
            cipher: ChaCha20Poly1305::new_from_slice(&[42; 32]).unwrap(),
            data: Mutex::default(),
        };
        for user in ["uno@demo.example", "dos@demo.example"] {
            a.store(user, &account("huella", 0)).unwrap();
        }
        a
    }
    fn door(net: Option<&str>, seen: &str) -> Door {
        Door {
            net: net.map(str::to_owned),
            seen: seen.into(),
            device: String::new(),
        }
    }
    fn account(password: &str, changed: i64) -> Account {
        Account {
            seed: vec![42; 20],
            last: 0,
            recovery: vec![digest("salvavidas")],
            password: password.into(),
            changed,
        }
    }
    fn session(user: &str, age: u64, idle: u64) -> Session {
        let now = Instant::now();
        let ago = |s| now - std::time::Duration::from_secs(s);
        Session {
            user: user.into(),
            born: ago(age),
            seen: ago(idle),
            id: "s".into(),
            started: 0,
            device: String::new(),
            proved: ago(age),
        }
    }
    #[test]
    fn sessions_expire_and_are_personal() {
        let auth = access();
        let mut h = HeaderMap::new();
        h.insert("cookie", HeaderValue::from_static("__Secure-Mostrador=abc"));
        for (age, idle, active) in [(1, 1, true), (1801, 1801, false), (28801, 1, false)] {
            let mut d = auth.data.lock().unwrap();
            d.sessions.insert(digest("abc"), session("uno", age, idle));
            drop(d);
            assert_eq!(auth.visitor(&h).is_some(), active);
            assert!(!auth.active("otro", &h));
            assert_eq!(auth.active("uno", &h), active)
        }
        // Una galleta parecida no vale por la sesión.
        h.insert(
            "cookie",
            HeaderValue::from_static("__Secure-Mostrador-Equipo=abc; x=y"),
        );
        assert!(cookie(&h).is_none());
    }
    #[test]
    fn los_fallos_de_fuera_no_dejan_en_pausa_a_un_navegador_conocido() {
        let auth = access();
        let user = "uno@demo.example";
        let seen = auth.sign(user).unwrap();
        let mut d = auth.data.lock().unwrap();
        let outside = auth.bucket(" UNO@demo.example", Some(user), &door(None, ""));
        for _ in 0..TRIES {
            assert!(auth.attempt(&mut d, &outside));
        }
        for _ in 0..3 {
            assert!(!auth.attempt(&mut d, &outside));
        }
        assert!(!auth.attempt(
            &mut d,
            &auth.bucket(user, Some(user), &door(None, "inventada"))
        ));
        let known = auth.bucket(user, Some(user), &door(None, &seen));
        assert!(known.key != outside.key && auth.attempt(&mut d, &known));
        // El suyo también se agota, y la señal de una persona no sirve con el correo de otra.
        while auth.attempt(&mut d, &known) {}
        assert_eq!(d.attempts[&known.key].len(), TRIES + 1);
        let two = Some("dos@demo.example");
        let other = auth.bucket("dos@demo.example", two, &door(None, &seen));
        let plain = auth.bucket("dos@demo.example", two, &door(None, ""));
        assert_eq!(other.key, plain.key);
    }
    #[test]
    fn en_la_red_privada_los_fallos_son_de_quien_los_hace() {
        let auth = access();
        let (one, two) = ("uno@demo.example", "dos@demo.example");
        let mut d = auth.data.lock().unwrap();
        // Con el correo de otra persona no se la deja en pausa a ella, sino a quien lo escribe.
        let hers = auth.bucket(one, None, &door(Some(two), ""));
        while auth.attempt(&mut d, &hers) {}
        assert!(auth.attempt(&mut d, &auth.bucket(one, Some(one), &door(Some(one), ""))));
        assert!(!auth.attempt(&mut d, &auth.bucket(two, Some(two), &door(Some(two), ""))));
    }
    #[test]
    fn con_demasiados_correos_a_la_vez_se_olvida_el_mas_antiguo() {
        let auth = access();
        let mut d = auth.data.lock().unwrap();
        let now = Instant::now();
        for n in 0..CROWD {
            let at = now - std::time::Duration::from_millis((CROWD - n) as u64);
            d.attempts.insert(n.to_string(), vec![at; TRIES + 1]);
        }
        let new = auth.bucket("nadie@x.es", None, &door(None, ""));
        assert!(auth.attempt(&mut d, &new) && auth.attempt(&mut d, &new));
        assert_eq!(d.attempts.len(), CROWD);
        assert!(!d.attempts.contains_key("0") && d.attempts.contains_key("1"));
    }
    #[test]
    fn la_senal_del_navegador_caduca_al_cambiar_la_contrasena() {
        let auth = access();
        let user = "uno@demo.example";
        let seen = auth.sign(user).unwrap();
        assert!(auth.recognise(user, &seen).is_some());
        assert!(auth.recognise("dos@demo.example", &seen).is_none());
        let mut bytes = B64.decode(&seen).unwrap();
        bytes[20] ^= 1;
        assert!(auth.recognise(user, &B64.encode(&bytes)).is_none());
        // Lo cifrado para otra cosa no vale como señal.
        let sealed = auth
            .seal(user, format!("9999999999\nx\n{user}").as_bytes())
            .unwrap();
        assert!(auth.recognise(user, &B64.encode(sealed)).is_none());
        auth.store(user, &account("otra", org::now() + 1)).unwrap();
        assert!(auth.recognise(user, &seen).is_none());
        auth.erase(user).unwrap();
        assert!(auth.recognise(user, &seen).is_none());
    }
    #[test]
    fn dentro_los_fallos_se_cuentan_por_sesion() {
        let auth = access();
        let user = "uno@demo.example";
        let insert = |key: &str| {
            let s = session(user, PROOF + 1, 0);
            auth.data.lock().unwrap().sessions.insert(key.into(), s);
        };
        insert("a");
        insert("b");
        for _ in 0..TRIES {
            assert!(!auth.prove(user, "a", "000000"));
        }
        let code = totp(user, &[42; 20])
            .unwrap()
            .generate(Utc::now().timestamp() as u64);
        assert!(!auth.prove(user, "a", &code), "la sesión está en pausa");
        assert!(!auth.prove("dos@demo.example", "b", &code));
        assert!(auth.prove(user, "b", &code), "la otra no");
        assert!(auth.proved(user, "b") && !auth.proved(user, "a"));
        // Un código no sirve dos veces.
        insert("c");
        assert!(!auth.prove(user, "c", &code));
    }
}
