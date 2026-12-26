//! Lectura de un aviso de devolución: qué enviado cita, a quién no le ha llegado y por qué.
//!
//! Lo escribe un desconocido. Todo tiene tope (las partes, en `mime`; aquí, los destinatarios y el texto) y
//! nada de lo que se lee vale por sí solo: quien llama comprueba que el enviado y la dirección existen.
use super::super::mime::{self, Fields, fields, first};
use super::super::store::{Fate, Why, clean_id};
use super::*;
use mailparse::dateparse;

/// Informe de entrega (RFC 3464 y su versión internacional).
const REPORT: [&str; 2] = ["message/delivery-status", "message/global-delivery-status"];
/// El correo devuelto, entero o solo sus cabeceras.
const ORIGINAL: [&str; 4] = [
    "message/rfc822",
    "text/rfc822-headers",
    "message/global",
    "message/global-headers",
];
const PEOPLE: usize = 100;
const DETAIL: usize = 300;

/// Lo que dice un aviso, sin comprobar.
#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub(super) struct Notice {
    /// Message-ID del correo devuelto: lo normal es uno.
    pub ids: Vec<String>,
    pub people: Vec<Verdict>,
}
/// Lo que dice de un destinatario.
#[derive(Default, Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub(super) struct Verdict {
    /// La dirección a la que se escribió, con las formas en que puede venir puesta.
    pub who: Vec<String>,
    /// La que ha fallado, si es otra: aquella a la que reenvía la primera.
    pub onward: Vec<String>,
    pub fate: Fate,
    pub why: Why,
    pub code: String,
    pub detail: String,
    pub until: i64,
}
/// ¿Es un informe de entrega este tipo de adjunto?
pub(super) fn is_report(mime: &str) -> bool {
    let mime = mime.trim().to_ascii_lowercase();
    REPORT.iter().any(|r| mime.starts_with(r))
}
/// Lee el aviso entero, tal como llegó.
pub(super) fn read(raw: &[u8]) -> Notice {
    let (head, leaves) = mime::open(raw);
    let (mut ids, mut people, mut text) = (vec![], vec![], String::new());
    for leaf in leaves {
        if REPORT.contains(&leaf.mime.as_str()) {
            let part = report(&leaf.content());
            cite(&mut ids, part.ids);
            people.extend(part.people);
        } else if ORIGINAL.contains(&leaf.mime.as_str()) {
            let original = mime::head(leaf.content().as_bytes());
            cite(&mut ids, named(&original, "message-id"));
        } else if leaf.mime == "text/plain" && text.is_empty() {
            text = leaf.content();
        }
    }
    // Sin informe quedan la cabecera de Google y de Exim y lo que explica el texto.
    if people.is_empty() {
        people = failed(&head, &text);
    }
    // Hay servidores que pegan el correo devuelto en el propio texto.
    if ids.is_empty() {
        let pasted = text.lines().filter_map(|l| {
            let (k, v) = l.trim_start_matches(['>', ' ']).split_once(':')?;
            k.eq_ignore_ascii_case("message-id").then_some(v)
        });
        cite(&mut ids, pasted.flat_map(tokens));
    }
    // Una respuesta cita la conversación entera: solo el último es el correo devuelto.
    if ids.is_empty() {
        cite(&mut ids, named(&head, "in-reply-to"));
    }
    if ids.is_empty() {
        cite(&mut ids, named(&head, "references").into_iter().next_back());
    }
    people.truncate(PEOPLE);
    Notice { ids, people }
}
/// Lee solo el informe de entrega: un bloque sobre el envío y otro por cada destinatario.
pub(super) fn report(text: &str) -> Notice {
    let mut n = Notice::default();
    let mut block = String::new();
    // La línea vacía del final cierra el último bloque.
    for line in text.lines().chain([""]) {
        if !line.trim().is_empty() {
            block.push_str(line);
            block.push('\n');
            continue;
        }
        let f = fields(&std::mem::take(&mut block));
        cite(&mut n.ids, named(&f, "x-original-message-id"));
        if let Some(v) = verdict(&f) {
            n.people.push(v)
        }
        if n.people.len() >= PEOPLE {
            break;
        }
    }
    n
}
fn verdict(f: &Fields) -> Option<Verdict> {
    // La original puede venir con los signos cambiados por su código («ana+2Bweb@…»).
    let forms = |key| {
        let v = first(f, key).unwrap_or_default();
        let v = v.split_once(';').map_or(v, |x| x.1);
        let mut list: Vec<String> = [address(v), address(&unescape(v))]
            .into_iter()
            .flatten()
            .collect();
        list.dedup();
        list
    };
    let (mut who, mut onward) = (forms("original-recipient"), forms("final-recipient"));
    if who.is_empty() {
        who = std::mem::take(&mut onward);
    } else if onward.iter().any(|a| who.contains(a)) {
        onward.clear();
    }
    if who.is_empty() {
        return None;
    }
    let status = first(f, "status").and_then(enhanced).unwrap_or_default();
    let said = first(f, "diagnostic-code").unwrap_or_default();
    let detail = tidy(said.split_once(';').map_or(said, |x| x.1));
    let action = first(f, "action").unwrap_or_default().to_ascii_lowercase();
    let fate = match action.split_whitespace().next().unwrap_or_default() {
        "failed" => Fate::Bounced,
        "delayed" => Fate::Delayed,
        "delivered" | "relayed" | "expanded" => Fate::Delivered,
        _ => match status.as_bytes().first() {
            Some(b'5') => Fate::Bounced,
            Some(b'4') => Fate::Delayed,
            _ => return None,
        },
    };
    let (why, code) = reason(&status, &detail);
    Some(Verdict {
        who,
        onward,
        fate,
        why,
        code,
        detail,
        until: first(f, "will-retry-until")
            .and_then(|d| dateparse(d).ok())
            .unwrap_or(0),
    })
}
/// Los de `X-Failed-Recipients`, con lo que el texto diga de cada uno.
fn failed(head: &Fields, text: &str) -> Vec<Verdict> {
    let list = first(head, "x-failed-recipients").unwrap_or_default();
    let mut out: Vec<Verdict> = vec![];
    for a in list.split(',').filter_map(address).take(PEOPLE) {
        if out.iter().any(|v| v.who[0] == a) {
            continue;
        }
        let said: Vec<&str> = text
            .lines()
            .take(2000)
            .skip_while(|l| address(l.trim_end_matches(':')).as_ref() != Some(&a))
            .skip(1)
            .take_while(|l| !l.trim().is_empty())
            .take(8)
            .collect();
        let detail = tidy(&said.join(" "));
        let (why, code) = reason("", &detail);
        out.push(Verdict {
            who: vec![a],
            fate: Fate::Bounced,
            why,
            code,
            detail,
            ..Default::default()
        })
    }
    out
}

