//! La puerta del CRM: por aquí pasa cada petición antes de llegar a ninguna pantalla.
//!
//! El orden importa y no es casual: origen e identidad, ficha en el directorio, estado de la
//! cuenta, sesión, permiso de la ruta, vista previa y puesta en marcha. Lo que no tiene regla no
//! existe para nadie.
//!
//! Quién hace la petición lo dice la red privada (Tailscale) o, si el CRM se abre por internet, la
//! sesión. La sesión se abre siempre igual: correo, contraseña y código de la aplicación.
//!
//! Una instalación de prueba (`local`) va por http y solo desde el propio ordenador, así que su origen y su
//! `Host` tienen que ser los de ese ordenador: en cualquier otra dirección, ni arranca ni contesta.
use super::*;
use axum::http::Uri;
use axum::{extract::OriginalUri, extract::Request, middleware::Next};
use perms::{A, M};

#[derive(Clone)]
pub(crate) struct Config {
    pub origin: String,
    /// Por dónde se entra.
    pub net: org::Net,
}
/// El puerto de una instalación de prueba. Nada, si esa dirección no es la del propio ordenador.
fn trial(origin: &str) -> Option<u16> {
    let rest = origin.strip_prefix("http://")?;
    let mut hosts = LOOP.iter().filter_map(|h| rest.strip_prefix(h));
    match hosts.next()? {
        "" => Some(80),
        port => {
            let port = port.strip_prefix(':')?;
            let n = port.parse::<u16>().ok().filter(|n| *n > 0)?;
            // El navegador se calla el puerto de siempre: escrito, no coincidiría nunca.
            (n.to_string() == port && n != 80).then_some(n)
        }
    }
}
/// Los nombres con los que un ordenador se llama a sí mismo.
const LOOP: [&str; 3] = ["localhost", "127.0.0.1", "[::1]"];
impl Config {
    pub fn new(access: &str, origin: String) -> Res<Self> {
        // Abrirlo a internet o dejarlo de prueba se escribe a propósito: ni falta ni se adivina.
        let net = match access {
            "" | "tailscale" => org::Net::Private,
            "internet" => org::Net::Public,
            "local" => {
                let port = trial(&origin).ok_or(
                    "Con CRM_ACCESS=local, CRM_ORIGIN tiene que ser http://localhost, http://127.0.0.1 o http://[::1], con su puerto. Para entrar desde otro sitio usa «internet» o «tailscale»",
                )?;
                return Ok(Self {
                    origin,
                    net: org::Net::Local(port),
                });
            }
            _ => {
                return Err("CRM_ACCESS solo puede ser «tailscale», «internet» o «local»".into());
            }
        };
        let uri = origin
            .parse::<axum::http::Uri>()
            .map_err(|_| "CRM_ORIGIN no es válido")?;
        if uri.scheme_str() != Some("https")
            || uri.host().is_none()
            || uri
                .authority()
                .is_none_or(|a| a.as_str().contains('@') || origin != format!("https://{a}"))
        {
            return Err("CRM_ORIGIN debe ser un origen HTTPS sin ruta".into());
        }
        Ok(Self { origin, net })
    }
    pub fn load() -> Res<Self> {
        let access = match env::var("CRM_ACCESS") {
            Err(env::VarError::NotPresent) => String::new(),
            Ok(way) if !way.is_empty() => way,
            _ => "?".into(),
        };
        Self::new(
            &access,
            env::var("CRM_ORIGIN").map_err(|_| "Falta CRM_ORIGIN")?,
        )
    }
    /// ¿Dice quién es cada uno la red privada? Si no, lo dice la sesión.
    fn private(&self) -> bool {
        self.net == org::Net::Private
    }
    /// ¿Sale el formulario de una página del CRM?
    pub fn ours(&self, h: &HeaderMap) -> bool {
        single(h, "origin") == Some(&self.origin)
    }
    /// Quién dice la red privada que hace la petición. Un POST exige además el origen del CRM. Por
    /// internet, nadie: esa cabecera la puede poner cualquiera.
    pub fn identify(&self, h: &HeaderMap, post: bool) -> Option<String> {
        if !self.private() || post && !self.ours(h) {
            return None;
        }
        let login = single(h, "tailscale-user-login")?;
        (!login.trim().is_empty()).then(|| login.to_owned())
    }
}
/// En una instalación de prueba solo se contesta a quien la llama por el nombre del propio ordenador: así no
/// sirve de nada publicarla en una red ni que otra página haga apuntar su dirección hacia aquí. Con otro de sus
/// nombres se va al bueno, que es donde valen sus formularios.
fn astray(cfg: &Config, req: &Request) -> Option<Response> {
    if !matches!(cfg.net, org::Net::Local(_)) {
        return None;
    }
    let host = single(req.headers(), "host").unwrap_or_default();
    let home = cfg.origin.trim_start_matches("http://");
    if host == home {
        return None;
    }
    let here = trial(&format!("http://{host}")).is_some_and(|p| cfg.net == org::Net::Local(p));
    let path = req.uri().path_and_query().map_or("/crm", |p| p.as_str());
    Some(if here && req.method() == "GET" {
        Redirect::temporary(&format!("{}{path}", cfg.origin)).into_response()
    } else {
        (StatusCode::FORBIDDEN, Html(ui::stranger())).into_response()
    })
}
/// Una cabecera que tiene que venir una sola vez.
fn single<'a>(h: &'a HeaderMap, key: &str) -> Option<&'a str> {
    let mut values = h.get_all(key).iter();
    let first = values.next()?.to_str().ok()?;
    values.next().is_none().then_some(first)
}
/// Quién hace la petición y en qué estado está su cuenta. Nada: ni es de aquí ni puede llegar a la
/// página de acceso. Por internet, quien no ha entrado no es nadie y solo tiene esa página.
fn caller(
    cfg: &Config,
    access: &auth::Access,
    h: &HeaderMap,
    post: bool,
) -> Option<(Arc<perms::Grant>, org::Status)> {
    if cfg.private() {
        let login = cfg.identify(h, post)?;
        // Sin estrenar no hay nadie en el directorio: se llega solo a los pasos del enlace.
        if !org::claimed() {
            return Some((Arc::default(), org::Status::Active));
        }
        return org::lookup(&login);
    }
    if post && !cfg.ours(h) {
        return None;
    }
    let known = access.visitor(h).and_then(|login| org::lookup(&login));
    known.or_else(|| Some((Arc::default(), org::Status::Active)))
}
/// Lo que se sabe de una petición sin mirar quién la hace.
struct Visit {
    uri: Uri,
    get: bool,
    post: bool,
    /// La pide un navegador para enseñarla: se le contesta con una página, no con un código.
    page: bool,
    /// Iconos, manifiesto y tipografía: iguales para todos.
    asset: bool,
    /// Aceptar una invitación.
    joining: bool,
}
impl Visit {
    fn of(req: &Request, uri: Uri) -> Self {
        let (get, path) = (req.method() == "GET", uri.path());
        Visit {
            get,
            post: req.method() == "POST",
            page: (req.headers().get("accept"))
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.contains("text/html")),
            asset: get && (path.starts_with("/crm/app/") || path == "/crm/font"),
            joining: path.starts_with("/crm/unirse"),
            uri,
        }
    }
    fn path(&self) -> &str {
        self.uri.path()
    }
    /// ¿Trae el enlace con el que se estrena la instalación?
    fn founding(&self) -> bool {
        let link = self.path().strip_prefix("/crm/unirse/");
        link.and_then(org::invitation).is_some()
    }
    /// Lo que se puede pedir sin haber entrado todavía.
    fn open(&self) -> bool {
        self.asset || self.joining || self.path() == "/crm/acceso" || returning(self)
    }
}
pub(crate) async fn guard(
    State((cfg, access)): State<(Config, Arc<auth::Access>)>,
    OriginalUri(uri): OriginalUri,
    mut req: Request,
    next: Next,
) -> Response {
    let v = Visit::of(&req, uri);
    if let Some(no) = astray(&cfg, &req) {
        return protect(&cfg, v.path(), no);
    }
    // Sin nadie dentro solo vale el enlace creado en el servidor. Nunca se enseña un formulario sin él: se lo
    // quedaría el primero que pasara.
    if !org::claimed() && !v.asset && !v.founding() {
        let no = (StatusCode::FORBIDDEN, Html(ui::unclaimed()));
        return protect(&cfg, v.path(), no.into_response());
    }
    // Denegación por defecto: sin identidad o sin ficha en el directorio no hay acceso.
    let Some((own, status)) = caller(&cfg, &access, req.headers(), v.post) else {
        let no = StatusCode::FORBIDDEN;
        return protect(
            &cfg,
            v.path(),
            if v.page {
                (no, Html(ui::stranger())).into_response()
            } else {
                no.into_response()
            },
        );
    };
    let net = cfg.identify(req.headers(), v.post);
    req.extensions_mut().insert(auth::Net(net));
    let mut look = ui::read(req.headers(), &v.uri);
    look.inside =
        status == org::Status::Active && !v.open() && access.active(&own.login, req.headers());
    // Vista previa: se pinta con los permisos de otra persona o de un rol, sin escrituras.
    let mut grant = own.clone();
    if status == org::Status::Active
        && let Some(seen) = people::preview(req.headers(), &own)
    {
        grant = seen
    }
    let caller = Caller {
        origin: cfg.origin.clone(),
        status,
        own,
        grant,
        look,
    };
    let answer = async {
        if v.get && matches!(v.path(), "/" | "/crm/") {
            return Redirect::to("/crm").into_response();
        }
        // Fuera de /crm no hay nada: solo una redirección que lleva dentro.
        if v.get && v.path() != "/crm" && !v.path().starts_with("/crm/") {
            return next.run(req).await;
        }
        match caller.admit(&v) {
            // Un correo a medio escribir no se pierde porque la sesión haya caducado. Por internet solo se
            // lee el de un navegador en el que ya se ha entrado.
            Err(no)
                if status == org::Status::Active
                    && letter(&v, no.status())
                    && (!caller.guest() || access.familiar(req.headers())) =>
            {
                mail::compose::rescue(req, no.status()).await
            }
            Err(no) => tell(&v, no),
            Ok(()) => serve(&v, &caller, req, next).await,
        }
    };
    let r = caller.scoped(v.post, &v.uri, answer).await;
    let shown = r.extensions().get::<Shown>().map(|s| s.0.clone());
    protect(&cfg, shown.as_deref().unwrap_or(v.path()), r)
}
/// La pantalla que se enseña, si no es la de la dirección que se ha pedido: manda en qué puede cargar.
#[derive(Clone)]
struct Shown(String);

