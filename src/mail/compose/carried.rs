//! El presupuesto que lleva un correo: si se puede mandar, su PDF y que quede marcado como «Enviado».
//!
//! La ficha está en una base y el correo en otra, y no se pueden guardar a la vez. Primero entra el correo en
//! la salida y después se marca el presupuesto, sin esperas entre medias (`compose::queue`). Si no se puede
//! marcar, el correo vuelve a ser un borrador. Si el programa cae justo entre las dos cosas, el presupuesto
//! sigue en borrador y `halted` no deja que el correo salga: así nunca se da por enviado lo que no está en la
//! salida, ni sale un presupuesto que aún se puede cambiar.
use super::*;
use crate::mail::store::{Carried, Return};
use sha2::{Digest, Sha256};

/// ¿Puede la persona mandar por correo los presupuestos de esta ficha? Hace falta a la vez lo que pide marcarlos
/// como «Enviado», lo que pide descargar su PDF y lo que pide enviar un correo nuevo.
fn may_carry(c: &Contact) -> bool {
    let on = |a| team::on(M::Presupuestos, a, c);
    may_send(Kind::New) && on(A::Aprobar) && on(A::Descargar) && team::priced(M::Presupuestos, c)
}
/// Cómo puede la persona mandar un presupuesto por correo desde el CRM.
pub enum Way {
    /// No le toca, o no está para enviarlo.
    Shut,
    /// Le toca, pero no tiene ninguna cuenta con la que hacerlo. Dice qué falta.
    Missing(&'static str),
    /// La dirección de la pantalla.
    Open(String),
}
pub fn way(c: &Contact, index: usize) -> Way {
    let sendable = |q: &&Quote| matches!(q.status, QuoteStatus::Draft | QuoteStatus::Sent);
    if !ready() || c.quotes.get(index).filter(sendable).is_none() || !may_carry(c) {
        return Way::Shut;
    }
    match lacking(&writers()) {
        Some(text) => Way::Missing(text),
        None => Way::Open(format!(
            "/crm/buzon/redactar?ct={}&presupuesto={index}",
            c.id
        )),
    }
}
/// Lo que les falta a estas cuentas para mandar un PDF.
pub(super) fn lacking(list: &[Account]) -> Option<&'static str> {
    if list.is_empty() {
        Some("No tienes ninguna cuenta de correo desde la que enviar.")
    } else if !list.iter().any(|a| a.caps.send_attachments) {
        Some("Ninguna de tus cuentas de correo admite adjuntos, y el presupuesto va en PDF.")
    } else {
        None
    }
}
/// La ficha y el presupuesto de un correo que la persona puede mandar.
fn load(db: &Database, o: &Out) -> Result<(Contact, Quote), Refusal> {
    let k = o.quote.as_ref().ok_or(Refusal::Missing)?;
    let c = reach(db, o.contact.unwrap_or(0))?;
    let q = c.quotes.get(k.index).filter(|q| q.number == k.number);
    let q = q.cloned().ok_or(Refusal::Missing)?;
    Ok((c, q))
}
fn reach(db: &Database, id: u64) -> Result<Contact, Refusal> {
    let c = contacts::find(db, id).map_err(|why| match why {
        contacts::Refusal::Missing => Refusal::Missing,
        contacts::Refusal::Broken => Refusal::Broken,
    })?;
    may_carry(&c).then_some(c).ok_or(Refusal::Forbidden)
}
/// Pone en un correo nuevo el presupuesto que va a llevar. `heeded`: cómo estaba cuando se abrió la pantalla.
pub(super) fn bind(
    db: &Database,
    o: &mut Out,
    card: u64,
    index: usize,
    heeded: &str,
) -> Result<(Contact, Quote), Refusal> {
    let c = reach(db, card)?;
    let q = c.quotes.get(index).cloned().ok_or(Refusal::Missing)?;
    o.contact = Some(c.id);
    o.quote = Some(Carried {
        index,
        number: q.number.clone(),
        ..Default::default()
    });
    noted(db, o, heeded);
    Ok((c, q))
}
/// Correo nuevo con un presupuesto: a quién va, el asunto y lo que se propone escribir.
pub(super) fn begin(db: &Database, o: &mut Out, q: &Open) -> Result<Vec<String>, Refusal> {
    let index = q.presupuesto.ok_or(Refusal::Missing)?;
    let (c, q) = bind(db, o, q.ct, index, "")?;
    // La dirección de hoy; la que tenía al hacer el presupuesto, solo si la ficha se ha quedado sin ella.
    let (name, before) = q.recipient(&c);
    if address_ok(&c.email) {
        o.to = vec![Addr::new(&c.name, &c.email)];
    } else if address_ok(before) {
        o.to = vec![Addr::new(name, before)];
    }
    o.subject = format!("Presupuesto {}", q.number);
    Ok(letter(&c, &q))
}
/// Lo que se propone escribir, párrafo a párrafo. Sin tú ni usted, para que valga con cualquier cliente.
fn letter(c: &Contact, q: &Quote) -> Vec<String> {
    let mut what = format!(
        "Adjuntamos el presupuesto {}, por un total de {}",
        q.number,
        web::amount(q.total)
    );
    what += if q.tax > 0 { " (IVA incluido)." } else { "." };
    if let Ok(end) = q.expires.parse::<NaiveDate>() {
        what += &format!(" Es válido hasta el {}.", crate::dates::long(end))
    }
    vec![
        format!("Hola, {}:", c.name.trim()),
        what,
        "Para cualquier duda o cambio, basta con responder a este correo.".into(),
    ]
}
pub(super) fn file_name(number: &str) -> String {
    files::safe_name(&format!("Presupuesto-{number}.pdf"))
}

