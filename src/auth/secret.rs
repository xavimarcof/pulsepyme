//! Contraseñas: qué se admite y cómo se guardan. Solo se guarda su huella, con argon2id y dentro
//! de la ficha cifrada de cada persona.
use super::*;
use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
};
use std::sync::{
    LazyLock,
    atomic::{AtomicUsize, Ordering},
};
use tokio::sync::Semaphore;

pub const LEAST: usize = 10;
pub const MOST: usize = 128;

/// Cada comprobación ocupa 19 MB y un núcleo un instante: se hacen de una en una, y si se junta
/// demasiada gente esperando, a los siguientes se les dice que vuelvan a intentarlo.
static TURN: Semaphore = Semaphore::const_new(1);
static WAITING: AtomicUsize = AtomicUsize::new(0);
const QUEUE: usize = 24;

struct Place;
impl Place {
    /// Un sitio, si queda. El que sobra se cuenta y se descuenta al soltarlo, como los demás.
    fn take() -> Option<Self> {
        let place = Place;
        (WAITING.fetch_add(1, Ordering::Relaxed) < QUEUE).then_some(place)
    }
}
impl Drop for Place {
    fn drop(&mut self) {
        WAITING.fetch_sub(1, Ordering::Relaxed);
    }
}
/// Hace el cálculo fuera del hilo que atiende a los demás, por turno. El turno se lo queda el
/// cálculo, que sigue hasta el final aunque quien lo pidió corte: si lo soltara al cortar, bastaría
/// con pedir y colgar para tener muchos a la vez.
async fn apart<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Answer<T> {
    let place = Place::take().ok_or(Unavailable)?;
    let turn = TURN.acquire().await.map_err(|_| Unavailable)?;
    let whole = move || {
        let _held = (turn, place);
        work()
    };
    let done = tokio::task::spawn_blocking(whole).await;
    done.map_err(|_| Unavailable)
}
fn seal(text: &str, salt: &[u8]) -> Option<String> {
    let salt = SaltString::encode_b64(salt).ok()?;
    let hash = Argon2::default().hash_password(text.as_bytes(), &salt);
    Some(hash.ok()?.to_string())
}
fn check(text: &str, hash: &str) -> bool {
    PasswordHash::new(hash)
        .is_ok_and(|h| (Argon2::default().verify_password(text.as_bytes(), &h)).is_ok())
}
/// La huella que se guarda de una contraseña nueva.
pub async fn hash(text: String) -> Answer<String> {
    let salt = random::<16>()?;
    apart(move || seal(&text, &salt)).await?.ok_or(Unavailable)
}
/// Con la que se compara cuando no hay nadie detrás del correo: así se tarda lo mismo y la espera
/// no dice qué correos existen.
static NOBODY: LazyLock<String> =
    LazyLock::new(|| seal("nadie tiene esta contraseña", &[7; 16]).unwrap_or_default());
