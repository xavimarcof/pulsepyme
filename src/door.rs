//! `pulsepyme puerta`: lo único que recibe a la gente. Pone el HTTPS, frena a quien insiste y pasa cada
//! petición al CRM por su socket. No sabe quién es nadie ni puede leer los datos: eso es cosa del CRM.
use crate::{
    Res,
    launch::{Https, Jail, Settings},
};
use axum::http::{HeaderMap, HeaderName, HeaderValue, Method, StatusCode, header};
use http_body_util::{BodyExt, Full, combinators::BoxBody};
use hyper::{
    Request, Response,
    body::{Bytes, Incoming},
    service::service_fn,
};
use hyper_util::rt::{TokioIo, TokioTimer};
use std::{convert::Infallible, net::IpAddr, path::PathBuf, sync::Arc, time::Duration};
use tokio::{
    net::{TcpListener, UnixStream},
    sync::Semaphore,
};

mod certs;
mod limits;
mod slow;
use certs::Certs;
use limits::{Limits, Zone};
use slow::Pushed;

type Failure = Box<dyn std::error::Error + Send + Sync>;
type Body = BoxBody<Bytes, Failure>;

/// Lo que tarda en contestar la pantalla más lenta: la que espera a la IA y a sus relevos.
const PATIENCE: Duration = Duration::from_secs(270);
/// Los archivos que se suben (un Excel, un PDF, los adjuntos de un correo) y los formularios de entrada.
const UPLOAD: u64 = 64 << 20;
const FORM: u64 = 16 << 10;
/// Conexiones a la vez, en total y desde un mismo sitio.
const CROWD: usize = 1024;
const EACH: usize = 96;
/// Lo que se espera a que alguien recoja lo que ya se le ha enviado.
const STUCK: Duration = Duration::from_secs(30);

struct Door {
    settings: Settings,
    /// El nombre con el que se tiene que pedir: el de la dirección, con su puerto.
    authority: String,
    web: PathBuf,
    remote: PathBuf,
    limits: Limits,
    certs: Arc<Certs>,
    room: Arc<Semaphore>,
}
pub(crate) async fn run() -> Res<()> {
    let s = Settings::load()?;
    let certs = Arc::new(Certs::new(&s)?);
    let plain = listen(&s.plain).await?;
    let secure = match s.https {
        Https::Own => Some(listen(&s.secure).await?),
        _ => None,
    };
    let (web, remote) = (s.socket("web"), s.socket("mcp"));
    Jail {
        read: std::env::var_os("PULSEPYME_ACME_CA")
            .map(PathBuf::from)
            .into_iter()
            .collect(),
        write: vec![s.data.join("https")],
        call: vec![web.clone(), remote.clone(), s.run.clone()],
        network: true,
    }
    .close()?;
    let door = Arc::new(Door {
        authority: s.origin.split("://").nth(1).unwrap_or_default().to_owned(),
        web,
        remote,
        limits: Limits::default(),
        certs: certs.clone(),
        room: Arc::new(Semaphore::new(CROWD)),
        settings: s,
    });
    if let Some(secure) = secure {
        tokio::spawn(certs.clone().renew());
        let tls = tokio_rustls::TlsAcceptor::from(certs.config()?);
        tokio::spawn(accept(secure, door.clone(), Some(tls)));
    }
    accept(plain, door, None).await;
    Ok(())
}
/// Escucha en todas las direcciones, también en un servidor sin IPv6.
async fn listen(at: &str) -> Res<TcpListener> {
    let say = |e: std::io::Error| match e.kind() {
        std::io::ErrorKind::AddrInUse => format!("El puerto de {at} ya lo usa otro programa"),
        std::io::ErrorKind::PermissionDenied => format!(
            "Sin permiso para escuchar en {at}: los puertos por debajo del 1024 son del sistema"
        ),
        _ => format!("No se puede escuchar en {at}: {e}"),
    };
    match TcpListener::bind(at).await {
        Err(e)
            if at.starts_with("[::]")
                && !matches!(
                    e.kind(),
                    std::io::ErrorKind::AddrInUse | std::io::ErrorKind::PermissionDenied
                ) =>
        {
            TcpListener::bind(at.replace("[::]", "0.0.0.0"))
                .await
                .map_err(say)
        }
        other => other.map_err(say),
    }
}
async fn accept(listener: TcpListener, door: Arc<Door>, tls: Option<tokio_rustls::TlsAcceptor>) {
    loop {
        let Ok(permit) = door.room.clone().acquire_owned().await else {
            return;
        };
        let (stream, peer) = match listener.accept().await {
            Ok(x) => x,
            Err(_) => {
                // Sin descriptores libres: esperar a que se cierre alguna.
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let ip = peer.ip().to_canonical();
        // Detrás de otro servidor todas llegan de él.
        let entry = match door.settings.https {
            Https::Own => match door.limits.enter(ip, tls.is_some(), EACH) {
                Some(entry) => Some(entry),
                None => continue,
            },
            _ => None,
        };
        let (door, tls) = (door.clone(), tls.clone());
        tokio::spawn(async move {
            let _ = stream.set_nodelay(true);
            match tls {
                None => attend(stream, ip, door, false).await,
                Some(tls) => {
                    let wait = Duration::from_secs(10);
                    if let Ok(Ok(stream)) = tokio::time::timeout(wait, tls.accept(stream)).await {
                        attend(stream, ip, door, true).await
                    }
                }
            }
            drop((permit, entry))
        });
    }
}
async fn attend<S>(stream: S, ip: IpAddr, door: Arc<Door>, secure: bool)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let work = service_fn(|req| {
        let door = door.clone();
        async move { Ok::<_, Infallible>(door.answer(req, ip, secure).await) }
    });
    let _ = hyper::server::conn::http1::Builder::new()
        .timer(TokioTimer::new())
        .header_read_timeout(Duration::from_secs(30))
        .max_buf_size(64 << 10)
        .serve_connection(TokioIo::new(Pushed::new(stream, STUCK)), work)
        .await;
}

fn full(text: impl Into<Bytes>) -> Body {
    Full::new(text.into()).map_err(|e| match e {}).boxed()
}
fn say(code: StatusCode, text: &str) -> Response<Body> {
    let mut r = Response::new(full(text.to_owned()));
    *r.status_mut() = code;
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    h.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    r
}
fn go(to: &str, code: StatusCode) -> Response<Body> {
    let mut r = say(code, "");
    match HeaderValue::from_str(to) {
        Ok(to) => {
            r.headers_mut().insert(header::LOCATION, to);
            r
        }
        Err(_) => say(StatusCode::NOT_FOUND, "No existe"),
    }
}
/// Una página de espera que se vuelve a pedir sola. Es de la casa, sin nada de fuera.
fn wait(title: &str, text: &str) -> Response<Body> {
    let page = format!(
        "<!doctype html><html lang=es><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><meta http-equiv=refresh content=5><title>{title}</title><style>:root{{color-scheme:light dark}}body{{font:17px/1.55 system-ui,sans-serif;max-width:34rem;margin:18vh auto;padding:0 1.25rem}}h1{{font-size:1.5rem}}</style><h1>{title}</h1><p>{}</p><p>Esta página se actualiza sola.</p></html>",
        crate::web::esc(text)
    );
    let mut r = say(StatusCode::SERVICE_UNAVAILABLE, "");
    *r.body_mut() = full(page);
    let h = r.headers_mut();
    h.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    h.insert(header::RETRY_AFTER, HeaderValue::from_static("5"));
    h.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(
            "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'",
        ),
    );
    r
}

