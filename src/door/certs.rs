//! El certificado del HTTPS. Se pide a Let's Encrypt, que es gratuito, y se renueva solo. Vale tanto para un
//! dominio como para la IP de un servidor que todavía no tiene ninguno.
use crate::{
    Res, err,
    launch::{Row, Settings, write_private},
};
use instant_acme::{
    Account, AccountCredentials, AuthorizationStatus, BodyWrapper, BytesResponse, ChallengeType,
    Error, HttpClient, Identifier, LetsEncrypt, NewAccount, NewOrder, OrderStatus, RetryPolicy,
};
use std::{
    collections::HashMap,
    fs,
    net::ToSocketAddrs,
    path::PathBuf,
    pin::Pin,
    sync::{Arc, Mutex, RwLock},
    time::Duration,
};
use tokio_rustls::rustls::{
    ServerConfig,
    crypto::aws_lc_rs,
    pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject},
    server::{ClientHello, ResolvesServerCert},
    sign::CertifiedKey,
};

const NAME: &str = "Certificado HTTPS";

pub(super) struct Certs {
    dir: PathBuf,
    settings: Settings,
    current: RwLock<Option<(Arc<CertifiedKey>, Life)>>,
    /// Lo que pregunta quien da el certificado para comprobar que la dirección es de este servidor.
    challenges: Mutex<HashMap<String, String>>,
    /// Por qué no hay certificado todavía.
    why: Mutex<String>,
}
impl std::fmt::Debug for Certs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Certs")
    }
}
impl ResolvesServerCert for Certs {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        self.current.read().ok()?.as_ref().map(|c| c.0.clone())
    }
}
/// Desde cuándo y hasta cuándo vale, en segundos.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Life(i64, i64);
impl Life {
    /// Se renueva cuando queda un tercio: sobra tiempo aunque falle varias veces.
    fn due(self, now: i64) -> bool {
        self.1 - now < (self.1 - self.0) / 3
    }
}
fn now() -> i64 {
    chrono::Utc::now().timestamp()
}
impl Certs {
    pub fn new(s: &Settings) -> Res<Self> {
        let me = Self {
            dir: s.data.join("https"),
            settings: s.clone(),
            current: RwLock::default(),
            challenges: Mutex::default(),
            why: Mutex::new("Se está pidiendo el certificado que cifra la conexión. Suele tardar menos de un minuto.".into()),
        };
        // El de otra dirección no sirve: si se ha cambiado de dominio, se pide otro.
        if fs::read_to_string(me.dir.join("de.txt")).is_ok_and(|of| of == s.host)
            && let Ok(pem) = fs::read(me.dir.join("certificado.pem"))
            && let Ok(key) = fs::read(me.dir.join("clave.pem"))
        {
            me.load(&pem, &key)
                .unwrap_or_else(|e| eprintln!("El certificado guardado no sirve: {e}"))
        }
        Ok(me)
    }
    pub fn config(self: &Arc<Self>) -> Res<Arc<ServerConfig>> {
        let mut config =
            ServerConfig::builder_with_provider(Arc::new(aws_lc_rs::default_provider()))
                .with_safe_default_protocol_versions()
                .map_err(err)?
                .with_no_client_auth()
                .with_cert_resolver(self.clone());
        config.alpn_protocols = vec![b"http/1.1".to_vec()];
        Ok(Arc::new(config))
    }
    pub fn challenge(&self, token: &str) -> Option<String> {
        self.challenges.lock().ok()?.get(token).cloned()
    }
    /// Por qué hay que esperar, si todavía no hay certificado en vigor.
    pub fn waiting(&self) -> Option<String> {
        let ready = self
            .current
            .read()
            .is_ok_and(|c| c.as_ref().is_some_and(|c| c.1.1 > now()));
        (!ready).then(|| self.why.lock().map_or(String::new(), |w| w.clone()))
    }
    fn load(&self, pem: &[u8], key: &[u8]) -> Res<()> {
        let chain: Vec<CertificateDer<'static>> = CertificateDer::pem_slice_iter(pem)
            .collect::<Result<_, _>>()
            .map_err(err)?;
        let life = life(chain.first().ok_or("Está vacío")?).ok_or("No se entiende")?;
        let key = PrivateKeyDer::from_pem_slice(key).map_err(err)?;
        let ready =
            CertifiedKey::from_der(chain, key, &aws_lc_rs::default_provider()).map_err(err)?;
        *self.current.write().map_err(err)? = Some((Arc::new(ready), life));
        Ok(())
    }
    fn note(&self, fine: bool, note: String) {
        let row = Row {
            name: NAME.into(),
            fine,
            note,
            ..Default::default()
        };
        if let Ok(raw) = serde_json::to_vec(&row) {
            let _ = write_private(&self.dir.join("estado.json"), &raw);
        }
    }
    /// Lo pide si falta y lo renueva cuando toca. No acaba nunca.
    pub async fn renew(self: Arc<Self>) {
        let mut falls = 0u32;
        loop {
            let life = self
                .current
                .read()
                .ok()
                .and_then(|c| c.as_ref().map(|c| c.1));
            if let Some(life) = life.filter(|l| !l.due(now())) {
                falls = 0;
                let until = chrono::DateTime::from_timestamp(life.1, 0)
                    .map_or(String::new(), |t| t.format("%d/%m/%Y").to_string());
                self.note(true, format!("En vigor hasta el {until}. Se renueva solo"));
                tokio::time::sleep(Duration::from_secs(3600)).await;
                continue;
            }
            let (why, pause) = match self.clone().order().await {
                Ok(()) => {
                    eprintln!("Certificado de {} listo", self.settings.host);
                    continue;
                }
                // Sin haber llamado a nadie se puede volver a mirar enseguida.
                Err(Trouble::NotYet(why)) => (why, 30),
                Err(Trouble::Refused(why)) => {
                    falls += 1;
                    // Let's Encrypt admite cinco intentos fallidos por hora.
                    (why, if falls < 3 { 120 } else { 1800 })
                }
            };
            let mut again = false;
            if let Ok(mut old) = self.why.lock() {
                again = *old == why;
                *old = why.clone()
            }
            if !again {
                eprintln!("{NAME}: {why}")
            }
            // Con uno en vigor todavía, que falle la renovación no deja a nadie fuera.
            self.note(self.waiting().is_none() && falls < 3, why);
            tokio::time::sleep(Duration::from_secs(pause)).await;
        }
    }
    async fn order(self: Arc<Self>) -> Result<(), Trouble> {
        let host = self.settings.host.clone();
        let ip = self.settings.ip();
        if ip.is_none() {
            let at = format!("{host}:80");
            let found =
                tokio::task::spawn_blocking(move || at.to_socket_addrs().map(|a| a.count())).await;
            if !matches!(found, Ok(Ok(1..))) {
                return Err(Trouble::NotYet(format!(
                    "{host} todavía no lleva a ningún sitio. En el panel de tu dominio, crea un registro A con la IP de este servidor. En cuanto funcione, sigue solo"
                )));
            }
        }
        let account = self.account().await.map_err(refused)?;
        let who = [match ip {
            Some(ip) => Identifier::Ip(ip),
            None => Identifier::Dns(host),
        }];
        let mut order = NewOrder::new(&who);
        if ip.is_some() {
            // Los de una IP solo existen en la modalidad de seis días.
            order = order.profile("shortlived")
        }
        let mut order = account.new_order(&order).await.map_err(refused)?;
        let result = self.prove(&mut order).await;
        if let Ok(mut all) = self.challenges.lock() {
            all.clear()
        }
        let (key, chain) = result?;
        (self.load(chain.as_bytes(), key.as_bytes()))
            .and_then(|_| write_private(&self.dir.join("clave.pem"), key.as_bytes()))
            .and_then(|_| write_private(&self.dir.join("certificado.pem"), chain.as_bytes()))
            .and_then(|_| write_private(&self.dir.join("de.txt"), self.settings.host.as_bytes()))
            .map_err(Trouble::Refused)
    }
    async fn prove(&self, order: &mut instant_acme::Order) -> Result<(String, String), Trouble> {
        let mut parts = order.authorizations();
        while let Some(part) = parts.next().await {
            let mut part = part.map_err(refused)?;
            match part.status {
                AuthorizationStatus::Pending => {}
                AuthorizationStatus::Valid => continue,
                _ => {
                    return Err(Trouble::Refused(
                        "Let's Encrypt no ha aceptado la dirección".into(),
                    ));
                }
            }
            let mut ask = (part.challenge(ChallengeType::Http01)).ok_or(Trouble::Refused(
                "Let's Encrypt no ofrece la comprobación por el puerto 80".into(),
            ))?;
            if let Ok(mut all) = self.challenges.lock() {
                all.insert(
                    ask.token.clone(),
                    ask.key_authorization().as_str().to_owned(),
                );
            }
            ask.set_ready().await.map_err(refused)?
        }
        let patience = RetryPolicy::new()
            .initial_delay(Duration::from_secs(1))
            .timeout(Duration::from_secs(90));
        let said = match order.poll_ready(&patience).await {
            Ok(OrderStatus::Ready) => None,
            Ok(_) => Some(cause(order).await),
            Err(e @ Error::Api(_)) => Some(e.to_string()),
            Err(e) => return Err(refused(e)),
        };
        if let Some(said) = said {
            return Err(Trouble::Refused(explain(&self.settings.host, &said)));
        }
        let key = order.finalize().await.map_err(refused)?;
        let chain = order.poll_certificate(&patience).await.map_err(refused)?;
        Ok((key, chain))
    }
    async fn account(&self) -> Result<Account, Error> {
        let path = self.dir.join("cuenta.json");
        // Quien tiene su propia autoridad la escribe aquí; las pruebas, también.
        let at = std::env::var("PULSEPYME_ACME")
            .ok()
            .filter(|v| !v.is_empty());
        let at = at.unwrap_or_else(|| LetsEncrypt::Production.url().to_owned());
        let saved: Option<(String, AccountCredentials)> = fs::read(&path)
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok());
        if let Some((of, saved)) = saved
            && of == at
        {
            return Account::builder_with_http(client()?)
                .from_credentials(saved)
                .await;
        }
        let new = NewAccount {
            contact: &[],
            terms_of_service_agreed: true,
            only_return_existing: false,
        };
        let (account, made) = Account::builder_with_http(client()?)
            .create(&new, at.clone(), None)
            .await?;
        if let Ok(raw) = serde_json::to_vec(&(at, made)) {
            let _ = write_private(&path, &raw);
        }
        Ok(account)
    }
}
enum Trouble {
    /// Falta algo de este lado: no se ha pedido nada.
    NotYet(String),
    Refused(String),
}
/// Lo que ha contestado al comprobar la dirección.
async fn cause(order: &mut instant_acme::Order) -> String {
    let mut said = String::new();
    let mut parts = order.authorizations();
    while let Some(Ok(part)) = parts.next().await {
        let found = (part.challenges.iter()).find_map(|c| c.error.as_ref()?.detail.clone());
        said = found.unwrap_or(said)
    }
    said
}
/// Lo mismo, en palabras de quien puede arreglarlo.
fn explain(host: &str, said: &str) -> String {
    let low = said.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| low.contains(w));
    let ip = host
        .trim_matches(['[', ']'])
        .parse::<std::net::IpAddr>()
        .is_ok();
    let plain = if any(&["nxdomain", "no valid a records", "dns problem", "error:dns"]) {
        format!(
            "{host} todavía no lleva a este servidor. Revisa el registro A de tu dominio: los cambios pueden tardar unas horas"
        )
    } else if any(&[
        "timeout",
        "timed out",
        "refused",
        "unreachable",
        "no route",
        "error:connection",
    ]) {
        let also = if ip {
            ""
        } else {
            ", y comprueba que el dominio apunta a este servidor"
        };
        format!(
            "Desde internet no se llega al puerto 80 de {host}. Ábrelo en el cortafuegos de tu proveedor{also}"
        )
    } else if any(&["invalid response", "unauthorized"]) && !ip {
        format!(
            "{host} lleva a otro servidor. Cambia el registro A de tu dominio para que apunte a este"
        )
    } else {
        format!("No se ha podido comprobar que {host} es de este servidor")
    };
    if said.is_empty() {
        plain
    } else {
        format!("{plain}. La autoridad de certificados dice: {said}")
    }
}
fn refused(e: Error) -> Trouble {
    let said = e.to_string();
    let low = said.to_lowercase();
    Trouble::Refused(
        if low.contains("ratelimited") || low.contains("rate limit") {
            format!(
                "Let's Encrypt pide esperar porque se han pedido demasiados certificados. Se vuelve a intentar solo. Dice: {said}"
            )
        } else {
            format!("No se ha podido pedir el certificado a Let's Encrypt: {said}")
        },
    )
}

