//! Qué ha pasado cuando un proveedor no contesta. Los operarios pasan por aquí lo que ha dicho y se
//! quedan con el motivo y, si lo da, con cuándo volverá.
//!
//! El texto del proveedor no sale de estas funciones: puede llevar datos de la cuenta o de la petición.
//! Lo que no se reconoce cuenta como que no responde: se prueba otra vez a los dos minutos.
use super::*;
use chrono::{DateTime, NaiveDate, NaiveTime};

/// Más allá de un año no es un límite de uso: la fecha está mal escrita o mal leída.
const FAR: i64 = 400 * 86400;
/// Se ha acabado el dinero: el saldo, los créditos o el tope de gasto. Esperar no lo arregla solo.
const MONEY: &[&str] = &[
    "insufficient_quota",
    "insufficient balance",
    "insufficient credits",
    "insufficient funds",
    "credit_balance",
    "credit balance",
    "credits are depleted",
    "out of credits",
    "out of usage credits",
    "used all available credits",
    "any credits or licenses",
    "purchase more credits",
    "spend limit",
    "spend_limit",
    "spend cap",
    "spending limit",
    "spending cap",
    "specified api usage limits",
    "specified workspace api usage limits",
    "enable billing",
    "without billing enabled",
    "requires a subscription",
    "need a subscription",
    // Tipos de Mistral y de Anthropic: billing_wallet_depleted, billing_error…
    "billing_",
    // De dónde sale el tope en OpenRouter.
    "openrouter_guardrail_budget",
    "openrouter_workspace_budget",
    "openrouter_key_limit",
    "key limit exceeded",
    // Alibaba Cloud: se ha acabado la cuota gratuita o hay recibos sin pagar.
    "freetieronly",
    "good standing",
    // Kimi.
    "exceeded_current_quota",
    "account balance is insufficient",
];
/// El modelo pedido no existe o la cuenta no lo tiene.
const NO_MODEL: &[&str] = &[
    "model_not_found",
    "invalid_model",
    "invalid model",
    "unknown model",
    "model not exist",
    "not a valid model",
    "access to model",
];
/// Lo mismo, si además se habla de un modelo.
const GONE: &[&str] = &[
    "does not exist",
    "not found",
    "not supported",
    "not have access",
    "no longer available",
    "deprecated",
];

impl Fault {
    /// Lo que contesta un operario cuando falla. Lo lee `read`.
    pub fn reply(self) -> Value {
        json!({"error": self.state, "until": self.until})
    }
    fn at(state: KeyState, until: i64) -> Self {
        Fault { state, until }
    }
}

