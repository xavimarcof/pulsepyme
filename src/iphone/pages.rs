//! Lo que se ve en el móvil: iconos y arranque de la app instalada, navegación inferior y la
//! pantalla «App y avisos».
use super::*;

pub const SCRIPT: &str = include_str!("app.js");
/// El símbolo del programa y, al lado, el nombre de la empresa; mientras no lo tenga, el del programa.
pub fn logo(brand: &str) -> String {
    format!(
        "<img class=brand-symbol src='/crm/app/icono.svg' alt=''><span>{}</span>",
        web::esc(brand)
    )
}
pub fn head() -> String {
    let product = web::esc(&control::product());
    let splash = include_str!("startup.html");
    format!(
        "<meta name=viewport content='width=device-width,initial-scale=1,viewport-fit=cover'><meta name=mobile-web-app-capable content=yes><meta name=apple-mobile-web-app-capable content=yes><meta name=apple-mobile-web-app-title content='{product}'><meta name=apple-mobile-web-app-status-bar-style content=default><link rel=manifest crossorigin=use-credentials href='/crm/app/manifest.webmanifest'><link rel=apple-touch-icon sizes=180x180 href='/crm/app/icon180.png'><link rel=icon type='image/svg+xml' href='/crm/app/icono.svg'>{splash}"
    )
}
pub async fn asset(Path(name): Path<String>) -> Response {
    if let Some(r) = brand::serve(&name) {
        return r;
    }
    match name.as_str() {
        "icono.svg" => (
            [("content-type", "image/svg+xml")],
            include_str!("brand.svg"),
        )
            .into_response(),
        "manifest.webmanifest" => {
            let product = control::product();
            ([("content-type","application/manifest+json")],json!({"id":"/crm","name":product,"short_name":product,"lang":"es","start_url":"/crm","scope":"/","display":"standalone","background_color":"#ffffff","theme_color":"#0F3B32","icons":[{"src":"/crm/app/icon192.png","sizes":"192x192","type":"image/png"},{"src":"/crm/app/icon512.png","sizes":"512x512","type":"image/png"},{"src":"/crm/app/iconround.png","sizes":"512x512","type":"image/png","purpose":"maskable"}]}).to_string()).into_response()
        }
        "sw.js" => (
            [
                ("content-type", "application/javascript"),
                ("service-worker-allowed", "/crm/"),
            ],
            include_str!("sw.js"),
        )
            .into_response(),
        _ => {
            let bytes: &[u8] = include!("images.inc");
            ([("content-type", "image/png")], bytes).into_response()
        }
    }
}
/// Navegación inferior del móvil: cuatro destinos frecuentes y un panel con el resto.
pub fn dock(here: &str, extra: &str) -> String {
    let mut h = String::from("<div class=dock role=navigation aria-label='Navegación móvil'>");
    let places = if nivel::simple() {
        [
            ("/crm", "Inicio", "house"),
            ("/crm/contactos", "Contactos", "users"),
            ("/crm/agenda", "Agenda", "calendar-check"),
            ("/crm/documentos", "Presupuestos", "file-text"),
        ]
    } else {
        [
            ("/crm", "Inicio", "house"),
            ("/crm/contactos", "Contactos", "users"),
            ("/crm/proyectos", "Proyectos", "folder-kanban"),
            ("/crm/chat", "Asistente", "sparkles"),
        ]
    };
    for (href, label, glyph) in places {
        if !ui::allowed(href) {
            continue;
        }
        h += &format!(
            "<a href='{href}'{}>{}{label}</a>",
            if here == href {
                " aria-current=page"
            } else {
                ""
            },
            ui::icon(glyph)
        )
    }
    h += &format!(
        "<details><summary>{}Más</summary><div class=sheet>{extra}</div></details></div>",
        ui::icon("menu")
    );
    h
}
impl From<Refusal> for StatusCode {
    fn from(e: Refusal) -> Self {
        match e {
            Refusal::Invalid => StatusCode::BAD_REQUEST,
            Refusal::Nobody => StatusCode::FORBIDDEN,
            Refusal::Broken => StatusCode::INTERNAL_SERVER_ERROR,
            Refusal::Full => StatusCode::CONFLICT,
            Refusal::Gone => StatusCode::GONE,
            Refusal::Undelivered => StatusCode::BAD_GATEWAY,
        }
    }
}
const IOS: &str = "<li>Abre esta página en Safari, con la conexión a tu CRM activa.<li>Pulsa Compartir y después «Añadir a pantalla de inicio». Si aparece «Abrir como app web», déjalo activado.<li>Abre el CRM desde su icono nuevo y vuelve a esta pantalla: en el iPhone y en el iPad los avisos solo se pueden activar desde la app instalada. Hace falta iOS 16.4 o posterior.";
const ANDROID: &str = "<li>Abre esta página en Chrome, con la conexión a tu CRM activa.<li>Abre el menú de los tres puntos y pulsa «Añadir a pantalla de inicio» o «Instalar aplicación».<li>Abre el CRM desde su icono. Los avisos también funcionan sin instalarlo, y con Firefox.";
const COMPUTER: &str = "<li>En Chrome y en Edge, pulsa el icono de instalar que sale en la barra de direcciones. En Safari, usa Archivo y después «Añadir al Dock».<li>Los avisos funcionan sin instalar nada, en Chrome, Firefox y Safari. Llegan mientras el navegador está abierto.";
/// Lo que se puede avisar a esta persona, con sus casillas.
fn choices(offer: &Offer) -> String {
    let mail = if offer.inbox {
        "Correo recibido y correos tuyos que no llegan"
    } else {
        "Correos tuyos que no llegan"
    };
    let boxes: String = [
        "Contactos nuevos y los que pasan a cliente",
        mail,
        "Seguimientos: a su hora y si se te pasan",
        "Mensajes de WhatsApp",
    ]
    .iter()
    .enumerate()
    .filter(|(i, _)| offer.topics[*i])
    .map(|(i, label)| {
        format!("<label><input type=checkbox name=tema value={i} checked> {label}</label>")
    })
    .collect();
    if boxes.is_empty() {
        return "<p>Tu perfil no ve contactos, seguimientos ni correo, así que por ahora no hay nada de lo que avisarte.</p>".into();
    }
    let whose = if offer.wide {
        "<fieldset class=phonewho><legend>De qué se te avisa</legend><label><input type=radio name=alcance value=todo checked> De todo lo que veo</label><label><input type=radio name=alcance value=mio> Solo de lo mío: lo que llevo yo o comparten conmigo</label></fieldset>"
    } else {
        ""
    };
    format!("<div class=phoneopts>{boxes}</div>{whose}")
}
pub async fn panel(State(db): State<Db>) -> Result<Html<String>, StatusCode> {
    let grant = team::grant().ok_or(StatusCode::FORBIDDEN)?;
    let key = web::esc(&env::var("CRM_PUSH_PUBLIC").unwrap_or_default());
    // Solo los suyos: que falle el de otra persona no es asunto de quien mira.
    let mut own = devices(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    own.retain(|d| d.owner == grant.login);
    let warning = if own.iter().any(|d| d.failed) {
        "<p class=warn>No se pudo enviar el último aviso a uno de tus dispositivos. Se volverá a intentar.</p>"
    } else {
        ""
    };
    let steps = |name: &str, title: &str, list: &str| {
        format!("<details data-para={name}><summary>{title}</summary><ol>{list}</ol></details>")
    };
    Ok(Html(web::settings_page(&format!(
        "{}<article><div class=appintro><img src='/crm/app/icon180.png' alt=''><b>{}</b></div><h2>Instalar la app</h2>{}{}{}</article><article><h2>Avisos en este dispositivo</h2><p id=phone-status role=status>Comprobando dispositivo…</p>{}<div id=phone-actions><button id=phone-enable disabled data-key='{key}'>Activar avisos</button><button id=phone-test disabled>Probar aviso</button><button id=phone-stop disabled>Desactivar</button></div><p>Los avisos no llevan datos: ni nombres, ni asuntos, ni importes. Se busca si hay novedades cada 90 segundos, solo entre lo que puedes ver, y se avisa de lo que pase después de activarlos.</p><small>Tus dispositivos registrados · {}</small>{warning}</article><script>{SCRIPT}</script>",
        ui::header(
            "Cuenta",
            "App y avisos",
            "Instala el CRM en tu móvil o en tu ordenador y elige de qué se te avisa. Cada persona gestiona los suyos.",
            &ui::back("/crm/cuenta", "Mi cuenta")
        ),
        web::esc(&control::product()),
        steps("ios", "En un iPhone o un iPad", IOS),
        steps("android", "En un móvil Android", ANDROID),
        steps("ordenador", "En un ordenador", COMPUTER),
        choices(&Offer::of(&grant)),
        own.len(),
    ))))
}
pub async fn update(
    State(db): State<Db>,
    axum::Json(a): axum::Json<Action>,
) -> Result<axum::Json<Value>, StatusCode> {
    Ok(axum::Json(match attend(&db, a).await? {
        Reply::Status(on) => {
            json!({"active":on.is_some(),"topics":on.map(|v|v.0),"mine":on.is_some_and(|v|v.1)})
        }
        Reply::Done => json!({"ok":true}),
    }))
}