// ── Las peticiones a quien da el certificado ──

struct Client(ureq::Agent);
fn client() -> Result<Box<dyn HttpClient>, Error> {
    use ureq::tls::{Certificate, RootCerts, TlsConfig};
    let mut config = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(30)))
        .http_status_as_error(false)
        .user_agent("pulsepyme")
        .proxy(None);
    if let Some(path) = std::env::var_os("PULSEPYME_ACME_CA") {
        let pem = fs::read(path).map_err(|e| Error::Other(Box::new(e)))?;
        let root = Certificate::from_pem(&pem).map_err(|e| Error::Other(Box::new(e)))?;
        let tls = TlsConfig::builder()
            .root_certs(RootCerts::new_with_certs(&[root]))
            .build();
        config = config.tls_config(tls)
    }
    Ok(Box::new(Client(ureq::Agent::new_with_config(
        config.build(),
    ))))
}
impl HttpClient for Client {
    fn request(
        &self,
        req: axum::http::Request<BodyWrapper<hyper::body::Bytes>>,
    ) -> Pin<Box<dyn Future<Output = Result<BytesResponse, Error>> + Send>> {
        let agent = self.0.clone();
        Box::pin(async move {
            use http_body_util::BodyExt;
            let other = |e: Box<dyn std::error::Error + Send + Sync>| Error::Other(e);
            let (head, body) = req.into_parts();
            let body = match body.collect().await {
                Ok(b) => b.to_bytes().to_vec(),
                Err(e) => match e {},
            };
            let work = move || -> Result<BytesResponse, ureq::Error> {
                let r = agent.run(axum::http::Request::from_parts(head, body))?;
                let (head, mut body) = r.into_parts();
                let bytes = body.with_config().limit(1 << 20).read_to_vec()?;
                let full = http_body_util::Full::new(hyper::body::Bytes::from(bytes));
                Ok(axum::http::Response::from_parts(head, full).into())
            };
            tokio::task::spawn_blocking(work)
                .await
                .map_err(|e| other(e.into()))?
                .map_err(|e| other(e.into()))
        })
    }
}