// ── Que no haya cambiado mientras se escribía ──

/// Marca con la que se recuerda cómo estaba el presupuesto. Cambia si se toca, si cambia de estado o si se manda
/// en otro correo.
fn token(id: u64, q: &Quote) -> String {
    let outs = store().outs().unwrap_or_default().into_iter();
    let other = outs.filter(|o| holds(o, id, &q.number) && under_way(o.state));
    let last = other.map(|o| o.id).max().unwrap_or(0);
    let text = serde_json::to_string(q).unwrap_or_default();
    let hash = Sha256::digest(format!("{last}|{text}"));
    format!("presupuesto:{}", &format!("{hash:x}")[..16])
}
/// La de este momento, para quien está viendo la pantalla. Vacía si el correo no lleva un presupuesto.
pub(super) fn current(db: &Database, o: &Out) -> String {
    load(db, o).map_or(String::new(), |(c, q)| token(c.id, &q))
}
/// Apunta cómo estaba el presupuesto si es así como lo ha visto quien escribe.
pub(super) fn noted(db: &Database, o: &mut Out, heeded: &str) {
    let now = current(db, o);
    if let Some(k) = &mut o.quote
        && (heeded.is_empty() || heeded.split_whitespace().any(|h| h == now))
    {
        k.seen = now
    }
}
/// ¿Ha cambiado el presupuesto desde que se escribió este correo?
pub(super) fn stale(db: &Database, o: &Out) -> Option<String> {
    let (c, q) = load(db, o).ok()?;
    let seen = &o.quote.as_ref()?.seen;
    (*seen != token(c.id, &q)).then(|| changed(&q))
}
fn changed(q: &Quote) -> String {
    match q.status {
        // Uno enviado ya no se puede tocar: lo que ha cambiado es que alguien lo ha mandado.
        QuoteStatus::Sent => format!(
            "{} se ha marcado como «Enviado», o ha salido en otro correo, mientras escribías este. ¿Seguro que quieres enviarlo?",
            q.number
        ),
        _ => format!(
            "{} ha cambiado mientras escribías: ahora son {}. Mira el PDF y lo que dice el correo antes de enviarlo",
            q.number,
            web::amount(q.total)
        ),
    }
}

// ── Enviarlo ──