// ── API ──
/// ¿Es un error lo que hay en este campo? Unos no lo ponen y otros lo dejan en `null` si va bien.
pub(crate) fn flagged(error: &Value) -> bool {
    error.is_object() || error.as_str().is_some_and(|s| !s.is_empty())
}
/// Un fallo de una API: estado HTTP, cuándo dice la cabecera que se vuelva a probar y cuerpo. Con
/// estado 200 el error va en el cuerpo, y el código, si es un estado HTTP, hace de tal.
pub(crate) fn http(status: u16, wait: &str, body: &Value, now: i64) -> Fault {
    let e = if body["error"].is_object() {
        &body["error"]
    } else {
        body
    };
    let status = if status >= 400 {
        status
    } else {
        e["code"].as_u64().map_or(0, |c| c.min(999) as u16)
    };
    let source = &e["metadata"]["limit_source"];
    let said = [
        &e["message"],
        &e["code"],
        &e["type"],
        &e["status"],
        &e["details"]["error_code"],
        source,
        // xAI y Ollama ponen aquí la frase; Mistral, con una clave mala, en `detail`.
        &body["error"],
        &body["detail"],
    ]
    .iter()
    .filter_map(|v| v.as_str())
    .collect::<Vec<_>>()
    .join(" ");
    let said = plain(&said);
    let is = |words: &[&str]| has(&said, words);
    let until = || back(wait, e, &said, now);
    // OpenRouter aparta dinero para lo que tiene en marcha: al acabar eso, vuelve a haber.
    if is(&["in_flight_budget"]) {
        return Fault::at(KeyState::Limit, until());
    }
    // Perplexity contesta 401, como a una clave mala, cuando se acaba el saldo.
    let spent = status == 401 && is(&["exceeded your current quota"]);
    if status == 402 || spent || matches!(status, 0 | 400 | 403 | 429) && is(MONEY) {
        return Fault::at(KeyState::Credit, until());
    }
    if status == 429 || status == 0 && is(&["rate_limit", "rate limit"]) {
        return Fault::at(KeyState::Limit, until());
    }
    // Google y xAI contestan 400 a una clave que no existe.
    if status == 401 || status < 500 && is(&["api key", "api_key_invalid", "invalid_api_key"]) {
        return KeyState::Auth.into();
    }
    if matches!(status, 404 | 405)
        || status < 500 && (is(NO_MODEL) || said.contains("model") && is(GONE))
    {
        return KeyState::Model.into();
    }
    match status {
        // Un filtro de contenidos rechaza esta petición, no la clave.
        403 if is(&["moderation", "flagged", "guardrail"])
            || e["metadata"]["reasons"].is_array() =>
        {
            KeyState::Format
        }
        403 => KeyState::Auth,
        400 | 409 | 413 | 422 => KeyState::Format,
        // Saturado o caído: también puede decir cuánto hay que esperar.
        _ => return Fault::at(KeyState::Network, until()),
    }
    .into()
}
/// Cuándo se puede volver a preguntar, según la cabecera o, si falta, el propio error.
fn back(wait: &str, e: &Value, said: &str, now: i64) -> i64 {
    let header = match wait.trim().parse::<f64>() {
        // `X-RateLimit-Reset` es un instante, en milisegundos o en segundos; `Retry-After`, una espera.
        Ok(n) if n > 1e12 => (n / 1000.0) as i64,
        Ok(n) if n > 1e9 => n as i64,
        Ok(n) => now + n.min(FAR as f64).ceil() as i64,
        Err(_) => DateTime::parse_from_rfc2822(wait.trim()).map_or(0, |d| d.timestamp()),
    };
    // Google: la espera va en uno de los detalles. Si el límite es del día, esa espera no basta.
    let details = e["details"].as_array().map_or(&[][..], Vec::as_slice);
    let daily = details.iter().any(|d| d.to_string().contains("PerDay"));
    let google = details
        .iter()
        .filter(|_| !daily)
        .find_map(|d| Some(now + span(d["retryDelay"].as_str()?)));
    let resets = e["metadata"]["resets_at"]
        .as_str()
        .and_then(|t| DateTime::parse_from_rfc3339(t).ok())
        .map(|d| d.timestamp());
    [Some(header), google, resets, Some(moment(said, now))]
        .into_iter()
        .map(|t| later(t, now))
        .find(|t| *t > 0)
        .unwrap_or(0)
}

// ── Textos ──
/// En minúsculas y con el apóstrofo recto: unos escriben «You’ve», y otros, «You've».
fn plain(text: &str) -> String {
    text.to_lowercase().replace('\u{2019}', "'")
}
fn has(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.contains(w))
}
/// Una fecha futura y creíble. Si no, cero: no se sabe cuándo.
fn later(t: Option<i64>, now: i64) -> i64 {
    t.filter(|t| (now + 1..now + FAR).contains(t)).unwrap_or(0)
}
/// Cuándo dice el texto que se puede volver. Cero si no lo dice o no se entiende.
fn moment(said: &str, now: i64) -> i64 {
    let after = |mark: &str| said.split_once(mark).map(|(_, tail)| tail);
    let t = after("try again in ")
        .map(|t| now + span(t))
        .or_else(|| after("regain access on ").and_then(day));
    later(t, now)
}
/// «2026-09-01 at 00:00 utc», como lo escribe Anthropic.
fn day(tail: &str) -> Option<i64> {
    let date = NaiveDate::parse_from_str(tail.get(..10)?, "%Y-%m-%d").ok()?;
    let time = tail.get(10..)?.strip_prefix(" at ");
    let time = time.and_then(|t| NaiveTime::parse_from_str(t.get(..5)?, "%H:%M").ok());
    Some(
        date.and_time(time.unwrap_or_default())
            .and_utc()
            .timestamp(),
    )
}
/// Segundos de una espera: «20s», «6m0s», «1.5s», «350ms», «2 days 3 hours».
fn span(mut tail: &str) -> i64 {
    let mut secs = 0.0;
    loop {
        tail = tail.trim_start();
        let n = tail
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(tail.len());
        let Ok(value) = tail[..n].parse::<f64>() else {
            break;
        };
        let rest = tail[n..].trim_start();
        let u = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        secs += value
            * match &rest[..u] {
                "ms" => 0.001,
                "s" | "sec" | "secs" | "second" | "seconds" => 1.0,
                "m" | "min" | "mins" | "minute" | "minutes" => 60.0,
                "h" | "hr" | "hrs" | "hour" | "hours" => 3600.0,
                "d" | "day" | "days" => 86400.0,
                _ => break,
            };
        tail = &rest[u..];
    }
    secs.min(FAR as f64).ceil() as i64
}

#[cfg(test)]
mod tests;
