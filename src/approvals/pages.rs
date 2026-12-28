//! Las propuestas por revisar: la lista general y las tarjetas de cada ficha.
use super::*;
use web::{esc, start};

impl Priority {
    fn badge(self) -> String {
        let tone = match self {
            Priority::High => "danger",
            Priority::Medium | Priority::Other(_) => "warn",
            Priority::Low => "",
        };
        ui::badge(tone, &format!("Prioridad {}", esc(self.text())))
    }
}
pub async fn center(State(db): State<Db>) -> Result<Html<String>, StatusCode> {
    let cs = directory::proposed(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let mut rows: Vec<_> = cs
        .iter()
        .flat_map(|c| {
            c.proposals
                .iter()
                .filter(move |p| p.visible(c))
                .map(move |p| (c, p))
        })
        .collect();
    rows.sort_by_key(|(_, p)| p.priority.rank());
    let mut html = ui::header(
        "Principal",
        "Por revisar",
        "Propuestas de los correos comerciales. Primero aparecen las de prioridad alta.",
        "",
    );
    if rows.is_empty() {
        html += &format!(
            "<article>{}</article>",
            ui::empty(
                "circle-check",
                "Todo al día",
                "Aquí aparecerán las propuestas de los próximos correos comerciales.",
                ""
            )
        )
    }
    for (c, p) in rows {
        html += &format!(
            "<article class=review><div class=cardhead><small>{}Propuesta de IA · {}</small>{}</div><h2>{}</h2><p>{}</p><a class=btn href='/crm/f/{}#ia-{}'>Revisar propuesta →</a></article>",
            ui::icon("sparkles"),
            ui::moment(&p.received),
            p.priority.badge(),
            esc(&c.name),
            esc(&p.summary),
            c.id,
            p.number
        )
    }
    Ok(Html(web::page(&html)))
}
/// La respuesta que propone, para leerla aquí y, si la persona puede, terminarla en el redactor.
fn reply(c: &Contact, p: &Proposal) -> String {
    let write = if mail::writes_to(c) {
        format!(
            "<a class='btn primary' href='/crm/buzon/redactar?ct={}&propuesta={}'>{}Revisar y enviar</a>",
            c.id,
            p.number,
            ui::icon("mail")
        )
    } else {
        String::new()
    };
    format!(
        "<details open><summary>Respuesta propuesta</summary><p><b>{}</b></p><p class=tltext>{}</p>{write}</details>",
        esc(&p.subject),
        esc(&p.reply)
    )
}
pub fn cards(c: &Contact) -> String {
    let mut html = String::new();
    let may = may(c);
    for p in c.proposals.iter().rev().filter(|p| p.visible(c)) {
        let form = |op| {
            format!(
                "{}<input type=hidden name=index value={}>",
                start(c.id, op),
                p.number
            )
        };
        html += &format!(
            "<article class=review id=ia-{}><div class=cardhead><small>{}Propuesta de IA · {}</small>{}</div><h2>Consulta comercial</h2><p>{}</p>",
            p.number,
            ui::icon("sparkles"),
            ui::moment(&p.received),
            p.priority.badge(),
            esc(&p.summary)
        );
        if !p.missing.is_empty() {
            html += &format!("<p><b>Por aclarar</b> · {}</p>", esc(&p.missing))
        }
        if !may {
            html += "</article>";
            continue;
        }
        if p.has_data() {
            html += "<details><summary>Revisar datos del contacto</summary><small>Deja vacío cualquier campo que quieras omitir.</small>";
            html += &form(Op::AiData);
            for (label, k, v) in [
                ("Nombre", "name", &p.name),
                ("Empresa", "company", &p.company),
                ("Teléfono", "phone", &p.phone),
            ] {
                if !v.is_empty() {
                    html += &format!(
                        "<label class=wide>{label}<input name={k} value='{}'></label>",
                        esc(v)
                    )
                }
            }
            html += "<button>Confirmar datos</button></form></details>";
        }
        if !p.task.is_empty() {
            let due = p.due();
            html += &format!(
                "<details><summary>Programar seguimiento</summary>{}<label class=wide>Acción<textarea required name=text rows=2 maxlength=220>{}</textarea></label><label>Fecha<input type=date name=date required value='{due}'></label><button>Programar</button></form></details>",
                form(Op::AiTask),
                esc(&p.task)
            );
        }
        if !p.reply.is_empty() {
            html += &reply(c, p)
        }
        html += &format!(
            "{}<button class=discard>Descartar lo pendiente</button></form></article>",
            form(Op::AiDiscard)
        );
    }
    html
}