/// Quién pide y cómo quiere ver las páginas.
struct Caller {
    origin: String,
    status: org::Status,
    own: Arc<perms::Grant>,
    /// Los permisos con los que se pinta: los suyos o, en la vista previa, los de otro perfil.
    grant: Arc<perms::Grant>,
    look: ui::Prefs,
}
impl Caller {
    /// ¿Llega por internet sin haber entrado?
    fn guest(&self) -> bool {
        self.own.login.is_empty()
    }
    /// Atiende algo como esta persona, con los importes que ve en la pantalla de esa dirección.
    async fn scoped<T>(&self, post: bool, uri: &Uri, work: impl Future<Output = T>) -> T {
        let who = team::Principal::User(self.grant.clone());
        let module = perms::route(post, uri.path()).map_or(M::Mando, |(_, m)| m);
        let money = team::USER.sync_scope(who.clone(), || team::Money::of(module));
        let mut look = self.look.clone();
        look.url = uri
            .path_and_query()
            .map_or(String::new(), |p| p.to_string());
        ui::PREFS
            .scope(look, team::MONEY.scope(money, team::USER.scope(who, work)))
            .await
    }
    /// Las comprobaciones, en orden.
    fn admit(&self, v: &Visit) -> Pass {
        if !v.get && !v.post {
            return Err(StatusCode::METHOD_NOT_ALLOWED.into_response());
        }
        account(v, self.status)?;
        if !v.open() && !self.look.inside {
            return Err(if v.get {
                Redirect::to("/crm/acceso").into_response()
            } else {
                StatusCode::UNAUTHORIZED.into_response()
            });
        }
        // Política central: una ruta sin regla no existe para nadie.
        let (need, _) =
            perms::route(v.post, v.path()).ok_or_else(|| StatusCode::NOT_FOUND.into_response())?;
        // La vuelta del proveedor de correo solo enseña lo que trae: quien la confirma ya es alguien.
        if !need.met(&self.grant) && !(self.guest() && returning(v)) {
            refuse(v, &self.own);
            return Err(StatusCode::FORBIDDEN.into_response());
        }
        if self.grant.preview.is_some() && !people::preview_allows(v.post, v.path(), &need) {
            return Err((
                StatusCode::FORBIDDEN,
                Html(ui::notice(
                    "Vista previa de solo lectura",
                    "Estás viendo el CRM como lo ve otro perfil. Aquí no se puede guardar, enviar, descargar ni ejecutar nada.",
                    "/crm",
                    "Volver al inicio",
                )),
            )
                .into_response());
        }
        setup(v)
    }
    /// La pantalla de esa dirección, tal como la ve ahora esta persona, si puede abrirla.
    async fn screen(&self, home: &str, headers: &HeaderMap, next: Next) -> Option<String> {
        let uri: Uri = home.parse().ok()?;
        let mut req = Request::builder()
            .uri(uri.clone())
            .body(Default::default())
            .ok()?;
        for (k, value) in headers {
            if !matches!(k.as_str(), "content-type" | "content-length" | "origin") {
                req.headers_mut().append(k, value.clone());
            }
        }
        req.extensions_mut().insert(OriginalUri(uri.clone()));
        let v = Visit::of(&req, uri);
        let work = async {
            self.admit(&v).ok()?;
            let path = v.path().to_owned();
            Some(web::CURRENT_PATH.scope(path, next.run(req)).await)
        };
        let r = self.scoped(false, &v.uri, work).await?;
        let html = r.status() == StatusCode::OK
            && (r.headers().get("content-type"))
                .is_some_and(|t| t.as_bytes().starts_with(b"text/html"));
        if !html {
            return None;
        }
        let body = axum::body::to_bytes(r.into_body(), usize::MAX).await.ok()?;
        String::from_utf8(body.to_vec()).ok()
    }
}
/// ¿Se ha quedado fuera un correo que alguien estaba escribiendo?
fn letter(v: &Visit, code: StatusCode) -> bool {
    v.post
        && !team::preview()
        && matches!(code, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN)
        && mail::compose::holds(v.path())
}
/// Pasa o se queda fuera, con la respuesta que le toca.
type Pass = Result<(), Response>;
/// Una cuenta pendiente solo puede aceptar su invitación; suspendida o archivada, nada.
fn account(v: &Visit, status: org::Status) -> Pass {
    match status {
        org::Status::Active => Ok(()),
        _ if v.asset => Ok(()),
        org::Status::Pending if v.joining => Ok(()),
        org::Status::Pending if v.get => Err(Redirect::to("/crm/unirse").into_response()),
        _ => Err((
            StatusCode::FORBIDDEN,
            Html(ui::plain(
                "Acceso",
                "CRM privado",
                "<h1>Acceso suspendido</h1><p>Tu cuenta no está activa. Habla con la persona que administra el CRM en tu empresa.</p>",
            )),
        )
            .into_response()),
    }
}
/// El regreso del proveedor de correo puede llegar sin la cookie Strict. El POST que lo
/// completa sigue exigiendo sesión, origen y estado vinculado.
fn returning(v: &Visit) -> bool {
    v.get
        && matches!(
            v.path(),
            "/crm/ajustes/correo/google/retorno" | "/crm/ajustes/integraciones/retorno"
        )
        && Query::<std::collections::HashMap<String, String>>::try_from_uri(&v.uri).is_ok_and(|q| {
            q.get("state").is_some_and(|s| {
                s.len() == 43
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
            }) && q
                .get("code")
                .is_some_and(|c| !c.is_empty() && c.len() <= 8192)
        })
}
/// Un intento de escribir sin permiso queda en el registro de actividad.
fn refuse(v: &Visit, own: &perms::Grant) {
    if let Some(db) = store::DB.get().filter(|_| v.post) {
        org::record(
            db,
            &own.login,
            org::Origin::Interface,
            org::Draft::new(org::Action::Denied, v.path().to_owned())
                .result("denegado: falta el permiso de la ruta"),
        )
    }
}
/// Mientras la empresa no tiene nombre solo se puede configurar, y solo quien tiene permiso.
fn setup(v: &Visit) -> Pass {
    if !control::current().name.is_empty() {
        return Ok(());
    }
    let may = team::can(M::Empresa, A::Configurar);
    let always = v.asset
        || v.joining
        || matches!(
            v.path(),
            "/crm/acceso" | "/crm/font" | "/crm/salir" | "/crm/ajustes/empresa"
        )
        || v.path().starts_with("/crm/estreno");
    if always || v.path() == "/crm" && may {
        Ok(())
    } else if may {
        Err(Redirect::to("/crm/estreno").into_response())
    } else if !v.page {
        Err(StatusCode::FORBIDDEN.into_response())
    } else {
        Err((
            StatusCode::FORBIDDEN,
            Html(ui::plain(
                "Acceso",
                "CRM privado",
                "<h1>El CRM aún se está preparando</h1><p>Quien lo administra tiene que completar primero los datos de la empresa. Vuelve a entrar cuando lo haya hecho.</p>",
            )),
        )
            .into_response())
    }
}
async fn serve(v: &Visit, caller: &Caller, req: Request, next: Next) -> Response {
    let headers = req.headers().clone();
    let referer = (headers.get("referer"))
        .and_then(|r| r.to_str().ok())
        .and_then(|r| r.strip_prefix(caller.origin.as_str()));
    let (req, sent) = if v.post {
        web::again::keep(v.path(), req).await
    } else {
        (req, None)
    };
    let mut look = ui::current();
    look.from = match &sent {
        Some(sent) => sent.home(referer.unwrap_or_default()),
        None => referer.map_or(String::new(), |r| ui::safe(r).to_owned()),
    };
    let from = look.from.clone();
    let again = next.clone();
    let work = web::CURRENT_PATH.scope(v.path().to_owned(), next.run(req));
    let work = ui::PREFS.scope(look.clone(), work);
    let who = &caller.own.login;
    if v.get && v.page {
        web::once::looked(who, &headers)
    }
    let r = match &sent {
        Some(sent) if v.page && !caller.guest() => web::once::once(who, &headers, sent, work).await,
        _ => work.await,
    };
    let (r, why) = reason(v, r).await;
    // Lo que no se ha podido guardar vuelve a su pantalla, con lo escrito.
    if let (Some(why), Some(sent), true) = (&why, &sent, v.page)
        && let Some(html) = caller.screen(&from, &headers, again).await
    {
        let html = web::again::refill(&html, &from, sent, why);
        let path = from.split('?').next().unwrap_or_default().to_owned();
        let mut out = (r.status(), Html(html)).into_response();
        out.extensions_mut().insert(Shown(path));
        return out;
    }
    ui::PREFS.sync_scope(look, || match why {
        Some(why) => (r.status(), why).into_response(),
        None => tell(v, explain(v, r)),
    })
}

