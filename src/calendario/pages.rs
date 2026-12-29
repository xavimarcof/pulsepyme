//! El archivo que leen los calendarios y la pantalla en la que cada persona se suscribe al suyo.
use super::*;
use crate::web::esc;
use axum::extract::Path;

pub const HERE: &str = "/crm/agenda/calendario";

/// Lo que pide un calendario. No trae sesión: vale quien trae la dirección.
pub async fn file(State(db): State<Db>, Path(file): Path<String>) -> Response {
    let Some((who, feed)) = owner(&file) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Ok(body) = text(&db, who, &feed) else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    (
        [
            ("content-type", "text/calendar; charset=utf-8"),
            ("content-disposition", "inline; filename=\"agenda.ics\""),
            ("cache-control", "private, no-store"),
            ("x-content-type-options", "nosniff"),
            ("x-robots-tag", "noindex"),
        ],
        body,
    )
        .into_response()
}
/// Desde dónde se puede leer la dirección, si no es desde cualquier sitio.
fn reach() -> &'static str {
    if org::local() {
        "Esta instalación es de prueba y solo se abre desde este ordenador: un calendario de internet o de tu móvil no puede leerla."
    } else if org::private() {
        "A este CRM solo se llega por tu red privada: lo lee el calendario de un móvil o de un ordenador que esté en ella, pero no Google Calendar ni Outlook.com, que leen desde internet."
    } else {
        ""
    }
}
/// Cuántas citas salen, dicho para que nadie espere horas a un calendario vacío.
fn told(own: usize, all: usize) -> String {
    let say = |n| match n {
        0 => "no saldría ninguna cita".into(),
        1 => "saldría 1 cita".into(),
        n => format!("saldrían {n} citas"),
    };
    if own == all {
        format!("Ahora mismo {}.", say(own))
    } else {
        format!(
            "Ahora mismo, solo con lo tuyo {}; con todo lo que ves, {}.",
            say(own),
            say(all)
        )
    }
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct News {
    aviso: String,
}
pub async fn page(
    State(db): State<Db>,
    Query(news): Query<News>,
) -> Result<Html<String>, StatusCode> {
    let (id, feed) = mine().ok_or(StatusCode::FORBIDDEN)?;
    let (own, all) = counts(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut body = format!(
        "{}{}",
        ui::back("/crm/agenda", "Agenda"),
        ui::header(
            "",
            "Tu agenda en tu calendario",
            "Las llamadas, las reuniones y lo pendiente, en el calendario que ya usas.",
            ""
        )
    );
    if !news.aviso.is_empty() {
        body += &format!(
            "<div class='note ok' role=status>{}<div><p>{}</p></div></div>",
            ui::icon("check"),
            esc(&news.aviso)
        )
    }
    body += &google::card(&db).await;
    let warn = reach();
    if !warn.is_empty() {
        body += &format!(
            "<div class='note warn'>{}<div><p>{warn}</p></div></div>",
            ui::icon("shield-alert")
        )
    }
    let options = |f: &Feed| {
        let tick = |on| if on { " checked" } else { "" };
        format!(
            "<p>{}</p><label class=wide><input type=checkbox name=all value=1{}> Todo lo que veo en la agenda, y no solo lo mío</label><label class=wide><input type=checkbox name=bare value=1{}> Sin nombres ni textos: solo si es una llamada, una reunión o un seguimiento, y cuándo. Lleva un enlace a la ficha, que solo abre quien entra en el CRM</label>",
            told(own, all),
            tick(f.all),
            tick(f.bare)
        )
    };
    let form = |op: &str, inside: &str, button: &str| {
        format!(
            "<form method=post action='{HERE}'><input type=hidden name=op value={op}>{inside}{button}</form>"
        )
    };
    let Some(feed) = feed else {
        body += &format!(
            "<article><h2>Crear tu dirección</h2><p>El calendario leerá de ella cada poco. Es solo para mirar: las citas se siguen apuntando y cambiando en el CRM.</p>{}<p>Lo que lleve el calendario queda también en él y, si es de Google o de Outlook, en sus servidores. Si no quieres que salgan los nombres de tus clientes, marca la segunda casilla.</p></article>",
            form(
                "crear",
                // Quien no lleva nada, pero ve lo de los demás, querrá eso.
                &options(&Feed {
                    all: own == 0 && all > 0,
                    ..Default::default()
                }),
                "<button class=primary>Crear mi dirección</button>"
            )
        );
        return Ok(Html(web::page(&body)));
    };
    let Some(file) = name(id, &feed) else {
        body += "<p class=warn>Falta la clave con la que se protege la dirección. Mira cómo va el programa en el servidor.</p>";
        return Ok(Html(web::page(&body)));
    };
    let url = format!("{}/crm/calendario/{file}", origin());
    let bare = url.split_once("://").map_or("", |(_, rest)| rest);
    let webcal = format!("webcal://{bare}");
    let far = if warn.is_empty() {
        format!(
            "<a class=btn target=_blank rel='noopener noreferrer' href='https://calendar.google.com/calendar/r?cid={}'>{}Google Calendar</a><a class=btn target=_blank rel='noopener noreferrer' href='https://outlook.live.com/calendar/0/addfromweb?url={}&amp;name=Agenda'>{}Outlook.com</a>",
            web::urlencode(&webcal),
            brand::logo("google-calendar", 20),
            web::urlencode(&url),
            brand::logo("microsoft-calendar", 20),
        )
    } else {
        String::new()
    };
    if if feed.all { all } else { own } == 0 {
        body += &format!(
            "<div class='note warn'>{}<div><p>Tu calendario saldría vacío: no hay ninguna cita {}.</p></div></div>",
            ui::icon("calendar"),
            if all > 0 {
                "que lleves tú. Si quieres ver las de los demás, marca más abajo «Todo lo que veo en la agenda» y guarda"
            } else {
                "todavía en la agenda. Las que apuntes irán saliendo"
            }
        )
    }
    let (pick, paste) = if far.is_empty() {
        (
            "",
            "O copia la dirección y pégala donde tu calendario diga «Añadir por URL» o «Suscribirse»",
        )
    } else {
        (
            "Pulsa el tuyo. ",
            "O copia la dirección y pégala: en Google Calendar, en «Otros calendarios», «Desde URL»; en Outlook, en «Agregar calendario», «Suscribirse desde la web»",
        )
    };
    body += &format!(
        "<article><h2>Añadirla a tu calendario</h2><p>{pick}En el iPhone, el iPad y el Mac se abre Calendario y pregunta si te suscribes.</p><div class=links><a class=btn href='{}'>{}iPhone, iPad o Mac</a>{far}</div><label class=wide>{paste}<input readonly value='{}'></label><p>Quien la tenga ve tu agenda sin contraseña: no la mandes a nadie. Los cambios tardan en verse lo que tarde tu calendario en volver a leer: el iPhone, lo que tengas puesto; Google, varias horas.</p></article>",
        esc(&webcal),
        ui::icon("calendar"),
        esc(&url)
    );
    body += &format!(
        "<article><h2>Qué se ve</h2>{}</article>",
        form("ajustar", &options(&feed), "<button>Guardar</button>")
    );
    body += &format!(
        "<article><h2>Cambiarla o quitarla</h2><p>Si alguien la ha visto, cámbiala: la de ahora deja de funcionar y tendrás que añadir la nueva.</p><div class=links>{}{}</div></article>",
        form("cambiar", "", "<button>Cambiar la dirección</button>"),
        form("quitar", "", "<button class=danger>Quitarla</button>")
    );
    Ok(Html(web::page(&body)))
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Change {
    op: FeedOp,
    all: String,
    bare: String,
}
pub async fn change(State(db): State<Db>, Form(f): Form<Change>) -> Response {
    if team::preview() {
        return StatusCode::FORBIDDEN.into_response();
    }
    if f.op == FeedOp::Unknown {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match apply(&db, f.op, !f.all.is_empty(), !f.bare.is_empty()) {
        Ok(()) => Redirect::to(HERE).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