/// Adónde va una dirección y cuánto se le admite.
struct Route {
    remote: bool,
    zone: Zone,
    most: u64,
}
fn route(path: &str) -> Option<Route> {
    let (remote, zone, most) = match path {
        "/mcp" => (true, Zone::Remote, 32 << 10),
        "/firma" => (true, Zone::Remote, 2 << 10),
        "/crm/acceso" => (false, Zone::Entry, FORM),
        p if p.starts_with("/crm/unirse") => (false, Zone::Entry, FORM),
        p if p.starts_with("/crm/formulario/") => (false, Zone::Entry, FORM),
        p if p == "/crm" || p.starts_with("/crm/") => (false, Zone::Pages, UPLOAD),
        _ => return None,
    };
    Some(Route { remote, zone, most })
}
/// Las que son de cada tramo de la conexión y no se pasan.
const HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-connection",
    "proxy-authenticate",
    "proxy-authorization",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];
/// Lo único que llega al conector y a la firma: no necesitan ni las cookies ni el navegador.
const REMOTE: [&str; 8] = [
    "host",
    "origin",
    "authorization",
    "content-type",
    "content-length",
    "accept",
    "mcp-protocol-version",
    "accept-language",
];
fn forbidden(name: &HeaderName, tailscale: bool) -> bool {
    let name = name.as_str();
    HOP.contains(&name)
        || name == "forwarded"
        || name == "x-real-ip"
        || name.starts_with("x-forwarded-")
        // Solo la pone la red privada: si llega de fuera, es mentira.
        || !tailscale && name.starts_with("tailscale-")
}
impl Door {
    async fn answer(&self, req: Request<Incoming>, ip: IpAddr, secure: bool) -> Response<Body> {
        let path = req.uri().path().to_owned();
        let whole = req
            .uri()
            .path_and_query()
            .map_or("/", |p| p.as_str())
            .to_owned();
        let own = self.settings.https == Https::Own;
        if own && !secure {
            if let Some(token) = path.strip_prefix("/.well-known/acme-challenge/") {
                return match self.certs.challenge(token) {
                    Some(answer) => say(StatusCode::OK, &answer),
                    None => say(StatusCode::NOT_FOUND, "No existe"),
                };
            }
            return match self.certs.waiting() {
                // El cifrado todavía no está: decir por qué, en vez de una conexión rota.
                Some(why) => wait("Preparando tu CRM", &why),
                None => go(
                    &format!("{}{whole}", self.settings.origin),
                    StatusCode::PERMANENT_REDIRECT,
                ),
            };
        }
        // Con otro nombre no se contesta: en local, evita que una web ajena use el navegador para llegar aquí.
        if self.settings.https != Https::Other && !self.asked(&req) {
            let safe = matches!(*req.method(), Method::GET | Method::HEAD);
            return if safe {
                go(
                    &format!("{}{whole}", self.settings.origin),
                    StatusCode::TEMPORARY_REDIRECT,
                )
            } else {
                say(
                    StatusCode::MISDIRECTED_REQUEST,
                    "Abre el CRM con su dirección",
                )
            };
        }
        if path == "/" {
            return go("/crm", StatusCode::FOUND);
        }
        let Some(route) = route(&path) else {
            return say(StatusCode::NOT_FOUND, "No existe");
        };
        if route.remote && req.uri().query().is_some() {
            return say(StatusCode::BAD_REQUEST, "Sin parámetros");
        }
        let ip = self.client(req.headers(), ip);
        if self.settings.https != Https::None && !self.limits.pass(ip, route.zone) {
            let mut r = say(
                StatusCode::TOO_MANY_REQUESTS,
                "Demasiadas peticiones. Espera un momento.",
            );
            r.headers_mut()
                .insert(header::RETRY_AFTER, HeaderValue::from_static("5"));
            return r;
        }
        if hyper::body::Body::size_hint(req.body()).lower() > route.most {
            return say(StatusCode::PAYLOAD_TOO_LARGE, "Pesa demasiado");
        }
        let path = if route.remote {
            &self.remote
        } else {
            &self.web
        };
        match tokio::time::timeout(PATIENCE, self.pass(req, &route, path)).await {
            Ok(Ok(r)) => r,
            Ok(Err(Lost::Starting)) => wait("PulsePyme está arrancando", "Tarda unos segundos."),
            Ok(Err(Lost::Large)) => say(StatusCode::PAYLOAD_TOO_LARGE, "Pesa demasiado"),
            Ok(Err(Lost::Broken)) => say(
                StatusCode::BAD_GATEWAY,
                "El CRM no ha contestado. Vuelve a intentarlo.",
            ),
            Err(_) => say(
                StatusCode::GATEWAY_TIMEOUT,
                "El CRM ha tardado demasiado. Vuelve a intentarlo.",
            ),
        }
    }
    /// ¿Se pide con el nombre de la dirección?
    fn asked(&self, req: &Request<Incoming>) -> bool {
        let mut hosts = req.headers().get_all(header::HOST).iter();
        let host = hosts
            .next()
            .and_then(|h| h.to_str().ok())
            .unwrap_or_default();
        let usual = if self.settings.https == Https::Own {
            ":443"
        } else {
            ":80"
        };
        hosts.next().is_none()
            && host
                .trim_end_matches(usual)
                .eq_ignore_ascii_case(self.authority.trim_end_matches(usual))
    }
    /// Quién llama. Si delante hay otro servidor, lo dice él, y solo vale lo último que ha apuntado.
    fn client(&self, h: &HeaderMap, ip: IpAddr) -> IpAddr {
        if self.settings.https != Https::Other {
            return ip;
        }
        h.get_all("x-forwarded-for")
            .iter()
            .next_back()
            .and_then(|v| v.to_str().ok()?.rsplit(',').next()?.trim().parse().ok())
            .unwrap_or(ip)
    }
    async fn pass(
        &self,
        req: Request<Incoming>,
        route: &Route,
        socket: &PathBuf,
    ) -> Result<Response<Body>, Lost> {
        let stream = tokio::time::timeout(Duration::from_secs(3), UnixStream::connect(socket))
            .await
            .map_err(|_| Lost::Starting)?
            .map_err(|_| Lost::Starting)?;
        let (mut send, link) = hyper::client::conn::http1::handshake(TokioIo::new(stream))
            .await
            .map_err(|_| Lost::Broken)?;
        tokio::spawn(link);
        let (head, body) = req.into_parts();
        let mut out = Request::new(slow::Upload::new(body, route.most));
        *out.method_mut() = head.method;
        *out.uri_mut() = (head.uri.path_and_query())
            .and_then(|p| p.as_str().parse().ok())
            .ok_or(Lost::Broken)?;
        for (name, value) in &head.headers {
            let wanted = !route.remote || REMOTE.contains(&name.as_str());
            if wanted && !forbidden(name, self.settings.tailscale) {
                out.headers_mut().append(name, value.clone());
            }
        }
        // HTTP/1.0 y algún programa no lo mandan.
        if !out.headers().contains_key(header::HOST) {
            let host = HeaderValue::from_str(&self.authority).map_err(|_| Lost::Broken)?;
            out.headers_mut().insert(header::HOST, host);
        }
        let r = send.send_request(out).await.map_err(|e| {
            if slow::too_large(&e) {
                Lost::Large
            } else {
                Lost::Broken
            }
        })?;
        let (mut head, body) = r.into_parts();
        for name in HOP {
            head.headers.remove(name);
        }
        Ok(Response::from_parts(head, body.map_err(Into::into).boxed()))
    }
}
/// Por qué no hay respuesta del CRM.
enum Lost {
    /// Todavía no escucha.
    Starting,
    Broken,
    Large,
}
#[cfg(test)]
mod tests;
