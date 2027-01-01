//! La conversación con el asistente y los formularios que propone. Una propuesta nunca se aplica
//! sola: la confirma una persona.
use super::*;
use web::esc;

impl From<Refusal> for StatusCode {
    fn from(why: Refusal) -> StatusCode {
        match why {
            Refusal::Forbidden => StatusCode::FORBIDDEN,
            Refusal::Missing => StatusCode::NOT_FOUND,
            Refusal::Invalid => StatusCode::BAD_REQUEST,
            Refusal::TooLong => StatusCode::PAYLOAD_TOO_LARGE,
            Refusal::Busy => StatusCode::SERVICE_UNAVAILABLE,
            Refusal::Failed => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}
/// La pregunta de quien empieza, en la bienvenida.
const HOW: &str = "¿Cómo funciona el CRM?";
pub const SCRIPT: &str = include_str!("../chat.js");
pub fn policy(base: &str) -> HeaderValue {
    script_policy(base, SCRIPT)
}
pub fn script_policy(base: &str, script: &str) -> HeaderValue {
    use base64::Engine;
    use sha2::{Digest, Sha256};
    let hash = base64::engine::general_purpose::STANDARD.encode(Sha256::digest(script));
    HeaderValue::from_str(&format!("{base}; script-src 'sha256-{hash}'"))
        .unwrap_or_else(|_| HeaderValue::from_static("default-src 'none'"))
}
/// ¿Está ya en la ficha lo que se propone, tal cual?
fn noted(c: &Contact, a: &Answer) -> bool {
    let text = a.texto.trim();
    match a.accion {
        Offer::Task => {
            (c.tasks.iter()).any(|t| !t.cancelled && t.text == text && t.date == a.fecha)
        }
        Offer::Note => {
            let line = format!(" · Nota · {text}");
            c.history.iter().any(|h| h.contains(&line))
        }
        _ => false,
    }
}
fn proposal(cs: &[Contact], a: &Answer) -> String {
    let Some(c) = cs.iter().find(|c| c.id == a.id) else {
        return String::new();
    };
    if a.texto.trim().is_empty() {
        return String::new();
    }
    // La propuesta solo se ofrece si la persona puede hacer esa acción sobre la ficha.
    let allowed = match a.accion {
        Offer::Note => team::card(perms::A::Editar, c),
        Offer::Task => team::on(perms::M::Seguimientos, perms::A::Crear, c),
        _ => true,
    };
    if !allowed {
        return String::new();
    }
    let inner = match a.accion {
        // Ya está hecho: quien vuelve a la conversación, u otra persona, no lo apunta otra vez.
        Offer::Note | Offer::Task if noted(c, a) => {
            return format!(
                "<p class=muted>{}Ya está apuntado en la ficha de <a href='/crm/f/{}'>{}</a>.</p>",
                ui::icon("check"),
                c.id,
                esc(&c.name)
            );
        }
        Offer::Note | Offer::Task => {
            let (op, label, date) = if a.accion == Offer::Task {
                (
                    Op::Task,
                    "Programar tarea",
                    format!(
                        "<label>Fecha<input type=date required name=date value='{}'></label>",
                        esc(&a.fecha)
                    ),
                )
            } else {
                (Op::Note, "Guardar nota", String::new())
            };
            let long = if a.texto.trim().chars().count() > 1000 {
                "<p role=alert>Es demasiado largo: caben 1000 letras. Recórtalo antes de guardarlo.</p>"
            } else {
                ""
            };
            format!(
                "{}{long}<label class=wide>Texto<textarea rows=3 name=text maxlength=1000 required>\n{}</textarea></label>{date}<button>{label}</button></form>",
                web::start(c.id, op),
                esc(&a.texto)
            )
        }
        Offer::Mail => match mail::handed(c, &a.asunto, &a.texto) {
            // Sin desde dónde escribirle, lo redactado se puede copiar.
            form if form.is_empty() => format!(
                "<label class=wide>Asunto<input readonly value='{}'></label><label class=wide>Mensaje<textarea rows=6 readonly>\n{}</textarea></label><p><small>Para enviarlo desde aquí hace falta un buzón desde el que puedas escribir y que la ficha tenga correo.</small></p>",
                esc(&a.asunto),
                esc(&a.texto)
            ),
            form => form,
        },
        _ => return String::new(),
    };
    format!(
        "<article class=review><small>{}Propuesta sin confirmar</small><h2><a href='/crm/f/{}'>{}</a></h2>{inner}</article>",
        ui::icon("sparkles"),
        c.id,
        esc(&c.name)
    )
}
/// Debajo del formulario: quién recibe lo que se pregunta.
fn fine(who: Option<&str>, others: &[String]) -> String {
    let Some(who) = who else {
        return no_provider();
    };
    format!(
        "<small class=fine>Al preguntar se envían a {} tu consulta, el contexto indicado y hasta ocho intercambios.{} El historial local caduca tras 30 minutos de inactividad. Comprueba las propuestas antes de confirmar.</small>",
        esc(ia::name_of(who)),
        if others.is_empty() {
            String::new()
        } else {
            format!(
                " Si no puede contestar, se envían a {}.",
                esc(&ia::names(others))
            )
        }
    )
}
/// Sin ningún proveedor conectado, el asistente no puede contestar: se dice, y dónde se conecta.
pub fn no_provider() -> String {
    let place = "Ajustes → Inteligencia artificial";
    let place = if ui::allowed("/crm/ajustes/ia") {
        format!("<a href='/crm/ajustes/ia'>{place}</a>")
    } else {
        place.into()
    };
    format!(
        "<small class=fine>El asistente todavía no puede contestar: no hay ninguna IA conectada. Se conecta en {place}.</small>"
    )
}
fn render(
    db: &Database,
    cs: &[Contact],
    form: &Input,
    turns: &[Turn],
    error: &str,
) -> Html<String> {
    let id = form.id;
    let (title, scope, suggestion) = if let Some(c) = cs.first().filter(|_| id != 0) {
        (
            ui::back(&format!("/crm/f/{id}"), &esc(&c.name)),
            "Esta ficha y sus seis últimas actividades",
            "Prepara una respuesta al último correo",
        )
    } else {
        (
            String::new(),
            "Resumen de tus fichas, tareas y presupuestos",
            "¿Qué debería priorizar hoy?",
        )
    };
    let second = if id == 0 {
        "¿Qué presupuestos esperan respuesta?"
    } else {
        "Resume sus necesidades, datos de contacto, prioridad y qué falta por preguntar"
    };
    // El que contestará de verdad, no el principal si está en pausa. Los demás se nombran abajo.
    let who = ia::answering(ia::Use::Assistant, dashboard::control::room(db));
    let mut others = ia::candidates(ia::Use::Assistant);
    others.retain(|k| who.as_ref() != Some(k));
    // Un fallo se enseña siempre, y con el mensaje que se estaba escribiendo.
    if !estreno::assisted() && turns.is_empty() && error.is_empty() {
        return Html(web::page(&format!(
            "<div class=chat>{title}<div class=ph><div><small class=eyebrow>Inteligencia artificial</small><h1>Asistente</h1></div></div>{}</div>",
            manual::instead()
        )));
    }
    let mut s = format!(
        "<div class=chat>{title}<div class=ph><div><small class=eyebrow>Inteligencia artificial</small><h1>Asistente</h1><p class=brandline>{scope} y catálogo{}</p></div></div>",
        who.as_deref().map_or(String::new(), |k| format!(
            " · {}",
            brand::tag(ia::logo_of(k), ia::name_of(k))
        ))
    );
    if turns.is_empty() {
        s += &format!(
            "<article class=welcome><span class=spark>{}</span><h2>¿En qué te ayudo?</h2><p>Solo gestiono asuntos de este CRM. Puedo consultar tus fichas, explicarte cómo se hace algo, prepararte un Excel con tus datos y dejar listas notas, tareas o correos. Tú confirmas cada cambio.</p><form class=ask method=post action='/crm/chat'><input type=hidden name=id value={id}><button class=hint name=q value='{suggestion}'>{suggestion} ↗</button><button class=hint name=q value='{second}'>{second} ↗</button><button class=hint name=q value='{HOW}'>{HOW} ↗</button></form></article>",
            ui::icon("sparkles")
        )
    }
    for (i, t) in turns.iter().enumerate() {
        if i + 1 == turns.len() {
            s += "<div id=ultimo>";
        }
        s += &format!(
            "<div class=bubble><small>Tú</small>{}</div><div class='bubble reply'><small>Asistente</small>{}</div>",
            esc(&t.pregunta),
            esc(&t.asistente.respuesta).replace('\n', "<br>")
        );
        // Los archivos pedidos antes siguen a mano; el último lleva su tarjeta entera.
        if i + 1 < turns.len() && t.asistente.tipo == Topic::Export && !t.asistente.query.is_empty()
        {
            s += &format!(
                "<p><a class='btn sm' href='{}/exportar?{}'>{}Volver a este archivo</a></p>",
                import::wizard::BASE,
                esc(&t.asistente.query),
                ui::icon("file-down")
            )
        }
    }
    if turns.is_empty() {
        s += "<div id=ultimo>";
    }
    if let Some(t) = turns.last() {
        s += &if t.asistente.tipo == Topic::Team {
            if t.asistente.id == 0 {
                String::new()
            } else {
                people::assistant::card(t.asistente.id, "/crm/chat")
            }
        } else if t.asistente.query.is_empty() {
            proposal(cs, &t.asistente)
        } else {
            import::export::card(db, &t.asistente.query)
        }
    }
    s += &format!(
        "<p role=status>{error}</p><form class=ask method=post action='/crm/chat'><input type=hidden name=id value={id}><label class=wide><span class=sr>Mensaje</span><textarea name=q rows=2 required maxlength=2000 placeholder='Escribe tu pregunta…'>{}</textarea></label><button aria-label='Preguntar' title='Preguntar'>{}</button></form>{}",
        esc(&form.q),
        ui::icon("send"),
        fine(who.as_deref(), &others)
    );
    if !turns.is_empty() {
        s += &format!(
            "<form method=post action='/crm/chat'><input type=hidden name=id value={id}><button class='ghost sm' name=clear value=yes>{}Borrar conversación</button></form>",
            ui::icon("trash-2")
        )
    }
    Html(web::page(
        &(s + "</div></div><script>" + SCRIPT + "</script>"),
    ))
}
pub async fn page(
    State(db): State<Db>,
    Query(form): Query<Input>,
) -> Result<Html<String>, StatusCode> {
    let cs = contacts(&db, form.id)?;
    Ok(render(
        &db,
        &cs,
        &Input {
            id: form.id,
            ..Default::default()
        },
        &history(&cs, form.id, false, None)?,
        "",
    ))
}
pub async fn submit(State(db): State<Db>, Form(form): Form<Input>) -> Result<Response, StatusCode> {
    let (cs, turns, why) = match converse(&db, &form).await? {
        Outcome::Done => {
            return Ok(Redirect::to(&format!("/crm/chat?id={}#ultimo", form.id)).into_response());
        }
        Outcome::Team => return Ok(Redirect::to("/crm/chat#ultimo").into_response()),
        Outcome::Stopped(cs, turns, why) => (cs, turns, why),
    };
    let error = match why {
        Why::Waiting => {
            "Hay una consulta en curso. Espera unos segundos y vuelve a intentarlo.".to_owned()
        }
        Why::Provider(e) => format!("{} Tu mensaje sigue aquí para reintentarlo.", esc(&e)),
    };
    Ok(render(&db, &cs, &form, &turns, &error).into_response())
}
pub fn bot_proposal(c: Contact, job: bots::Job, v: &serde_json::Value) -> String {
    use bots::Job;
    let mut a: Answer = serde_json::from_value(v.clone()).unwrap_or_default();
    a.accion = match job {
        Job::Note => Offer::Note,
        Job::Task => Offer::Task,
        Job::Mail => Offer::Mail,
        // El informe no propone nada y el presupuesto tiene su propio formulario.
        Job::Report | Job::Quote | Job::Other(_) => Offer::Nothing,
    };
    proposal(&[c], &a)
}
