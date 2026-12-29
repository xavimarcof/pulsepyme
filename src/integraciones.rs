//! Centro de integraciones: qué servicios externos usa la empresa, en qué estado están y cómo
//! conectarlos. Aquí no se guarda nada: reúne lo que ya sabe cada módulo y enlaza con él.
//!
//! Una integración que no existe se enseña como «Próximamente» y no tiene botones.
use super::*;
use ia::KeyState;
use mail::store::{Account, AccountState, Operator};
use perms::{A, M};
use serde_json::json;

pub(crate) mod apps;
mod pages;
pub use pages::{CSS, act, app, callback, finish, leave, page, save_app};
pub(crate) use pages::{Trip, leave_with, returned};

pub const SCRIPT: &str = include_str!("integraciones/integraciones.js");
pub const PAGE: &str = "/crm/ajustes/integraciones";

/// Rutas de Ajustes que llevan el guion de estas pantallas (se autoriza por su huella).
pub fn scripted(path: &str) -> bool {
    path.starts_with("/crm/ajustes/correo")
        || path.starts_with(PAGE)
        || path.starts_with("/crm/ajustes/ia")
}
/// Lo único que se pide a esta pantalla sobre una cuenta: probar su conexión.
pub(crate) const TEST: &str = "probar";
#[derive(Clone, Copy, PartialEq)]
enum State {
    Ok,
    Attention,
    Error,
    /// No se le pregunta por ahora: sin cuota, sin saldo o sin respuesta.
    Paused,
    Off,
    Soon,
}
/// Estado de una cuenta de correo para el semáforo.
fn health(a: &Account) -> State {
    if a.state == AccountState::Reconnect || (!a.sync.error.is_empty() && a.sync.fails >= 3) {
        State::Error
    } else if !provider_ready(a)
        || !a.assigned()
        || !a.sync.error.is_empty()
        || a.sync.quota_until > mail::now()
        || a.sync.paused
    {
        State::Attention
    } else {
        State::Ok
    }
}
fn provider_ready(a: &Account) -> bool {
    mail::provider::available(a.provider)
}
/// Estado de un proveedor de inteligencia artificial, según su clave y el modelo elegido.
fn ai_health(state: &KeyState, model: &str) -> State {
    match state {
        KeyState::Ok if !model.is_empty() => State::Ok,
        KeyState::Ok | KeyState::Unchecked | KeyState::Limit | KeyState::Credit => State::Attention,
        KeyState::Auth
        | KeyState::Model
        | KeyState::Format
        | KeyState::Network
        | KeyState::Other(_) => State::Error,
    }
}
fn worst(list: impl Iterator<Item = State>) -> State {
    let mut out = State::Off;
    for s in list {
        out = match (out, s) {
            (_, State::Error) | (State::Error, _) => State::Error,
            (_, State::Attention) | (State::Attention, _) => State::Attention,
            _ => s,
        }
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn semaforo() {
        assert!(worst([].into_iter()) == State::Off);
        assert!(worst([State::Ok, State::Ok].into_iter()) == State::Ok);
        assert!(worst([State::Ok, State::Attention].into_iter()) == State::Attention);
        assert!(worst([State::Error, State::Ok, State::Attention].into_iter()) == State::Error);
    }
}
