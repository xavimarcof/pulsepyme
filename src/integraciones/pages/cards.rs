//! Tarjetas de los proveedores de correo y de inteligencia artificial.
use super::*;
use apps::Vendor;

fn accounts(list: &[&Account], manage: bool) -> String {
    if list.is_empty() {
        return String::new();
    }
    let rows: String = list
        .iter()
        .map(|a| {
            let (tone, text) = mail::sync::status(a);
            let tone = if health(a) == State::Error { "danger" } else { tone };
            let extra = if !provider_ready(a) {
                "El servicio que atiende este correo no está en marcha: no llegan ni salen mensajes. Avisa a quien administra el servidor."
            } else if !a.assigned() {
                "Falta decidir quién la usa."
            } else {
                ""
            };
            format!(
                "<li><i class='mdot {tone}'></i><div><b>{}</b><small>{}</small>{}</div>{}</li>",
                esc(&a.address),
                esc(&text),
                if extra.is_empty() {
                    String::new()
                } else {
                    format!("<small class=warn>{extra}</small>")
                },
                if manage {
                    format!(
                        "<span class=iacts>{}<a class='btn ghost sm' href='/crm/ajustes/correo/cuenta/{id}'>Configurar</a><form method=post action='{PAGE}'><input type=hidden name=op value={TEST}><input type=hidden name=c value={id}><button class='ghost sm' data-busy='Probando…'>Probar conexión</button></form><a class='btn ghost sm' href='/crm/ajustes/correo/retirar/{id}'>Desconectar</a></span>",
                        mail::setup::reconnect(a).map_or(String::new(), |u| format!(
                            "<a class='btn ghost sm' href='{u}'>Volver a conectar</a>"
                        )),
                        id = a.id
                    )
                } else {
                    String::new()
                }
            )
        })
        .collect();
    format!("<ul class=iaccts>{rows}</ul>")
}
/// Google y Microsoft piden además una aplicación propia de esta instalación.
fn app_link(key: &str) -> String {
    match key {
        "gmail" => link(&Vendor::Google.url(), "Aplicación de Google"),
        "outlook" => link(&Vendor::Microsoft.url(), "Aplicación de Microsoft"),
        _ => String::new(),
    }
}
pub(super) fn mail_cards() -> Vec<Card> {
    let manage = mail::connect::may();
    let all = mail::store().accounts();
    let live: Vec<&Account> = all.iter().filter(|a| a.active()).collect();
    let of = |marks: &[&str]| -> Vec<&Account> {
        live.iter()
            .copied()
            .filter(|a| marks.contains(&a.mark()))
            .collect()
    };
    let ready = mail::connect::ready();
    let mut out = vec![];
    let known: Vec<&str> = vec![
        "gmail",
        "workspace",
        "outlook",
        "microsoft365",
        "hostinger",
        "icloud",
        "yahoo",
        "zoho",
    ];
    for (marks, logo, name, text, key) in [
        (
            &["gmail", "workspace"][..],
            "gmail",
            "Gmail y Google Workspace",
            "Con una contraseña de aplicación o con el botón de Google.",
            "gmail",
        ),
        (
            &["outlook", "microsoft365"][..],
            "outlook",
            "Outlook y Microsoft 365",
            "Con el botón de Microsoft, sin contraseña en el CRM.",
            "outlook",
        ),
        (
            &["hostinger"][..],
            "hostinger",
            "Hostinger",
            "Buzones de tu dominio en Hostinger.",
            "hostinger",
        ),
        (
            &["icloud"][..],
            "icloud",
            "Apple iCloud",
            "Con una contraseña de app de tu cuenta de Apple.",
            "icloud",
        ),
        (
            &["yahoo"][..],
            "yahoo",
            "Yahoo Mail",
            "Con una contraseña de aplicación.",
            "yahoo",
        ),
        (
            &["zoho"][..],
            "zoho",
            "Zoho Mail",
            "Con una contraseña de aplicación o la del buzón.",
            "zoho",
        ),
    ] {
        let list = of(marks);
        let state = worst(list.iter().map(|a| health(a)));
        let available = ready || (key == "gmail" && mail::provider::available(Operator::Gmail));
        let body = accounts(&list, manage)
            + if available || !list.is_empty() {
                ""
            } else {
                "<p class=mhint>El servicio que atiende esta conexión no está activado en esta instalación.</p>"
            };
        out.push(Card {
            logo: brand::logo(logo, 36),
            name: name.into(),
            text: text.into(),
            state,
            body,
            acts: if manage && available {
                link(
                    &format!("/crm/ajustes/correo/conectar?paso=2&p={key}"),
                    if list.is_empty() {
                        "Conectar"
                    } else {
                        "Conectar otra cuenta"
                    },
                ) + &app_link(key)
            } else {
                String::new()
            },
            id: String::new(),
        });
    }
    let rest: Vec<&Account> = live
        .iter()
        .copied()
        .filter(|a| !known.contains(&a.mark()))
        .collect();
    out.push(Card {
        logo: brand::logo("imap", 36),
        name: "Otro proveedor".into(),
        text: "Cualquier buzón con IMAP o POP3 y SMTP: IONOS, OVH, Arsys, tu propio servidor…"
            .into(),
        state: worst(rest.iter().map(|a| health(a))),
        body: accounts(&rest, manage),
        acts: if manage && ready {
            link("/crm/ajustes/correo/conectar?paso=2&p=otro", "Conectar")
        } else {
            String::new()
        },
        id: String::new(),
    });
    out.push(Card {
        logo: brand::logo("proton", 36),
        name: "Proton Mail".into(),
        text: "Proton cifra el correo de extremo a extremo y solo lo entrega a través de Proton Mail Bridge, un programa que funciona en tu ordenador (<a class=und href='https://proton.me/mail/bridge' target=_blank rel='noopener noreferrer'>proton.me</a>).".into(),
        state: State::Off,
        body: "<p class=mhint>El CRM está en un servidor y no puede conectarse a un programa de tu ordenador: hoy no es posible usarlo.</p>".into(),
        acts: String::new(),
        id: String::new(),
    });
    out
}
/// Por qué no se le pregunta por ahora.
fn paused(p: &ia::Pause) -> String {
    format!(
        "<p class='mhint bad'>No se le pregunta: {}</p>",
        p.explain()
    )
}
pub(super) fn ai_cards() -> Vec<Card> {
    let edit = team::can(M::Agentes, A::Configurar) && !team::preview();
    let mut out = vec![];
    for p in ia::CATALOG.iter() {
        let Some(s) = ia::state(&p.clave) else {
            continue;
        };
        let pause = ia::pause(&p.clave);
        let state = if pause.is_some() {
            State::Paused
        } else {
            ai_health(&s.0, &s.2)
        };
        out.push(Card {
            logo: brand::logo(&p.logo, 36),
            name: esc(&p.nombre),
            text: if s.2.is_empty() {
                "Falta elegir el modelo.".into()
            } else {
                format!("Modelo: {}", esc(&s.2))
            },
            state,
            body: if let Some(p) = pause {
                paused(&p)
            } else {
                format!(
                    "<p class='mhint{}'>{}</p>",
                    if state == State::Error { " bad" } else { "" },
                    esc(&ia::status(&p.clave))
                )
            },
            acts: if edit {
                link(&format!("/crm/ajustes/ia#ia-{}", p.clave), "Configurar")
                    + &ia::tools(&p.clave)
            } else {
                String::new()
            },
            id: format!("ia-{}", p.clave),
        });
    }
    let mut logos: Vec<&str> = vec![];
    for p in ia::CATALOG.iter() {
        if !logos.contains(&p.logo.as_str()) {
            logos.push(&p.logo)
        }
    }
    let logos: String = logos.iter().map(|l| brand::logo(l, 22)).collect();
    out.push(Card {
        logo: ui::icon("sparkles").into(),
        name: if ia::ready() {
            "Añadir otra IA".into()
        } else {
            "Conectar la IA".into()
        },
        text: "Paso a paso, con un proveedor de internet o con un programa de tu ordenador.".into(),
        state: State::Off,
        body: format!("<p class=ailogos>{logos}</p>"),
        acts: if edit {
            link("/crm/ajustes/ia/conectar", "Conectar")
        } else {
            String::new()
        },
        id: "ia-conectar".into(),
    });
    out
}
