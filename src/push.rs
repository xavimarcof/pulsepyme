//! `pulsepyme push-worker`: manda un aviso a un móvil o a un navegador. Es de los pocos procesos que salen
//! a internet, y solo a los servicios de avisos conocidos. Recibe el dispositivo y el asunto, nunca un
//! nombre ni un importe: lo demás se ve al abrir el CRM.
use crate::Res;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use serde_json::Value;
use std::{io::Read, time::Duration};
use web_push_native::{
    WebPushBuilder,
    jwt_simple::algorithms::{ECDSAP256PublicKeyLike, ES256KeyPair},
};
mod endpoint;
pub(crate) use endpoint::service;

type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

/// Una clave nueva para firmar los avisos.
pub(crate) fn key() -> Res<Vec<u8>> {
    Ok(ES256KeyPair::generate().to_bytes())
}
/// La parte pública: el navegador la pide para dar de alta el dispositivo.
pub(crate) fn public(key: &[u8]) -> Res<String> {
    let key = ES256KeyPair::from_bytes(key).map_err(|_| "La clave de los avisos no es válida")?;
    let point = key.public_key().public_key().to_bytes_uncompressed();
    Ok(URL_SAFE_NO_PAD.encode(point))
}
fn make(data: Value, key: &ES256KeyPair, contact: &str) -> Fallible<ureq::http::Request<Vec<u8>>> {
    let (sub, topic): (Value, String) = serde_json::from_value(data)?;
    if !service(sub["endpoint"].as_str().ok_or("endpoint")?)
        || !matches!(
            topic.as_str(),
            "test" | "contact" | "task" | "mail" | "chat" | "mixed"
        )
    {
        return Err("invalid".into());
    }
    let b: WebPushBuilder = serde_json::from_value(sub)?;
    Ok(b.with_valid_duration(Duration::from_secs(3600))
        .with_vapid(key, contact)
        .build(topic)?)
}
/// A quién puede escribir el servicio de avisos si algo va mal. Pide un correo o una página: es la
/// dirección del CRM o, si solo se abre en este ordenador, la del proyecto.
fn contact() -> String {
    let origin = std::env::var("CRM_ORIGIN").unwrap_or_default();
    if origin.starts_with("https://") {
        origin
    } else {
        crate::launch::PROJECT.into()
    }
}
fn deliver() -> Fallible<u16> {
    let dir = std::env::var("CREDENTIALS_DIRECTORY")?;
    let key = std::fs::read(std::path::Path::new(&dir).join("pulsepyme-push"))?;
    let key = ES256KeyPair::from_bytes(&key)?;
    let v = serde_json::from_reader(std::io::stdin().take(8192))?;
    let req = make(v, &key, &contact())?;
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .proxy(None)
        .timeout_global(Some(Duration::from_secs(12)))
        .http_status_as_error(false)
        .build();
    let response = ureq::Agent::new_with_config(config).run(req)?;
    Ok(response.status().as_u16())
}
pub(crate) fn worker() {
    print!("{}", deliver().unwrap_or(500))
}

#[cfg(test)]
mod tests {
    use super::*;
    const WHO: &str = "https://crm.demo.example";
    fn demo(endpoint: &str) -> Value {
        let client = ES256KeyPair::generate();
        let keys = client.public_key().public_key().to_bytes_uncompressed();
        serde_json::json!({"endpoint":endpoint,"keys":{"auth":URL_SAFE_NO_PAD.encode([1u8;16]),"p256dh":URL_SAFE_NO_PAD.encode(keys)}})
    }
    #[test]
    fn encrypted() {
        let key = ES256KeyPair::from_bytes(&super::key().unwrap()).unwrap();
        for host in [
            "https://web.push.apple.com",
            "https://fcm.googleapis.com",
            "https://updates.push.services.mozilla.com",
        ] {
            let path = match host {
                "https://web.push.apple.com" => "/demo",
                "https://fcm.googleapis.com" => "/fcm/send/demo-demo-demo:demo",
                _ => "/wpush/v2/demo-demo-demo-demo",
            };
            let data = serde_json::json!([demo(&format!("{host}{path}")), "test"]);
            let req = make(data, &key, WHO).expect("build");
            assert_eq!(req.uri().to_string(), format!("{host}{path}"));
            assert_eq!(req.headers()["content-encoding"], "aes128gcm");
            assert_ne!(req.body(), b"test");
            // La firma va dirigida al servicio de ese dispositivo, y a ningún otro.
            let auth = req.headers()["authorization"].to_str().unwrap();
            let claims = auth.split('.').nth(1).expect(auth);
            let claims: Value =
                serde_json::from_slice(&URL_SAFE_NO_PAD.decode(claims).unwrap()).unwrap();
            assert_eq!(
                (&claims["aud"], &claims["sub"]),
                (&host.into(), &WHO.into())
            );
        }
    }
    #[test]
    fn refuses_other_sites_and_topics() {
        let key = ES256KeyPair::generate();
        let good = "https://fcm.googleapis.com/wp/demo-demo-demo-demo";
        assert!(make(serde_json::json!([demo(good), "mixed"]), &key, WHO).is_ok());
        assert!(make(serde_json::json!([demo(good), "Ana Ruiz"]), &key, WHO).is_err());
        for bad in [
            "https://example.com/wp/demo-demo-demo-demo",
            "https://fcm.googleapis.com@127.0.0.1/wp/demo-demo-demo-demo",
            "http://127.0.0.1/wp/demo-demo-demo-demo",
        ] {
            assert!(
                make(serde_json::json!([demo(bad), "test"]), &key, WHO).is_err(),
                "{bad}"
            );
        }
    }
}