/// Por qué no se envía un presupuesto que ya no está en juego.
pub(super) fn closed(q: &Quote) -> Option<String> {
    let done = !matches!(q.status, QuoteStatus::Draft | QuoteStatus::Sent);
    let state = q.status.text().to_lowercase();
    done.then(|| format!("{} ya está {state} y no se envía otra vez", q.number))
}
/// Qué impide mandar el presupuesto, o conviene mirar antes.
pub(super) fn faults(db: &Database, o: &Out, r: &Review) -> Vec<Fault> {
    let Some(k) = &o.quote else {
        return vec![];
    };
    let no = |text: &str| Fault::general(Refusal::Rejected, text);
    let (c, q) = match load(db, o) {
        Ok(x) => x,
        Err(Refusal::Broken) => {
            let text = "No se ha podido leer la ficha del cliente. Vuelve a intentarlo";
            return vec![Fault::general(Refusal::Broken, text)];
        }
        Err(_) => {
            let text = format!("Ya no puedes enviar el presupuesto {}", k.number);
            return vec![Fault::general(Refusal::Forbidden, &text)];
        }
    };
    if let Some(text) = closed(&q) {
        return vec![no(&text)];
    }
    let edit = q.status == QuoteStatus::Draft && team::on(M::Presupuestos, A::Editar, &c);
    let fix = |label| edit.then(|| (format!("/crm/p/{}/{}", c.id, k.index), label));
    let mut out = vec![];
    if q.expired() {
        let after = match q.status {
            QuoteStatus::Draft => "Pon otra fecha en «Condiciones y validez»",
            _ => "Ya no se puede cambiar: haz un presupuesto nuevo",
        };
        let text = format!(
            "La validez de {} pasó el {}. {after}",
            q.number,
            ui::date(&q.expires)
        );
        out.push(Fault {
            link: fix("Cambiar la validez"),
            ..no(&text)
        })
    }
    if q.lines().iter().all(|l| l.item.trim().is_empty()) {
        let text = format!("{} no tiene ningún concepto", q.number);
        out.push(Fault {
            link: fix("Añadir los conceptos"),
            ..no(&text)
        })
    }
    if r.plan.is_some() {
        let text = "Un presupuesto se envía al momento: no se puede programar";
        out.push(Fault::rejected(Field::When, text))
    }
    let now = token(c.id, &q);
    if out.is_empty() && !r.heeded.split_whitespace().any(|h| h == now) {
        out.push(Fault {
            asks: now,
            ..no(&changed(&q))
        })
    }
    out
}
/// Lo que hace falta para mandar el presupuesto, ya preparado.
pub(super) struct Paper {
    att: Att,
    /// Está en borrador: hay que marcarlo como «Enviado».
    pub(super) draft: bool,
}
/// Hace el PDF definitivo, con el presupuesto como está ahora. Nada si el correo no lleva ninguno.
pub(super) fn paper(db: &Database, o: &Out) -> Result<Option<Paper>, Fault> {
    let Some(k) = &o.quote else {
        return Ok(None);
    };
    let broken = |text: &str| Fault::general(Refusal::Broken, text);
    let (c, q) = load(db, o)
        .map_err(|_| broken("No se ha podido leer el presupuesto. Vuelve a intentarlo"))?;
    let data = pdf::offer(&c, &q)
        .map_err(|_| broken("No se ha podido hacer el PDF del presupuesto. Vuelve a intentarlo"))?;
    let mut o = o.clone();
    strip(&mut o);
    draft::add_att(&mut o, &file_name(&k.number), &data)
        .map_err(|e| Fault::rejected(Field::Files, &e))?;
    let att = o.atts.pop().ok_or_else(|| broken("Falta el PDF"))?;
    let draft = q.status == QuoteStatus::Draft;
    Ok(Some(Paper { att, draft }))
}
impl Paper {
    /// Lo pone el primero de los adjuntos, en lugar del que hubiera de un intento anterior.
    pub(super) fn put(self, o: &mut Out) {
        strip(o);
        if let Some(k) = &mut o.quote {
            k.file = self.att.sha.clone();
            k.marks |= self.draft;
        }
        o.atts.insert(0, self.att)
    }
}
/// ¿Es este adjunto el PDF del presupuesto? No lo ha puesto la persona, y se rehace en cada envío.
pub(super) fn is_paper(o: &Out, a: &Att) -> bool {
    let file = o.quote.as_ref().map_or("", |k| &k.file);
    !file.is_empty() && a.sha == file
}
fn strip(o: &mut Out) {
    let Some(k) = &mut o.quote else { return };
    let file = std::mem::take(&mut k.file);
    if !file.is_empty() {
        o.atts.retain(|a| a.sha != file)
    }
}
/// Marca el presupuesto como «Enviado», con su seguimiento. El correo ya está en la salida.
pub(super) fn mark(db: &Database, o: &Out) -> Res<()> {
    let k = o.quote.as_ref().ok_or("Falta el presupuesto")?;
    let sent = Action {
        op: Op::QuoteStatus,
        id: o.contact.unwrap_or(0),
        index: k.index,
        status: QuoteStatus::Sent.text().into(),
        ..Default::default()
    };
    cards::change(db, sent).map(|_| ())
}
/// Lo que se dice al enviarlo, con lo demás que hubiera que decir.
pub(super) fn said(o: &Out, more: Told) -> Told {
    let n = o.quote.as_ref().map_or("", |k| &k.number);
    let text = format!("{n} queda marcado como «Enviado»");
    match more.text.as_str() {
        "" => Told::good(&text),
        also => Told {
            text: format!("{text}. {also}"),
            good: more.good,
        },
    }
}
/// Un correo anterior con este presupuesto que no llegó, y que la persona puede repetir: con este queda arreglado.
/// 0 si no hay ninguno.
pub(super) fn first(me: &Me, o: &Out) -> u64 {
    let Some((k, id)) = o.quote.as_ref().zip(o.contact) else {
        return 0;
    };
    let mut outs = store().outs().unwrap_or_default();
    outs.retain(|x| x.sent != 0 && x.id != o.id && holds(x, id, &k.number));
    let lost = |m: &Msg| m.returns.iter().any(Return::open) && past(me, m.id).is_some();
    let mut copies = outs.iter().filter_map(|x| store().msg(x.sent).ok()?);
    copies.find(lost).map_or(0, |m| m.id)
}

