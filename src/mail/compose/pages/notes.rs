//! Lo que el redactor dice de cada campo: qué está mal, por qué, y la dirección que se propone.
use super::*;
use crate::mail::store::Return;

/// Id del texto que explica un campo, para `aria-describedby`.
pub(super) fn slot(field: Field) -> String {
    format!("n-{}", field.key())
}
/// Lo que pone en el botón con el que se envía.
pub(super) fn send_verb(op: ComposeOp, o: Option<&Out>) -> &'static str {
    if op == ComposeOp::Schedule {
        "Programar envío"
    } else if o.is_some_and(|o| o.quote.is_some()) {
        "Enviar presupuesto"
    } else {
        "Enviar"
    }
}
/// Dónde se arregla lo que no está en el correo.
fn way(f: &Fault) -> String {
    match &f.link {
        Some((to, label)) => format!(" <a href='{}' target=_blank>{label}</a>", esc(to)),
        None if f.why == Refusal::Offline => " Avisa a quien administra el CRM.".into(),
        None => String::new(),
    }
}
/// El aviso de arriba: qué ha pasado y todo lo que hay que corregir. `saved`: el borrador en el que ha quedado lo
/// escrito, si se ha podido guardar.
pub(super) fn trouble(me: &Me, op: ComposeOp, list: &[Fault], saved: Option<&Out>) -> String {
    let Some(first) = list.first() else {
        return String::new();
    };
    let sending = matches!(op, ComposeOp::Send | ComposeOp::Schedule);
    let head = match (sending, saved.is_some()) {
        (true, _) => "No se ha enviado todavía.",
        (false, true) => "El correo está guardado, pero falta algo.",
        (false, false) => "No se ha guardado.",
    };
    let text = |f: &Fault| esc(&check::sentence(std::slice::from_ref(f))) + &way(f);
    // `data-de`: al corregir ese campo, lo suyo se quita también de aquí.
    let what = if list.len() == 1 {
        format!(
            " <span data-de='{}'>{}</span>",
            first.field.key(),
            text(first)
        )
    } else {
        let items = list
            .iter()
            .map(|f| format!("<li data-de='{}'>{}</li>", f.field.key(), text(f)));
        format!("<ul>{}</ul>", items.collect::<String>())
    };
    let after = if sending && list.iter().all(Fault::soft) {
        format!(
            "Si está bien así, vuelve a pulsar «{}».",
            send_verb(op, saved)
        )
    } else {
        match saved {
            // Con el correo vacío no hay nada que tranquilice saber guardado.
            Some(o) if draft::untouched(me, o) => String::new(),
            Some(_) => "Lo que has escrito está guardado como borrador.".into(),
            None => "Lo que has escrito sigue aquí.".into(),
        }
    };
    format!(
        "<div class='cfail{}' role=alert>{}<div><b>{head}</b>{what} <small>{after}</small></div></div>",
        if list.iter().all(Fault::soft) {
            " soft"
        } else {
            ""
        },
        ui::icon("triangle-alert"),
    )
}
/// Un aviso suelto, que no es de ningún campo.
pub(super) fn plain(text: &str) -> String {
    format!(
        "<div class='cfail soft' role=alert>{}<div>{}</div></div>",
        ui::icon("triangle-alert"),
        esc(text)
    )
}
/// Lo que se sabe de los destinatarios de un campo: a los que rebotó, y por qué, juntos por motivo. No impide
/// escribirles. De aquellos por los que se está preguntando ya se dice.
fn past_failures(db: &Database, me: &Me, o: &Out, field: Field, asked: &[Fault]) -> String {
    let first = again::past(me, o.again).map_or(vec![], |p| p.m.returns);
    let back: Vec<&Return> = o
        .returns
        .iter()
        .chain(&first)
        .filter(|r| r.open())
        .collect();
    let list = match field {
        Field::To => &o.to,
        Field::Cc => &o.cc,
        Field::Bcc => &o.bcc,
        _ => return String::new(),
    };
    let told = |a: &str| {
        asked
            .iter()
            .any(|f| f.asks.split_whitespace().any(|x| x == a))
    };
    let mut out = String::new();
    let mut line = |text: String, who: &[&str]| {
        out += &format!(
            "<p class=cnote>{}<span>{}</span></p>{}",
            ui::icon("mail-warning"),
            esc(&text),
            bounce::whose(who)
        )
    };
    let list = list.iter().filter(|p| !told(&p.a));
    let (here, before): (Vec<&Addr>, Vec<&Addr>) =
        list.partition(|p| back.iter().any(|r| r.a == p.a));
    let here = here
        .iter()
        .filter_map(|p| back.iter().find(|r| r.a == p.a).copied());
    for (why, who) in bounce::groups(here) {
        let text = match &who[..] {
            [one] => format!("A {one} no le ha llegado: {}. {}", why.told(), why.advice()),
            many => format!(
                "A {} no les ha llegado: {}. {}",
                these(many),
                why.told_all(),
                why.advice_all()
            ),
        };
        line(text, &who)
    }
    let known: Vec<(&str, bounce::Sight)> = before
        .iter()
        .filter_map(|p| Some((p.a.as_str(), bounce::known(db, me, &p.a)?)))
        .collect();
    match &known[..] {
        [] => {}
        [(a, s)] => line(said(a, s), &[a]),
        many => {
            let who: Vec<&str> = many.iter().map(|x| x.0).collect();
            let text = format!(
                "A {} no les llegó un correo anterior: mira si están bien escritas",
                these(&who)
            );
            line(text, &who)
        }
    }
    out
}
/// «ana@x.es y luis@y.es» o «12 de estas direcciones».
fn these(who: &[&str]) -> String {
    match who {
        [head @ .., last] if (2..4).contains(&who.len()) => {
            format!("{} y {last}", head.join(", "))
        }
        many => format!("{} de estas direcciones", many.len()),
    }
}
/// Lo que se dice de una dirección a la que ya rebotó otro correo.
pub(super) fn said(address: &str, s: &bounce::Sight) -> String {
    format!(
        "Un correo anterior a {address} no {} ({}): {}",
        if s.unsent { "salió" } else { "llegó" },
        when(s.at),
        s.why.told()
    )
}
/// Debajo de un campo: sus errores, cada uno con su propuesta, y lo que conviene saber.
pub(super) fn under(db: &Database, me: &Me, o: &Out, list: &[Fault], field: Field) -> String {
    let mut s = String::new();
    // Que la cuenta esté sin conexión se dice antes de que se intente enviar desde ella.
    let down = (field == Field::From && !list.iter().any(|f| f.why == Refusal::Offline))
        .then(|| check::offline(me.sender(o.account)?))
        .flatten();
    for f in list.iter().chain(&down).filter(|f| f.field == field) {
        let fix = match &f.good {
            Some(good) => format!(
                " <button class=sm name=cambiar value='{}|{}|{}' formaction='/crm/buzon/borrador' formnovalidate>Cambiar a {}</button>",
                field.key(),
                esc(&f.bad),
                esc(good),
                esc(good)
            ),
            None => String::new(),
        };
        s += &format!(
            "<p class='cnote{}'>{}<span>{}{}</span>{fix}</p>",
            if f.soft() { "" } else { " bad" },
            ui::icon(if f.soft() {
                "circle-help"
            } else {
                "circle-alert"
            }),
            esc(&check::sentence(std::slice::from_ref(f))),
            way(f)
        );
    }
    s + &past_failures(db, me, o, field, list)
}
/// Lo mismo para todos los campos, para quien no recarga la página.
pub(super) fn all(db: &Database, me: &Me, o: &Out, list: &[Fault]) -> serde_json::Value {
    let one = |f: Field| (f.key().to_owned(), under(db, me, o, list, f).into());
    let named = Field::ALL.into_iter().filter(|f| *f != Field::Whole);
    serde_json::Value::Object(named.map(one).collect())
}
