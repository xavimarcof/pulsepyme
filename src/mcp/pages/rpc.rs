//! Lo que contesta el conector: peticiones JSON-RPC, cada una con su clave.
use super::*;
use axum::{Json, body::Bytes, http::header};
use subtle::ConstantTimeEq;

fn denied() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Bearer realm=\"Mostrador\"")],
    )
        .into_response()
}
fn rpc_error(id: &Value, code: i32, message: &str) -> Response {
    Json(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})).into_response()
}
pub(in crate::mcp) async fn endpoint(
    State((db, access, hub)): State<(Db, Arc<auth::Access>, Arc<bots::Hub>)>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response, StatusCode> {
    let allowed = origin();
    if headers
        .get_all(header::ORIGIN)
        .iter()
        .any(|o| (allowed.is_empty() || o != allowed.as_str()) && o != "https://claude.ai")
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let Some(hash) = presented(&headers) else {
        return Ok(denied());
    };
    let mut reg = Registry::load(&access)?;
    let Some(pos) = reg
        .keys
        .iter()
        .position(|k| bool::from(k.hash.ct_eq(&hash)))
    else {
        return Ok(denied());
    };
    let label = reg.keys[pos].label.clone();
    // La clave vale lo que valga hoy su titular: si se le suspende o pierde el
    // permiso de integraciones, deja de responder sin esperar a que nadie la revoque.
    let Some(grant) = holder(&reg.keys[pos]) else {
        reg.record(&access, format!("{label} · Rechazada: titular sin acceso"))?;
        return Ok(denied());
    };
    if !headers
        .get(header::CONTENT_TYPE)
        .and_then(|h| h.to_str().ok())
        .is_some_and(|s| s.split(';').next() == Some("application/json"))
    {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let req: Value = serde_json::from_slice(&body).map_err(|_| StatusCode::BAD_REQUEST)?;
    let method = req["method"].as_str().ok_or(StatusCode::BAD_REQUEST)?;
    if req["jsonrpc"] != "2.0" {
        return Err(StatusCode::BAD_REQUEST);
    }
    if req.get("id").is_none() && method.starts_with("notifications/") {
        return Ok(StatusCode::ACCEPTED.into_response());
    }
    let id = &req["id"];
    if !id.is_string() && !id.is_number() {
        return Err(StatusCode::BAD_REQUEST);
    }
    let result = match method {
        "initialize" => {
            let version = match req["params"]["protocolVersion"].as_str() {
                Some(v @ ("2025-03-26" | "2025-06-18" | "2025-11-25")) => v,
                _ => "2025-11-25",
            };
            json!({"protocolVersion":version,"capabilities":{"tools":{}},"serverInfo":{"name":control::product(),"version":env!("CARGO_PKG_VERSION")}})
        }
        "ping" => json!({}),
        "tools/list" => json!({"tools":tools::catalog(&reg.keys[pos], &grant)}),
        "tools/call" => {
            let caller = tools::Caller {
                db,
                access,
                grant,
                label,
            };
            match caller.tool(hub, reg, pos, &req["params"])? {
                Some(result) => result,
                None => return Ok(rpc_error(id, -32602, "Herramienta no disponible")),
            }
        }
        _ => return Ok(rpc_error(id, -32601, "Método desconocido")),
    };
    Ok(Json(json!({"jsonrpc":"2.0","id":id,"result":result})).into_response())
}
/// Huella de la clave que trae la petición, si tiene la forma de una clave.
fn presented(headers: &HeaderMap) -> Option<[u8; 32]> {
    let secret = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .filter(|s| s.len() == 47 && s.starts_with("mos_"))?;
    Some(Sha256::digest(secret.as_bytes()).into())
}
