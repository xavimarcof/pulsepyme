//! Lo que manda Meta: los mensajes que escribe la gente y cómo les van llegando los nuestros.
//!
//! Cualquiera puede llamar a esa dirección, así que lo que no viene firmado con el secreto de la aplicación no
//! se lee. Meta repite lo que cree que no ha llegado: cada mensaje se guarda una vez.
use super::*;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::sync::atomic::{AtomicI64, Ordering};
use store::Desk;

/// Lo que ocupa como mucho un aviso de Meta, con margen.
pub(super) const LARGEST: usize = 4 << 20;
/// Cuándo llegó el último que no traía la firma buena. En memoria: apuntarlo dejaría que cualquiera
/// escribiera en el disco.
static FORGED: AtomicI64 = AtomicI64::new(0);
pub(super) fn forged() -> i64 {
    FORGED.load(Ordering::Relaxed)
}
/// Un identificador de Meta: ni espacios ni nada raro.
pub(super) fn plain(v: &str) -> bool {
    !v.is_empty()
        && v.len() <= 200
        && v.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-=+/:".contains(&b))
}
fn same(a: &str, b: &str) -> bool {
    use subtle::ConstantTimeEq;
    !b.is_empty() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}
/// Meta comprueba que la dirección es nuestra: hay que devolverle lo que manda si trae la clave buena.
pub(super) fn greet(mode: &str, verify: &str, challenge: &str) -> Option<String> {
    (mode == "subscribe" && same(verify, &keys().verify) && plain(challenge))
        .then(|| challenge.to_owned())
}
fn signed(secret: &str, sign: &str, body: &[u8]) -> bool {
    let hex = sign.strip_prefix("sha256=").unwrap_or_default();
    let bytes: Option<Vec<u8>> = (hex.len() == 64 && hex.is_ascii())
        .then(|| {
            (0..32)
                .map(|i| u8::from_str_radix(&hex[2 * i..2 * i + 2], 16).ok())
                .collect()
        })
        .flatten();
    let Ok(mut mac) = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()) else {
        return false;
    };
    mac.update(body);
    !secret.is_empty() && bytes.is_some_and(|b| mac.verify_slice(&b).is_ok())
}
/// Qué se le contesta a Meta.
#[derive(Debug, PartialEq)]
pub(super) enum Mail {
    Taken,
    Forged,
    /// No se ha podido guardar: que lo repita.
    Broken,
}
pub(super) fn receive(db: &Database, sign: &str, body: &[u8]) -> Mail {
    let keys = keys();
    if !signed(&keys.secret, sign, body) {
        FORGED.store(org::now(), Ordering::Relaxed);
        return Mail::Forged;
    }
    let Ok(all) = serde_json::from_slice::<Value>(body) else {
        return Mail::Taken;
    };
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    let done: Res<()> = store::change(db, |d| {
        d.set("aviso", &org::now())?;
        for change in list(&all["entry"]).iter().flat_map(|e| list(&e["changes"])) {
            let v = &change["value"];
            // La misma aplicación puede llevar varios números: aquí solo entra lo del nuestro.
            if change["field"] != "messages"
                || v["metadata"]["phone_number_id"].as_str() != Some(&keys.phone)
            {
                continue;
            }
            let people = list(&v["contacts"]);
            for m in list(&v["messages"]) {
                take(db, d, &people, &m)?
            }
            for s in list(&v["statuses"]) {
                track(d, &s)?
            }
        }
        Ok(())
    });
    match done {
        Ok(()) => Mail::Taken,
        Err(_) => Mail::Broken,
    }
}
fn word<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}
/// Cuándo pasó. Uno del futuro no puede abrir la conversación más de la cuenta.
fn moment(v: &Value) -> i64 {
    let at = &v["timestamp"];
    let at = at.as_i64().or_else(|| at.as_str()?.parse().ok());
    let now = org::now();
    at.filter(|t| *t > 0).unwrap_or(now).min(now)
}
fn digits(v: &str) -> String {
    let d: String = v.chars().filter(char::is_ascii_digit).collect();
    if (6..=18).contains(&d.len()) {
        d
    } else {
        String::new()
    }
}
/// La conversación con quien escribe. Se le busca por su identificador y, si no, por su teléfono.
fn whose(db: &Database, d: &mut Desk, people: &[Value], m: &Value) -> Res<Option<Thread>> {
    let wa = digits(word(m, "from"));
    let user = word(m, "from_user_id");
    let user = if plain(user) { user } else { "" }.to_owned();
    if wa.is_empty() && user.is_empty() {
        return Ok(None);
    }
    let known = |d: &Desk, mark: &str, v: &str| -> Res<Option<Thread>> {
        match d.at(&format!("{mark}:{v}"))? {
            Some((id, _)) if !v.is_empty() => d.thread(id),
            _ => Ok(None),
        }
    };
    let mut t = match known(d, "id", &user)? {
        Some(t) => t,
        None => match known(d, "wa", &wa)? {
            Some(t) => t,
            None => d.begin()?,
        },
    };
    if !wa.is_empty() {
        t.wa = wa
    }
    if !user.is_empty() {
        t.user = user
    }
    let me = people.iter().find(|p| {
        !t.user.is_empty() && word(p, "user_id") == t.user
            || !t.wa.is_empty() && digits(word(p, "wa_id")) == t.wa
    });
    let name = me.map(|p| word(&p["profile"], "name")).unwrap_or_default();
    let name: String = tidy(name).chars().take(80).collect();
    if !name.is_empty() {
        t.name = name
    }
    // Una ficha que ya no está no deja la conversación sin dueño.
    if t.card != 0 && !directory::exists(db, t.card)? {
        t.card = 0
    }
    if t.card == 0 {
        t.card = directory::ringing(db, &t.wa)?.unwrap_or_default()
    }
    Ok(Some(t))
}
/// Lo que dice un mensaje, según de qué clase sea.
fn read(m: &Value) -> (Kind, String, Option<Media>) {
    let kind = word(m, "type");
    let v = &m[kind];
    let text = |key: &str| word(v, key).to_owned();
    let media = |kind: Kind, name: String| {
        let id = word(v, "id");
        let file = Media {
            id: if plain(id) { id.into() } else { String::new() },
            mime: word(v, "mime_type").chars().take(100).collect(),
            name,
            lost: if plain(id) {
                ""
            } else {
                "WhatsApp no ha dicho dónde está"
            }
            .into(),
            ..Default::default()
        };
        (kind, text("caption"), Some(file))
    };
    let named = |stem: &str| {
        let mime = word(v, "mime_type");
        let end = match mime.split(';').next().unwrap_or_default().trim() {
            "image/jpeg" => "jpg",
            "image/png" => "png",
            "image/webp" => "webp",
            "audio/ogg" => "ogg",
            "audio/mpeg" => "mp3",
            "audio/mp4" => "m4a",
            "audio/aac" => "aac",
            "audio/amr" => "amr",
            "video/mp4" => "mp4",
            "video/3gpp" => "3gp",
            _ => "bin",
        };
        format!("{stem}.{end}")
    };
    match kind {
        "text" => (Kind::Text, text("body"), None),
        "image" => media(Kind::Image, named("foto")),
        "audio" => media(Kind::Audio, named("audio")),
        "video" => media(Kind::Video, named("video")),
        "sticker" => media(Kind::Sticker, named("pegatina")),
        "document" => {
            let name = mail::files::safe_name(word(v, "filename"));
            media(Kind::Document, name)
        }
        "location" => {
            let place = [text("name"), text("address")];
            let place: Vec<String> = place.into_iter().filter(|p| !p.is_empty()).collect();
            let at = match (v["latitude"].as_f64(), v["longitude"].as_f64()) {
                (Some(a), Some(b)) => format!("{a:.6}, {b:.6}"),
                _ => String::new(),
            };
            let all = [place.join(" · "), at];
            let all: Vec<String> = all.into_iter().filter(|p| !p.is_empty()).collect();
            (Kind::Place, all.join("\n"), None)
        }
        "contacts" => {
            let people = v.as_array().cloned().unwrap_or_default();
            let lines = people.iter().take(20).map(|p| {
                let phones = p["phones"].as_array().cloned().unwrap_or_default();
                let phones: Vec<&str> = phones.iter().map(|x| word(x, "phone")).collect();
                format!(
                    "{} {}",
                    word(&p["name"], "formatted_name"),
                    phones.join(", ")
                )
                .trim()
                .to_owned()
            });
            (Kind::Person, lines.collect::<Vec<_>>().join("\n"), None)
        }
        "button" => (Kind::Text, text("text"), None),
        "interactive" => {
            let v = [&v["button_reply"], &v["list_reply"]];
            let said = v.iter().map(|r| word(r, "title")).find(|t| !t.is_empty());
            match said {
                Some(t) => (Kind::Text, t.into(), None),
                None => (Kind::Hidden, String::new(), None),
            }
        }
        "system" => (Kind::Notice, text("body"), None),
        _ => (Kind::Hidden, String::new(), None),
    }
}
/// Guarda un mensaje recibido.
fn take(db: &Database, d: &mut Desk, people: &[Value], m: &Value) -> Res<()> {
    let id = word(m, "id");
    if !plain(id) {
        return Ok(());
    }
    if word(m, "type") == "reaction" {
        // Va encima de un mensaje: no es otro, ni abre la conversación.
        let v = &m["reaction"];
        if let Some((t, seq)) = d.at(&format!("m:{}", word(v, "message_id")))?
            && let Some(mut on) = d.message(t, seq)?
        {
            on.reaction = word(v, "emoji").chars().take(12).collect();
            d.say(t, seq, &on)?
        }
        return Ok(());
    }
    if d.at(&format!("m:{id}"))?.is_some() {
        return Ok(());
    }
    let Some(mut t) = whose(db, d, people, m)? else {
        return Ok(());
    };
    let (kind, text, file) = read(m);
    let quote = word(&m["context"], "id");
    let msg = Message {
        id: id.into(),
        at: moment(m),
        kind,
        text: text.chars().take(8000).collect(),
        file,
        quote: if plain(quote) {
            quote.into()
        } else {
            String::new()
        },
        state: Trip::Received,
        ..Default::default()
    };
    t.seq += 1;
    if kind == Kind::Notice {
        let v = &m["system"];
        let wa = digits(word(v, "wa_id"));
        if !wa.is_empty() && d.at(&format!("wa:{wa}"))?.is_none() {
            t.wa = wa
        }
        let user = word(v, "user_id");
        if plain(user) && d.at(&format!("id:{user}"))?.is_none() {
            t.user = user.into()
        }
    } else {
        t.heard = t.heard.max(msg.at);
        t.unread = t.unread.saturating_add(1);
        t.pending = msg.id.clone()
    }
    t.follow(&msg);
    d.put(&t)?;
    d.say(t.id, t.seq, &msg)?;
    if msg.waits() {
        let mut late: Vec<Late> = d.state(LATE)?;
        late.push(Late::new(t.id, t.seq));
        d.set(LATE, &late)?
    }
    Ok(())
}
/// Cómo le va a uno nuestro.
fn track(d: &mut Desk, s: &Value) -> Res<()> {
    let id = word(s, "id");
    let state = match word(s, "status") {
        "sent" => Trip::Sent,
        "delivered" => Trip::Delivered,
        "read" | "played" => Trip::Read,
        "failed" => Trip::Failed,
        _ => return Ok(()),
    };
    let why = match state {
        Trip::Failed => reason(&s["errors"][0]),
        _ => String::new(),
    };
    match d.at(&format!("m:{id}"))? {
        Some((t, seq)) => {
            if let Some(mut m) = d.message(t, seq)?
                && m.id == id
            {
                m.advance(state, &why);
                d.say(t, seq, &m)?
            }
        }
        None if plain(id) => early(id, state, &why),
        None => {}
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn la_firma_es_del_cuerpo_y_del_secreto() {
        let sign = |k: &str, b: &[u8]| {
            let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(k.as_bytes()).expect("clave");
            mac.update(b);
            let hex: String = (mac.finalize().into_bytes().iter())
                .map(|b| format!("{b:02x}"))
                .collect();
            format!("sha256={hex}")
        };
        let good = sign("s3creto", b"{}");
        assert!(signed("s3creto", &good, b"{}"));
        assert!(!signed("s3creto", &good, b"{ }"));
        assert!(!signed("otro", &good, b"{}"));
        // Sin secreto puesto no vale ninguna, ni siquiera la que le tocaría.
        assert!(!signed("", &sign("", b"{}"), b"{}"));
        for bad in [
            "",
            "sha256=",
            "sha256=zz",
            &good[7..],
            &good[..60],
            "sha256=ñññññññññññññññññññññññññññññññ1",
        ] {
            assert!(!signed("s3creto", bad, b"{}"), "{bad}");
        }
    }
    #[test]
    fn cada_clase_de_mensaje_se_entiende() {
        let of = |v: Value| {
            let (k, t, f) = read(&v);
            (k, t, f.map(|f| (f.id, f.name, f.lost)))
        };
        assert_eq!(
            of(json!({"type":"text","text":{"body":"Hola"}})),
            (Kind::Text, "Hola".into(), None)
        );
        assert_eq!(
            of(
                json!({"type":"image","image":{"id":"12","mime_type":"image/jpeg","caption":"La barra"}})
            ),
            (
                Kind::Image,
                "La barra".into(),
                Some(("12".into(), "foto.jpg".into(), String::new()))
            )
        );
        let (_, _, file) = of(
            json!({"type":"document","document":{"id":"9","filename":"../../plano\u{202e}.pdf"}}),
        );
        assert_eq!(file.map(|f| f.1), Some("plano.pdf".into()));
        let (_, _, file) =
            of(json!({"type":"audio","audio":{"mime_type":"audio/ogg; codecs=opus"}}));
        assert!(file.is_some_and(|f| f.0.is_empty() && !f.2.is_empty()));
        assert_eq!(
            of(json!({"type":"location","location":{"latitude":41.38,"longitude":2.17,"name":"Bar"}})).1,
            "Bar\n41.380000, 2.170000"
        );
        assert_eq!(
            of(json!({"type":"contacts","contacts":[{"name":{"formatted_name":"Luis"},"phones":[{"phone":"+34 1"}]}]})).1,
            "Luis +34 1"
        );
        assert_eq!(
            of(json!({"type":"interactive","interactive":{"type":"button_reply","button_reply":{"id":"1","title":"Sí"}}})).1,
            "Sí"
        );
        for odd in [
            json!({}),
            json!({"type":"unsupported"}),
            json!({"type":"order","order":7}),
            json!({"type":3}),
        ] {
            assert_eq!(of(odd), (Kind::Hidden, String::new(), None));
        }
    }
}
