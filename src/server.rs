//! El servicio en marcha: abre los datos, lanza el trabajo de fondo y atiende sus sockets.
use super::*;
use guard::{Config, guard};

type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

pub(crate) async fn serve() -> Fallible<()> {
    let cfg = Config::load()?;
    let db = store::open()?;
    import::tune();
    import::wizard::clean();
    let _ = store::DB.set(db.clone());
    let access = auth::Access::open()?;
    org::set_net(cfg.net);
    // El directorio se crea vacío la primera vez: la primera persona es la que lo estrena con su enlace.
    org::init(&db)?;
    welcome(&db)?;
    // Correo: almacén propio junto al del CRM y trabajo de fondo (salida, cambios
    // pendientes y, solo si está autorizada, la sincronización periódica).
    mail::init()?;
    ia::init();
    whatsapp::init();
    tokio::spawn(mail::sync::run(db.clone()));
    let hub = bots::Hub::open()?;
    let remote = remote(&db, &access, &hub);
    background(&db, &hub);
    tokio::spawn(disk::watch());
    let gate = || axum::middleware::from_fn(disk::gate);
    let app = private(cfg, &db, access, hub).layer(gate());
    let remote = remote.layer(gate());
    listen(db, app, remote).await
}
/// Un enlace creado al arrancar, para estrenar la instalación o recuperar el acceso: llega la huella, nunca
/// el enlace, y hasta cuándo vale. Uno ya caducado no impide arrancar.
fn welcome(db: &Db) -> Fallible<()> {
    let text = env::var("CRM_SETUP").unwrap_or_default();
    if text.is_empty() {
        return Ok(());
    }
    let (hash, until) = text.split_once(':').ok_or("CRM_SETUP no es válido")?;
    org::fingerprint(hash)?;
    let until = until.parse()?;
    if until > org::now() {
        org::setup_link(db, hash, until, None)?;
    }
    Ok(())
}
/// Trabajos periódicos que dependen de cómo esté configurada la instalación.
fn background(db: &Db, hub: &Arc<bots::Hub>) {
    if env::var_os("CRM_PUSH_PUBLIC").is_some() {
        tokio::spawn(iphone::monitor(db.clone()));
    }
    tokio::spawn(avisar::monitor(db.clone()));
    tokio::spawn(whatsapp::monitor(db.clone()));
    tokio::spawn(calendario::google::monitor(db.clone()));
    tokio::spawn(bots::scheduler(hub.clone(), db.clone()));
}

// ── Rutas ──

