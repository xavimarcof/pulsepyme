//! La pantalla de integraciones: las tarjetas por categoría y la prueba de una conexión. Las
//! tarjetas del correo y de la IA, y la vuelta de los proveedores, van en los módulos.
use super::*;
use std::sync::LazyLock;
use web::esc;

mod app;
mod cards;
mod oauth;
pub use app::{app, save_app};
use cards::{ai_cards, mail_cards};
pub(crate) use oauth::{Trip, leave_with, returned};
pub use oauth::{callback, finish, leave};

pub static CSS: LazyLock<String> = LazyLock::new(|| ui::minify(include_str!("integraciones.css")));

impl State {
    fn badge(self) -> String {
        let (tone, label) = match self {
            State::Ok => ("ok dot", "Conectado"),
            State::Attention => ("warn dot", "Requiere atención"),
            State::Error => ("danger dot", "Error de conexión"),
            State::Paused => ("warn dot", "En pausa"),
            State::Off => ("dot", "Sin conectar"),
            State::Soon => ("", "Próximamente"),
        };
        ui::badge(tone, label)
    }
}
struct Card {
    logo: String,
    name: String,
    text: String,
    state: State,
    /// Detalle ya preparado: cuentas, última sincronización, errores.
    body: String,
    acts: String,
    /// Ancla de la tarjeta, para volver a ella después de una acción.
    id: String,
}
impl Card {
    fn html(&self) -> String {
        format!(
            "<article class='card icard{1}'{0}><header>{2}<div><h3>{3}</h3>{4}</div></header><p>{5}</p>{6}{7}</article>",
            if self.id.is_empty() {
                String::new()
            } else {
                format!(" id='{}'", self.id)
            },
            if self.state == State::Soon {
                " soon"
            } else {
                ""
            },
            self.logo,
            self.name,
            self.state.badge(),
            self.text,
            self.body,
            if self.acts.is_empty() {
                String::new()
            } else {
                format!("<div class=iacts>{}</div>", self.acts)
            }
        )
    }
}
fn soon(logo: &str, name: &str, text: &str) -> Card {
    Card {
        logo: brand::logo(logo, 36),
        name: name.into(),
        text: text.into(),
        state: State::Soon,
        body: String::new(),
        acts: String::new(),
        id: String::new(),
    }
}
fn link(href: &str, label: &str) -> String {
    format!("<a class='btn sm' href='{href}'>{label}</a>")
}
fn section(id: &str, title: &str, hint: &str, cards: &[Card]) -> String {
    if cards.is_empty() {
        return String::new();
    }
    format!(
        "<section class=igroup id={id}><h2>{title}</h2><p>{hint}</p><div class=igrid>{}</div></section>",
        cards.iter().map(Card::html).collect::<String>()
    )
}
pub async fn page(
    axum::extract::State(db): axum::extract::State<Db>,
    axum::Extension(access): axum::Extension<Arc<auth::Access>>,
    axum::Extension(hub): axum::Extension<Arc<bots::Hub>>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Result<Html<String>, StatusCode> {
    let mails = team::can(M::CorreoCuentas, A::Ver) || team::can(M::Buzon, A::Configurar);
    if mails && !team::preview() {
        mail::setup::discover().await;
    }
    let mut body = String::new();
    let mut index = String::new();
    let mut add = |id: &str, title: &str, hint: &str, cards: Vec<Card>| {
        let html = section(id, title, hint, &cards);
        if !html.is_empty() {
            index += &format!("<a class=chip href='#{id}'>{title}</a>");
            body += &html;
        }
    };
    if mails {
        add(
            "correo",
            "Correo electrónico",
            "Buzones que se leen y desde los que se escribe en el CRM.",
            mail_cards(),
        );
    }
    if team::can(M::Agentes, A::Ver) {
        add(
            "ia",
            "Inteligencia artificial",
            "Proveedores para el asistente, los agentes y el correo.",
            ai_cards(),
        );
    }
    let mut days = vec![];
    if ui::allowed(calendario::HERE) {
        let on = calendario::on();
        days.push(Card {
            logo: format!(
                "<span class='logo neutral' style='--s:36px'>{}</span>",
                ui::icon("calendar-days")
            ),
            name: "Tu agenda en tu calendario".into(),
            text: "Lo que tienes en la agenda del CRM, solo para mirarlo, en el calendario del iPhone y del Mac, en Outlook o en el que uses. Cada persona añade la suya."
                .into(),
            state: if on { State::Ok } else { State::Off },
            body: String::new(),
            acts: link(calendario::HERE, if on { "Ver" } else { "Configurar" }),
            id: String::new(),
        });
        let going = calendario::google::going(&db).await;
        days.push(Card {
            logo: brand::logo("google-calendar", 36),
            name: "Google Calendar, en los dos sentidos".into(),
            text: "Lo que apuntas en el CRM sale en tu Google Calendar, y lo que cambias allí se cambia aquí. Cada persona conecta el suyo."
                .into(),
            state: match going {
                Some(true) => State::Ok,
                Some(false) => State::Attention,
                None => State::Off,
            },
            body: String::new(),
            acts: link(
                &format!("{}#google", calendario::HERE),
                if going.is_some() { "Ver" } else { "Configurar" },
            ),
            id: String::new(),
        })
    }
    days.push(soon(
        "microsoft-calendar",
        "Citas del calendario de Microsoft",
        "Ver y crear citas de tu calendario de Outlook desde el CRM.",
    ));
    add(
        "calendarios",
        "Calendarios",
        "La agenda del CRM en el calendario que ya usas. Con Google Calendar va en los dos sentidos.",
        days,
    );
    let mut talk = vec![];
    if ui::allowed(formulario::HERE) {
        let on = formulario::on(&db);
        talk.push(Card {
            logo: format!(
                "<span class='logo neutral' style='--s:36px'>{}</span>",
                ui::icon("message-square")
            ),
            name: "Formulario de tu web".into(),
            text: "Quien te escriba desde tu web entra como contacto nuevo, con un seguimiento para contestarle."
                .into(),
            state: if on { State::Ok } else { State::Off },
            body: String::new(),
            acts: link(formulario::HERE, if on { "Ver" } else { "Configurar" }),
            id: "web".into(),
        })
    }
    if ui::allowed("/crm/ajustes/iphone") {
        talk.push(Card {
            logo: format!(
                "<span class='logo neutral' style='--s:36px'>{}</span>",
                ui::icon("smartphone")
            ),
            name: "App y avisos del móvil".into(),
            text: "El CRM en el móvil y en el ordenador, con avisos que no llevan datos. Cada persona activa los suyos."
                .into(),
            state: if env::var_os("CRM_PUSH_PUBLIC").is_some() {
                State::Ok
            } else {
                State::Off
            },
            body: String::new(),
            acts: link("/crm/ajustes/iphone", "Configurar"),
            id: String::new(),
        });
    }
    if ui::allowed(whatsapp::SETUP) {
        let going = whatsapp::going(&db);
        talk.push(Card {
            logo: brand::logo("whatsapp", 36),
            name: "WhatsApp de la empresa".into(),
            text: "Los clientes escriben a vuestro número y se les contesta desde el CRM, cada conversación en su ficha. Con la conexión oficial de Meta."
                .into(),
            state: match going {
                Some(true) => State::Ok,
                Some(false) => State::Attention,
                None => State::Off,
            },
            body: match going {
                Some(_) => format!("<p class=mhint>{}</p>", esc(&whatsapp::state_line())),
                None => String::new(),
            },
            acts: link(
                whatsapp::SETUP,
                if going.is_some() { "Ver" } else { "Configurar" },
            ),
            id: "whatsapp".into(),
        })
    }
    add(
        "comunicacion",
        "Comunicación",
        "Canales para hablar con clientes y con tu equipo.",
        talk,
    );
    add(
        "facturacion",
        "Facturación",
        "Las facturas se registran dentro del CRM.",
        vec![Card {
            logo: format!(
                "<span class='logo neutral' style='--s:36px'>{}</span>",
                ui::icon("receipt-euro")
            ),
            ..soon(
                "",
                "Programas de facturación",
                "Intercambio de facturas con tu programa de facturación. Hoy puedes hacerlo con archivos Excel o CSV en «Importar y exportar».",
            )
        }],
    );
    let mut auto = vec![];
    if ui::allowed("/crm/ajustes/mcp") {
        let n = mcp::count(&access);
        auto.push(Card {
            logo: brand::logo("mcp", 36),
            name: nivel::say("Integraciones MCP"),
            text: "Para que Claude, Codex u otra aplicación consulte el CRM y trabaje con él, cada una con su clave y sus permisos.".into(),
            state: if n > 0 { State::Ok } else { State::Off },
            body: match n {
                0 => String::new(),
                1 => "<p class=mhint>1 conexión activa</p>".into(),
                n => format!("<p class=mhint>{n} conexiones activas</p>"),
            },
            acts: link("/crm/ajustes/mcp", "Configurar"),
            id: String::new(),
        });
    }
    if team::can(M::Agentes, A::Ver) {
        let n = hub.hooks();
        auto.push(Card {
            logo: format!("<span class='logo neutral' style='--s:36px'>{}</span>", ui::icon("zap")),
            name: "Agentes a la llamada de otra aplicación".into(),
            text: nivel::say("Una aplicación de tu red privada pone en marcha un agente llamando a su dirección, con su clave (webhook)."),
            state: if n > 0 { State::Ok } else { State::Off },
            body: if n > 0 { format!("<p class=mhint>{n} en uso</p>") } else { String::new() },
            acts: link("/crm/agentes", "Configurar"),
            id: String::new(),
        });
    }
    if ui::allowed(avisar::HERE) {
        let health = avisar::health(&db);
        auto.push(Card {
            logo: ["n8n", "make", "zapier"].map(|key| brand::logo(key, 36)).concat(),
            name: "n8n, Make, Zapier y otros".into(),
            text: "Se les avisa cuando entra un contacto, se acepta un presupuesto o se cobra una factura, y ellos hacen el resto."
                .into(),
            state: match health {
                Some(true) => State::Ok,
                Some(false) => State::Attention,
                None => State::Off,
            },
            body: String::new(),
            acts: link(avisar::HERE, if health.is_some() { "Ver" } else { "Configurar" }),
            id: String::new(),
        })
    }
    add(
        "automatizaciones",
        &nivel::say("Automatizaciones y API"),
        "Otras aplicaciones que trabajan con los datos del CRM.",
        auto,
    );
    let notice = q.get("aviso").map_or(String::new(), |t| {
        format!(
            "<p class='mnote {}' role=status>{}</p>",
            if q.contains_key("mal") { "warn" } else { "ok" },
            esc(t)
        )
    });
    Ok(Html(web::settings_page(&format!(
        "<style>{}{}</style>{}{notice}<nav class=inav aria-label='Categorías'>{index}</nav>{body}<script>{SCRIPT}</script>",
        ui::MAIL.as_str(),
        CSS.as_str(),
        ui::header(
            "Ajustes",
            "Integraciones",
            "Conecta las herramientas de tu empresa. No hace falta entrar en el servidor.",
            ""
        ),
    ))))
}
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
/// «Probar conexión» de una cuenta ya conectada. No envía ni cambia nada.
pub async fn act(
    headers: HeaderMap,
    Form(f): Form<std::collections::HashMap<String, String>>,
) -> Result<Response, StatusCode> {
    if !mail::connect::may() {
        return Err(StatusCode::FORBIDDEN);
    }
    let id = f.get("c").and_then(|v| v.parse().ok()).unwrap_or(0);
    let a = mail::store()
        .account(id)
        .filter(Account::active)
        .ok_or(StatusCode::NOT_FOUND)?;
    if f.get("op").map(String::as_str) != Some(TEST) {
        return Err(StatusCode::BAD_REQUEST);
    }
    if a.provider == Operator::Imap {
        // El operario de buzones detalla cada paso: se enseña entero.
        let s = mail::connect::session(&headers).ok_or(StatusCode::FORBIDDEN)?;
        let r = mail::provider::setup(
            json!({"op": "test", "session": s, "account": a.address}),
            60,
        )
        .await;
        return Ok(match r {
            Ok(v) => {
                let list = v["checks"].as_array().cloned().unwrap_or_default();
                Html(web::settings_page(&format!(
                    "<style>{}{}</style><div class=wiz>{}<article class=card><div class=wwho>{}<b>{}</b></div>{}<div class=wacts><a class=btn href='{PAGE}'>Volver</a><a class=btn href='/crm/ajustes/correo/conectar?cuenta={}'>Cambiar los datos de conexión</a></div></article></div>",
                    ui::MAIL.as_str(),
                    CSS.as_str(),
                    ui::header("Integraciones", "Resultado de la comprobación", "No se ha enviado ni modificado ningún correo.", ""),
                    brand::logo(a.mark(), 28),
                    esc(&a.address),
                    mail::connect::checks(&list),
                    a.id
                )))
                .into_response()
            }
            Err(e) => {
                Redirect::to(&format!("{PAGE}?mal=1&aviso={}", enc(e.text()))).into_response()
            }
        });
    }
    Ok(match mail::provider::ping(&a).await {
        Ok(()) => Redirect::to(&format!(
            "{PAGE}?aviso={}",
            enc(&format!("{} responde correctamente", a.address))
        )),
        Err(e) => Redirect::to(&format!(
            "{PAGE}?mal=1&aviso={}",
            enc(&format!("{}: {}", a.address, e.text()))
        )),
    }
    .into_response())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn proximamente_no_tiene_botones() {
        let h = soon("make", "Make", "x").html();
        assert!(h.contains("Próximamente") && !h.contains("<button") && !h.contains("href="));
    }
}
