//! Cómo se cuenta a la persona que un correo no ha llegado: la etiqueta, la frase y qué hacer.
use super::*;
use web::esc;

/// Etiqueta de un envío o de un aviso: su tono y su texto.
fn mark(list: &[Return]) -> Option<(&'static str, &'static str)> {
    if list.iter().any(Return::open) {
        Some(("bad", "Rebotado"))
    } else if list.iter().any(Return::late) {
        Some(("warn", "Retrasado"))
    } else if list.iter().any(|r| r.fate == Fate::Bounced) {
        Some(("", "Rebotado, reenviado"))
    } else {
        None
    }
}
/// En la lista de correos y en la conversación.
pub fn tag(list: &[Return]) -> String {
    mark(list).map_or(String::new(), |(tone, label)| {
        format!("<i class='mtag {tone}'>{label}</i>")
    })
}
/// En la bandeja de salida y en la ficha.
pub fn badge(list: &[Return]) -> Option<String> {
    mark(list).map(|(tone, label)| {
        let tone = if tone == "bad" { "danger" } else { tone };
        ui::badge(tone, label)
    })
}
/// Dónde puede ver la persona un enviado: en la bandeja o, si no la tiene y lo escribió ella, en su bandeja
/// de salida.
fn place(me: &Me, id: u64) -> Option<String> {
    if me.msg(id).is_some() {
        return Some(format!("/crm/buzon?v=enviados&m={id}"));
    }
    let mut outs = store().outs().ok()?.into_iter();
    let own = outs.find(|o| o.sent == id && wrote(me, &o.author))?;
    Some(format!("/crm/buzon/salida#s{}", own.id))
}
/// Una frase por motivo. Si son muchos, sus direcciones van plegadas: el botón no puede quedar al final de una
/// lista de doce frases iguales.
fn lines(me: &Me, list: &[Return]) -> String {
    let mut out = String::new();
    for (why, who) in groups(list.iter().filter(|r| r.open())) {
        let (told, advice) = match who.len() {
            1 => (why.told(), why.advice()),
            _ => (why.told_all(), why.advice_all()),
        };
        out += &format!(
            "<p class=mfno>{}<b>No ha llegado a {}: {}.</b> <small>{}</small></p>{}",
            ui::icon("circle-x"),
            esc(&alerts::whom(&who)),
            esc(told),
            esc(advice),
            whose(&who)
        )
    }
    let again = |r: &&Return| r.fate == Fate::Bounced && r.again != 0;
    for r in list.iter().filter(again) {
        let see = place(me, r.again).map(|p| format!(" <a href='{}'>Verlo</a>", esc(&p)));
        out += &format!(
            "<p class=mfno>{}<b>No ha llegado a {}: {}.</b> <small>Ya se ha vuelto a enviar.{}</small></p>",
            ui::icon("circle-x"),
            esc(&r.a),
            esc(r.why.told()),
            see.unwrap_or_default()
        )
    }
    let late: Vec<&str> = list.iter().filter(|r| r.late()).map(|r| &r.a[..]).collect();
    if !late.is_empty() {
        out += &format!(
            "<p class=mflate>{}<b>Tarda en llegar a {}.</b> <small>{}: no tienes que hacer nada.</small></p>{}",
            ui::icon("clock"),
            esc(&alerts::whom(&late).replace(" ni a ", " y a ")),
            if late.len() == 1 {
                "Su servidor lo sigue intentando"
            } else {
                "Sus servidores lo siguen intentando"
            },
            whose(&late)
        )
    }
    out
}
/// Las direcciones que en la frase solo se cuentan.
pub fn whose(who: &[&str]) -> String {
    if who.len() < 4 {
        return String::new();
    }
    let list: String = who.iter().map(|a| format!("<li>{}</li>", esc(a))).collect();
    format!("<details><summary>Ver quiénes son</summary><ul class=mfwho>{list}</ul></details>")
}
/// El botón para arreglarlo, según lo que haya que cambiar.
pub fn verb<'a>(mut list: impl Iterator<Item = &'a Return>) -> &'static str {
    if list.any(|r| r.why.mend() != Mend::Nothing) {
        "Corregir y reenviar"
    } else {
        "Volver a enviar"
    }
}
/// Lo que dijo el servidor, plegado: no hace falta para entenderlo.
fn technical(list: &[Return]) -> String {
    let said: Vec<String> = list
        .iter()
        .filter(|r| r.fate == Fate::Bounced || r.late())
        .map(|r| {
            let parts = [when_full(r.at), r.code.clone(), r.detail.clone()];
            let parts = parts.iter().filter(|t| !t.is_empty());
            let text = parts.map(String::as_str).collect::<Vec<_>>().join(" · ");
            format!("<p>{}<br><code>{}</code></p>", esc(&r.a), esc(&text))
        })
        .collect();
    if said.is_empty() {
        return String::new();
    }
    format!(
        "<details><summary>Detalle técnico</summary>{}</details>",
        said.concat()
    )
}
/// A quién le ha llegado mal un correo y por qué. `rest`: los destinatarios de los que no hay queja.
/// Vacío si no hay nada que contar.
pub fn notes(me: &Me, list: &[Return], rest: &[&str], actions: &str) -> String {
    let lines = lines(me, list);
    let Some((tone, _)) = mark(list).filter(|_| !lines.is_empty()) else {
        return String::new();
    };
    let rest = match rest {
        [] => String::new(),
        [head @ .., last] if (1..4).contains(&head.len()) => format!(
            "<p class=mfok>{}A {} y {} sí se les ha enviado, y no consta ningún problema.</p>",
            ui::icon("check"),
            esc(&head.join(", ")),
            esc(last)
        ),
        [one] => format!(
            "<p class=mfok>{}A {} sí se le ha enviado, y no consta ningún problema.</p>",
            ui::icon("check"),
            esc(one)
        ),
        many => format!(
            "<p class=mfok>{}A los otros {} sí se les ha enviado, y no consta ningún problema.</p>",
            ui::icon("check"),
            many.len()
        ),
    };
    let tone = if tone.is_empty() { "done" } else { tone };
    boxed(tone, &lines, actions, &rest, list)
}
fn boxed(tone: &str, text: &str, actions: &str, rest: &str, list: &[Return]) -> String {
    let actions = match actions {
        "" => String::new(),
        a => format!("<div class=mfacts2>{a}</div>"),
    };
    format!(
        "<section class='mfail {tone}' role=status>{text}{actions}{rest}{}</section>",
        technical(list)
    )
}
/// Lo que se enseña de un correo que el servidor no ha admitido al enviarlo: no ha salido para nadie.
pub fn refusal(error: &str, list: &[Return], actions: &str) -> String {
    let first = groups(list.iter()).into_iter().next();
    let (advice, who) = first.map_or(("", vec![]), |(why, who)| match who.len() {
        1 => (why.advice(), who),
        _ => (why.advice_all(), who),
    });
    let text = format!(
        "<p class=mfno>{}<b>{}</b> <small>{}</small></p>{}",
        ui::icon("circle-x"),
        esc(error),
        esc(advice),
        whose(&who)
    );
    boxed("bad", &text, actions, "", list)
}
/// Los destinatarios de un enviado de los que no hay queja.
fn fine(m: &Msg) -> Vec<&str> {
    people(m)
        .filter(|p| {
            !m.returns
                .iter()
                .any(|r| r.a == **p && (r.fate == Fate::Bounced || r.late()))
        })
        .map(String::as_str)
        .collect()
}
/// Encima de un enviado que no ha llegado a todos: qué ha pasado y el botón para arreglarlo.
pub fn block(me: &Me, m: &Msg) -> String {
    let mut acts = String::new();
    let open = m.returns.iter().filter(|r| r.open()).count();
    if open > 0 {
        acts += &fix(me, m, &ui::icon("send"));
        let offered = acts.starts_with("<a ");
        let back = place(me, m.id).unwrap_or_else(|| "/crm/buzon".into());
        acts += &forget(me, &format!("m{}", m.id), &back);
        if people(m).count() > 1 && offered {
            acts += if open == 1 {
                "<small>Solo se envía a quien no le ha llegado.</small>"
            } else {
                "<small>Solo se envía a quienes no les ha llegado.</small>"
            }
        }
    }
    notes(me, &m.returns, &fine(m), &acts)
}
/// El botón para arreglarlo o, si ya se está volviendo a enviar, dónde se ve.
pub fn fix(me: &Me, m: &Msg, icon: &str) -> String {
    match compose::going(m.id) {
        Some(o) => format!("<span>{}</span>", compose::under_way(me, &o)),
        None if compose::repeats(me, m) => format!(
            "<a class='btn primary' href='/crm/buzon/redactar?corregir={}'>{icon}{}</a>",
            m.id,
            verb(m.returns.iter().filter(|r| r.open()))
        ),
        None => String::new(),
    }
}
/// «Ya lo sé», para quien lo tiene entre sus asuntos por arreglar.
fn forget(me: &Me, key: &str, back: &str) -> String {
    if !news(me).iter().any(|n| n.key == key) {
        return String::new();
    }
    format!(
        "<form method=post action='/crm/buzon/devueltos' class=inline><input type=hidden name=clave value='{}'><input type=hidden name=volver value='{}'><button class=ghost title='Dejar de recordármelo en Inicio'>Ya lo sé</button></form>",
        esc(key),
        esc(back)
    )
}
/// Un aviso de un servidor, contado en vez de su correo en inglés.
pub struct Brief {
    /// «Correo rebotado».
    pub what: &'static str,
    /// Si es una mala noticia, una buena o ninguna de las dos: «bad», «warn», «ok» o nada.
    pub tone: &'static str,
    /// El asunto del correo del que habla.
    pub subject: String,
    pub text: String,
}
const BOUNCED: &str = "Correo rebotado";
const LATE: &str = "Correo retrasado";
/// Con `whole`, lo que se sabe hoy de todo el envío; si no, solo de quienes nombra este aviso.
pub fn brief(me: &Me, m: &Msg, whole: bool) -> Option<Brief> {
    if m.outbound() || m.returns.is_empty() {
        return None;
    }
    let sent = me.msg(m.about);
    let now = sent.as_ref().map_or(&m.returns, |s| &s.returns);
    let named = |r: &&Return| whole || m.returns.iter().any(|x| x.a == r.a);
    let list: Vec<Return> = now.iter().filter(named).cloned().collect();
    let first = |f: Fate| list.iter().find(|r| r.fate == f);
    let (what, tone, text) = if let Some(t) = alerts::said(&list) {
        (BOUNCED, "bad", t)
    } else if let Some(r) = list.iter().find(|r| r.late()) {
        (LATE, "warn", format!("Tarda en llegar a {}", r.a))
    } else if let Some(r) = first(Fate::Bounced) {
        let text = format!("No había llegado a {}, y ya se ha vuelto a enviar", r.a);
        (BOUNCED, "", text)
    } else if let Some(r) = first(Fate::Delivered) {
        let text = format!("Ya ha llegado a {}", r.a);
        ("Correo entregado", "ok", text)
    } else {
        let who = m.returns.first().map_or("", |r| r.a.as_str());
        (LATE, "", format!("Tardaba en llegar a {who}"))
    };
    Some(Brief {
        what,
        tone,
        subject: sent.map_or_else(|| m.subject.clone(), |s| s.subject),
        text,
    })
}
/// En la ficha: el último correo que no le ha llegado y qué hacer. `live`: se le puede escribir.
pub fn card(db: &Database, c: &Contact, live: bool) -> String {
    if !ready() || c.email.is_empty() {
        return String::new();
    }
    let me = me(db);
    // Lo que salió de un buzón que la persona no ve solo se cuenta aquí.
    alerts::seen_card(&me, c.id);
    let note = |tone: &str, badge: String, text: String, acts: String| {
        format!(
            "<div class='note {tone}'>{}<div><p>{badge} {text}</p>{}</div></div>",
            ui::icon("mail-warning"),
            if acts.is_empty() {
                String::new()
            } else {
                format!("<div class=acts>{acts}</div>")
            }
        )
    };
    if let Some(m) = last(&me, c).or_else(|| own(&me, c))
        && let Some(r) = m.returns.iter().find(|r| r.a == c.email)
    {
        alerts::seen(&me, &format!("m{}", m.id));
        let subject = if m.subject.trim().is_empty() {
            "(sin asunto)"
        } else {
            &m.subject
        };
        let about = format!("«{}» · {}", esc(subject), when(m.date));
        let one = std::slice::from_ref(r);
        let badge = badge(one).unwrap_or_default();
        let see = place(&me, m.id).map_or(String::new(), |p| {
            format!("<a class=btn href='{}'>Ver el correo</a>", esc(&p))
        });
        if !r.open() {
            let text = format!(
                "<b>Tarda en llegar a {}.</b> Su servidor lo sigue intentando. <small>{about}</small>",
                esc(&r.a)
            );
            return note("warn", badge, text, see);
        }
        let text = format!(
            "<b>No ha llegado a {}: {}.</b> {} <small>{about}</small>",
            esc(&r.a),
            esc(r.why.told()),
            esc(r.why.advice())
        );
        return note("bad", badge, text, fix(&me, &m, "") + &see);
    }
    // Escrito desde un buzón que la persona no ve. Consta en el historial: se le dice a quien puede leerlo o
    // escribir correos.
    let told = team::shows(perms::Field::Notas) || compose::may_write();
    match on_card(db, c).filter(|_| told) {
        Some(s) => note(
            "bad",
            ui::badge("danger", if s.unsent { "No enviado" } else { "Rebotado" }),
            format!(
                "<b>Un correo a {} no {}: {}.</b> {} <small>{}</small>",
                esc(&c.email),
                if s.unsent { "salió" } else { "llegó" },
                esc(s.why.told()),
                esc(s.why.advice()),
                when(s.at)
            ),
            // El redactor deja escribir otra dirección y ofrece guardarla en la ficha.
            match held(&me, c).filter(|_| s.unsent) {
                _ if !live || !crate::mail::writes_to(c) => String::new(),
                Some(id) => format!(
                    "<a class='btn primary' href='/crm/buzon/redactar?b={id}'>Corregir y reenviar</a>"
                ),
                None => format!(
                    "<a class='btn primary' href='/crm/buzon/redactar?ct={}'>Escribir la dirección correcta</a>",
                    c.id
                ),
            },
        ),
        None => String::new(),
    }
}