// ── Por qué ──

/// El motivo de un rechazo y su código, a partir de lo que dijo el servidor. Manda el código
/// ampliado si es concreto; muchos servidores ponen uno genérico y lo explican en el texto.
pub(super) fn reason(status: &str, said: &str) -> (Why, String) {
    let inner = enhanced(said).unwrap_or_default();
    let vague = |c: &str| c.is_empty() || c.ends_with(".0.0");
    let code = if vague(status) && !inner.is_empty() {
        inner
    } else {
        status.to_owned()
    };
    let smtp = said
        .split(|c: char| !c.is_ascii_digit())
        .find(|w| w.len() == 3 && matches!(w.as_bytes()[0], b'4' | b'5'))
        .unwrap_or_default();
    // Sin direcciones ni nombres de servidor: «contenidos.es» no habla del contenido.
    let named = |w: &str| {
        w.contains(['@', '/']) || w.trim_matches(|c: char| !c.is_alphanumeric()).contains('.')
    };
    let text = said
        .to_lowercase()
        .split_whitespace()
        .filter(|w| !named(w))
        .collect::<Vec<_>>()
        .join(" ");
    let says = |words: &[&str]| words.iter().any(|w| text.contains(w));
    let class = code.split_once('.').map_or("", |x| x.1);
    let why = match class {
        "1.1" | "1.3" | "1.6" | "1.10" | "2.1" => Why::NoAddress,
        "1.2" | "4.4" | "4.310" => Why::NoDomain,
        "2.2" => Why::Full,
        "2.3" | "3.4" => Why::Large,
        "6.0" | "6.1" => Why::Content,
        "7.23" | "7.25" | "7.26" | "7.27" | "7.28" => Why::Reputation,
        _ if says(NO_DOMAIN) => Why::NoDomain,
        _ if says(FULL) => Why::Full,
        _ if says(LARGE) => Why::Large,
        _ if says(NO_ADDRESS) => Why::NoAddress,
        _ if says(REPUTATION) => Why::Reputation,
        _ if says(CONTENT) => Why::Content,
        // Sin más explicación, la dirección no existe, salvo que la rechace una norma (5.7.x).
        c if !c.starts_with("7.") && says(REFUSED) => Why::NoAddress,
        _ if smtp == "552" => Why::Full,
        _ => Why::Unknown,
    };
    (
        why,
        if code.is_empty() {
            smtp.to_owned()
        } else {
            code
        },
    )
}
const NO_DOMAIN: &[&str] = &[
    "domain not found",
    "domain name not found",
    "domain does not exist",
    "no such domain",
    "unknown domain",
    "nxdomain",
    "non-existent host",
];
const FULL: &[&str] = &[
    "mailbox full",
    "mailbox is full",
    "over quota",
    "overquota",
    "quota exceeded",
    "exceeded storage",
    "exceeded the storage",
    "out of storage",
    "insufficient storage",
    "buzón lleno",
];
const LARGE: &[&str] = &[
    "message size exceeds",
    "message too large",
    "message too big",
    "message is too large",
    "size limit",
    "maximum message size",
];
const REPUTATION: &[&str] = &[
    "blacklist",
    "blocklist",
    "block list",
    "blocked using",
    "client host",
    "spamhaus",
    "barracuda",
    "reputation",
    "dnsbl",
    "listed",
    "spf",
    "dkim",
    "dmarc",
    "reverse dns",
    "ptr record",
    "unauthenticated",
    "banned",
];
const CONTENT: &[&str] = &[
    "spam",
    "unsolicited",
    "virus",
    "malware",
    "phishing",
    "content",
    "attachment",
];
const NO_ADDRESS: &[&str] = &[
    "user unknown",
    "unknown user",
    "unknown recipient",
    "recipient unknown",
    "no such user",
    "no such recipient",
    "no such address",
    "no such mailbox",
    "no mailbox",
    "mailbox not found",
    "recipient not found",
    "recipientnotfound",
    "user not found",
    "address not found",
    "invalid recipient",
    "invalid mailbox",
    "does not exist",
    "doesn't exist",
    "unrouteable address",
    "account is disabled",
    "account disabled",
    "no longer available",
];
/// Lo dicen de una dirección que no existe, pero también de cualquier otro rechazo.
const REFUSED: &[&str] = &["recipient address rejected", "mailbox unavailable"];
/// El primer código ampliado de un texto: «550 5.1.1 User unknown» → «5.1.1».
fn enhanced(s: &str) -> Option<String> {
    s.split(|c: char| !c.is_ascii_digit() && c != '.')
        .map(|w| w.trim_matches('.'))
        .find(|w| {
            let mut n = w.split('.');
            matches!(n.next(), Some("2" | "4" | "5"))
                && n.clone().count() == 2
                && n.all(|x| (1..=3).contains(&x.len()))
        })
        .map(String::from)
}

