//! Quien pulsa dos veces no lo hace dos veces. Si llega otra vez el mismo formulario, igual letra por letra
//! y del mismo navegador, antes de haber visto lo que hizo el primero, se contesta lo mismo sin repetirlo.
use super::again::Sent;
use axum::{
    http::{HeaderMap, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
    time::{Duration, Instant},
};

/// Lo que se tarda, como mucho, en rellenar otra vez el mismo formulario a propósito: menos es un doble toque.
const DOUBLE: Duration = Duration::from_secs(3);
/// Cuánto se recuerda el último formulario de cada navegador.
const KEEP: Duration = Duration::from_secs(60);

type Print = [u8; 32];

/// Lo que contestó el primero.
struct Done {
    status: StatusCode,
    to: HeaderValue,
    at: Instant,
}
struct Last {
    body: Print,
    since: Instant,
    /// Cuándo se pidió otra página después de enviarlo.
    seen: Mutex<Option<Instant>>,
    /// Cerrada mientras se atiende: el segundo espera a que acabe el primero.
    done: tokio::sync::Mutex<Option<Done>>,
}
impl Last {
    /// ¿Sigue valiendo lo que contestó? En cuanto se ha visto otra página, solo un momento más.
    fn fresh(&self, now: Instant) -> bool {
        let Ok(done) = self.done.try_lock() else {
            return true;
        };
        let seen = *lock(&self.seen);
        done.as_ref()
            .is_some_and(|d| now.duration_since(d.at) < KEEP)
            && seen.is_none_or(|at| now.duration_since(at) < DOUBLE)
    }
}
static LAST: LazyLock<Mutex<HashMap<Print, Arc<Last>>>> = LazyLock::new(Mutex::default);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}
/// Cada navegador, por quién ha entrado en él y sus cookies.
fn browser(login: &str, headers: &HeaderMap) -> Print {
    let mut h = Sha256::new_with_prefix(login);
    for c in headers.get_all("cookie") {
        h.update([0]);
        h.update(c.as_bytes())
    }
    h.finalize().into()
}
/// Ese navegador ha pedido otra página.
pub fn looked(login: &str, headers: &HeaderMap) {
    let last = lock(&LAST).get(&browser(login, headers)).cloned();
    if let Some(last) = last {
        lock(&last.seen).get_or_insert_with(Instant::now);
    }
}
/// Atiende el formulario o, si es el mismo de hace un momento, contesta lo que ya se contestó.
pub async fn once(
    login: &str,
    headers: &HeaderMap,
    sent: &Sent,
    work: impl Future<Output = Response>,
) -> Response {
    let (who, body, now) = (browser(login, headers), sent.print(), Instant::now());
    let last = {
        let mut all = lock(&LAST);
        all.retain(|_, l| now.duration_since(l.since) < KEEP);
        match all.get(&who).filter(|l| l.body == body && l.fresh(now)) {
            Some(last) => last.clone(),
            None => {
                let new = Arc::new(Last {
                    body,
                    since: now,
                    seen: Mutex::default(),
                    done: tokio::sync::Mutex::default(),
                });
                all.insert(who, new.clone());
                new
            }
        }
    };
    let mut done = last.done.lock().await;
    if let Some(d) = done.as_ref() {
        return (d.status, [("location", d.to.clone())]).into_response();
    }
    let r = work.await;
    // Solo si ha salido bien: lo que se ha rechazado se puede repetir. Una respuesta con cookies es de quien la pidió.
    if r.status().is_redirection()
        && !r.headers().contains_key("set-cookie")
        && let Some(to) = r.headers().get("location")
    {
        *done = Some(Done {
            status: r.status(),
            to: to.clone(),
            at: Instant::now(),
        })
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    async fn press(who: &str, text: &str, times: &AtomicUsize, ok: bool) -> StatusCode {
        let sent = Sent::of("/crm/guardar", &[("op", "nota"), ("text", text)]);
        let work = async {
            tokio::task::yield_now().await;
            let n = times.fetch_add(1, Ordering::SeqCst);
            if ok {
                (StatusCode::SEE_OTHER, [("location", format!("/crm/{n}"))]).into_response()
            } else {
                StatusCode::BAD_REQUEST.into_response()
            }
        };
        once(who, &HeaderMap::new(), &sent, work).await.status()
    }
    #[tokio::test]
    async fn dos_toques_son_uno() {
        let n = AtomicUsize::new(0);
        // A la vez, y otra después sin haber visto nada.
        let two = tokio::join!(
            press("dos", "hola", &n, true),
            press("dos", "hola", &n, true)
        );
        assert_eq!(two, (StatusCode::SEE_OTHER, StatusCode::SEE_OTHER));
        press("dos", "hola", &n, true).await;
        assert_eq!(n.load(Ordering::SeqCst), 1);
        // Otro texto, otra persona, o lo mismo después de otra cosa, sí.
        press("dos", "adiós", &n, true).await;
        press("tres", "hola", &n, true).await;
        press("dos", "hola", &n, true).await;
        assert_eq!(n.load(Ordering::SeqCst), 4);
    }
    #[tokio::test]
    async fn lo_rechazado_se_puede_repetir() {
        let n = AtomicUsize::new(0);
        press("mal", "x", &n, false).await;
        press("mal", "x", &n, false).await;
        assert_eq!(n.load(Ordering::SeqCst), 2);
    }
    #[tokio::test]
    async fn despues_de_ver_la_pagina_vuelve_a_contar() {
        let n = AtomicUsize::new(0);
        press("ve", "x", &n, true).await;
        looked("ve", &HeaderMap::new());
        press("ve", "x", &n, true).await;
        assert_eq!(
            n.load(Ordering::SeqCst),
            1,
            "un doble toque con la página ya de camino"
        );
        let last = lock(&LAST)[&browser("ve", &HeaderMap::new())].clone();
        *lock(&last.seen) = Instant::now().checked_sub(DOUBLE);
        press("ve", "x", &n, true).await;
        assert_eq!(n.load(Ordering::SeqCst), 2);
    }
}
