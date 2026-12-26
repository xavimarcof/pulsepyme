use super::*;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

/// Una puerta con un CRM de mentira detrás, que contesta con lo que le ha llegado.
struct Bench {
    door: Arc<Door>,
    dir: PathBuf,
}
impl Bench {
    fn new(name: &str, origin: &str, https: Https) -> Self {
        let dir = std::env::temp_dir().join(format!("mo-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("https")).unwrap();
        let authority = origin.split("://").nth(1).unwrap().to_owned();
        let settings = Settings {
            data: dir.clone(),
            run: dir.clone(),
            origin: origin.into(),
            host: authority.split(':').next().unwrap().to_owned(),
            https,
            tailscale: false,
            plain: String::new(),
            secure: String::new(),
        };
        let door = Arc::new(Door {
            authority,
            web: dir.join("web.sock"),
            remote: dir.join("mcp.sock"),
            limits: Limits::default(),
            certs: Arc::new(Certs::new(&settings).unwrap()),
            room: Arc::new(Semaphore::new(9)),
            settings,
        });
        Self { door, dir }
    }
    fn serving(self) -> Self {
        for (name, path) in [("web", &self.door.web), ("mcp", &self.door.remote)] {
            let listener = tokio::net::UnixListener::bind(path).unwrap();
            tokio::spawn(async move {
                while let Ok((stream, _)) = listener.accept().await {
                    let echo = service_fn(move |req: Request<Incoming>| async move {
                        let (head, body) = req.into_parts();
                        let size = body.collect().await.map(|b| b.to_bytes().len());
                        let mut text = format!("{name} {} {}\n", head.method, head.uri);
                        for (k, v) in &head.headers {
                            text += &format!("{k}: {}\n", v.to_str().unwrap());
                        }
                        text += &format!("cuerpo: {size:?}");
                        let r = Response::builder()
                            .header("x-suyo", "1")
                            .header("keep-alive", "9");
                        Ok::<_, Infallible>(r.body(Full::new(Bytes::from(text))).unwrap())
                    });
                    tokio::spawn(
                        hyper::server::conn::http1::Builder::new()
                            .serve_connection(TokioIo::new(stream), echo),
                    );
                }
            });
        }
        self
    }
    async fn send(&self, raw: &str, secure: bool) -> String {
        let (mut mine, theirs) = tokio::io::duplex(1 << 20);
        let (door, ip) = (self.door.clone(), "203.0.113.7".parse().unwrap());
        tokio::spawn(async move { attend(theirs, ip, door, secure).await });
        mine.write_all(raw.as_bytes()).await.unwrap();
        let mut out = vec![];
        let read = mine.read_to_end(&mut out);
        let _ = tokio::time::timeout(Duration::from_secs(5), read).await;
        String::from_utf8(out).unwrap()
    }
    async fn get(&self, path: &str, more: &str) -> String {
        let host = &self.door.authority;
        let raw = format!("GET {path} HTTP/1.1\r\nhost: {host}\r\nconnection: close\r\n{more}\r\n");
        self.send(&raw, true).await
    }
}
impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}
const SITE: &str = "https://crm.demo.example";

#[tokio::test]
async fn passes_only_what_belongs_to_the_crm() {
    let b = Bench::new("reparto", SITE, Https::Own).serving();
    let r = b.get("/crm/contactos?q=ana", "cookie: a=b\r\n").await;
    assert!(
        r.starts_with("HTTP/1.1 200") && r.contains("web GET /crm/contactos?q=ana\n"),
        "{r}"
    );
    assert!(
        r.contains("cookie: a=b\n") && r.contains("x-suyo: 1") && !r.contains("keep-alive"),
        "{r}"
    );
    assert!(b.get("/", "").await.contains("location: /crm\r\n"));
    for path in ["/otra", "/crmx", "/.env", "/mcp/otra", "//crm"] {
        assert!(b.get(path, "").await.starts_with("HTTP/1.1 404"), "{path}");
    }
    let r = b
        .get(
            "/mcp",
            "authorization: Bearer x\r\ncookie: a=b\r\nuser-agent: z\r\n",
        )
        .await;
    assert!(
        r.contains("mcp GET /mcp\n") && r.contains("authorization: Bearer x"),
        "{r}"
    );
    assert!(!r.contains("cookie") && !r.contains("user-agent"), "{r}");
    assert!(b.get("/mcp?clave=1", "").await.starts_with("HTTP/1.1 400"));
}
#[tokio::test]
async fn nobody_says_who_they_are_with_a_header() {
    let b = Bench::new("cabeceras", SITE, Https::Own).serving();
    let lies = "Tailscale-User-Login: jefa@demo.example\r\nx-forwarded-for: 1.2.3.4\r\nx-forwarded-host: otra\r\nforwarded: for=1\r\nx-real-ip: 1\r\n";
    let r = b.get("/crm", lies).await.to_lowercase();
    assert!(
        r.contains("web get /crm")
            && !r.contains("tailscale")
            && !r.contains("forwarded")
            && !r.contains("real-ip"),
        "{r}"
    );
}
#[tokio::test]
async fn only_answers_to_its_name() {
    let b = Bench::new("nombre", "http://localhost:8080", Https::None).serving();
    let ask = |method: &str, host: &str| {
        format!(
            "{method} /crm/acceso?a=1 HTTP/1.1\r\n{host}content-length: 0\r\nconnection: close\r\n\r\n"
        )
    };
    let r = b.send(&ask("GET", "host: localhost:8080\r\n"), false).await;
    assert!(r.starts_with("HTTP/1.1 200"), "{r}");
    // Una web ajena que haga pasar su nombre por este ordenador no llega al CRM.
    for host in [
        "host: malo.example:8080\r\n",
        "host: 192.168.1.9:8080\r\n",
        "host: localhost\r\n",
        "host: localhost:8080\r\nhost: b\r\n",
        "",
    ] {
        let r = b.send(&ask("POST", host), false).await;
        assert!(
            r.starts_with("HTTP/1.1 4") && !r.contains("web POST"),
            "{host} {r}"
        );
        let r = b.send(&ask("GET", host), false).await;
        assert!(!r.contains("web GET"), "{host} {r}");
    }
    let r = b.send(&ask("GET", "host: 127.0.0.1:8080\r\n"), false).await;
    assert!(
        r.contains("location: http://localhost:8080/crm/acceso?a=1\r\n"),
        "{r}"
    );
}
#[tokio::test]
async fn what_is_too_big_or_too_often() {
    let b = Bench::new("limites", SITE, Https::Own).serving();
    let post = |path: &str, size: usize| {
        let body = "a".repeat(size);
        format!(
            "POST {path} HTTP/1.1\r\nhost: crm.demo.example\r\nconnection: close\r\ncontent-length: {size}\r\n\r\n{body}"
        )
    };
    assert!(
        b.send(&post("/crm/guardar", 100_000), true)
            .await
            .contains("cuerpo: Ok(100000)")
    );
    assert!(
        b.send(&post("/crm/acceso", 17_000), true)
            .await
            .starts_with("HTTP/1.1 413")
    );
    // Sin decir cuánto ocupa, se corta al pasarse.
    let body = format!("{:x}\r\n{}\r\n0\r\n\r\n", 17_000, "a".repeat(17_000));
    let raw = format!(
        "POST /crm/acceso HTTP/1.1\r\nhost: crm.demo.example\r\nconnection: close\r\ntransfer-encoding: chunked\r\n\r\n{body}"
    );
    let r = b.send(&raw, true).await;
    assert!(
        r.starts_with("HTTP/1.1 413") || r.starts_with("HTTP/1.1 502"),
        "{r}"
    );
    let mut codes = vec![];
    for _ in 0..30 {
        codes.push(b.get("/crm/acceso", "").await[9..12].to_owned())
    }
    assert!(
        codes.iter().any(|c| c == "429") && codes[0] == "200",
        "{codes:?}"
    );
    assert!(b.get("/crm", "").await.starts_with("HTTP/1.1 200"));
}
#[tokio::test]
async fn while_it_starts() {
    let b = Bench::new("espera", SITE, Https::Own);
    let r = b.get("/crm", "").await;
    assert!(
        r.starts_with("HTTP/1.1 503")
            && r.contains("Mostrador está arrancando")
            && r.contains("refresh"),
        "{r}"
    );
    // Sin certificado todavía, el puerto 80 dice qué falta y contesta a quien lo comprueba.
    let plain = |path: &str| {
        format!("GET {path} HTTP/1.1\r\nhost: crm.demo.example\r\nconnection: close\r\n\r\n")
    };
    let r = b.send(&plain("/crm"), false).await;
    assert!(
        r.starts_with("HTTP/1.1 503") && r.contains("certificado"),
        "{r}"
    );
    assert!(
        b.send(&plain("/.well-known/acme-challenge/nada"), false)
            .await
            .starts_with("HTTP/1.1 404")
    );
}
