//! El manual dentro del programa: su índice, su buscador y cada apartado, sin depender de ninguna inteligencia
//! artificial. Y la ayuda que sale en cada pantalla, que es el principio de su apartado: no se escribe dos veces.
use super::*;
use axum::extract::Path;
use nivel::Level;
use web::esc;

const HERE: &str = "/crm/ayuda";

// ── De texto a página ──

/// Las negritas, que es lo único que se marca dentro de una frase.
fn inline(text: &str) -> String {
    let mut out = String::new();
    for (i, part) in esc(text).split("**").enumerate() {
        out += &if i % 2 == 1 {
            format!("<b>{part}</b>")
        } else {
            part.to_owned()
        };
    }
    out
}
/// ¿Empieza la línea como un paso numerado? Devuelve lo que va detrás.
fn numbered(line: &str) -> Option<&str> {
    let (n, rest) = line.split_once(". ")?;
    (!n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())).then_some(rest)
}
#[derive(PartialEq, Clone, Copy)]
enum Block {
    Text,
    List,
    Steps,
    Quote,
    Table,
}
/// Lo que usan los capítulos: párrafos, listas, pasos, avisos y tablas.
pub(super) fn html(text: &str) -> String {
    let mut out = String::new();
    for block in text.split("\n\n").filter(|b| !b.trim().is_empty()) {
        let mut kind = None;
        let mut rows: Vec<&str> = vec![];
        for line in block.lines().filter(|l| !l.trim().is_empty()) {
            let (now, rest) = if let Some(rest) = line.strip_prefix("- ") {
                (Block::List, rest)
            } else if let Some(rest) = numbered(line) {
                (Block::Steps, rest)
            } else if let Some(rest) = line.strip_prefix("> ") {
                (Block::Quote, rest)
            } else if line.starts_with('|') {
                (Block::Table, line)
            } else {
                (Block::Text, line)
            };
            if kind.is_some_and(|k| k != now) {
                out += &finish(kind.unwrap_or(now), &rows);
                rows.clear();
            }
            kind = Some(now);
            rows.push(rest);
        }
        if let Some(kind) = kind {
            out += &finish(kind, &rows);
        }
    }
    out
}
fn finish(kind: Block, rows: &[&str]) -> String {
    let items = || -> String { rows.iter().map(|r| format!("<li>{}", inline(r))).collect() };
    match kind {
        Block::Text => format!("<p>{}</p>", inline(&rows.join(" "))),
        Block::List => format!("<ul>{}</ul>", items()),
        Block::Steps => format!("<ol>{}</ol>", items()),
        Block::Quote => format!("<p class=note>{}</p>", inline(&rows.join(" "))),
        Block::Table => {
            let cells = |row: &str| -> Vec<String> {
                let row = row.trim_matches('|');
                row.split('|').map(|c| inline(c.trim())).collect()
            };
            let head = rows.first().map(|r| cells(r)).unwrap_or_default();
            let top: String = head.iter().map(|c| format!("<th>{c}")).collect();
            let body: String = rows
                .iter()
                .skip(2)
                .map(|r| {
                    let named = cells(r).into_iter().enumerate();
                    let row: String = named
                        .map(|(i, c)| match head.get(i) {
                            Some(name) if i > 0 => format!("<td data-l='{name}'>{c}"),
                            _ => format!("<td>{c}"),
                        })
                        .collect();
                    format!("<tr>{row}")
                })
                .collect();
            format!("<table class=cards><thead><tr>{top}<tbody>{body}</table>")
        }
    }
}