// ── Lo que hay en una cabecera ──

fn named(f: &Fields, key: &str) -> Vec<String> {
    first(f, key).map(tokens).unwrap_or_default()
}
/// Los Message-ID de una cabecera.
fn tokens(v: &str) -> Vec<String> {
    v.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | ','))
        .filter(|w| w.contains('@'))
        .map(clean_id)
        .take(100)
        .collect()
}
fn cite(ids: &mut Vec<String>, more: impl IntoIterator<Item = String>) {
    for id in more {
        if ids.len() < 5 && !ids.contains(&id) {
            ids.push(id)
        }
    }
}
fn address(s: &str) -> Option<String> {
    let a = s
        .trim()
        .trim_matches(['<', '>'])
        .trim()
        .to_ascii_lowercase();
    address_ok(&a).then_some(a)
}
/// «+2B» → «+» (xtext, RFC 3461).
fn unescape(s: &str) -> String {
    let mut parts = s.split('+');
    let mut out = parts.next().unwrap_or_default().to_owned();
    for p in parts {
        let code = p.get(..2).and_then(|h| u8::from_str_radix(h, 16).ok());
        match code.filter(u8::is_ascii_graphic) {
            Some(c) => {
                out.push(c as char);
                out.push_str(&p[2..]);
            }
            None => {
                out.push('+');
                out.push_str(p);
            }
        }
    }
    out
}
/// Una línea corta, sin caracteres de control ni de los que dan la vuelta al texto.
pub(super) fn tidy(s: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
    };
    s.chars()
        .take(DETAIL * 8)
        .map(|c| if hidden(c) { ' ' } else { c })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(DETAIL)
        .collect()
}