/// ¿Es esa la contraseña? `hash` vacío: no hay a quién comparar, y la respuesta es siempre no.
pub async fn verify(text: String, hash: String) -> Answer<bool> {
    // Una más larga no la ha podido poner nadie; calcularla solo gastaría.
    let sound = text.len() <= MOST * 4 && !hash.is_empty();
    apart(move || check(&text, if sound { &hash } else { &NOBODY }) && sound).await
}
/// Las que se prueban primero, sin contar mayúsculas.
const COMMON: [&str; 26] = [
    "1234567890",
    "12345678910",
    "0123456789",
    "0987654321",
    "9876543210",
    "contraseña",
    "contrasena",
    "contraseña1",
    "contrasena1",
    "contraseña123",
    "contrasena123",
    "password12",
    "password123",
    "password1234",
    "qwertyuiop",
    "qwerty1234",
    "qwerty12345",
    "1q2w3e4r5t",
    "asdfghjkl",
    "asdfghjklñ",
    "administrador",
    "administrador1",
    "bienvenido1",
    "bienvenido123",
    "iloveyou12",
    "holahola12",
];
/// Por qué no se admite una contraseña, si es el caso. `known`: lo que cualquiera prueba con esa
/// persona, como su correo o el nombre de la empresa.
pub fn weak(text: &str, again: &str, known: &[&str]) -> Option<&'static str> {
    let size = text.chars().count();
    let low = text.to_lowercase();
    let kinds = low.chars().collect::<std::collections::BTreeSet<_>>().len();
    // «ana» sale en medio de cualquier palabra: solo cuentan los nombres de cuatro letras o más.
    let hers = known.iter().map(|k| k.to_lowercase()).any(|k| {
        let rest = size.saturating_sub(k.chars().count());
        k.chars().count() >= 4 && low.contains(&k) && rest < 6
    });
    if text != again {
        Some("Las dos contraseñas no coinciden.")
    } else if size < LEAST {
        Some("Tiene que tener al menos 10 caracteres. Tres o cuatro palabras seguidas valen.")
    } else if size > MOST {
        Some("Es demasiado larga: caben 128 caracteres.")
    } else if text.chars().any(char::is_control) {
        Some("Tiene algún carácter que no se puede escribir. Prueba con letras, números y signos.")
    } else if COMMON.contains(&low.as_str()) || kinds < 5 {
        Some("Es de las primeras que prueba cualquiera. Elige otra.")
    } else if hers {
        Some("Se parece demasiado a tu correo o al nombre de la empresa. Elige otra.")
    } else {
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn la_huella_solo_vale_para_su_contraseña() {
        let h = seal("tres tristes tigres", &[1; 16]).unwrap();
        assert!(h.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{h}");
        assert!(check("tres tristes tigres", &h));
        assert!(!check("tres tristes tigre", &h) && !check("", &h));
        assert!(!check("tres tristes tigres", "") && !check("x", "no es una huella"));
        // La misma contraseña en dos personas no deja la misma huella.
        assert_ne!(h, seal("tres tristes tigres", &[2; 16]).unwrap());
    }
    #[tokio::test]
    async fn sin_nadie_detras_la_respuesta_es_no() {
        assert!(
            !verify("nadie tiene esta contraseña".into(), String::new())
                .await
                .unwrap()
        );
        let h = hash("tres tristes tigres".into()).await.unwrap();
        assert!(
            verify("tres tristes tigres".into(), h.clone())
                .await
                .unwrap()
        );
        assert!(!verify("x".repeat(100_000), h).await.unwrap());
        assert_eq!(WAITING.load(Ordering::Relaxed), 0);
        // Llenar la cola no la estropea: al vaciarse vuelve a caber la misma gente. Va en esta
        // prueba porque la cola es una sola para todo el programa.
        for _ in 0..3 {
            let mut full: Vec<Place> = vec![];
            while let Some(place) = Place::take() {
                full.push(place)
            }
            assert_eq!(full.len(), QUEUE);
            assert!((0..100).all(|_| Place::take().is_none()));
            assert!(hash("tres tristes tigres".into()).await.is_err());
        }
        assert!(hash("tres tristes tigres".into()).await.is_ok());
    }
    #[test]
    fn se_rechazan_las_que_prueba_cualquiera() {
        let known = ["laura.gil", "Talleres Gil"];
        for (text, why) in [
            ("corta", "al menos 10"),
            ("Contraseña123", "primeras"),
            ("aaaaaaaaaaaa", "primeras"),
            ("121212121212", "primeras"),
            ("Laura.Gil2026", "correo"),
            ("talleres gil!", "correo"),
        ] {
            let said = weak(text, text, &known).unwrap_or("se admite");
            assert!(said.contains(why), "{text}: {said}");
        }
        for text in [
            "tres tristes tigres",
            "Año nuevo, vida nueva",
            "laura.gil come tomates en agosto",
            "kX9#pQ2!vB",
        ] {
            assert_eq!(weak(text, text, &known), None, "{text}");
        }
        let long = "abcdefgh".repeat(17);
        assert!(weak(&long, &long, &known).unwrap().contains("larga"));
        assert!(weak("tres tristes tigres", "tres tristes tigre", &known).is_some());
    }
}
