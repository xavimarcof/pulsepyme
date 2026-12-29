//! Capa de presentación: sistema de diseño, iconos, preferencias de aspecto y estructura de página.
//! No contiene lógica de negocio ni escribe en la base de datos.
use super::*;
use std::sync::LazyLock;
use web::esc;

#[derive(Clone, Default)]
pub struct Prefs {
    /// 0 automático · 1 claro · 2 oscuro
    pub theme: u8,
    pub mini: bool,
    /// Ruta y consulta de la petición, para volver tras cambiar una preferencia.
    pub url: String,
    /// ¿Ha pasado la puerta quien pide? Solo entonces una página de error lleva el menú.
    pub inside: bool,
    /// De dónde viene un formulario: adonde se vuelve si no se puede guardar.
    pub from: String,
}
tokio::task_local! {pub static PREFS: Prefs;}

pub fn read(headers: &HeaderMap, uri: &axum::http::Uri) -> Prefs {
    let mut p = Prefs {
        url: uri
            .path_and_query()
            .map(|v| v.as_str().to_owned())
            .unwrap_or_default(),
        ..Prefs::default()
    };
    for part in headers
        .get_all("cookie")
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
    {
        match part.trim() {
            "pul_tema=claro" => p.theme = 1,
            "pul_tema=oscuro" => p.theme = 2,
            "pul_menu=mini" => p.mini = true,
            _ => {}
        }
    }
    p
}
pub fn current() -> Prefs {
    PREFS.try_with(Clone::clone).unwrap_or_default()
}
pub fn safe(url: &str) -> &str {
    let rest = url.strip_prefix("/crm").unwrap_or("x");
    if (rest.is_empty() || rest.starts_with('/') || rest.starts_with('?'))
        && !url.contains("//")
        && url.len() < 400
        && url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
    {
        url
    } else {
        "/crm"
    }
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Look {
    tema: String,
    menu: String,
    volver: String,
}
/// Guarda el tema y el estado del menú en cookies de presentación. Sin datos personales.
pub async fn look(Form(f): Form<Look>) -> Response {
    let mut r = Redirect::to(safe(&f.volver)).into_response();
    let mut set = |name: &str, value: &str, keep: bool| {
        let age = if keep { 31_536_000 } else { 0 };
        if let Ok(v) = HeaderValue::from_str(&web::cookie(name, value, "Lax", age)) {
            r.headers_mut().append("set-cookie", v);
        }
    };
    match f.tema.as_str() {
        "claro" | "oscuro" => set("pul_tema", &f.tema, true),
        "auto" => set("pul_tema", "auto", false),
        _ => {}
    }
    match f.menu.as_str() {
        "mini" => set("pul_menu", "mini", true),
        "amplio" => set("pul_menu", "amplio", false),
        _ => {}
    }
    r
}

pub fn icon(name: &str) -> String {
    let body: &str = include!("ui/icons.inc");
    format!("<svg class=i viewBox='0 0 24 24' aria-hidden=true>{body}</svg>")
}

pub fn minify(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(i) = rest.find("/*") {
        out += &rest[..i];
        rest = rest[i..].find("*/").map_or("", |j| &rest[i + j + 2..]);
    }
    out += rest;
    out.lines().map(str::trim).collect::<Vec<_>>().join("")
}
/// La paleta oscura se escribe una vez en `@dark{…}` y se aplica al tema fijado y al automático.
static CSS: LazyLock<String> = LazyLock::new(|| {
    let css = minify(include_str!("style.css"));
    let (start, tail) = css.split_once("@dark{").unwrap_or((&css, "}"));
    let (dark, end) = tail.split_once('}').unwrap_or(("", tail));
    format!(
        "{start}:root[data-theme=dark]{{{dark}}}@media (prefers-color-scheme:dark){{:root:not([data-theme=light]){{{dark}}}}}{end}"
    )
});
pub static KANBAN: LazyLock<String> =
    LazyLock::new(|| minify(include_str!("dashboard/kanban.css")));
pub static MAIL: LazyLock<String> = LazyLock::new(|| minify(include_str!("mail/mail.css")));

/// Apertura común del documento: metadatos, tema sin parpadeo y estilos.
pub fn open(title: &str) -> String {
    let p = current();
    let (attr, colors) = match p.theme {
        1 => (
            " data-theme=light",
            "<meta name=theme-color content='#FFFFFF'>",
        ),
        2 => (
            " data-theme=dark",
            "<meta name=theme-color content='#111A18'>",
        ),
        _ => (
            "",
            "<meta name=theme-color content='#FFFFFF' media='(prefers-color-scheme: light)'><meta name=theme-color content='#111A18' media='(prefers-color-scheme: dark)'>",
        ),
    };
    let nav = if p.mini { " data-nav=mini" } else { "" };
    format!(
        "<!doctype html><html lang=es{attr}{nav}><meta charset=utf-8>{}{colors}<meta name=color-scheme content='light dark'><title>{}</title><style>{}</style>",
        iphone::head(),
        esc(title),
        CSS.as_str()
    )
}
/// Página sin navegación: acceso, errores y avisos previos a la sesión.
pub fn plain(title: &str, kicker: &str, html: &str) -> String {
    let brand = control::brand();
    format!(
        "{}<body class=solo><main id=contenido><a class=brand href='/crm'>{}</a><article class=gate><small class=eyebrow>{}</small>{html}</article></main></body></html>",
        open(&format!("{title} · {brand}")),
        iphone::logo(&brand),
        esc(kicker)
    )
}
/// Página de la puesta en marcha: sin menú, como la de acceso, y con más sitio.
pub fn guide(title: &str, html: &str) -> String {
    let brand = control::brand();
    format!(
        "{}<body class='solo wide'><main id=contenido><a class=brand href='/crm'>{}</a><article class='gate guide'>{html}</article></main></body></html>",
        open(&format!("{title} · {brand}")),
        iphone::logo(&brand),
    )
}
/// Lo que ve quien abre una instalación que todavía no ha estrenado nadie sin el enlace para hacerlo.
pub fn unclaimed() -> String {
    guide(
        "Falta el enlace",
        "<h1>Este CRM está sin estrenar</h1><p>Para crear la primera cuenta hace falta un enlace de un solo uso que se saca en el ordenador o en el servidor donde está instalado. Así nadie más puede quedárselo.</p><p>Abre allí un terminal y escribe:</p><code class=order>pulsepyme enlace</code><p>Si lo instalaste con Docker:</p><code class=order>docker exec pulsepyme pulsepyme enlace</code><p>Abre después la dirección que aparece. Vale durante 24 horas y sirve una sola vez; si se te pasa, saca otra.</p>",
    )
}
/// Lo que ve quien no es del equipo o llega sin identificarse: nada que diga de quién es esto ni qué hay.
pub fn stranger() -> String {
    format!(
        "<!doctype html><html lang=es><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1,viewport-fit=cover'><meta name=color-scheme content='light dark'><title>Sin acceso</title><style>{}</style><body class=solo><main id=contenido><article class=gate><h1>Sin acceso</h1><p>Con esta cuenta no se puede entrar. Si crees que es un error, habla con quien te dio la dirección.</p></article></main></body></html>",
        CSS.as_str()
    )
}
/// Página de error con salida clara. Solo para navegadores; las respuestas a API quedan intactas.
/// `reading`: se pedía una página; si no, se enviaba algo.
pub fn problem(status: StatusCode, reading: bool) -> Option<String> {
    let from = current().from;
    let (title, text) = match status {
        StatusCode::UNAUTHORIZED => {
            return Some(notice(
                "Tu sesión ha caducado",
                "No se ha guardado nada. Entra otra vez y repite el cambio.",
                "/crm/acceso",
                "Entrar",
            ));
        }
        StatusCode::FORBIDDEN => (
            "Sin permiso",
            "Tu perfil no permite abrir esta página ni hacer este cambio. Si lo necesitas, pídeselo a quien administra el CRM.",
        ),
        StatusCode::NOT_FOUND | StatusCode::GONE => (
            "No encontrado",
            "Esta página, ficha o documento no existe o ya no está disponible para tu cuenta.",
        ),
        StatusCode::BAD_REQUEST if reading => (
            "Dirección no válida",
            "La dirección está incompleta o mal escrita. Ábrela otra vez desde el menú.",
        ),
        StatusCode::METHOD_NOT_ALLOWED => (
            "Dirección no válida",
            "Esta dirección no se puede abrir así. Vuelve a intentarlo desde el menú.",
        ),
        StatusCode::CONFLICT => (
            "Cambio sin guardar",
            "La información ha cambiado desde que abriste la página. Vuelve a abrirla y comprueba si tu cambio ya está hecho antes de repetirlo.",
        ),
        StatusCode::PAYLOAD_TOO_LARGE => (
            "Demasiado grande",
            "Lo que has enviado ocupa más de lo que se admite aquí. Reduce el tamaño y vuelve a intentarlo.",
        ),
        StatusCode::TOO_MANY_REQUESTS => (
            "Espera un momento",
            "Hay demasiadas peticiones seguidas. Vuelve a intentarlo dentro de un minuto.",
        ),
        s if s.is_client_error() => (
            "Cambio sin guardar",
            "Falta algún dato o no se entiende. Repasa lo que has escrito y vuelve a enviarlo.",
        ),
        s if s.is_server_error() => (
            "No se ha podido completar",
            "Ha ocurrido un problema al preparar la página. Vuelve a intentarlo en unos segundos.",
        ),
        _ => return None,
    };
    Some(if reading || from.is_empty() {
        notice(title, text, "/crm", "Volver al inicio")
    } else {
        notice(title, text, &from, "Volver")
    })
}
/// Un aviso en su propia página, con el menú si la persona ya está dentro. `text` va ya preparado.
pub fn notice(title: &str, text: &str, href: &str, label: &str) -> String {
    let go = format!(
        "<a class='btn primary' href='{}'>{label}</a>",
        esc(if href.is_empty() { "/crm" } else { href })
    );
    if !current().inside {
        return plain(
            title,
            "CRM privado",
            &format!("<h1>{title}</h1><p>{text}</p>{go}"),
        );
    }
    let body = format!("<article class=halt><h1>{title}</h1><p>{text}</p>{go}</article>");
    // La dirección pedida no se repite: puede llevar algo que no toca, y volver a ella no arregla nada.
    let look = Prefs {
        url: String::new(),
        ..current()
    };
    PREFS.sync_scope(look, || framed(title, &body, false))
}

struct Item {
    href: &'static str,
    label: &'static str,
    icon: &'static str,
    count: usize,
}
fn item(href: &'static str, label: &'static str, icon: &'static str) -> Item {
    Item {
        href,
        label,
        icon,
        count: 0,
    }
}
impl Item {
    fn count(mut self, n: usize) -> Self {
        self.count = n;
        self
    }
}
/// ¿Puede la persona abrir esta dirección? Lo decide la misma tabla que usa el servidor.
pub fn allowed(href: &str) -> bool {
    let path = href.split(['?', '#']).next().unwrap_or(href);
    match (perms::route(false, path), team::grant()) {
        (Some((need, _)), Some(g)) => need.met(&g),
        _ => false,
    }
}
/// ¿Puede la persona enviar un formulario a esta dirección?
pub fn may_post(path: &str) -> bool {
    match (perms::route(true, path), team::grant()) {
        (Some((need, _)), Some(g)) => g.preview.is_none() && need.met(&g),
        _ => false,
    }
}
/// Contadores que requieren acción: seguimientos hasta hoy, propuestas por revisar y correo sin analizar.
/// Cada uno cuenta solo lo que la persona puede ver.
fn counts() -> (usize, usize, usize, usize) {
    let Some(db) = store::DB.get() else {
        return (0, 0, 0, 0);
    };
    let (due, review) = directory::COUNTS.try_with(|v| *v).unwrap_or_else(|_| {
        directory::visible(db)
            .map(|cs| directory::counts(&cs))
            .unwrap_or_default()
    });
    // Correos sin leer en la bandeja de entrada de los buzones que la persona ve.
    let mail = mail::unread(db);
    (due, review, mail, whatsapp::unread(db))
}
fn groups() -> Vec<(&'static str, Vec<Item>)> {
    use perms::{A, M};
    let (due, review, mail, chats) = counts();
    let mut g = vec![
        (
            "Principal",
            vec![
                if team::can(M::Mando, A::Ver) {
                    item("/crm", "Centro de mando", "layout-dashboard")
                } else {
                    item("/crm", "Inicio", "house")
                },
                item("/crm/agenda", "Agenda", "calendar-check").count(due),
                item("/crm/revisar", "Por revisar", "clipboard-check").count(review),
            ],
        ),
        (
            "Comercial",
            vec![
                item("/crm/contactos", "Contactos", "users"),
                item("/crm/tablero", "Oportunidades", "square-kanban"),
                item("/crm/documentos", "Presupuestos", "file-text"),
                item("/crm/contratos", "Contratos", "file-pen-line"),
                item(
                    "/crm/catalogo",
                    if team::can(M::Catalogo, A::Ver) {
                        "Catálogo"
                    } else {
                        "Tarifas"
                    },
                    "tag",
                ),
            ],
        ),
        (
            "Operaciones",
            vec![item("/crm/proyectos", "Proyectos", "folder-kanban")],
        ),
        (
            "Finanzas",
            vec![
                item("/crm/cobros", "Facturación y cobros", "receipt-euro"),
                item("/crm/informe", "Informe", "chart-column"),
            ],
        ),
        (
            "Inteligencia artificial",
            vec![
                item("/crm/chat", "Asistente", "sparkles"),
                item("/crm/equipo-ia", "Informes de IA", "list-checks"),
                item("/crm/agentes", "Agentes", "bot"),
            ],
        ),
        (
            "Comunicación",
            vec![
                item("/crm/buzon", "Bandeja", "inbox").count(mail),
                item(whatsapp::HERE, "WhatsApp", "message-square").count(chats),
            ],
        ),
        (
            "Configuración",
            vec![
                item("/crm/ajustes/empresa", "Empresa", "building-2"),
                item("/crm/ajustes/equipo", "Equipo y permisos", "users-round"),
                item("/crm/ajustes/integraciones", "Integraciones", "plug"),
                item(
                    "/crm/ajustes/automatizaciones",
                    "Automatizaciones",
                    "workflow",
                ),
                item("/crm/ajustes/control", "Alertas y límites", "shield-check"),
                item("/crm/datos", "Importar y exportar", "database"),
                item("/crm/ajustes", "Ajustes", "settings"),
            ],
        ),
    ];
    // Los módulos sin acceso desaparecen de la navegación.
    for (_, items) in &mut g {
        items.retain(|i| allowed(i.href));
        // El de WhatsApp sale cuando hay algo que ver: sin conectar solo sería una pantalla vacía.
        items.retain(|i| {
            i.href != whatsapp::HERE || store::DB.get().is_some_and(|db| whatsapp::used(db))
        });
    }
    g.retain(|(_, items)| !items.is_empty());
    g
}
type Menu = Vec<(&'static str, Vec<Item>)>;
/// Reparte el menú según el nivel: lo que sale de entrada y lo que queda detrás de «Más». En el sencillo, lo
/// de entrada va seguido, sin grupos, y con lo principal primero.
fn by_level(level: nivel::Level, groups: Menu) -> (Menu, Menu) {
    if level == nivel::Level::Expert {
        return (groups, vec![]);
    }
    let used = (store::DB.get()).map_or_else(Default::default, |db| nivel::Used::now(db));
    let mut first: Menu = vec![];
    let mut rest: Menu = vec![];
    for (name, items) in groups {
        let (up, down): (Vec<_>, Vec<_>) = items
            .into_iter()
            .partition(|i| nivel::upfront(level, i.href, &used, i.count > 0));
        first.push((name, up));
        rest.push((name, down));
    }
    if level == nivel::Level::Simple {
        let mut all: Vec<Item> = first.into_iter().flat_map(|(_, l)| l).collect();
        let place = |i: &Item| nivel::SHORT.iter().position(|h| *h == i.href);
        all.sort_by_key(|i| place(i).unwrap_or(usize::MAX));
        for i in &mut all {
            if i.href == "/crm" {
                (i.label, i.icon) = ("Inicio", "house")
            }
        }
        first = vec![("", all)];
    }
    let full = |m: &mut Menu| m.retain(|(_, l)| !l.is_empty());
    full(&mut first);
    full(&mut rest);
    (first, rest)
}
/// Lo que hay que saber de esta instalación en cualquier página: que es de prueba, que tiene datos inventados o
/// que se está a medias de prepararla.
fn strip() -> String {
    let trial = if org::local() {
        format!(
            "<p>{}CRM de prueba: solo se abre desde este ordenador. <a href='/crm/ayuda/pasar-de-la-prueba-a-internet'>Pasarlo a internet</a></p>",
            icon("circle-help")
        )
    } else {
        String::new()
    };
    let notes = trial + &ejemplo::bar();
    let notes = if notes.is_empty() {
        notes
    } else {
        format!("<div class=strip>{notes}</div>")
    };
    estreno::helper() + &notes
}
/// Los campos de un formulario que casi nunca hacen falta. En el nivel sencillo se pliegan, salvo que ya
/// digan algo (`filled`): lo escrito no se esconde. Dentro no va ningún campo obligatorio, porque el
/// navegador no puede llevar hasta uno que está plegado.
pub fn more(fields: &str, filled: bool) -> String {
    if !nivel::simple() || fields.is_empty() {
        return fields.to_owned();
    }
    let open = if filled { " open" } else { "" };
    format!(
        "<details class=more{open}><summary>Más opciones</summary><div class=fields>{fields}</div></details>"
    )
}
/// Entrada de navegación que corresponde a la página actual.
fn active(url: &str) -> &'static str {
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let path = path.trim_end_matches('/');
    const EXACT: [&str; 20] = [
        "/crm/agenda",
        "/crm/revisar",
        "/crm/contactos",
        "/crm/tablero",
        "/crm/documentos",
        "/crm/contratos",
        "/crm/catalogo",
        "/crm/proyectos",
        "/crm/cobros",
        "/crm/informe",
        "/crm/chat",
        "/crm/equipo-ia",
        "/crm/agentes",
        "/crm/buzon",
        "/crm/whatsapp",
        "/crm/ajustes/empresa",
        "/crm/ajustes/equipo",
        "/crm/ajustes/automatizaciones",
        "/crm/ajustes/control",
        "/crm/ajustes/integraciones",
    ];
    if let Some(hit) = EXACT.iter().find(|e| **e == path) {
        return hit;
    }
    if path == "/crm" {
        return if ["q=", "stage=", "new="].iter().any(|k| {
            query
                .split('&')
                .any(|p| p.starts_with(k) && p.len() > k.len())
        }) {
            "/crm/contactos"
        } else {
            "/crm"
        };
    }
    for (prefix, target) in [
        ("/crm/agenda/", "/crm/agenda"),
        ("/crm/f/", "/crm/contactos"),
        ("/crm/p/", "/crm/documentos"),
        ("/crm/facturas/", "/crm/cobros"),
        ("/crm/historico", "/crm/cobros"),
        ("/crm/datos", "/crm/datos"),
        ("/crm/proyectos/", "/crm/proyectos"),
        ("/crm/ajustes/correo", "/crm/buzon"),
        ("/crm/ajustes/equipo", "/crm/ajustes/equipo"),
        ("/crm/ajustes/ia", "/crm/ajustes/integraciones"),
        ("/crm/ajustes/integraciones", "/crm/ajustes/integraciones"),
        ("/crm/ajustes/formulario", "/crm/ajustes/integraciones"),
        ("/crm/ajustes/avisar", "/crm/ajustes/integraciones"),
        ("/crm/ajustes/whatsapp", "/crm/ajustes/integraciones"),
        ("/crm/whatsapp/", "/crm/whatsapp"),
        ("/crm/ajustes", "/crm/ajustes"),
        ("/crm/mando", "/crm"),
    ] {
        if path.starts_with(prefix) {
            return target;
        }
    }
    ""
}
pub fn appearance(p: &Prefs) -> String {
    let mut s = format!(
        "<form class=seg method=post action='/crm/apariencia' aria-label='Tema'><input type=hidden name=volver value='{}'>",
        esc(safe(&p.url))
    );
    for (value, label, glyph, code) in [
        ("claro", "Claro", "sun", 1),
        ("oscuro", "Oscuro", "moon", 2),
        ("auto", "Auto", "sun-moon", 0),
    ] {
        s += &format!(
            "<button name=tema value={value} aria-pressed={}{}>{}{label}</button>",
            p.theme == code,
            if value == "auto" {
                " title='Automático: sigue el tema del dispositivo'"
            } else {
                ""
            },
            icon(glyph)
        );
    }
    s + "</form>"
}
pub fn shell(body: &str, settings: bool) -> String {
    framed(if settings { "Ajustes" } else { "Trabajo" }, body, settings)
}
/// El marco del CRM alrededor de una pantalla. `title` es el de la pestaña del navegador.
fn framed(title: &str, body: &str, settings: bool) -> String {
    let p = current();
    use perms::{A, M};
    let brand = control::brand();
    let logo = iphone::logo(&brand);
    let here = active(&p.url);
    let groups = groups();
    let link = |i: &Item| {
        format!(
            "<a href='{}'{} title='{}'>{}<span>{}</span>{}</a>",
            i.href,
            if i.href == here {
                " aria-current=page"
            } else {
                ""
            },
            i.label,
            icon(i.icon),
            i.label,
            if i.count > 0 {
                format!(
                    "<b class=count aria-label='{}'>{}</b>",
                    import::wizard::plural(i.count, "pendiente", "pendientes"),
                    i.count
                )
            } else {
                String::new()
            }
        )
    };
    let level = nivel::current();
    let (first, rest) = by_level(level, groups);
    let mut nav = String::new();
    let mut sheet = String::new();
    for (name, items) in &first {
        let links: String = items.iter().map(&link).collect();
        if !name.is_empty() {
            nav += &format!("<h2>{name}</h2>");
            sheet += &format!("<h2>{name}</h2>");
        }
        nav += &links;
        sheet += &format!("<div class=sheetgrid>{links}</div>");
    }
    if !rest.is_empty() {
        // Lo de un nivel más alto no se quita: está aquí, y abierto si es donde se está.
        let mut inside = String::new();
        sheet += "<h2>Todo lo demás</h2><div class=sheetgrid>";
        for (name, items) in &rest {
            let links: String = items.iter().map(&link).collect();
            inside += &format!("<h2>{name}</h2>{links}");
            sheet += &links;
        }
        sheet += "</div>";
        let open = rest.iter().any(|(_, l)| l.iter().any(|i| i.href == here));
        nav += &format!(
            "<details class=rest{}><summary title='Más'>{}<span>Más</span></summary>{inside}</details>",
            if open { " open" } else { "" },
            icon("menu")
        );
    }
    nav += &nivel::link();
    let grant = team::grant().unwrap_or_default();
    let user = if grant.name.is_empty() {
        team::actor()
    } else {
        grant.name.clone()
    };
    let face = org::live()
        .org
        .user(grant.id)
        .map(|u| people::face(u, false))
        .unwrap_or_else(|| {
            format!(
                "<span class=avatar aria-hidden=true>{}</span>",
                web::initial(&user)
            )
        });
    let role = esc(&grant.role_name);
    let may_lead = team::can(M::Leads, A::Crear) && !team::preview();
    let may_find = allowed("/crm/contactos");
    let look = appearance(&p);
    let (fold, fold_label, fold_icon) = if p.mini {
        ("amplio", "Expandir el menú", "panel-left-open")
    } else {
        ("mini", "Contraer el menú", "panel-left-close")
    };
    let back = esc(safe(&p.url));
    let exit = format!(
        "<form class=exit method=post action='/crm/salir'><button class=ghost>{}Salir</button></form>",
        icon("log-out")
    );
    // Los avisos son de cada persona: se llega con cualquier perfil. Con los ojos de otro no se ven.
    let phone = if team::preview() {
        String::new()
    } else {
        format!(
            "<a href='/crm/ajustes/iphone'>{}App y avisos</a>",
            icon("smartphone")
        )
    };
    let mut settings_link = format!(
        "<a href='/crm/cuenta'>{}Mi cuenta</a>{phone}",
        icon("circle-user")
    );
    if allowed("/crm/ajustes") {
        settings_link += &format!("<a href='/crm/ajustes'>{}Ajustes</a>", icon("settings"));
    }
    settings_link += &format!("<a href='/crm/ayuda'>{}Ayuda</a>", icon("circle-help"));
    let new_lead = if may_lead {
        format!(
            "<a class='btn primary new' href='/crm?new=1' title='{0}'>{1}<span>{0}</span></a>",
            nivel::say("Nuevo lead"),
            icon("plus")
        )
    } else {
        String::new()
    };
    let find = if may_find {
        format!(
            "<form class=find action='/crm/contactos' role=search>{}<input type=search name=q aria-label='Buscar contacto' placeholder='Buscar contacto' maxlength=120></form>",
            icon("search")
        )
    } else {
        String::new()
    };
    let side = format!(
        "<aside class=side><div class=sidehead><a class=brand href='/crm' aria-label='{brand_e} · Inicio'>{logo}</a><form class=fold method=post action='/crm/apariencia'><input type=hidden name=volver value='{back}'><button class=ghost name=menu value={fold} aria-label='{fold_label}' title='{fold_label}'>{}</button></form></div>{new_lead}{find}<nav aria-label='Principal'>{nav}</nav><details class=me><summary title='{user_e}'>{face}<span class=who><b>{user_e}</b><small>{role}</small></span>{}</summary><div class=pop><small>Tema</small>{look}{settings_link}{exit}</div></details></aside>",
        icon(fold_icon),
        icon("chevron-down"),
        brand_e = esc(&brand),
        user_e = esc(&user),
    );
    let top = format!(
        "<header class=top><a class=brand href='/crm' aria-label='{} · Inicio'>{logo}</a><div>{}{}</div></header>",
        esc(&brand),
        if may_find {
            format!(
                "<a class='btn ghost' href='/crm/contactos' aria-label='Buscar contacto'>{}</a>",
                icon("search")
            )
        } else {
            String::new()
        },
        if may_lead {
            format!(
                "<a class='btn primary' href='/crm?new=1'>{}<span>{}</span></a>",
                icon("plus"),
                if level == nivel::Level::Simple {
                    "Contacto"
                } else {
                    "Lead"
                }
            )
        } else {
            String::new()
        },
    );
    let device = if phone.is_empty() {
        String::new()
    } else {
        format!("<h2>Este dispositivo</h2><div class=sheetgrid>{phone}</div>")
    };
    let extra = format!(
        "{sheet}{device}<h2>Aspecto</h2>{look}{}<div class=sheetfoot><a class=mine href='/crm/cuenta'><b>{}</b><small>{role}</small></a>{exit}</div>",
        nivel::link(),
        esc(&user)
    );
    let dock = iphone::dock(here, &extra);
    let crumb = if settings && p.url.split('?').next() != Some("/crm/ajustes") {
        self::back("/crm/ajustes", "Ajustes")
    } else {
        String::new()
    };
    let class = if settings { "prefs" } else { "work" };
    format!(
        "{}<body class='app {class}'><a class=skip href='#contenido'>Saltar al contenido</a>{top}{side}<main id=contenido>{}{}{crumb}{}{}</main>{dock}</body></html>",
        open(&format!("{title} · {}", control::product())),
        people::preview_bar(),
        strip(),
        manual::help(&p.url),
        polish(&fitting(body))
    )
}

/// Sustituye las flechas tipográficas que cierran un enlace o botón por iconos
/// del sistema. Solo actúa justo antes de una etiqueta de cierre, de modo que
/// nunca toca el contenido de campos de formulario ni texto escrito por el usuario.
fn polish(body: &str) -> String {
    let mut out = body.to_owned();
    for (mark, glyph) in [
        ("→", "arrow-right"),
        ("↗", "arrow-up-right"),
        ("↓", "download"),
    ] {
        if !out.contains(mark) {
            continue;
        }
        let svg = icon(glyph).replacen("class=i", "class='i a'", 1);
        for end in ["</a>", "</b></a>", "</button>"] {
            out = out.replace(&format!(" {mark}{end}"), &format!("{svg}{end}"));
        }
    }
    out
}

// ── Componentes ──────────────────────────────────────────────────────────────

/// Cabecera de página con título, contexto y acciones.
pub fn header(eyebrow: &str, title: &str, sub: &str, actions: &str) -> String {
    format!(
        "<div class=ph><div>{}<h1>{title}</h1>{}</div>{}</div>",
        if eyebrow.is_empty() {
            String::new()
        } else {
            format!("<small class=eyebrow>{eyebrow}</small>")
        },
        if sub.is_empty() {
            String::new()
        } else {
            format!("<p>{sub}</p>")
        },
        if actions.is_empty() {
            String::new()
        } else {
            format!("<div class=acts>{actions}</div>")
        }
    )
}
/// Un fragmento tal como lo ve quien no puede cambiar nada en él. El servidor lo rechazaría igualmente.
pub fn look_only(html: &str) -> String {
    web::markup::look_only(html, |post, url| {
        let path = url.split(['?', '#']).next().unwrap_or(url);
        if post {
            return matches!(path, "/crm/vista-previa" | "/crm/apariencia");
        }
        // Dar de alta, escribir, importar o descargar: solo llevan a algo que aquí no se puede hacer.
        let makes = ["new=1", "open=new"].iter().any(|k| url.contains(k))
            || [
                "/nuevo",
                "/buzon/redactar",
                "/datos/importar",
                "/ajustes/correo/conectar",
            ]
            .iter()
            .any(|k| path.ends_with(k));
        !makes
            && perms::route(false, path)
                .is_none_or(|(need, _)| people::preview_allows(false, path, &need))
    })
}
/// La pantalla sin lo que esta persona no puede enviar: en su lugar, los datos.
fn fitting(body: &str) -> String {
    if team::preview() {
        return look_only(body);
    }
    let grant = team::grant();
    web::markup::look_only(body, |post, url| {
        let path = url.split(['?', '#']).next().unwrap_or(url);
        let rule = perms::route(true, path).filter(|_| post);
        match (rule, &grant) {
            (Some((need, _)), Some(g)) => need.met(g),
            _ => true,
        }
    })
}
/// Vuelta a otra página, si la persona puede abrirla. Lo que se enseña sin sesión la lleva siempre.
pub fn back(href: &str, label: &str) -> String {
    if team::grant().is_some() && !allowed(href) {
        return String::new();
    }
    format!(
        "<a class=back href='{href}'>{}{label}</a>",
        icon("arrow-left")
    )
}
pub fn badge(tone: &str, label: &str) -> String {
    format!("<span class='badge {tone}'>{label}</span>")
}
/// Etiqueta de fase comercial con un tono estable por fase.
pub fn stage(stage: Stage) -> String {
    let tone = match stage {
        Stage::Lead => "info",
        Stage::Deal => "warn",
        Stage::Client => "ok",
        Stage::Archived | Stage::Other(_) => "",
    };
    badge(tone, &esc(&nivel::say(stage.text())))
}
/// Etiqueta de estado de presupuesto.
pub fn quote(status: QuoteStatus) -> String {
    let tone = match status {
        QuoteStatus::Accepted => "ok",
        QuoteStatus::Sent => "warn",
        QuoteStatus::Rejected => "danger",
        QuoteStatus::Draft | QuoteStatus::Other(_) => "",
    };
    badge(tone, &esc(status.text()))
}
/// Etiqueta de estado de cobro.
pub fn payment(state: Payment) -> String {
    let tone = match state {
        Payment::Paid => "ok",
        Payment::Pending => "warn",
        Payment::Credited => "ai",
        Payment::Unverified | Payment::Other(_) => "",
    };
    badge(tone, &esc(state.text()))
}
/// `<option>` de cada valor, con el actual elegido.
pub fn choices<T: Copy + PartialEq + std::fmt::Display>(all: &[T], current: T) -> String {
    all.iter()
        .map(|v| {
            let on = if *v == current { "selected" } else { "" };
            let value = v.to_string();
            let label = nivel::say(&value);
            // Se envía siempre el valor, se llame como se llame en ese nivel.
            if label == value {
                format!("<option {on}>{v}</option>")
            } else {
                format!("<option value='{v}' {on}>{label}</option>")
            }
        })
        .collect()
}
/// Buscador de una lista y, mientras se busca algo, cómo volver a verla entera. `keep`: el otro filtro de la
/// dirección, si lo hay, que se conserva.
pub fn finder(path: &str, keep: (&str, &str), label: &str, hint: &str, q: &str) -> String {
    let (name, value) = (keep.0, esc(keep.1));
    let kept = !value.is_empty();
    format!(
        "<div class=toolbar><form action='{path}' role=search>{}<input type=search aria-label='{label}' name=q placeholder='{hint}' value='{}' maxlength=120><button>Buscar</button></form>{}</div>",
        if kept {
            format!("<input type=hidden name={name} value='{value}'>")
        } else {
            String::new()
        },
        esc(q),
        if q.trim().is_empty() {
            String::new()
        } else {
            let all = if kept {
                format!("?{name}={value}")
            } else {
                String::new()
            };
            format!(
                "<a class='btn ghost' href='{path}{all}'>{}Quitar búsqueda</a>",
                icon("x")
            )
        }
    )
}
/// Cuántas filas de una lista larga caben en una página.
pub const PER_PAGE: usize = 100;
/// La página pedida, dentro de las que hay, y cuántas son.
pub fn paged(asked: usize, total: usize) -> (usize, usize) {
    let pages = total.div_ceil(PER_PAGE).max(1);
    (asked.clamp(1, pages), pages)
}
/// Pie de una lista larga; vacío si cabe en una página. `keep`: los demás filtros, ya preparados para
/// la dirección y empezando por «&amp;». `count`: cuántas filas hay en total, con su nombre.
pub fn pager(path: &str, keep: &str, (current, pages): (usize, usize), count: &str) -> String {
    if pages < 2 {
        return String::new();
    }
    let link = |page: usize, label: &str, on: bool| {
        if on {
            format!("<a class=btn href='{path}?p={page}{keep}'>{label}</a>")
        } else {
            format!("<span class='btn ghost' aria-disabled=true>{label}</span>")
        }
    };
    format!(
        "<nav class=pager aria-label='Páginas'>{}<span>Página {current} de {pages} · {count}</span>{}</nav>",
        link(current - 1, "Anteriores", current > 1),
        link(current + 1, "Siguientes", current < pages),
    )
}
/// Lo buscado, para añadirlo a un enlace que ya lleva otros parámetros.
pub fn asked(q: &str) -> String {
    match q.trim() {
        "" => String::new(),
        q => format!("&amp;q={}", web::urlencode(q)),
    }
}
pub fn empty(glyph: &str, title: &str, text: &str, action: &str) -> String {
    format!(
        "<div class=empty>{}<b>{title}</b><p>{text}</p>{action}</div>",
        icon(glyph)
    )
}
/// Fecha ISO en formato corto legible. Devuelve el texto original si no es una fecha.
pub fn date(iso: &str) -> String {
    NaiveDate::parse_from_str(iso, "%Y-%m-%d").map_or_else(|_| esc(iso), dates::short)
}
/// Fecha y hora legibles de cualquier marca de tiempo guardada: «20 dic · 16:47».
pub fn moment(stamp: &str) -> String {
    dates::instant(stamp).map_or_else(|| esc(stamp), dates::moment)
}
/// Un texto guardado con marcas de máquina: dicho para una persona y, aparte, su huella en «Ver
/// detalles».
pub fn told(text: &str) -> (String, String) {
    let (text, marks) = dates::spoken(text);
    (esc(&text), marks.into_iter().map(proof).collect())
}
/// La huella de una versión, a mano de quien la quiera comprobar.
pub fn proof(hash: &str) -> String {
    format!(
        "<details class=proof><summary>Ver detalles</summary><small>Huella de esta versión, para comprobar que nadie la ha cambiado (SHA-256): {}</small></details>",
        esc(hash)
    )
}
/// Distancia de una fecha respecto a hoy: «Hoy», «Mañana», «Hace 3 días»…
pub fn relative(iso: &str, today: &str) -> String {
    let parse = |v: &str| NaiveDate::parse_from_str(v, "%Y-%m-%d").ok();
    match (parse(iso), parse(today)) {
        (Some(d), Some(t)) => match (d - t).num_days() {
            0 => "Hoy".into(),
            1 => "Mañana".into(),
            -1 => "Ayer".into(),
            n if n < 0 => format!("Hace {} días", -n),
            n => format!("En {n} días"),
        },
        _ => esc(iso),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn return_path_stays_inside_the_app() {
        assert_eq!(safe("/crm/f/3?x=1"), "/crm/f/3?x=1");
        assert_eq!(safe("/crm"), "/crm");
        for bad in [
            "https://example.org",
            "//example.org",
            "/crm//example.org",
            "/crmx",
            "/otra",
            "/crm/a b",
            "/crm/\\x",
        ] {
            assert_eq!(safe(bad), "/crm");
        }
    }
    #[test]
    fn dark_palette_is_applied_to_fixed_and_automatic_themes() {
        assert!(CSS.contains(":root[data-theme=dark]{"));
        assert!(CSS.contains("prefers-color-scheme:dark"));
        assert!(!CSS.contains("@dark"));
    }
    #[test]
    fn navigation_marks_the_section_of_each_page() {
        assert_eq!(active("/crm"), "/crm");
        assert_eq!(active("/crm?stage=Lead"), "/crm/contactos");
        assert_eq!(active("/crm/f/12"), "/crm/contactos");
        assert_eq!(active("/crm/ajustes/iphone"), "/crm/ajustes");
        assert_eq!(active("/crm/ajustes/equipo"), "/crm/ajustes/equipo");
        assert_eq!(active("/crm/facturas/P-0001-001"), "/crm/cobros");
    }
}
