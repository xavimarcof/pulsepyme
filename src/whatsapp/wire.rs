//! `pulsepyme whatsapp-worker`: habla con Meta. Tiene red y no ve la base: recibe una petición con su clave
//! y, si hace falta, un archivo, y devuelve lo que le han contestado.
//!
//! Solo llama a Meta. De lo que no ha llegado a salir se distingue lo que no se sabe: repetir lo segundo
//! sería escribir dos veces a la misma persona.
use super::*;
use bots::provider::{Home, agent};
use std::io::{BufRead, Read, Write};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Lo que ocupa como mucho un archivo, de entrada y de salida.
pub(super) const LARGEST: usize = 16 << 20;
/// No ha salido de aquí.
pub(super) const UNREACHED: u16 = 0;
/// Ha salido y no se sabe qué ha pasado.
pub(super) const UNKNOWN: u16 = 1;
const HERE: &str = "https://graph.facebook.com/v27.0";
/// Lo que se espera a que conteste, en segundos.
const PATIENCE: u64 = 50;
/// Dónde tiene Meta los archivos: la dirección la da ella en cada descarga.
const HOSTS: [&str; 5] = [
    "facebook.com",
    "fbsbx.com",
    "fbcdn.net",
    "whatsapp.net",
    "whatsapp.com",
];

