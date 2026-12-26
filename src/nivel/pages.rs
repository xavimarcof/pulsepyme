//! Elegir cuánto explica el programa: las tres tarjetas, su pantalla y los enlaces que llevan a ella.
use super::*;
use web::esc;

const HERE: &str = "/crm/nivel";

impl Level {
    fn icon(self) -> &'static str {
        match self {
            Level::Simple => "handshake",
            Level::Middle => "sliders-horizontal",
            Level::Expert => "gauge",
        }
    }
    /// Para quién es, con sus palabras.
    fn who(self) -> &'static str {
        match self {
            Level::Simple => "Es mi primera vez. Quiero lo justo y que me vayan guiando.",
            Level::Middle => "He usado algo parecido. Elijo lo importante y veo casi todo.",
            Level::Expert => "Quiero verlo y decidirlo todo, sin ayudas por medio.",
        }
    }
    /// Qué cambia en la pantalla.
    fn what(self) -> &'static str {
        match self {
            Level::Simple => {
                "Menú corto, formularios con lo imprescindible y una explicación en cada pantalla. Lo demás está en «Más»."
            }
            Level::Middle => {
                "Se añaden oportunidades, contratos, proyectos, cobros, catálogo e informe. La ayuda queda en un enlace."
            }
            Level::Expert => "El menú entero, todos los campos a la vista y ninguna ayuda.",
        }
    }
}
/// Lo de dentro de cada tarjeta. `more`: el detalle de lo que cambia, además de para quién es.
pub fn face(level: Level, more: &str) -> String {
    format!(
        "{}<b>{}</b><span>{}</span>{more}",
        ui::icon(level.icon()),
        level.label(),
        level.who()
    )
}
/// A dónde se vuelve después de elegir: de donde se venía, si no es de esta misma pantalla.
fn origin(asked: &str) -> String {
    let from = ui::current().from;
    let back = if asked.is_empty() { &from } else { asked };
    match ui::safe(back) {
        back if back.starts_with(HERE) => "/crm".into(),
        back => back.to_owned(),
    }
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Pick {
    nivel: String,
    /// Con cuál empieza la gente nueva, en vez del propio.
    base: String,
    volver: String,
}
pub async fn page(Query(q): Query<Pick>) -> Html<String> {
    let (now, back) = (current(), origin(&q.volver));
    let cards: String = Level::ALL
        .into_iter()
        .map(|l| {
            let more = format!("<small>{}</small>", l.what());
            format!(
                "<button name=nivel value={} aria-pressed={}>{}</button>",
                l.key(),
                l == now,
                face(l, &more)
            )
        })
        .collect();
    let others = if team::can(perms::M::Empresa, perms::A::Configurar) {
        let list: String = Level::ALL
            .into_iter()
            .map(|l| {
                let on = if l == usual() { " selected" } else { "" };
                format!("<option value={}{on}>{}</option>", l.key(), l.label())
            })
            .collect();
        format!(
            "<article><h2>Para la gente nueva</h2><p>Con este nivel empieza cada persona que se añade. Luego lo cambia cuando quiera.</p><form method=post action='{HERE}' class=inline><label>Empiezan en<select name=base>{list}</select></label><button>Guardar</button></form></article>"
        )
    } else {
        String::new()
    };
    Html(web::page(&format!(
        "{}{}<form class=levels method=post action='{HERE}'><input type=hidden name=volver value='{}'>{cards}</form><p class=muted>No quita nada ni cambia lo que puedes hacer: todo sigue estando, en el menú o detrás de «Más».</p>{others}",
        ui::back(&esc(&back), "Volver"),
        ui::header(
            "Mi cuenta",
            "¿Cuánta ayuda quieres?",
            "Elige lo que más se parezca a ti. Se nota al momento y puedes cambiarlo las veces que quieras.",
            ""
        ),
        esc(&back)
    )))
}
pub async fn change(State(db): State<Db>, Form(f): Form<Pick>) -> Response {
    if team::preview() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let done = if let Some(level) = Level::parse(&f.base) {
        if !team::can(perms::M::Empresa, perms::A::Configurar) {
            return StatusCode::FORBIDDEN.into_response();
        }
        dashboard::begin(&db, |s| s.level = Some(level)).map(|_| HERE.to_owned())
    } else if let Some(level) = Level::parse(&f.nivel) {
        org::prefer(&db, &team::login(), |u| u.level = Some(level)).map(|_| origin(&f.volver))
    } else {
        return web::wrong("", "Elige uno de los tres niveles").into_response();
    };
    match done {
        Ok(to) => Redirect::to(&to).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
/// Su tarjeta en «Mi cuenta».
pub fn card() -> String {
    let now = current();
    format!(
        "<article><h2>Cuánta ayuda quieres</h2><p>Ahora ves el CRM en nivel <b>{}</b>. {}</p><a class=btn href='{HERE}'>Cambiar de nivel</a></article>",
        now.label(),
        now.what()
    )
}
/// El enlace del menú. Discreto: dice en qué nivel se está y lleva a cambiarlo.
pub fn link() -> String {
    if team::preview() {
        return String::new();
    }
    format!(
        "<a class=levellink href='{HERE}' title='Cambiar de nivel'>{}<span>Nivel {}</span></a>",
        ui::icon(current().icon()),
        current().label().to_lowercase()
    )
}
