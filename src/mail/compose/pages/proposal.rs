//! La pantalla con la que se manda un presupuesto, y cómo le ha ido a su correo, para verlo en el presupuesto y en
//! la ficha.
use super::*;
use crate::mail::store::Return;
use carried::{Trip, last};

/// La página de un presupuesto.
fn sheet(card: u64, index: usize) -> String {
    format!("/crm/p/{card}/{index}")
}
/// Lo mismo que `wrap`, con la vuelta al presupuesto en vez de a la bandeja.
pub(super) fn framed(o: &Out, title: &str, body: &str) -> Html<String> {
    match o.quote.as_ref().zip(o.contact) {
        Some((k, card)) => dressed(title, &ui::back(&sheet(card, k.index), &k.number), body),
        None => wrap(title, body),
    }
}
/// Por qué no se puede abrir la pantalla, con lo que falta. Nada si se puede, o si no es suyo: eso se dice con su
/// código, como en el resto.
pub(super) fn shut(db: &Database, me: &Me, q: &Open) -> Option<Html<String>> {
    let index = q.presupuesto?;
    let c = contacts::find_on(db, q.ct, M::Presupuestos, A::Aprobar).ok()?;
    let quote = c.quotes.get(index)?;
    let back = ui::back(&sheet(c.id, index), &quote.number);
    let title = format!("Enviar {}", esc(&quote.number));
    if let Some(text) = carried::closed(quote) {
        let text = format!("<p class=mnote>{}.</p>", esc(&text));
        return Some(dressed(&title, &back, &text));
    }
    let what = carried::lacking(&me.senders)?;
    let to = sheet(c.id, index);
    let body = ui::empty(
        "mail",
        what,
        how(),
        &format!(
            "<div class=acts>{}<a class=btn href='{to}#otro'>Enviarlo con otro programa de correo</a></div>",
            connect_button()
        ),
    );
    Some(dressed(&title, &back, &body))
}
/// Qué hacer si no hay ninguna cuenta que valga.
fn how() -> &'static str {
    if connect::may() {
        "Conecta una cuenta para mandar el presupuesto desde aquí."
    } else {
        "Pide a quien administra el CRM que conecte la tuya o te deje usar una compartida."
    }
}
fn connect_button() -> &'static str {
    if connect::may() {
        "<a class='btn primary' href='/crm/ajustes/correo/conectar'>Conectar un buzón</a>"
    } else {
        ""
    }
}
/// En el presupuesto y en la ficha, en lugar del botón que no serviría.
/// Con `mark`, además, el camino de quien lo manda por su cuenta: marcarlo, para que el PDF deje de ser un borrador.
pub fn missing(what: &str, mark: bool) -> String {
    let (more, link) = if mark {
        (
            "<p>¿Lo mandas tú por otro lado? Márcalo antes como enviado: hasta entonces, el PDF lleva la palabra «Borrador».</p>",
            "<a class=btn href='#otro'>Marcarlo como enviado</a>",
        )
    } else {
        ("", "")
    };
    let acts = format!("{}{link}", connect_button());
    format!(
        "<div class=note>{}<div><p><b>{what}</b> {}</p>{more}{}</div></div>",
        ui::icon("mail"),
        how(),
        if acts.is_empty() {
            acts
        } else {
            format!("<div class=acts>{acts}</div>")
        }
    )
}
/// Lo que ya va escrito: los párrafos y la firma. Sin firma, quién escribe y su empresa.
pub(super) fn written(letter: &[String], signature: &str, login: &str) -> String {
    let mut s: String = letter
        .iter()
        .map(|p| format!("<p>{}</p>", esc(p)))
        .collect();
    // Hay firmas que ya se despiden.
    let bye = clean::html_text(signature)
        .to_lowercase()
        .contains("saludo");
    if !bye {
        s += "<p>Un saludo,</p>"
    }
    if signature.trim().is_empty() {
        s + &format!(
            "<p>{}<br>{}</p>",
            esc(&org::name_of(login)),
            esc(&dashboard::control::brand())
        )
    } else {
        s + signature
    }
}
/// Encima del correo: qué va a pasar con el presupuesto al enviarlo.
pub(super) fn intro(db: &Database, o: &Out) -> String {
    let Some((k, card)) = o.quote.as_ref().zip(o.contact) else {
        return String::new();
    };
    let Ok(c) = web::find(db, card) else {
        return String::new();
    };
    let Some(q) = c.quotes.get(k.index).filter(|q| q.number == k.number) else {
        return String::new();
    };
    let n = esc(&q.number);
    let text = if q.status == QuoteStatus::Draft {
        format!(
            "El PDF ya va adjunto. Al enviarlo, {n} queda marcado como «Enviado» y no se puede cambiar. También se agenda revisar la respuesta en {}, o al caducar si es antes.",
            count(q.review_days as usize, "día")
        )
    } else {
        let before = last(card, &[&q.number]).pop().flatten();
        let before = before.map_or("", |t| match t.o.state {
            OutState::Scheduled | OutState::Sending => {
                " Ahora mismo está saliendo otro correo con él."
            }
            _ => "",
        });
        format!(
            "{n} ya está marcado como «Enviado». Volver a enviarlo no cambia su estado ni crea otro seguimiento.{before}"
        )
    };
    format!("<p class=mhint>{}{text}</p>", ui::icon("file-text"))
}
/// El PDF del presupuesto, el primero de los adjuntos. No se puede quitar, y todavía no está hecho: se enseña
/// cómo va a quedar.
pub(super) fn attached(o: &Out) -> String {
    o.quote
        .as_ref()
        .zip(o.contact)
        .map_or(String::new(), |(k, card)| {
            format!(
                "<li><a href='/crm/pdf/{card}/{}?ver=1' target=_blank rel=noopener>{}<span>{}</span><small>Ver el PDF ↗</small></a></li>",
                k.index,
                ui::icon("file-text"),
                esc(&carried::file_name(&k.number))
            )
        })
}

