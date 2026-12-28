//! `pulsepyme hook-worker`: entrega un aviso a otro programa. Tiene red y no ve la base: recibe la
//! dirección y el aviso ya escrito, y solo devuelve el número con el que le han contestado.
use super::*;
use bots::provider::{Home, agent, url_ok};
use std::io::Read;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// No se ha llegado a hablar con él.
pub(super) const UNREACHED: u16 = 0;
const LARGEST: u64 = 64 << 10;
/// Lo que se espera a que conteste, en segundos.
const PATIENCE: u64 = 12;

#[derive(Serialize, Deserialize)]
pub(super) struct Parcel {
    pub url: String,
    pub event: String,
    pub id: String,
    pub sign: String,
    pub body: String,
}
/// A qué se puede llamar: a internet, con HTTPS; en la propia red, solo a la dirección escrita. Las de
/// algunos programas llevan su clave detrás de una interrogación.
pub(super) fn allowed(url: &str) -> bool {
    let (base, query) = url.split_once('?').unwrap_or((url, ""));
    let plain = |b: u8| b.is_ascii_graphic() && !b"'\"<>\\#@".contains(&b);
    url.len() <= 600 && query.bytes().all(plain) && (url_ok(base) || Home::read(base).is_some())
}
fn post(p: &Parcel) -> Option<u16> {
    if !allowed(&p.url) {
        return None;
    }
    let base = p.url.split('?').next().unwrap_or_default();
    let home = if url_ok(base) { None } else { Home::read(base) };
    let answer = agent(PATIENCE, home)
        .post(&p.url)
        .header("content-type", "application/json; charset=utf-8")
        .header("user-agent", control::PROGRAM)
        .header("x-pulsepyme-evento", &p.event)
        .header("x-pulsepyme-entrega", &p.id)
        .header("x-pulsepyme-firma", format!("sha256={}", p.sign))
        .send(&p.body);
    Some(answer.ok()?.status().as_u16())
}
pub fn worker() {
    let input = std::io::stdin().take(LARGEST);
    let parcel = serde_json::from_reader::<_, Parcel>(input).ok();
    print!("{}", parcel.and_then(|p| post(&p)).unwrap_or(UNREACHED))
}
/// Se lo da al operario y espera a que diga cómo ha ido.
pub(super) async fn hand(parcel: &Parcel) -> u16 {
    let path = admin::run_dir().join("hooks.sock");
    let job = async {
        let text = serde_json::to_vec(parcel).ok()?;
        let mut s = tokio::net::UnixStream::connect(path).await.ok()?;
        s.write_all(&text).await.ok()?;
        s.shutdown().await.ok()?;
        let mut code = String::new();
        s.take(8).read_to_string(&mut code).await.ok()?;
        code.trim().parse().ok()
    };
    let wait = std::time::Duration::from_secs(PATIENCE + 4);
    let code = tokio::time::timeout(wait, job).await;
    code.ok().flatten().unwrap_or(UNREACHED)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_donde_se_puede_avisar() {
        for bien in [
            "https://hooks.zapier.com/hooks/catch/123/abc/",
            "https://hook.eu1.make.com/abcdef",
            "https://demo.app.n8n.cloud/webhook/0a1b-2c",
            "https://a.example/flujo?version=1&sig=a%2Fb-_c",
            "http://192.168.1.20:5678/webhook/0a1b",
            "http://localhost:5678/webhook/0a1b",
        ] {
            assert!(allowed(bien), "{bien}");
        }
        for mal in [
            "",
            "hooks.zapier.com/1",
            "http://hooks.example.com.evil/ x",
            "http://8.8.8.8/x",
            "http://169.254.169.254/latest",
            "https://ana@a.example/x",
            "https://a.example/x?b=<c>",
            "https://a.example/x#b",
            "file:///etc/passwd",
        ] {
            assert!(!allowed(mal), "{mal}");
        }
    }
    /// De verdad, contra un servidor en este equipo.
    #[test]
    fn llega_con_su_firma() {
        use std::io::Write;
        let l = std::net::TcpListener::bind("127.0.0.1:0").expect("puerto");
        let port = l.local_addr().expect("puerto").port();
        let got = std::thread::spawn(move || {
            let (mut s, _) = l.accept().expect("conexión");
            let mut text = String::new();
            let mut b = [0; 4096];
            while !text.ends_with("{\"a\":1}") {
                let n = s.read(&mut b).expect("lectura");
                text += std::str::from_utf8(&b[..n]).expect("texto");
            }
            s.write_all(b"HTTP/1.1 202 Accepted\r\ncontent-length: 0\r\nconnection: close\r\n\r\n")
                .expect("respuesta");
            text
        });
        let p = Parcel {
            url: format!("http://127.0.0.1:{port}/webhook/x?k=1"),
            event: "prueba".into(),
            id: "abc".into(),
            sign: "00ff".into(),
            body: "{\"a\":1}".into(),
        };
        assert_eq!(post(&p), Some(202));
        let got = got.join().expect("servidor");
        assert!(got.starts_with("POST /webhook/x?k=1 HTTP/1.1\r\n"), "{got}");
        assert!(
            got.contains("x-pulsepyme-firma: sha256=00ff\r\n")
                && got.contains("x-pulsepyme-entrega: abc\r\n")
        );
    }
}
