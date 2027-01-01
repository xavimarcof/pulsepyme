//! Qué le falta a un correo para salir, campo por campo y con palabras. No cambia nada.
use super::*;
use crate::mail::store::Why;
use address::Slip;

/// Un campo del redactor, en el orden en que se ven.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Field {
    From,
    To,
    Cc,
    Bcc,
    Subject,
    Text,
    Files,
    When,
    /// Del correo entero.
    Whole,
}
impl Field {
    pub(super) const ALL: [Field; 9] = [
        Field::From,
        Field::To,
        Field::Cc,
        Field::Bcc,
        Field::Subject,
        Field::Text,
        Field::Files,
        Field::When,
        Field::Whole,
    ];
    /// Su nombre en el formulario.
    pub(super) fn key(self) -> &'static str {
        match self {
            Field::From => "c",
            Field::To => "para",
            Field::Cc => "cc",
            Field::Bcc => "cco",
            Field::Subject => "asunto",
            Field::Text => "html",
            Field::Files => "archivo",
            Field::When => "cuando",
            Field::Whole => "",
        }
    }
}
/// Algo que corregir antes de enviar.
#[derive(Clone, Debug)]
pub(super) struct Fault {
    pub(super) field: Field,
    pub(super) why: Refusal,
    pub(super) text: String,
    /// Lo que está mal, tal como se ha escrito.
    pub(super) bad: String,
    /// Lo que probablemente se quería escribir. Se propone; no se cambia solo.
    pub(super) good: Option<String>,
    /// Vale, pero conviene preguntar: a la segunda sale. Es lo que se recuerda para no preguntarlo otra vez,
    /// separado por espacios; vacío si hay que corregirlo.
    pub(super) asks: String,
    /// Dónde se arregla y con qué palabras se llega, si no es en el propio correo y la persona puede.
    pub(super) link: Option<(String, &'static str)>,
}
impl Fault {
    pub(super) fn of(field: Field, why: Refusal, text: &str) -> Fault {
        Fault {
            field,
            why,
            text: text.trim_end_matches('.').to_owned(),
            bad: String::new(),
            good: None,
            asks: String::new(),
            link: None,
        }
    }
    pub(super) fn rejected(field: Field, text: &str) -> Fault {
        Fault::of(field, Refusal::Rejected, text)
    }
    pub(super) fn general(why: Refusal, text: &str) -> Fault {
        Fault::of(Field::Whole, why, text)
    }
    fn slip(field: Field, s: Slip) -> Fault {
        Fault {
            bad: s.raw.clone(),
            good: s.good,
            ..Fault::rejected(field, &format!("{}: «{}»", s.why, s.raw))
        }
    }
    fn typo(field: Field, address: &str, good: String) -> Fault {
        Fault {
            bad: address.to_owned(),
            asks: address.to_owned(),
            ..Fault::rejected(field, &format!("Has escrito {address}. ¿No será {good}?"))
        }
        .with(good)
    }
    fn with(self, good: String) -> Fault {
        Fault {
            good: Some(good),
            ..self
        }
    }
    /// Direcciones a las que ya les falló un correo, todas por lo mismo.
    fn lost(field: Field, why: Why, unsent: bool, who: &[&str]) -> Fault {
        let went = if unsent { "salió" } else { "llegó" };
        let text = match who {
            [one] => format!(
                "A {one} no le {went} el último correo porque {}. ¿Seguro que quieres enviarlo ahí?",
                why.told()
            ),
            [head @ .., last] if who.len() < 4 => format!(
                "A {} y {last} no les {went} el último correo porque {}. ¿Seguro que quieres enviarlo ahí?",
                head.join(", "),
                why.told_all()
            ),
            many => format!(
                "A {} de estas direcciones no les {went} el último correo porque {}. ¿Seguro que quieres enviarlo ahí?",
                many.len(),
                why.told_all()
            ),
        };
        Fault {
            bad: who.first().copied().unwrap_or_default().to_owned(),
            asks: who.join(" "),
            ..Fault::rejected(field, &text)
        }
    }
    pub(super) fn soft(&self) -> bool {
        !self.asks.is_empty()
    }
}
/// Todo, en una línea. Es lo que se contesta a quien no pinta la pantalla.
pub(super) fn sentence(list: &[Fault]) -> String {
    let texts = list.iter().map(|f| match f.text.chars().last() {
        Some('?' | '!') | None => f.text.clone(),
        _ => format!("{}.", f.text),
    });
    texts.collect::<Vec<_>>().join(" ")
}
/// Lo que se quiere hacer con el correo.
pub(super) struct Review<'a> {
    /// La hora elegida, si se programa.
    pub(super) plan: Option<&'a str>,
    /// Aquello por lo que ya se ha preguntado: direcciones que parecían una errata o que no existen, y reenvíos ya
    /// hechos (`again::token`). Separados por espacios.
    pub(super) heeded: &'a str,
}
/// Los tres campos de destinatarios: lo escrito, si no se entiende entero, y lo que vale.
fn fields(o: &Out) -> [(Field, &str, &[Addr]); 3] {
    let typed = |i: usize| o.typed.get(i).map_or("", String::as_str);
    [
        (Field::To, typed(0), &o.to),
        (Field::Cc, typed(1), &o.cc),
        (Field::Bcc, typed(2), &o.bcc),
    ]
}
/// Direcciones que no valen y las que parecen una errata conocida, menos las de `heeded`.
pub(super) fn addresses(o: &Out, heeded: &str) -> Vec<Fault> {
    let mut out = vec![];
    for (field, typed, good) in fields(o) {
        let slips = address::read(typed).1.into_iter();
        out.extend(slips.map(|s| Fault::slip(field, s)));
        for a in good {
            if let Some(better) = address::typo(&a.a)
                && !heeded.split_whitespace().any(|h| h == a.a)
            {
                out.push(Fault::typo(field, &a.a, better))
            }
        }
    }
    out
}
/// Direcciones a las que se sabe que no les va a llegar, menos las de `heeded`.
fn lost(db: &Database, me: &Me, o: &Out, heeded: &str) -> Vec<Fault> {
    let mut out = vec![];
    for (field, _, good) in fields(o) {
        let mut found: Vec<(Why, bool, Vec<&str>)> = vec![];
        for a in good {
            let asked =
                heeded.split_whitespace().any(|h| h == a.a) || address::typo(&a.a).is_some();
            let Some(s) = (!asked).then(|| bounce::known(db, me, &a.a)).flatten() else {
                continue;
            };
            match found.iter_mut().find(|x| (x.0, x.1) == (s.why, s.unsent)) {
                Some(x) => x.2.push(&a.a),
                None => found.push((s.why, s.unsent, vec![&a.a])),
            }
        }
        out.extend(
            found
                .iter()
                .map(|(why, unsent, who)| Fault::lost(field, *why, *unsent, who)),
        );
    }
    out
}
/// Qué impide que salga, o conviene mirar antes, tal como está guardado.
pub(super) fn faults(db: &Database, me: &Me, o: &Out, r: &Review) -> Vec<Fault> {
    if !may_send(Kind::of(o)) || (r.plan.is_some() && !team::can(M::CorreoProgramado, A::Crear)) {
        return vec![Fault::general(
            Refusal::Forbidden,
            "Tu perfil no permite este envío",
        )];
    }
    let mut out = carried::faults(db, o, r);
    out.extend(addresses(o, r.heeded));
    out.extend(lost(db, me, o, r.heeded));
    let known = |t: &String| r.heeded.split_whitespace().any(|h| h == t);
    if let Some(text) = again::doubt(o)
        && let Some(asks) = Some(again::token(o)).filter(|t| !known(t))
    {
        out.push(Fault {
            asks,
            ..Fault::general(Refusal::Rejected, text)
        })
    }
    // El permiso para escribir puede no llegar a todas las fichas que se ven.
    let card = o
        .contact
        .filter(|_| Kind::of(o) == Kind::New && o.quote.is_none());
    if let Some(Ok(c)) = card.map(|id| contacts::find(db, id))
        && !team::on(M::Correo, A::Enviar, &c)
    {
        out.push(Fault::general(
            Refusal::Forbidden,
            &format!("Tu perfil no permite escribir a {}", c.name),
        ))
    }
    let a = me.sender(o.account);
    let mut add = |on: bool, f: Field, why: Refusal, text: &str| {
        if on {
            out.push(Fault::of(f, why, text))
        }
    };
    let mal = Refusal::Rejected;
    add(
        a.is_none(),
        Field::From,
        Refusal::Forbidden,
        "No puedes escribir desde esa cuenta",
    );
    let nobody = fields(o)
        .iter()
        .all(|(_, t, l)| t.is_empty() && l.is_empty());
    add(nobody, Field::To, mal, "Añade al menos un destinatario");
    add(
        o.subject.is_empty(),
        Field::Subject,
        mal,
        "Escribe un asunto",
    );
    add(
        o.text.trim().is_empty() && o.atts.is_empty() && o.quote.is_none(),
        Field::Text,
        mal,
        "El mensaje está vacío",
    );
    if let Some(a) = a {
        let bare = !a.caps.send_attachments;
        add(
            bare && o.quote.is_some(),
            Field::From,
            mal,
            "Esta cuenta no admite adjuntos, y el presupuesto va en PDF: elige otra",
        );
        add(
            bare && o.quote.is_none() && !o.atts.is_empty(),
            Field::Files,
            mal,
            "Esta cuenta no admite adjuntos: quítalos o usa otra cuenta",
        );
        if let Err((field, text)) = allowed(me, a, o) {
            add(true, field, Refusal::Forbidden, &text)
        }
    }
    add(
        r.plan.is_some() && departure(r).is_none(),
        Field::When,
        mal,
        "Elige un día y una hora futuros para programar el envío",
    );
    out.extend(a.and_then(offline));
    out.sort_by_key(|f| f.field);
    out
}
/// La cuenta no puede enviar.
pub(super) fn offline(a: &Account) -> Option<Fault> {
    let down =
        !provider::available(a.provider) || !a.active() || a.state == AccountState::Reconnect;
    let text = format!("{} está sin conexión y no puede enviar", a.address);
    down.then(|| Fault {
        link: setup::way_back(a).map(|to| (to, "Volver a conectar")),
        ..Fault::of(Field::From, Refusal::Offline, &text)
    })
}
/// ¿Puede escribir esta persona a cualquiera desde esta cuenta?
fn anyone(a: &Account, login: &str) -> bool {
    (a.personal && a.owner == login)
        || team::scope(M::Buzon, A::Ver) == perms::ALL
        || team::scope(M::Contactos, A::Ver) == perms::ALL
}
/// ¿A quién puede escribir esta persona desde esta cuenta? Quien no ve todas las fichas ni
/// toda la bandeja solo escribe, desde un buzón compartido, a contactos que ve o a quienes
/// ya participan en la conversación a la que responde.
fn allowed(me: &Me, a: &Account, o: &Out) -> Result<(), (Field, String)> {
    if anyone(a, &me.login) {
        return Ok(());
    }
    let mut known: HashSet<String> = me
        .people
        .values()
        .map(|c| c.email.clone())
        .filter(|e| !e.is_empty())
        .collect();
    if o.origin != 0 && Kind::of(o) == Kind::Reply {
        if let Some(m) = me.msg(o.origin) {
            for x in std::iter::once(&m.from).chain(&m.to).chain(&m.cc) {
                known.insert(x.a.clone());
            }
            let rt = store().body(m.id).map(|b| b.reply_to).unwrap_or_default();
            // Puede pedir la respuesta en más de una dirección.
            known.extend(address::read(&rt).0.into_iter().map(|x| x.a));
        }
    }
    for (field, _, list) in fields(o) {
        if let Some(x) = list.iter().find(|x| !known.contains(&x.a)) {
            return Err((
                field,
                format!(
                    "Desde un buzón compartido solo puedes escribir a contactos que ves en el CRM. {} no lo es",
                    x.a
                ),
            ));
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn draft(to: &str) -> Out {
        let (ok, bad) = address::read(to);
        Out {
            to: ok,
            typed: if bad.is_empty() {
                vec![]
            } else {
                vec![to.into(), String::new(), String::new()]
            },
            ..Default::default()
        }
    }
    #[test]
    fn dice_que_direccion_y_por_que() {
        let f = addresses(&draft("ana@x.es, pepe@, luis@gmial.com"), "");
        assert_eq!(
            f.iter()
                .map(|x| (x.text.as_str(), x.soft()))
                .collect::<Vec<_>>(),
            [
                ("Falta el dominio después de la @: «pepe@»", false),
                ("Has escrito luis@gmial.com. ¿No será luis@gmail.com?", true),
            ]
        );
        assert_eq!(f[1].good.as_deref(), Some("luis@gmail.com"));
        assert_eq!(
            sentence(&f),
            "Falta el dominio después de la @: «pepe@». Has escrito luis@gmial.com. ¿No será luis@gmail.com?"
        );
    }
    #[test]
    fn una_errata_ya_vista_no_se_repite() {
        let o = draft("luis@gmial.com, ana@hotmail.con");
        assert_eq!(addresses(&o, "").len(), 2);
        assert_eq!(addresses(&o, "luis@gmial.com").len(), 1);
        assert!(addresses(&o, "ana@hotmail.con luis@gmial.com").is_empty());
    }
}