// ── Cómo le ha ido ──

/// Lo que se cuenta del último correo con un presupuesto.
struct Story {
    tone: &'static str,
    badge: String,
    text: String,
    /// Qué hacer: en la ficha no, que ya lo dice su aviso.
    more: &'static str,
    /// El enlace para arreglarlo o para verlo.
    fix: String,
}
/// Quien lo escribió lo ve todo. De uno ajeno solo se dice que no ha llegado, y solo si salía de un buzón
/// compartido: un buzón personal es de su titular.
fn tell(me: &Me, t: &Trip, number: &str) -> Option<Story> {
    if t.o.author == me.login {
        return own(me, t);
    }
    let shared = store().account(t.o.account).is_some_and(|a| !a.personal);
    let knows = team::shows(perms::Field::Notas) || may_write();
    if !shared || !knows {
        return None;
    }
    let who = esc(&org::name_of(&t.o.author));
    let bad = |label: &str, text: String| {
        Some(Story {
            tone: "bad",
            badge: ui::badge("danger", label),
            text,
            more: "",
            fix: String::new(),
        })
    };
    let returns = t.copy.as_ref().map_or(&[][..], |m| &m.returns);
    if returns.iter().any(Return::open) {
        return bad(
            "Rebotado",
            format!("El correo de {who} con {number} no ha llegado a su destino."),
        );
    }
    if stopped(t.o.state) {
        return bad(
            "No enviado",
            format!("El correo de {who} con {number} no ha salido."),
        );
    }
    None
}
fn stopped(s: OutState) -> bool {
    s.editable() || s == OutState::Unsure
}
fn own(me: &Me, t: &Trip) -> Option<Story> {
    let o = &t.o;
    let to = esc(&show_people(o));
    let link = |href: String, label: &str| format!("<a href='{href}'>{label}</a>");
    let see = || link(format!("/crm/buzon/salida#s{}", o.id), "Verlo");
    let edit = |label| link(format!("/crm/buzon/redactar?b={}", o.id), label);
    let one = |tone, (badge, label), text: String, fix| {
        Some(Story {
            tone,
            badge: ui::badge(badge, label),
            text,
            more: "",
            fix,
        })
    };
    match o.state {
        OutState::Scheduled | OutState::Sending => one(
            "",
            ("info", "Saliendo"),
            format!("El correo para {to} está a punto de salir."),
            see(),
        ),
        OutState::Unsure => one(
            "warn",
            ("warn", "Por comprobar"),
            format!("No sabemos si el correo para {to} llegó a salir."),
            link(
                format!("/crm/buzon/salida#s{}", o.id),
                "Comprobarlo antes de repetirlo",
            ),
        ),
        s if s.editable() => {
            let why = match o.error.trim() {
                "" => "Sigue en tus borradores.".to_owned(),
                e => esc(e),
            };
            one(
                "bad",
                ("danger", "No enviado"),
                format!("<b>El correo para {to} no ha salido.</b> {why}"),
                edit("Corregir y enviar"),
            )
        }
        OutState::Sent => {
            let returns = t.copy.as_ref().map_or(&[][..], |m| &m.returns);
            let back = returns.iter().find(|r| r.open());
            if let Some((r, m)) = back.zip(t.copy.as_ref()) {
                let text = format!(
                    "<b>No ha llegado a {}: {}.</b>",
                    esc(&r.a),
                    esc(r.why.told())
                );
                let fix = bounce::fix(me, m, "").replace("class='btn primary' ", "");
                return one("bad", ("danger", "Rebotado"), text, fix).map(|t| Story {
                    more: r.why.advice(),
                    ..t
                });
            }
            let late = returns.iter().any(Return::late);
            let text = format!("Enviado por correo a {to} · {}", when(o.due));
            if late {
                let text = format!("{text}. Tarda en llegar: su servidor lo sigue intentando.");
                return one("warn", ("warn", "Retrasado"), text, see());
            }
            one("", ("ok", "Correo enviado"), text, see())
        }
        _ => None,
    }
}
fn show_people(o: &Out) -> String {
    let all: Vec<&str> =
        o.to.iter()
            .chain(&o.cc)
            .chain(&o.bcc)
            .map(|a| a.a.as_str())
            .collect();
    match all.as_slice() {
        [] => "el cliente".into(),
        [one] => (*one).to_owned(),
        [one, rest @ ..] => format!("{one} y {} más", rest.len()),
    }
}
/// Lo de cada presupuesto de la ficha, en su orden. En «Ver como» no se enseñan los correos de nadie.
fn stories(db: &Database, c: &Contact) -> Vec<Option<Story>> {
    let numbers: Vec<&str> = c.quotes.iter().map(|q| q.number.as_str()).collect();
    let trips = if ready() && !numbers.is_empty() && !team::preview() && !team::agent() {
        last(c.id, &numbers)
    } else {
        vec![]
    };
    if trips.iter().all(Option::is_none) {
        return vec![];
    }
    let me = me(db);
    let all = trips.iter().zip(numbers);
    all.map(|(t, n)| tell(&me, t.as_ref()?, n)).collect()
}
/// En la página del presupuesto.
pub fn quote_note(db: &Database, c: &Contact, index: usize) -> String {
    let story = stories(db, c).into_iter().nth(index).flatten();
    story.map_or(String::new(), |t| {
        format!(
            "<div class='note {}' role=status>{}<div><p>{} {} {} {}</p></div></div>",
            t.tone,
            ui::icon(if t.tone == "bad" {
                "mail-warning"
            } else {
                "send"
            }),
            t.badge,
            t.text,
            esc(t.more),
            t.fix
        )
    })
}
/// En la fila de cada presupuesto de la ficha, y solo de los que piden algo.
pub fn quote_rows(db: &Database, c: &Contact) -> Vec<String> {
    let row = |t: Story| match t.tone {
        "" => String::new(),
        _ => format!("<p class=qmail>{} {} {}</p>", t.badge, t.text, t.fix),
    };
    let all = stories(db, c).into_iter();
    all.map(|t| t.map_or(String::new(), row)).collect()
}