states! {
    pub(super) enum Way {
        Get = "get",
        Post = "post",
        Delete = "delete",
        /// Manda un archivo.
        Upload = "subir",
        /// Trae uno. `path` es su dirección entera.
        Fetch = "bajar",
    }
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Order {
    pub way: Way,
    pub token: String,
    /// Detrás de la dirección de Meta, sin barra.
    pub path: String,
    pub body: Value,
    /// De un archivo que se manda: su nombre y de qué clase es.
    pub name: String,
    pub mime: String,
}
#[derive(Default, Serialize, Deserialize, Debug)]
#[serde(default)]
pub(super) struct Answer {
    pub code: u16,
    pub body: Value,
    /// El archivo pasa de lo que se guarda.
    pub large: bool,
    #[serde(skip)]
    pub bytes: Vec<u8>,
}
impl Answer {
    fn of(code: u16) -> Self {
        Answer {
            code,
            ..Default::default()
        }
    }
    pub fn good(&self) -> bool {
        (200..300).contains(&self.code)
    }
    /// El número con el que Meta explica un fallo. Sin él, cero.
    pub fn fault(&self) -> i64 {
        self.body["error"]["code"].as_i64().unwrap_or_default()
    }
}

// ── El operario ──

/// Otra dirección a la que hablarle, en las pruebas. El arranque no la deja pasar, y solo vale una de la
/// propia red.
fn base() -> (String, Option<Home>) {
    match env::var("CRM_META_PRUEBA") {
        Ok(url) if url.starts_with("http://") => {
            let home = Home::read(&url);
            (url, home)
        }
        _ => (HERE.into(), None),
    }
}
/// ¿Es de Meta la dirección de un archivo?
fn theirs(url: &str) -> bool {
    let Ok(uri) = url.parse::<ureq::http::Uri>() else {
        return false;
    };
    let host = uri.host().unwrap_or_default().to_ascii_lowercase();
    url.starts_with("https://")
        && url.len() <= 4000
        && uri
            .authority()
            .is_some_and(|a| a.as_str() == uri.host().unwrap_or_default())
        && HOSTS.iter().any(|h| {
            host.strip_suffix(h)
                .is_some_and(|r| r.is_empty() || r.ends_with('.'))
        })
}
fn clean(path: &str) -> bool {
    let good = |b: u8| b.is_ascii_alphanumeric() || b"/_-.?=&,%".contains(&b);
    !path.is_empty() && path.len() < 1000 && path.bytes().all(good) && !path.contains("..")
}
/// El formulario con el que se manda un archivo.
fn parcel(o: &Order, file: &[u8]) -> Option<(String, Vec<u8>)> {
    let mut mark = [0u8; 16];
    getrandom::getrandom(&mut mark).ok()?;
    let mark: String = mark.iter().map(|b| format!("{b:02x}")).collect();
    let plain = |t: &str| t.replace(['"', '\r', '\n', '\\'], "_");
    let mut out = Vec::with_capacity(file.len() + 600);
    for (name, value) in [("messaging_product", "whatsapp"), ("type", &plain(&o.mime))] {
        out.extend(
            format!(
                "--{mark}\r\ncontent-disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .into_bytes(),
        );
    }
    out.extend(
        format!(
            "--{mark}\r\ncontent-disposition: form-data; name=\"file\"; filename=\"{}\"\r\ncontent-type: {}\r\n\r\n",
            plain(&o.name),
            plain(&o.mime)
        )
        .into_bytes(),
    );
    out.extend(file);
    out.extend(format!("\r\n--{mark}--\r\n").into_bytes());
    Some((format!("multipart/form-data; boundary={mark}"), out))
}
/// ¿Se sabe que no ha llegado a salir?
fn never_left(e: &ureq::Error) -> bool {
    match e {
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed => true,
        ureq::Error::Timeout(t) => matches!(t, ureq::Timeout::Resolve | ureq::Timeout::Connect),
        ureq::Error::Io(e) => e.kind() == std::io::ErrorKind::ConnectionRefused,
        _ => false,
    }
}
fn talk(o: &Order, file: &[u8]) -> Answer {
    let (base, home) = base();
    let fetch = o.way == Way::Fetch;
    let url = if fetch {
        o.path.clone()
    } else {
        format!("{base}/{}", o.path)
    };
    let known = match (&home, fetch) {
        (Some(_), true) => o.path.starts_with(&base),
        (None, true) => theirs(&o.path),
        (_, false) => clean(&o.path),
    };
    if !known || !o.token.bytes().all(|b| b.is_ascii_graphic()) {
        return Answer::of(UNREACHED);
    }
    let agent = agent(PATIENCE, home);
    let bearer = format!("Bearer {}", o.token);
    let sent = match o.way {
        Way::Get | Way::Fetch => agent
            .get(&url)
            .header("authorization", &bearer)
            .header("user-agent", control::PROGRAM)
            .call(),
        Way::Delete => agent.delete(&url).header("authorization", &bearer).call(),
        Way::Post => agent
            .post(&url)
            .header("authorization", &bearer)
            .header("content-type", "application/json; charset=utf-8")
            .send(o.body.to_string()),
        Way::Upload => match parcel(o, file) {
            Some((kind, form)) => agent
                .post(&url)
                .header("authorization", &bearer)
                .header("content-type", &kind)
                .send(&form[..]),
            None => return Answer::of(UNREACHED),
        },
        Way::Other(_) => return Answer::of(UNREACHED),
    };
    let mut r = match sent {
        Ok(r) => r,
        Err(e) if never_left(&e) => return Answer::of(UNREACHED),
        Err(_) => return Answer::of(UNKNOWN),
    };
    let code = r.status().as_u16();
    let most = if fetch { LARGEST } else { 2 << 20 };
    let mut bytes = vec![];
    let read = (r.body_mut().as_reader())
        .take(most as u64 + 1)
        .read_to_end(&mut bytes);
    // Si ha dicho que sí, ha sido que sí, aunque se corte después.
    let mut answer = Answer::of(code);
    if read.is_err() && fetch {
        return Answer::of(UNREACHED);
    }
    if fetch && answer.good() {
        answer.large = bytes.len() > most;
        if !answer.large {
            answer.bytes = bytes
        }
    } else {
        answer.body = serde_json::from_slice(&bytes).unwrap_or_default()
    }
    answer
}
pub fn worker() {
    let mut input = std::io::BufReader::new(std::io::stdin().take(LARGEST as u64 + (1 << 20)));
    let mut line = String::new();
    let mut file = vec![];
    let read = input.read_line(&mut line).is_ok() && input.read_to_end(&mut file).is_ok();
    let answer = match serde_json::from_str::<Order>(&line) {
        Ok(o) if read => talk(&o, &file),
        _ => Answer::of(UNREACHED),
    };
    let mut out = std::io::stdout().lock();
    if let Ok(head) = serde_json::to_string(&answer) {
        let _ = writeln!(out, "{head}");
        let _ = out.write_all(&answer.bytes);
        let _ = out.flush();
    }
}

// ── Desde el CRM ──

/// Se lo da al operario y espera a que diga cómo ha ido.
pub(super) async fn call(order: &Order, file: &[u8]) -> Answer {
    let path = admin::run_dir().join("whatsapp.sock");
    let Ok(mut head) = serde_json::to_vec(order) else {
        return Answer::of(UNREACHED);
    };
    head.push(b'\n');
    let Ok(mut s) = tokio::net::UnixStream::connect(path).await else {
        return Answer::of(UNREACHED);
    };
    let job = async {
        s.write_all(&head).await.ok()?;
        s.write_all(file).await.ok()?;
        s.shutdown().await.ok()?;
        let mut all = vec![];
        s.take(LARGEST as u64 + (3 << 20))
            .read_to_end(&mut all)
            .await
            .ok()?;
        let end = all.iter().position(|b| *b == b'\n')?;
        let mut answer: Answer = serde_json::from_slice(&all[..end]).ok()?;
        answer.bytes = all.split_off(end + 1);
        Some(answer)
    };
    let wait = std::time::Duration::from_secs(PATIENCE + 8);
    let done = tokio::time::timeout(wait, job).await;
    done.ok().flatten().unwrap_or_else(|| Answer::of(UNKNOWN))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn los_archivos_solo_se_piden_a_meta() {
        for bien in [
            "https://lookaside.fbsbx.com/whatsapp_business/attachments/?mid=1&ext=2&hash=a",
            "https://scontent.xx.fbcdn.net/v/t.1?a=b",
            "https://graph.facebook.com/x",
        ] {
            assert!(theirs(bien), "{bien}");
        }
        for mal in [
            "",
            "http://lookaside.fbsbx.com/x",
            "https://fbsbx.com.malo.example/x",
            "https://malofbsbx.com/x",
            "https://lookaside.fbsbx.com:8443/x",
            "https://ana@lookaside.fbsbx.com/x",
            "https://127.0.0.1/x",
        ] {
            assert!(!theirs(mal), "{mal}");
        }
    }
    #[test]
    fn a_meta_solo_se_le_piden_rutas_limpias() {
        assert!(clean("123/messages") && clean("1/message_templates?fields=name,status&limit=100"));
        for mal in ["", "../x", "1/x y", "1/x#a", "1@malo.example/x", "1/\r\nx"] {
            assert!(!clean(mal), "{mal}");
        }
    }
    #[test]
    fn el_archivo_va_entero_y_su_nombre_no_abre_nada() {
        let o = Order {
            name: "a\"\r\nx: y.pdf".into(),
            mime: "application/pdf".into(),
            ..Default::default()
        };
        let (kind, form) = parcel(&o, b"%PDF\r\n\x00\xff").expect("formulario");
        let mark = kind.split("boundary=").nth(1).expect("marca");
        let text = String::from_utf8_lossy(&form);
        assert!(text.contains("filename=\"a___x: y.pdf\"\r\n"), "{text}");
        assert!(form.windows(8).any(|w| w == b"%PDF\r\n\x00\xff"));
        assert!(text.ends_with(&format!("\r\n--{mark}--\r\n")));
    }
}