// ── Lo que pasa después ──

/// ¿Lleva este correo el presupuesto? También si se adjuntó a mano o si reenvía otro que lo llevaba.
fn holds(o: &Out, card: u64, number: &str) -> bool {
    let named = |a: &Att| a.name == file_name(number);
    o.contact == Some(card)
        && match &o.quote {
            Some(k) => k.number == number,
            None => o.atts.iter().any(named),
        }
}
/// Ha salido, está saliendo o no se sabe.
fn under_way(s: OutState) -> bool {
    matches!(
        s,
        OutState::Scheduled | OutState::Sending | OutState::Sent | OutState::Unsure
    )
}
/// Por qué no puede salir un correo al que le ha llegado la hora: su presupuesto no quedó marcado.
pub(super) fn halted(db: &Database, o: &Out) -> Option<String> {
    let k = o.quote.as_ref()?;
    let n = &k.number;
    let why = match store::quote_status(db, o.contact.unwrap_or(0), k.index, n) {
        Ok(Some(QuoteStatus::Draft)) => format!("{n} no quedó marcado como «Enviado»"),
        Ok(Some(_)) => return None,
        Ok(None) => format!("{n} ya no está en la ficha"),
        Err(_) => format!("No se ha podido leer {n}"),
    };
    Some(format!(
        "{why}, así que el correo no ha salido. Repásalo y vuelve a enviarlo."
    ))
}
/// ¿Hay otro correo, además de este, que haya llevado el presupuesto al cliente?
fn elsewhere(o: &Out, number: &str) -> bool {
    let id = o.contact.unwrap_or(0);
    let outs = store().outs().unwrap_or_default();
    outs.iter()
        .any(|x| x.id != o.id && under_way(x.state) && holds(x, id, number))
}
/// El correo se ha parado antes de salir: si fue el que marcó el presupuesto, vuelve a ser un borrador. Devuelve
/// lo que haya que decir.
pub(super) fn unmark(db: &Database, o: &Out) -> Told {
    let Some(k) = o.quote.as_ref().filter(|k| k.marks) else {
        return Told::default();
    };
    let n = &k.number;
    if elsewhere(o, n) {
        return Told::default();
    }
    match cards::recall(db, o.contact.unwrap_or(0), k.index, n) {
        Ok(()) => {
            let _ = store().move_out(o.id, &OutState::EDITABLE, |o| {
                if let Some(k) = &mut o.quote {
                    k.marks = false
                }
            });
            Told::good(&format!(
                "El correo no ha salido y {n} vuelve a ser un borrador"
            ))
        }
        Err(e) => Told::bad(&format!(
            "El correo no ha salido, pero {n} sigue marcado como «Enviado». {e}"
        )),
    }
}
/// Lo que hay que saber al descartar un correo que marcó su presupuesto y no llegó a salir.
pub(super) fn orphan(o: &Out) -> Option<String> {
    let k = o.quote.as_ref().filter(|k| k.marks)?;
    (!under_way(o.state) && !elsewhere(o, &k.number)).then(|| {
        format!(
            "Descartado. {} sigue marcado como «Enviado», aunque este correo no ha salido",
            k.number
        )
    })
}
/// El último intento de mandar un presupuesto por correo.
pub(super) struct Trip {
    pub(super) o: Out,
    /// Su copia de Enviados, donde se anota si rebota.
    pub(super) copy: Option<Msg>,
}
/// El de cada uno de estos presupuestos de una ficha. `due` es cuándo se quiso enviar: no cambia aunque después
/// se siga escribiendo en él.
pub(super) fn last(card: u64, numbers: &[&str]) -> Vec<Option<Trip>> {
    let mut outs = store().outs().unwrap_or_default();
    outs.retain(|o| {
        let marks = o.quote.as_ref().is_some_and(|k| k.marks);
        o.contact == Some(card) && (o.due > 0 || marks)
    });
    let one = |n: &&str| {
        let ours = outs.iter().filter(|o| holds(o, card, n));
        let o = ours.max_by_key(|o| (o.due, o.id))?.clone();
        let copy = store().msg(o.sent).ok().flatten().filter(|_| o.sent != 0);
        Some(Trip { o, copy })
    };
    numbers.iter().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    fn quote(number: &str, status: QuoteStatus) -> Quote {
        let mut q: Quote = serde_json::from_value(serde_json::json!({
            "number": number, "date": "2026-12-24", "item": "Web", "qty": 1, "unit": 100_000, "rate": 21,
            "tax": 21_000, "total": 121_000, "status": "Borrador", "extra": []
        }))
        .unwrap();
        q.status = status;
        q
    }
    fn carrying(number: &str) -> Out {
        Out {
            contact: Some(1),
            quote: Some(Carried {
                number: number.into(),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    fn att(name: &str, sha: &str) -> Att {
        Att {
            name: name.into(),
            sha: sha.into(),
            ..Default::default()
        }
    }
    #[test]
    fn el_texto_dice_lo_que_hay_y_nada_mas() {
        let c = Contact {
            name: " Marta Ferrer ".into(),
            ..Default::default()
        };
        let mut q = quote("P-0001-001", QuoteStatus::Draft);
        let text = letter(&c, &q);
        assert_eq!(text[0], "Hola, Marta Ferrer:");
        assert_eq!(
            text[1],
            "Adjuntamos el presupuesto P-0001-001, por un total de 1.210,00 € (IVA incluido)."
        );
        q.expires = "2027-01-15".into();
        (q.tax, q.total) = (0, 100_000);
        assert_eq!(
            letter(&c, &q)[1],
            "Adjuntamos el presupuesto P-0001-001, por un total de 1.000,00 €. Es válido hasta el 15 de enero de 2027."
        );
    }
    #[test]
    fn solo_se_manda_el_que_esta_en_juego() {
        let of = |s| closed(&quote("P-1", s));
        assert_eq!(of(QuoteStatus::Draft), None);
        assert_eq!(of(QuoteStatus::Sent), None);
        let said = of(QuoteStatus::Accepted);
        assert_eq!(
            said.as_deref(),
            Some("P-1 ya está aceptado y no se envía otra vez")
        );
        assert!(of(QuoteStatus::Rejected).is_some());
    }
    #[test]
    fn el_pdf_va_el_primero_y_sustituye_al_anterior() {
        let mut o = carrying("P-1");
        o.atts.push(att("planos.pdf", "aa"));
        let paper = |sha: &str, draft| Paper {
            att: att("Presupuesto-P-1.pdf", sha),
            draft,
        };
        paper("p1", true).put(&mut o);
        paper("p2", false).put(&mut o);
        let shas: Vec<&str> = o.atts.iter().map(|a| a.sha.as_str()).collect();
        assert_eq!(shas, ["p2", "aa"]);
        assert!(is_paper(&o, &o.atts[0]) && !is_paper(&o, &o.atts[1]));
        // Que lo marcó este correo no se olvida al repetirlo.
        assert!(o.quote.as_ref().unwrap().marks);
        // Sin PDF hecho todavía, ninguno de los adjuntos lo es.
        assert!(!is_paper(&carrying("P-1"), &att("a.pdf", "")));
    }
    #[test]
    fn se_sabe_que_correo_llevo_cada_presupuesto() {
        let o = carrying("P-1");
        assert!(holds(&o, 1, "P-1") && !holds(&o, 1, "P-2") && !holds(&o, 2, "P-1"));
        // Uno escrito aparte, al que se le adjuntó desde «Documentos del CRM».
        let mut o = Out {
            contact: Some(1),
            ..Default::default()
        };
        assert!(!holds(&o, 1, "P-1"));
        o.atts.push(att("Presupuesto-P-1.pdf", "aa"));
        assert!(holds(&o, 1, "P-1"));
    }
    #[test]
    fn no_sale_un_correo_cuyo_presupuesto_no_quedo_marcado() {
        let backend = redb::backends::InMemoryBackend::new();
        let db = Database::builder().create_with_backend(backend).unwrap();
        let put = |list: Vec<Quote>| {
            let c = Contact {
                id: 1,
                quotes: list,
                ..Default::default()
            };
            let tx = db.begin_write().unwrap();
            let row = serde_json::to_string(&c).unwrap();
            let mut t = tx.open_table(TABLE).unwrap();
            t.insert(1, row.as_str()).unwrap();
            drop(t);
            tx.commit().unwrap()
        };
        let o = carrying("P-1");
        put(vec![quote("P-1", QuoteStatus::Draft)]);
        assert_eq!(
            halted(&db, &o).as_deref(),
            Some(
                "P-1 no quedó marcado como «Enviado», así que el correo no ha salido. Repásalo y vuelve a enviarlo."
            )
        );
        for done in [QuoteStatus::Sent, QuoteStatus::Accepted] {
            put(vec![quote("P-1", done)]);
            assert_eq!(halted(&db, &o), None);
        }
        put(vec![quote("P-2", QuoteStatus::Sent)]);
        assert!(halted(&db, &o).unwrap().contains("ya no está en la ficha"));
        // Un correo sin presupuesto no se mira.
        assert_eq!(halted(&db, &Out::default()), None);
    }
    #[test]
    fn un_correo_sin_presupuesto_se_guarda_como_siempre() {
        let plain = serde_json::to_string(&Out::default()).unwrap();
        assert!(!plain.contains("\"quote\""), "{plain}");
        let back: Out = serde_json::from_str(&plain).unwrap();
        assert!(back.quote.is_none());
        let kept = serde_json::to_value(carrying("P-1")).unwrap();
        let bare = serde_json::json!({"index": 0, "number": "P-1", "seen": ""});
        assert_eq!(kept["quote"], bare);
    }
}
