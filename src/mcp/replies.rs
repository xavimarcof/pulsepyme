//! Lo que se contesta a un programa conectado cuando repite una petición o cuando algo no se puede hacer.
use super::*;
use std::{
    sync::{LazyLock, Mutex, PoisonError},
    time::{Duration, Instant},
};

/// Las que crean algo nuevo cada vez. Un programa que no recibe la respuesta a tiempo vuelve a pedir lo mismo.
const MAKERS: [&str; 7] = [
    "alta",
    "nota",
    "tarea",
    "presupuesto",
    "desde_catalogo",
    "linea",
    "linea_catalogo",
];
const KEEP: Duration = Duration::from_secs(60);
type Print = [u8; 32];
static LAST: LazyLock<Mutex<Vec<(Print, Instant, Value)>>> = LazyLock::new(Mutex::default);

/// Lo que se ha pedido, y con qué clave. Nada, si repetirlo no crea otra cosa igual.
pub(super) fn print(key: &str, name: &str, args: &Value) -> Option<Print> {
    MAKERS
        .contains(&name)
        .then(|| Sha256::digest(json!([key, name, args]).to_string()).into())
}
/// Lo que se contestó hace un momento a esa misma petición.
pub(super) fn done(print: Print) -> Option<Value> {
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    last.retain(|(_, at, _)| at.elapsed() < KEEP);
    let (_, _, said) = last.iter().find(|(p, _, _)| *p == print)?;
    let mut said = said.clone();
    said["aviso"] = json!(
        "Es la misma petición de hace un momento: ya estaba hecha y no se ha repetido. Si quieres otra igual, espera un minuto"
    );
    Some(said)
}
pub(super) fn keep(print: Print, said: &Value) {
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    last.push((print, Instant::now(), said.clone()))
}

/// Cómo empiezan los motivos que escribe el CRM para que se corrija la petición. El resto, como un fallo al leer
/// o guardar los datos, no sale de aquí.
const OURS: &[&str] = &[
    "Acceso denegado",
    "Actividad ",
    "Actualiza la ficha",
    "Cambio de estado",
    "Confirma ",
    "Debe quedar",
    "Duración ",
    "El importe",
    "El presupuesto",
    "El texto es",
    "Elige ",
    "Este correo",
    "Falta ",
    "Ficha inexistente",
    "Hora no válida",
    "Indica ",
    "Intervalo ",
    "La fecha",
    "La validez",
    "Los avisos",
    "Máximo ",
    "No se entiende el importe",
    "No se puede usar ese correo",
    "No tienes permiso",
    "Presupuesto inexistente",
    "Revisa ",
    "Servicio ",
    "Sobra ",
    "Tarifa ",
    "Tipo ",
    "«",
];
pub(super) fn told(why: &str) -> String {
    if OURS.iter().any(|start| why.starts_with(start)) {
        why.into()
    } else {
        "Revisa los datos de la operación".into()
    }
}
#[test]
fn lo_de_dentro_no_sale() {
    assert_eq!(told("Ficha inexistente"), "Ficha inexistente");
    for inside in [
        "I/O error: No space left on device (os error 28)",
        "Previous I/O error occurred",
        "missing field `name` at line 1 column 2",
    ] {
        assert_eq!(told(inside), "Revisa los datos de la operación");
    }
}
#[test]
fn solo_se_recuerda_lo_mismo_y_lo_que_crea() {
    let ask = |key, text: &str| print(key, "nota", &json!({"id":1,"text":text})).unwrap();
    assert!(print("a", "buscar", &json!({})).is_none());
    keep(ask("a", "hola"), &json!({"id":1}));
    assert_eq!(done(ask("a", "hola")).unwrap()["id"], 1);
    assert!(done(ask("a", "adiós")).is_none() && done(ask("b", "hola")).is_none());
}