// ── La respuesta ──

/// ¿Contesta solo con un código, o con el texto del servidor web, que está en inglés?
fn bare(r: &Response) -> bool {
    let kind = r.headers().get("content-type");
    (r.status().is_client_error() || r.status().is_server_error())
        && kind.is_none_or(|t| t.as_bytes().starts_with(b"text/plain"))
}
/// Qué hay que corregir en un formulario: lo que dice la pantalla que lo atiende o, si no ha llegado a
/// leerlo, el campo que no se entiende.
async fn reason(v: &Visit, mut r: Response) -> (Response, Option<web::again::Wrong>) {
    if let Some(why) = r.extensions_mut().remove() {
        return (r, Some(why));
    }
    let unread = matches!(
        r.status(),
        StatusCode::BAD_REQUEST | StatusCode::UNPROCESSABLE_ENTITY
    );
    if !v.post || !v.page || !unread || !bare(&r) || explained(v) {
        return (r, None);
    }
    let (head, body) = r.into_parts();
    let text = axum::body::to_bytes(body, 4096).await.unwrap_or_default();
    let why = web::again::unread(&String::from_utf8_lossy(&text));
    (head.status.into_response(), Some(why))
}
/// Los navegadores reciben una página con salida; quien no pide páginas, el código y nada más.
fn tell(v: &Visit, r: Response) -> Response {
    if !bare(&r) {
        return r;
    }
    match ui::problem(r.status(), v.get) {
        Some(html) if v.page => (r.status(), Html(html)).into_response(),
        _ => r.status().into_response(),
    }
}
/// Los envíos con archivos: el navegador no los puede repetir, así que no se vuelve a su formulario.
fn explained(v: &Visit) -> bool {
    let path = v.path();
    path.starts_with("/crm/facturas/") && path.contains("/pdf/")
        || path.starts_with("/crm/proyectos/") && path.contains("/adjuntar/")
}
/// Los que contestan solo con un código reciben aquí su explicación.
fn explain(v: &Visit, r: Response) -> Response {
    let (path, status) = (v.path(), r.status());
    let stale = status == StatusCode::CONFLICT;
    let failed = stale
        || matches!(
            status,
            StatusCode::BAD_REQUEST | StatusCode::PAYLOAD_TOO_LARGE
        );
    let notice = |title, text, link: &str, label| {
        (status, Html(ui::notice(title, text, link, label))).into_response()
    };
    if stale && path == "/crm/proyectos" {
        return notice(
            "Cambio sin guardar",
            "El proyecto ha cambiado desde que abriste la página, o le quedan tareas pendientes. Ábrelo otra vez y comprueba cómo está antes de repetir el cambio.",
            &ui::current().from,
            "Volver",
        );
    }
    if !failed || !explained(v) {
        return r;
    }
    if path.starts_with("/crm/facturas/") {
        return notice(
            "PDF sin guardar",
            "Vuelve a abrir la ficha y comprueba que sea un PDF definitivo de hasta 5 MB. No se admiten duplicados ni se sustituyen documentos.",
            "/crm/cobros",
            "Volver a cobros",
        );
    }
    notice(
        "Archivo sin guardar",
        "Vuelve a abrir el proyecto y comprueba el formato (PDF, JPEG o PNG), el tamaño, de 5 MB como mucho, y que no tenga ya 12 archivos.",
        "/crm/proyectos",
        "Volver a proyectos",
    )
}
/// Cabeceras de seguridad y de caché, iguales para todo el CRM.
fn protect(cfg: &Config, path: &str, mut r: Response) -> Response {
    // La tipografía y los iconos de la app son públicos e idénticos para todos: pueden guardarse en caché.
    let fixed = r.status() == StatusCode::OK
        && (path == "/crm/font"
            || path.starts_with("/crm/app/")
                && (path.ends_with(".png")
                    || path.ends_with(".jpg")
                    || path.starts_with("/crm/app/logo-")));
    let h = r.headers_mut();
    if cfg.net == org::Net::Public {
        let year = HeaderValue::from_static("max-age=31536000");
        h.insert("strict-transport-security", year);
    }
    // La dirección de una invitación lleva su clave: que el navegador no la cuente a nadie.
    let from = if path.starts_with("/crm/unirse/") {
        "strict-origin"
    } else {
        "same-origin"
    };
    h.insert("referrer-policy", HeaderValue::from_static(from));
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        "cache-control",
        HeaderValue::from_static(if fixed {
            "private, max-age=604800"
        } else {
            "no-store"
        }),
    );
    // El marco que enseña el HTML de un correo trae su propia política, más estricta
    // (sin guiones ni conexiones y dentro de un «sandbox»): no se sustituye.
    if h.remove("x-pul-marco").is_none() || !h.contains_key("content-security-policy") {
        h.insert("content-security-policy", policy(path));
    }
    r
}
/// Qué puede cargar cada página. Solo se ejecuta el guion propio de esa pantalla.
fn policy(path: &str) -> HeaderValue {
    const POLICY: &str = "default-src 'none'; img-src 'self'; manifest-src 'self'; worker-src 'self'; connect-src 'self'; style-src 'unsafe-inline'; font-src 'self'; form-action 'self'; frame-ancestors 'none'; base-uri 'none'";
    if path == "/crm/buzon" || path.starts_with("/crm/buzon/") {
        // La bandeja incrusta el marco del mensaje: solo se permiten marcos del propio CRM.
        chat::script_policy(
            "default-src 'none'; img-src 'self'; manifest-src 'self'; worker-src 'self'; connect-src 'self'; style-src 'unsafe-inline'; font-src 'self'; form-action 'self'; frame-src 'self'; frame-ancestors 'none'; base-uri 'none'",
            mail::SCRIPT,
        )
    } else if path.starts_with("/crm/ajustes/equipo") || path == "/crm/cuenta" {
        chat::script_policy(POLICY, people::SCRIPT)
    } else if integraciones::scripted(path) {
        chat::script_policy(POLICY, integraciones::SCRIPT)
    } else if path == "/crm/ajustes/iphone" {
        chat::script_policy(POLICY, iphone::SCRIPT)
    } else if path == "/crm/proyectos" {
        chat::script_policy(POLICY, kanban::SCRIPT)
    } else if matches!(path, "/crm/chat" | "/crm" | "/crm/mando") {
        chat::policy(POLICY)
    } else {
        HeaderValue::from_static(POLICY)
    }
}