// ── Leer las fechas del certificado ──

/// Un elemento DER: su clase, lo que lleva dentro y lo que queda detrás.
fn element(raw: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (tag, rest) = raw.split_first()?;
    let (first, mut rest) = rest.split_first()?;
    let mut size = *first as usize;
    if size > 127 {
        let n = size & 127;
        if n > 4 {
            return None;
        }
        size = rest.get(..n)?.iter().fold(0, |t, b| t << 8 | *b as usize);
        rest = rest.get(n..)?;
    }
    Some((*tag, rest.get(..size)?, rest.get(size..)?))
}
fn life(der: &[u8]) -> Option<Life> {
    let (_, cert, _) = element(der)?;
    let (_, mut rest, _) = element(cert)?;
    // Versión (si la lleva), número, algoritmo, emisor y, entonces, las fechas.
    if rest.first() == Some(&0xa0) {
        rest = element(rest)?.2
    }
    for _ in 0..3 {
        rest = element(rest)?.2
    }
    let (_, dates, _) = element(rest)?;
    let (a, from, rest) = element(dates)?;
    let (b, to, _) = element(rest)?;
    let read = |tag: u8, raw: &[u8]| {
        let text = std::str::from_utf8(raw).ok()?;
        let text = match tag {
            // Con dos cifras de año, del 1950 al 2049.
            0x17 if text < "50" => format!("20{text}"),
            0x17 => format!("19{text}"),
            _ => text.to_owned(),
        };
        let t = chrono::NaiveDateTime::parse_from_str(&text, "%Y%m%d%H%M%SZ").ok()?;
        Some(t.and_utc().timestamp())
    };
    let life = Life(read(a, from)?, read(b, to)?);
    (life.0 < life.1).then_some(life)
}
#[test]
fn dates_of_a_certificate() {
    let mut p = rcgen::CertificateParams::new(vec!["crm.demo.example".into()]).unwrap();
    p.not_before = rcgen::date_time_ymd(2026, 6, 1);
    p.not_after = rcgen::date_time_ymd(2026, 8, 30);
    let cert = p.self_signed(&rcgen::KeyPair::generate().unwrap()).unwrap();
    let life = life(cert.der()).unwrap();
    let day = |m, d| {
        chrono::NaiveDate::from_ymd_opt(2026, m, d)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
            .and_utc()
            .timestamp()
    };
    assert_eq!(life, Life(day(6, 1), day(8, 30)));
    assert!(!life.due(day(7, 30)) && life.due(day(8, 1)) && life.due(day(9, 9)));
    assert!(
        super::certs::life(b"nada").is_none()
            && super::certs::life(&[0x30, 0x84, 255, 255, 255, 255]).is_none()
    );
}
#[test]
fn troubles_say_what_to_fix() {
    let says =
        |host: &str, said: &str, part: &str| assert!(explain(host, said).contains(part), "{said}");
    let host = "crm.demo.example";
    says(
        host,
        "Timeout during connect (likely firewall problem)",
        "puerto 80",
    );
    says(
        host,
        "connect: no route to host (urn:ietf:params:acme:error:connection)",
        "puerto 80",
    );
    says(
        host,
        "DNS problem: NXDOMAIN looking up A for crm.demo.example",
        "registro A",
    );
    says(
        host,
        "Invalid response from http://crm.demo.example/.well-known: 404",
        "otro servidor",
    );
    says("203.0.113.5", "Timeout during connect", "cortafuegos");
    assert!(!explain("203.0.113.5", "Timeout during connect").contains("dominio"));
}