/// Lo único que se publica fuera de la red privada: el conector y la firma de contratos.
fn remote(db: &Db, access: &Arc<auth::Access>, hub: &Arc<bots::Hub>) -> Router {
    const HEADERS: [(&str, &str); 5] = [
        (
            "content-security-policy",
            "default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
        ),
        ("x-frame-options", "DENY"),
        ("x-content-type-options", "nosniff"),
        ("referrer-policy", "no-referrer"),
        ("cache-control", "no-store"),
    ];
    mcp::router(db.clone(), access.clone(), hub.clone())
        .merge(signing::router(db.clone()))
        .layer(axum::middleware::map_response(
            |mut r: Response| async move {
                for (name, value) in HEADERS {
                    r.headers_mut()
                        .insert(name, HeaderValue::from_static(value));
                }
                r
            },
        ))
}
/// El CRM, con su puerta delante, y lo que llega sin sesión: las entregas de los webhooks, los calendarios y
/// el formulario de la web.
fn private(cfg: Config, db: &Db, access: Arc<auth::Access>, hub: Arc<bots::Hub>) -> Router {
    let pages = account()
        .merge(sales())
        .merge(projects())
        .merge(billing())
        .merge(automation())
        .merge(settings())
        .merge(mail::routes())
        .merge(people::routes())
        .merge(import::routes())
        .with_state(db.clone());
    let inner = Router::new()
        .nest("/crm", pages)
        .fallback(|uri: axum::http::Uri| async move {
            let p = uri.path_and_query().map(|p| p.as_str()).unwrap_or("/");
            if p.starts_with("/crm/") {
                return StatusCode::NOT_FOUND.into_response();
            }
            if p == "/" {
                return Redirect::to("/crm").into_response();
            }
            Redirect::to(&format!("/crm{p}")).into_response()
        })
        .layer(axum::middleware::from_fn(import::trim_slow))
        .layer(axum::Extension(hub.clone()))
        .layer(axum::Extension(access.clone()));
    // La puerta va delante de todo el reparto, no de cada ruta: así puede volver a pedir la pantalla de
    // la que salió un formulario.
    let app = Router::new()
        .fallback_service(inner)
        .layer(axum::middleware::from_fn_with_state((cfg, access), guard));
    let hooks = Router::new()
        .route("/crm/hooks/{id}", post(bots::hook))
        .route(
            "/crm/hooks/whatsapp",
            get(whatsapp::knock)
                .post(whatsapp::hook)
                .layer(axum::extract::DefaultBodyLimit::max(whatsapp::HOOK_LIMIT)),
        )
        .route("/crm/calendario/{archivo}", get(calendario::file))
        .route(
            "/crm/formulario/{marca}",
            get(formulario::show)
                .post(formulario::receive)
                .layer(axum::extract::DefaultBodyLimit::max(16 << 10)),
        )
        .layer(axum::extract::DefaultBodyLimit::max(8192))
        .layer(axum::Extension(hub))
        .with_state(db.clone());
    Router::new().merge(hooks).fallback_service(app)
}
/// Acceso, aspecto y la aplicación del móvil.
fn account() -> Router<Db> {
    Router::new()
        .route("/app/{name}", get(iphone::asset))
        .route(
            "/ajustes/iphone",
            get(iphone::panel)
                .post(iphone::update)
                .layer(axum::extract::DefaultBodyLimit::max(4096)),
        )
        .merge(entry().layer(axum::extract::DefaultBodyLimit::max(8192)))
        .route("/salir", post(auth::logout))
        .route("/apariencia", post(ui::look))
        .route("/nivel", get(nivel::page).post(nivel::change))
        .route("/ayuda", get(manual::index).post(manual::close))
        .route("/ayuda/{apartado}", get(manual::read_section))
        .route("/cuenta/movil", get(auth::protect).post(auth::protect))
        .route(
            "/font",
            get(|| async {
                (
                    [("content-type", "font/woff2")],
                    include_bytes!("ui/inter.woff2").as_slice(),
                )
            }),
        )
}
/// Entrar, usar un enlace de invitación y cambiar la contraseña.
fn entry() -> Router<Db> {
    Router::new()
        .route("/acceso", get(auth::login).post(auth::verify))
        .route("/unirse", get(auth::pending))
        .route("/unirse/{token}", get(auth::invitation).post(auth::accept))
        .route("/cuenta/acceso", post(auth::own))
}
/// Inicio, fichas, presupuestos, contratos y correo de una ficha.
fn sales() -> Router<Db> {
    Router::new()
        .route("/", get(web::home))
        .route("/contactos", get(web::contacts))
        .route("/agenda", get(web::agenda))
        .route("/agenda/nueva", get(web::appoint))
        .route(
            "/agenda/calendario",
            get(calendario::page)
                .post(calendario::change)
                .layer(axum::extract::DefaultBodyLimit::max(1024)),
        )
        .route(
            "/agenda/google",
            get(calendario::google::whose)
                .post(calendario::google::act)
                .layer(axum::extract::DefaultBodyLimit::max(16 << 10)),
        )
        .route("/invitar/{id}/{i}", post(signing::invite))
        .route("/documentos", get(work::documents))
        .route("/contratos", get(work::contracts))
        .route("/borrador/{id}/{i}", get(work::draft))
        .route("/tablero", get(team::board))
        .route("/informe", get(team::report))
        .route("/correo/{id}/{idx}", get(docs::mail))
        .route("/importar/{id}", post(docs::import))
        .route("/contrato/{id}/{idx}", get(docs::pdf))
        .route("/catalogo", get(web::catalog))
        .route("/pdf/{id}/{idx}", get(web::pdf))
        .route("/f/{id}", get(web::detail))
        .route("/whatsapp", get(whatsapp::list).post(whatsapp::act_all))
        .route(
            "/whatsapp/{id}",
            get(whatsapp::page)
                .post(whatsapp::act)
                .layer(axum::extract::DefaultBodyLimit::max(128 << 10)),
        )
        .route(
            "/whatsapp/{id}/archivo",
            post(whatsapp::attach)
                .layer(axum::extract::DefaultBodyLimit::max(whatsapp::FILE_LIMIT)),
        )
        .route("/whatsapp/{id}/{seq}", get(whatsapp::file))
        .route(
            "/f/{id}/borrar",
            get(contacts::erase::page).post(contacts::erase::act),
        )
        .route("/p/{id}/{idx}", get(web::print))
        .route("/guardar", post(web::save))
}
/// Proyectos y sus archivos.
fn projects() -> Router<Db> {
    Router::new()
        .route("/proyectos/{key}/archivo/{id}", get(kanban::download))
        .route(
            "/proyectos/{key}/adjuntar/{rev}",
            post(kanban::upload).layer(axum::extract::DefaultBodyLimit::max(
                5 * 1024 * 1024 + 16384,
            )),
        )
        .route(
            "/proyectos",
            get(kanban::projects).post(kanban::change_project),
        )
}
/// Cobros, facturas y panel.
fn billing() -> Router<Db> {
    Router::new()
        .route("/cobros", get(work::billing_page).post(work::collect))
        .route(
            "/facturas/{key}",
            get(dashboard::facturas::page).post(dashboard::facturas::update),
        )
        .route(
            "/facturas/{key}/pdf/{kind}",
            get(dashboard::facturas::archive::download)
                .post(dashboard::facturas::archive::upload)
                .layer(axum::extract::DefaultBodyLimit::max(
                    dashboard::facturas::archive::MAX + 16384,
                )),
        )
        .route("/facturas.csv", get(dashboard::facturas::export))
        .route("/mando", get(dashboard::page).post(dashboard::update))
}
/// Asistente, agentes y conectores.
fn automation() -> Router<Db> {
    Router::new()
        .route("/equipo-ia", get(bots::reports))
        .route("/agentes", get(bots::page).post(bots::update))
        .route("/revisar", get(approvals::center))
        .route("/chat", get(chat::page).post(chat::submit))
        .route("/ajustes/mcp", get(mcp::page).post(mcp::edit))
        .route("/ajustes/ia", get(ia::page).post(ia::save))
        .route("/ajustes/ia/conectar", get(ia::start).post(ia::attempt))
}
/// Ajustes de la instalación.
fn settings() -> Router<Db> {
    Router::new()
        .route(
            "/ajustes/empresa",
            get(control::company).post(control::setup),
        )
        .route(
            "/ajustes/control",
            get(control::panel).post(control::limits),
        )
        .route("/ajustes", get(dashboard::settings))
        .route("/estreno", get(estreno::home))
        .route("/estreno/{paso}", get(estreno::page).post(estreno::act))
        .route("/datos/ejemplo", get(ejemplo::page).post(ejemplo::act))
        .route(
            "/ajustes/copias",
            get(copias::pages::page).post(copias::pages::act),
        )
        .route("/ajustes/copias/{name}", get(copias::pages::download))
        .route("/ajustes/correo/google", post(mail::google::action))
        .route(
            "/ajustes/correo/google/retorno",
            get(mail::google::callback),
        )
        .route(
            "/ajustes/integraciones",
            get(integraciones::page).post(integraciones::act),
        )
        .route(
            "/ajustes/integraciones/retorno",
            get(integraciones::callback).post(integraciones::finish),
        )
        .route(
            "/ajustes/integraciones/{quien}",
            get(integraciones::app).post(integraciones::save_app),
        )
        .route(
            "/ajustes/formulario",
            get(formulario::page)
                .post(formulario::change)
                .layer(axum::extract::DefaultBodyLimit::max(4096)),
        )
        .route(
            "/ajustes/avisar",
            get(avisar::page)
                .post(avisar::change)
                .layer(axum::extract::DefaultBodyLimit::max(4096)),
        )
        .route(
            "/ajustes/whatsapp",
            get(whatsapp::setup_page)
                .post(whatsapp::change)
                .layer(axum::extract::DefaultBodyLimit::max(8192)),
        )
        .route("/ajustes/{area}", get(dashboard::section))
}

// ── Sockets ──

/// Un socket por interlocutor: cada uno decide lo que se puede pedir por él.
async fn listen(db: Db, app: Router, remote: Router) -> Fallible<()> {
    let dir = admin::run_dir();
    let socket = |n: &str| crate::launch::bind_socket(&dir.join(format!("{n}.sock")));
    let web = socket("web")?;
    let public = socket("mcp")?;
    tokio::spawn(async move {
        if axum::serve(public, remote).await.is_err() {
            eprintln!("MCP no disponible")
        }
    });
    tokio::spawn(admin::serve(socket("admin")?, db));
    axum::serve(web, app).await?;
    Ok(())
}