// ── El manual ──

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Ask {
    q: String,
    /// La pantalla cuya explicación no se quiere ver más.
    cerrar: String,
    volver: String,
}
fn search(q: &str) -> String {
    format!(
        "<form class='find help' action='{HERE}' role=search>{}<input type=search name=q aria-label='Buscar en la ayuda' placeholder='¿Qué quieres hacer?' maxlength=200 value='{}'><button>Buscar</button></form>",
        ui::icon("search"),
        esc(q)
    )
}
fn row(s: &Section) -> String {
    format!(
        "<li><a href='{HERE}/{}'>{}{}</a></li>",
        s.slug,
        esc(&nivel::say(s.title)),
        ui::icon("chevron-right")
    )
}
pub async fn index(Query(ask): Query<Ask>) -> Html<String> {
    let q = ask.q.trim();
    let title = "Ayuda";
    let head = ui::header(
        "",
        title,
        "Cómo se hace cada cosa, explicado paso a paso. Escribe lo que buscas con tus palabras.",
        "",
    ) + &search(q);
    if !q.is_empty() {
        let found = MANUAL.find(q, None);
        let body = if found.is_empty() {
            ui::empty(
                "search",
                &format!("No hay nada sobre «{}»", esc(q)),
                "Prueba con otras palabras o busca en el índice.",
                &format!("<a class=btn href='{HERE}'>Ver el índice</a>"),
            )
        } else {
            let list: String = found
                .iter()
                .map(|s| {
                    format!(
                        "<a class=answer href='{HERE}/{}'><small>{}</small><b>{}</b><span>{}</span></a>",
                        s.slug,
                        esc(s.chapter),
                        esc(&nivel::say(s.title)),
                        inline(&nivel::say(s.opening()))
                    )
                })
                .collect();
            format!(
                "<h2>Lo que más se parece</h2><div class=answers>{list}</div><p><a class=btn href='{HERE}'>Ver todo el índice</a></p>"
            )
        };
        return Html(web::page(&(head + &body)));
    }
    let mut body = String::new();
    let mut chapter = "";
    for s in &MANUAL.sections {
        if s.chapter != chapter {
            if !chapter.is_empty() {
                body += "</ul></article>";
            }
            chapter = s.chapter;
            body += &format!("<article><h2>{}</h2><ul class=index>", esc(chapter));
        }
        body += &row(s);
    }
    Html(web::page(&format!(
        "{head}<div class='cols chapters'>{body}</ul></article></div>"
    )))
}
pub async fn section(Path(slug): Path<String>) -> Result<Html<String>, StatusCode> {
    let all = &MANUAL.sections;
    let s = all.iter().find(|s| s.slug == slug);
    let s = s.ok_or(StatusCode::NOT_FOUND)?;
    let go = match s.path.filter(|p| *p != "/crm" && !p.starts_with(HERE)) {
        Some(path) if s.open() => {
            format!("<p><a class='btn primary' href='{path}'>Ir a la pantalla</a></p>")
        }
        _ => String::new(),
    };
    let closed = if s.open() {
        ""
    } else {
        "<p class='note warn'>Tu perfil no incluye esta parte. Quien administra el CRM puede dártela.</p>"
    };
    let near: String = all
        .iter()
        .filter(|o| o.chapter == s.chapter && o.slug != s.slug)
        .map(row)
        .collect();
    let near = if near.is_empty() {
        near
    } else {
        format!(
            "<article><h2>{}</h2><ul class=index>{near}</ul></article>",
            esc(s.chapter)
        )
    };
    Ok(Html(web::page(&format!(
        "{}{}{}<article class=prose>{closed}{}{go}</article>{near}",
        ui::back(HERE, "Ayuda"),
        ui::header("Ayuda", &esc(&nivel::say(s.title)), "", ""),
        search(""),
        html(&nivel::say(&s.text))
    ))))
}
/// Deja de enseñar a esta persona la explicación de una pantalla.
pub async fn close(State(db): State<Db>, Form(ask): Form<Ask>) -> Response {
    if team::preview() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let known = MANUAL
        .sections
        .iter()
        .any(|s| s.screens.contains(&ask.cerrar.as_str()));
    if !known {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match org::prefer(&db, &team::login(), |u| _ = u.closed.insert(ask.cerrar)) {
        Ok(()) => Redirect::to(ui::safe(&ask.volver)).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

// ── En cada pantalla ──

/// La ayuda de la pantalla que se está viendo, según el nivel de quien mira.
pub fn help(url: &str) -> String {
    let level = nivel::current();
    if level == Level::Expert {
        return String::new();
    }
    let Some((screen, s)) = MANUAL.about(url) else {
        return String::new();
    };
    // Con el formulario de alta delante, la ayuda de Inicio no viene a cuento: la suya, a mano y sin ocupar.
    const NEW: &str = "/crm?new=1";
    let own = (url.split('#').next() == Some(NEW))
        .then(|| MANUAL.sections.iter().find(|s| s.path == Some(NEW)))
        .flatten();
    let live = org::live();
    let closed = (live.org.by_login(&team::login())).is_none_or(|u| u.closed.contains(screen));
    let s = own.unwrap_or(s);
    if level == Level::Middle || closed || own.is_some() {
        return format!(
            "<p class=howto><a href='{HERE}/{}'>{}¿Cómo funciona?</a></p>",
            s.slug,
            ui::icon("circle-help")
        );
    }
    // Con el asistente conectado, contesta él; si no, el manual.
    let (way, field) = if estreno::assisted() && ui::allowed("/crm/chat") {
        (
            "method=post action='/crm/chat'",
            "¿Se lo preguntas al asistente?",
        )
    } else {
        ("action='/crm/ayuda'", "¿Te lo contamos?")
    };
    let questions: String = s
        .questions
        .iter()
        .map(|q| format!("<button class=hint name=q value='{0}'>{0}</button>", esc(q)))
        .collect();
    let questions = if questions.is_empty() {
        questions
    } else {
        format!("<form class=asks {way} aria-label='{field}'>{questions}</form>")
    };
    format!(
        "<aside class=helpcard aria-label='Para qué sirve esta pantalla'>{}<div><p>{}</p>{questions}<div class=foot><a href='{HERE}/{}'>Leer más</a><form method=post action='{HERE}'><input type=hidden name=volver value='{}'><button class='ghost sm' name=cerrar value='{screen}'>Entendido, ocultar</button></form></div></div></aside>",
        ui::icon("circle-help"),
        inline(&nivel::say(s.opening())),
        s.slug,
        esc(ui::safe(url))
    )
}
/// Lo que se ofrece en el asistente mientras no haya ninguna inteligencia artificial conectada.
pub fn instead() -> String {
    let connect = if ui::allowed(estreno::AI) {
        format!(
            "<p>Para poder preguntarle, primero hay que conectarlo a una inteligencia artificial.</p><p><a class='btn primary' href='{}'>Conectar el asistente</a></p>",
            estreno::AI
        )
    } else {
        "<p>Quien administra el CRM puede conectarlo.</p>".to_owned()
    };
    format!(
        "<article class=welcome><span class=spark>{}</span><h2>El asistente todavía no está conectado</h2>{connect}<p>Mientras tanto, busca aquí cómo se hace lo que necesitas.</p>{}</article>",
        ui::icon("sparkles"),
        search("")
    )
}
