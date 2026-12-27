//! Correos rebotados: reconoce el aviso de un servidor, busca el enviado del que habla y anota en él
//! qué ha pasado con cada destinatario.
//!
//! Un aviso lo puede escribir cualquiera. Solo cuenta si cita el Message-ID de un enviado de la misma
//! cuenta, la dirección que da por fallida es una de sus destinatarias y no está en spam ni en la
//! papelera; lo demás se queda como un correo más. El rechazo que da el servidor al enviar (`refused`)
//! sigue el mismo camino.
//!
//! El correo entrante no espera a nada de esto: se apunta que hay un aviso y se mira aparte (`run`),
//! con su original, que se pide al proveedor.
use super::provider::{Fail, Refused};
use super::store::{AccountState, Cat, Fate, Incoming, Mend, Out, Return, Role, SPAM, TRASH, Why};
use super::*;

mod alerts;
mod notice;
mod pages;
mod store;
pub use alerts::{News, Trouble, UNSURE, dismiss, invited, mine, news, resent, seen, seen_all};
pub use alerts::{stuck, uninvited, unseen};
use notice::{Notice, Verdict};
pub use pages::{badge, block, brief, card, fix, notes, refusal, tag, verb, whose};
use store::{annotate, email_of};

/// Lo que se pide del original: un aviso con el correo entero dentro rara vez pasa de unos cientos de KB.
const ORIGINAL: u64 = 2 << 20;
/// Avisos en la lista y, de ellos, los que ya se han leído sin que hablen de ningún envío conocido. Lo que
/// pasa de ahí se deja (`surplus`).
const WAITING: usize = 3000;
const UNKNOWN: usize = 300;
/// Lo que se guarda, como mucho, de uno ya leído. Si dice más, se vuelve a pedir.
const KEPT: usize = 8 << 10;
/// Segundos entre un intento y el siguiente. Al enviado puede faltarle aún su copia en el buzón.
const AGAIN: [i64; 6] = [60, 300, 1800, 7200, 28_800, 86_400];
/// Veces que se empieza a mirar un aviso con el que el programa no llegó a terminar.
const FALLS: u8 = 2;
const DAY: i64 = 86_400;
/// Claves de `estado`: `aviso:<mensaje>` y, si ya se ha leído, `leido:<mensaje>`; `rebote:<dirección>` y
/// `fallo:<persona>|<correo>` (en `alerts`).
const NOTICE: &str = "aviso:";
const READ: &str = "leido:";
const DEAD: &str = "rebote:";

fn read<T: serde::de::DeserializeOwned>(key: &str) -> Option<T> {
    serde_json::from_str(&store().meta(key)?).ok()
}
fn write<T: Serialize>(key: &str, v: &T) {
    if let Ok(s) = serde_json::to_string(v) {
        let _ = store().set_meta(key, &s);
    }
}
fn erase(key: &str) {
    let _ = store().set_meta(key, "");
}

// ── Al entrar un correo ──

/// Lo que hay que saber de un mensaje que entra, recogido antes de guardarlo.
pub struct Arrival {
    from: String,
    date: i64,
    /// Puede ser un aviso de devolución: hay que mirarlo.
    notice: bool,
    /// Trae un informe de entrega, pero lo manda una persona y dice algo: sigue siendo un correo suyo.
    person: bool,
    /// Lo ha escrito alguien desde esa dirección, hasta donde se puede saber: no está en spam.
    heard: bool,
    /// Responde a otro mensaje.
    answers: bool,
    /// Boletines, publicidad y respuestas automáticas: lo dicen sus cabeceras.
    pub bulk: bool,
}
/// ¿Escribe desde esta dirección un servidor de correo, y no una persona?
pub fn automatic(address: &str) -> bool {
    let address = address.to_ascii_lowercase();
    let local = address.split('@').next().unwrap_or_default();
    ["", "mailer-daemon", "mail-daemon", "postmaster"].contains(&local)
        || local.starts_with("microsoftexchange")
}
impl Arrival {
    pub fn of(m: &Incoming) -> Arrival {
        let robot = automatic(&m.from.a);
        let inbound = !m.folder.outbound() && !matches!(m.folder, Role::Trash | Role::Spam);
        let report = m.atts.iter().any(|a| notice::is_report(&a.mime));
        let says = !m.text.trim().is_empty() || !clean::html_text(&m.html).trim().is_empty();
        Arrival {
            from: m.from.a.clone(),
            date: m.date,
            notice: inbound && (robot || report),
            person: !robot && says,
            heard: inbound && !robot,
            answers: !m.irt.is_empty(),
            bulk: m.bulk,
        }
    }
    /// Lo ha escrito un servidor, y no una persona que adjunta un aviso.
    pub fn notice(&self) -> bool {
        self.notice && !self.person
    }
}
/// Un aviso por mirar. Lo que dice va aparte: la lista se repasa cada poco y tiene que ser ligera.
#[derive(Default, Serialize, Deserialize, Clone, Copy)]
#[serde(default)]
struct Wait {
    tries: u8,
    next: i64,
    /// Veces que se ha empezado a mirar sin llegar a terminar.
    fell: u8,
    /// Su cabecera cita un envío reciente de la cuenta.
    cites: bool,
    /// Ya se ha leído, y no habla de ningún envío que se conozca.
    read: bool,
    person: bool,
}
impl Wait {
    /// Cuánto importa: lo primero que se deja es lo que no habla de ningún envío.
    fn rank(&self) -> u8 {
        match (self.cites, self.read) {
            (true, _) => 2,
            (_, false) => 1,
            _ => 0,
        }
    }
}
fn waiting() -> Vec<(String, Wait)> {
    let list = store().metas(NOTICE).unwrap_or_default().into_iter();
    list.filter_map(|(k, v)| Some((k, serde_json::from_str(&v).ok()?)))
        .collect()
}
/// El que sobra, si hay más de los que caben: de los que menos importan, el que más veces se ha mirado.
fn surplus(list: &[(String, Wait)]) -> Option<&str> {
    let unknown = list.iter().filter(|(_, w)| w.rank() == 0).count();
    let worst = |(_, w): &&(String, Wait)| (w.rank(), u8::MAX - w.tries);
    (list.len() > WAITING || unknown > UNKNOWN)
        .then(|| list.iter().min_by_key(worst))?
        .map(|(k, _)| k.as_str())
}
/// No hay que mirarlo más.
fn close(key: &str) {
    erase(key);
    erase(&key.replacen(NOTICE, READ, 1));
}
/// Ha entrado un mensaje nuevo.
pub fn arrived(id: u64, m: &Arrival) {
    // Lo antiguo de una primera lectura no es noticia.
    if m.date < now() - 30 * DAY {
        return;
    }
    if m.notice {
        let cites = matches!(store().msg(id), Ok(Some(x)) if named(&x));
        let person = m.person;
        write(
            &format!("{NOTICE}{id}"),
            &Wait {
                cites,
                person,
                ..Default::default()
            },
        );
        thin()
    }
    if m.heard {
        heard(id, m)
    }
}
/// Deja los avisos que no caben.
fn thin() {
    let list = waiting();
    if let Some(k) = surplus(&list) {
        close(k)
    }
}
/// ¿Cita en su cabecera un envío reciente de la cuenta?
fn named(m: &Msg) -> bool {
    let recent = |s: &Msg| s.date > now() - 30 * DAY;
    let sent = |id: &str| {
        store()
            .sent_as(m.account, id)
            .is_ok_and(|l| l.iter().any(recent))
    };
    let ids = std::iter::once(&m.irt).chain(m.refs.iter().rev().take(3));
    ids.filter(|id| !id.is_empty())
        .any(|id| sent(id) || compose::invitation(m.account, id).is_some())
}
/// Ha escrito alguien desde esa dirección: existe, y lo que tardaba en llegarle le ha llegado. Si contesta a
/// un correo que se daba por devuelto, también ese le llegó.
fn heard(id: u64, m: &Arrival) {
    let mut reached = vec![];
    if m.answers
        && let Ok(Some(new)) = store().msg(id)
    {
        let thread = store().thread(new.thread);
        for s in store().msgs(&thread).unwrap_or_default() {
            let mine = s.outbound() && s.account == new.account;
            let got = |r: &Return| match r.fate {
                Fate::Delayed => r.at <= m.date,
                Fate::Bounced => answers(&new, &s),
                _ => false,
            };
            let got = |r: &Return| r.a == m.from && got(r);
            if !mine || !s.returns.iter().any(got) {
                continue;
            }
            let _ = store().edit(s.id, |s| {
                for r in s.returns.iter_mut().filter(|r| got(r)) {
                    r.fate = Fate::Delivered;
                    r.at = m.date;
                }
            });
            reached.push(s.id);
            alerts::settled(s.id)
        }
    }
    alerts::reached(&m.from, m.date);
    let key = format!("{DEAD}{}", m.from);
    if let Some(mut list) = read::<Vec<Sight>>(&key) {
        list.retain(|s| s.at > m.date && !reached.contains(&s.msg));
        if list.is_empty() {
            erase(&key)
        } else {
            write(&key, &list)
        }
    }
}
/// ¿Responde este mensaje a aquel?
fn answers(new: &Msg, to: &Msg) -> bool {
    !to.mid.is_empty() && (new.irt == to.mid || new.refs.contains(&to.mid))
}
/// ¿Ha contestado ya a este enviado alguien desde esa dirección? Cuándo.
fn answered(s: &Msg, address: &str) -> Option<i64> {
    let thread = store().msgs(&store().thread(s.thread)).ok()?;
    let from = |m: &&Msg| !m.outbound() && m.folder != SPAM && m.from.a == address;
    let mut list = thread.iter().filter(from);
    list.find(|m| answers(m, s)).map(|m| m.date)
}

// ── En segundo plano ──

/// Va en su propia tarea y de uno en uno: ni la bandeja de salida ni la sincronización lo esperan.
pub async fn run(db: Db) {
    for turn in 0u64.. {
        if turn % 1800 == 0 {
            sweep(&db)
        }
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        next(&db).await;
    }
}
/// Mira el aviso al que le toca; antes, los que se sabe que citan un envío.
async fn next(db: &Db) {
    let at = now();
    let due = waiting()
        .into_iter()
        .filter(|(_, w)| w.next <= at)
        .min_by_key(|(_, w)| (!w.cites, w.next));
    let Some((key, mut w)) = due else { return };
    // Con él delante ha caído el programa más de una vez: puede que lo tire él.
    if w.fell >= FALLS {
        return close(&key);
    }
    // El intento se apunta antes de mirarlo. Si algo saliera tan mal que el programa cayera, al arrancar
    // otra vez no volvería a tocarle enseguida, ni para siempre.
    let wait = AGAIN.get(w.tries as usize);
    w.next = at + wait.unwrap_or(&DAY);
    w.tries += 1;
    w.fell += 1;
    write(&key, &w);
    let id = key[NOTICE.len()..].parse().unwrap_or(0);
    let found = tokio::spawn(look(db.clone(), id, w.person)).await;
    let found = found.unwrap_or(Look::Later);
    if found == Look::Done || wait.is_none() {
        return close(&key);
    }
    w.fell = 0;
    w.read |= found == Look::Unknown;
    write(&key, &w);
    thin()
}
/// Espera a que se miren los avisos recién llegados, sin pasar de unos segundos.
pub async fn caught_up() {
    let fresh = || waiting().iter().any(|(_, w)| w.tries == 0 || w.fell > 0);
    for _ in 0..40 {
        if !fresh() {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    }
}
/// Cómo ha ido al mirar un aviso.
#[derive(PartialEq)]
enum Look {
    /// No hay más que mirar.
    Done,
    /// No se ha podido leer.
    Later,
    /// No habla de ningún envío que se conozca. Puede llegar después.
    Unknown,
}
/// Lee el aviso, si falta, y lo aplica.
async fn look(db: Db, id: u64, person: bool) -> Look {
    let Ok(Some(m)) = store().msg(id) else {
        return Look::Done;
    };
    // En spam o en la papelera no se cree, también si se ha movido ahí después.
    if matches!(m.folder, SPAM | TRASH) {
        return Look::Done;
    }
    let Some(a) = store().account(m.account).filter(Account::active) else {
        return Look::Done;
    };
    let key = format!("{READ}{id}");
    let n = match read::<Notice>(&key) {
        Some(n) => n,
        // Sin acceso, o dentro de una espera que ha pedido el proveedor.
        None if a.state == AccountState::Reconnect || a.sync.quota_until > now() => {
            return Look::Later;
        }
        None => match fetch(&a, &m).await {
            Ok(n) => n,
            Err(f) => {
                return match f.code.as_str() {
                    "gone" | "invalid" | "unsupported" | "account" | "large" => Look::Done,
                    _ => Look::Later,
                };
            }
        },
    };
    if n.ids.is_empty() || n.people.is_empty() || settle(&db, &a, &m, &n, person) {
        return Look::Done;
    }
    match serde_json::to_string(&n) {
        Ok(s) if s.len() <= KEPT => {
            let _ = store().set_meta(&key, &s);
        }
        _ => {}
    }
    Look::Unknown
}
/// Lo que dice un aviso, sacado de su original. Si no cabe, porque lleva dentro el correo devuelto
/// con sus adjuntos, basta con el informe de entrega y lo que cita la cabecera.
async fn fetch(a: &Account, m: &Msg) -> Result<Notice, Fail> {
    let lost = |_| Fail::new("invalid");
    match provider::raw(a, m, ORIGINAL).await {
        Ok(raw) => tokio::task::spawn_blocking(move || notice::read(&raw))
            .await
            .map_err(lost),
        Err(f) if f.code == "large" => {
            let body = store().body(m.id).map_err(|_| Fail::new("partial"))?;
            let att = body.atts.iter().find(|x| notice::is_report(&x.mime));
            let part = provider::attachment(a, m, att.ok_or(f)?, mime::PART as u64).await?;
            let mut n = tokio::task::spawn_blocking(move || {
                notice::report(&String::from_utf8_lossy(&part))
            })
            .await
            .map_err(lost)?;
            if n.ids.is_empty() {
                let parent = Some(&m.irt).filter(|x| !x.is_empty());
                n.ids.extend(parent.or(m.refs.last()).cloned());
            }
            Ok(n)
        }
        Err(f) => Err(f),
    }
}
fn people(m: &Msg) -> impl Iterator<Item = &String> {
    m.to.iter().chain(&m.cc).chain(&m.bcc).map(|p| &p.a)
}

// ── El enviado del que habla ──

/// Un envío, con lo que hace falta para saber a quién se le puede contar lo que le pase.
struct Letter<'a> {
    account: &'a Account,
    /// Su mensaje en el almacén; 0 si no lo tiene.
    msg: u64,
    /// Quien lo escribió, si salió del CRM.
    by: String,
    /// La ficha a la que se escribió.
    contact: Option<u64>,
    /// La persona del equipo a la que invita; 0 si no es una invitación.
    invites: u64,
    /// Consta que no iba a nadie más: ninguna otra persona conoce su Message-ID para inventarse un aviso.
    alone: bool,
    /// No llegó a salir: nuestro servidor no admitió a su destinatario.
    unsent: bool,
}
/// Lo que un aviso dice de esta dirección.
fn about(n: &Notice, address: &str, at: i64) -> Option<Return> {
    let is = |a: &String| a == address;
    let to = n.people.iter().find(|v| v.who.iter().any(is));
    let v = to.or_else(|| n.people.iter().find(|v| v.onward.iter().any(is)))?;
    let Verdict {
        fate, why, code, ..
    } = v.clone();
    Some(Return {
        a: address.to_owned(),
        fate,
        // Existe: lo que falla es la otra.
        why: if to.is_some() && !v.onward.is_empty() {
            Why::Onward
        } else {
            why
        },
        at,
        until: if fate == Fate::Delayed {
            // Lo normal es insistir cinco días.
            if v.until > at {
                v.until.min(at + 10 * DAY)
            } else {
                at + 5 * DAY
            }
        } else {
            0
        },
        code,
        detail: v.detail.clone(),
        again: 0,
    })
}
/// Aplica un aviso. Falso si no se conoce ningún envío con lo que cita: puede llegar después. `person`: lo
/// adjunta una persona en un correo suyo, que se queda como está.
fn settle(db: &Database, a: &Account, m: &Msg, n: &Notice, person: bool) -> bool {
    let mut known = false;
    let mut of = 0;
    let mut said: Vec<Return> = vec![];
    // Del mismo envío puede haber dos copias: se cuenta una vez.
    let mut told: Vec<String> = vec![];
    for mid in &n.ids {
        for s in store().sent_as(a.id, mid).unwrap_or_default() {
            known = true;
            // De quien manda el aviso no hay nada que decir: escribe desde esa dirección.
            let others = people(&s).filter(|p| **p != m.from.a);
            let mut list: Vec<Return> = others.filter_map(|p| about(n, p, m.date)).collect();
            if list.is_empty() {
                continue;
            }
            // Quien ya le ha contestado lo ha recibido, diga lo que diga un servidor.
            for r in list.iter_mut().filter(|r| r.fate == Fate::Bounced) {
                if let Some(at) = answered(&s, &r.a) {
                    (r.fate, r.at) = (Fate::Delivered, at)
                }
            }
            of = s.id;
            said = list.clone();
            let mut news = vec![];
            let _ = store().edit(s.id, |s| {
                for r in list {
                    if Return::merge(&mut s.returns, r.clone()) && !told.contains(&r.a) {
                        told.push(r.a.clone());
                        news.push(r)
                    }
                }
            });
            let out = written(&s);
            let alone = |o: &Out| addressees(o).len() == 1;
            let alone = people(&s).count() == 1 && out.as_ref().is_none_or(alone);
            let out = out.unwrap_or_default();
            // Lo que sale de un buzón personal desde otro programa es de su titular.
            let owner = Some(&a.owner).filter(|_| a.personal);
            let letter = Letter {
                account: a,
                msg: s.id,
                contact: out.contact,
                by: [&s.by, &out.author]
                    .into_iter()
                    .chain(owner)
                    .find(|x| !x.is_empty())
                    .cloned()
                    .unwrap_or_default(),
                invites: 0,
                alone,
                unsent: false,
            };
            for r in &news {
                spread(db, &letter, r);
                alerts::raise(&letter, r, m.id);
            }
        }
        // Las invitaciones no dejan copia entre los enviados.
        if !known && let Some(o) = compose::invitation(a.id, mid) {
            known = true;
            let to = addressees(&o).into_iter().next().unwrap_or_default();
            if let Some(r) = about(n, to, m.date) {
                let letter = Letter {
                    account: a,
                    msg: 0,
                    contact: Linker::new(db).find(to),
                    by: o.author.clone(),
                    invites: o.invites,
                    alone: true,
                    unsent: false,
                };
                spread(db, &letter, &r);
                alerts::raise(&letter, &r, m.id);
                said = vec![r];
            }
        }
    }
    if person {
        return known;
    }
    if !said.is_empty() {
        let _ = store().edit(m.id, |m| {
            m.about = of;
            m.returns = said;
            if !m.cat_ok {
                m.cat = Cat::Notice;
            }
        });
    }
    // Se lee junto al correo del que habla.
    if of != 0 {
        let _ = store().gather(m.id, of);
    }
    known
}
/// El correo de la bandeja de salida del que es copia este enviado.
fn written(s: &Msg) -> Option<Out> {
    let outs = store().outs().ok()?;
    outs.into_iter().find(|o| o.sent == s.id)
}
/// Lo que cambia fuera del propio enviado cuando algo no llega: la dirección queda anotada y su ficha
/// lo cuenta.
fn spread(db: &Database, l: &Letter, r: &Return) {
    if r.fate != Fate::Bounced {
        return;
    }
    let card = Linker::new(db).find(&r.a);
    if r.why.dead() {
        let key = format!("{DEAD}{}", r.a);
        let mut list: Vec<Sight> = read(&key).unwrap_or_default();
        let same = |s: &Sight| s.account == l.account.id;
        let alone = l.alone || list.iter().any(|s| same(s) && s.alone);
        list.retain(|s| !same(s));
        list.insert(
            0,
            Sight {
                at: r.at,
                why: r.why,
                account: l.account.id,
                msg: l.msg,
                by: l.by.clone(),
                contact: card.unwrap_or(0),
                alone,
                unsent: l.unsent,
            },
        );
        list.truncate(5);
        write(&key, &list);
    }
    // Lo que pasa en un buzón personal no se cuenta fuera, salvo lo que ya constaba en la ficha.
    let private = l.account.personal;
    if let Some(id) = card.filter(|id| !private || l.contact == Some(*id)) {
        let _ = annotate(db, id, r, l.unsent);
    }
}

// ── Lo que rechaza el servidor al enviar ──

/// Los destinatarios que el servidor ha rechazado de forma definitiva, entre los del correo. Nada si
/// el problema es de la cuenta: su contraseña, su remitente o su cuota.
fn turned_down(f: &Fail, to: &[&str]) -> Vec<Return> {
    let account = matches!(f.code.as_str(), "auth" | "sender" | "limit");
    let ours = |r: &&Refused| !account && r.code >= 500 && to.contains(&r.a.as_str());
    f.refused
        .iter()
        .filter(ours)
        .map(|r| {
            let (why, code) = notice::reason("", &format!("{} {}", r.code, r.text));
            Return {
                a: r.a.clone(),
                fate: Fate::Bounced,
                why,
                at: now(),
                until: 0,
                code,
                detail: notice::tidy(&r.text),
                again: 0,
            }
        })
        .collect()
}
/// Un correo de la bandeja de salida no ha salido porque el servidor no admite a alguno de sus
/// destinatarios. Devuelve a quiénes y por qué.
pub fn refused(db: &Database, a: &Account, o: &Out, f: &Fail) -> Vec<Return> {
    let list = turned_down(f, &addressees(o));
    let letter = Letter {
        account: a,
        msg: 0,
        by: o.author.clone(),
        contact: o.contact,
        invites: o.invites,
        // Lo dice nuestro servidor, y no un correo que ha llegado.
        alone: true,
        unsent: true,
    };
    list.iter()
        .filter(|r| theirs(r))
        .for_each(|r| spread(db, &letter, r));
    list
}
/// Aquí quien contesta es nuestro servidor: solo lo que dice de la dirección se cuenta en su ficha.
fn theirs(r: &Return) -> bool {
    r.why.dead() || r.why == Why::Full
}
fn addressees(o: &Out) -> Vec<&str> {
    let all = o.to.iter().chain(&o.cc).chain(&o.bcc);
    all.map(|p| p.a.as_str()).collect()
}
/// Lo mismo, contado a quien lo escribió. Nada si no hay ningún rechazo definitivo.
pub fn explain(o: &Out, list: &[Return]) -> Option<String> {
    let said = blamed(list)?;
    let nobody = if addressees(o).len() > 1 {
        " para nadie"
    } else {
        ""
    };
    let then = if list.iter().all(|r| r.why.mend() == Mend::Nothing) {
        ""
    } else {
        " Corrígelo y vuelve a enviarlo."
    };
    Some(format!("El correo no ha salido{nobody}. {said}.{then}"))
}
/// Quién lo impide y por qué: «ana@x.es: la dirección no existe».
fn blamed(list: &[Return]) -> Option<String> {
    let said = groups(list.iter())
        .into_iter()
        .map(|(why, who)| match &who[..] {
            [one] => format!("{one}: {}", why.label()),
            [head @ .., last] if who.len() < 4 => {
                format!("{} y {last}: {}", head.join(", "), why.told_all())
            }
            many => format!("{} direcciones: {}", many.len(), why.told_all()),
        });
    let said = said.collect::<Vec<_>>().join("; ");
    (!said.is_empty()).then_some(said)
}
/// Las direcciones, juntas por motivo y en el orden en que salen: doce frases iguales no dicen más que una.
pub fn groups<'a>(list: impl Iterator<Item = &'a Return>) -> Vec<(Why, Vec<&'a str>)> {
    let mut out: Vec<(Why, Vec<&str>)> = vec![];
    for r in list {
        match out.iter_mut().find(|(why, _)| *why == r.why) {
            Some((_, who)) => who.push(&r.a),
            None => out.push((r.why, vec![&r.a])),
        }
    }
    out
}

// ── Direcciones que no existen ──

/// Una vez que una dirección resultó no existir, por cada cuenta desde la que se le escribió.
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Sight {
    pub at: i64,
    pub why: Why,
    account: u64,
    msg: u64,
    by: String,
    /// La ficha que tenía esa dirección; 0 si ninguna. Al corregirla deja de contar.
    contact: u64,
    /// Aquel correo no iba a nadie más.
    alone: bool,
    /// No llegó a salir: lo rechazó el servidor al enviarlo.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unsent: bool,
}
impl Sight {
    fn stale(&self, db: &Database, address: &str) -> bool {
        store().account(self.account).is_none()
            || (self.contact != 0
                && matches!(email_of(db, self.contact),
                    Ok(e) if e.as_deref().unwrap_or_default() != address))
    }
}
/// ¿Es esta la persona que lo escribió? En «Ver como», nunca: quien mira con los ojos de otra persona no ve lo
/// que esa persona sabe por ser suyo.
fn wrote(me: &Me, by: &str) -> bool {
    !me.login.is_empty() && by == me.login && !team::preview()
}
/// Lo que conviene saber antes de volver a escribir a esta dirección: avisa, no impide nada. Solo si la
/// persona ya podía saberlo, porque lo envió ella, porque ve el enviado o porque ve su ficha.
pub fn known(db: &Database, me: &Me, address: &str) -> Option<Sight> {
    let address = address.trim().to_ascii_lowercase();
    let list: Vec<Sight> = read(&format!("{DEAD}{address}"))?;
    let shared = |s: &Sight| store().account(s.account).is_some_and(|a| !a.personal);
    list.into_iter().find(|s| {
        !s.stale(db, &address)
            && (wrote(me, &s.by)
                || me.msg(s.msg).is_some()
                || (shared(s) && me.people.values().any(|c| c.email == address)))
    })
}
/// Lo mismo de la dirección de una ficha, para quien ya la está viendo.
pub fn on_card(db: &Database, c: &Contact) -> Option<Sight> {
    if !ready() || c.email.is_empty() {
        return None;
    }
    let address = c.email.to_ascii_lowercase();
    let me = Me {
        login: team::login(),
        ..Default::default()
    };
    let list: Vec<Sight> = read(&format!("{DEAD}{address}"))?;
    list.into_iter().find(|s| {
        let shared = store().account(s.account).is_some_and(|a| !a.personal);
        !s.stale(db, &address) && (shared || wrote(&me, &s.by))
    })
}
/// El último correo a esta ficha que no ha llegado o que tarda, entre los que ve la persona.
fn last(me: &Me, c: &Contact) -> Option<Msg> {
    let since = now() - 60 * DAY;
    let mut ids = vec![];
    store().scan(|r| {
        if r.contact == c.id && r.is(crate::mail::store::OUTBOUND) && me.vis.sees(r) {
            ids.push(r.id)
        }
        r.date >= since && ids.len() < 200
    });
    let mut list = store().msgs(&ids).ok()?;
    list.retain(|m| pending(m, c));
    list.into_iter().max_by_key(|m| (m.date, m.id))
}
/// Lo mismo entre los que escribió la persona, para quien envía desde un buzón que no puede consultar.
fn own(me: &Me, c: &Contact) -> Option<Msg> {
    let since = now() - 60 * DAY;
    let outs = store().outs().ok()?.into_iter();
    outs.filter(|o| wrote(me, &o.author) && o.sent != 0 && o.updated >= since)
        .filter(|o| addressees(o).contains(&c.email.as_str()))
        .filter_map(|o| store().msg(o.sent).ok().flatten())
        .find(|m| pending(m, c))
}
/// El correo a esta ficha que se quedó sin salir y que la persona puede corregir: es suyo y conserva lo escrito.
fn held(me: &Me, c: &Contact) -> Option<u64> {
    let outs = store().outs().ok()?.into_iter();
    outs.filter(|o| wrote(me, &o.author) && o.state == OutState::Failed)
        .filter(|o| addressees(o).contains(&c.email.as_str()))
        .max_by_key(|o| o.updated)
        .map(|o| o.id)
}
/// ¿Sigue sin llegarle a esta ficha?
fn pending(m: &Msg, c: &Contact) -> bool {
    let of = |r: &Return| r.a == c.email && (r.open() || r.late());
    m.returns.iter().any(of)
}
/// Olvida lo apuntado de un contacto que se borra: los avisos de sus correos y si su dirección existe.
pub fn bury(t: &super::store::Trail, card: u64, address: &str) {
    for id in &t.msgs {
        erase(&format!("{NOTICE}{id}"));
        erase(&format!("{READ}{id}"));
    }
    if !address.is_empty() {
        erase(&format!("{DEAD}{address}"))
    }
    alerts::bury(t, card, address);
}
/// Quita lo que ya no sirve: direcciones corregidas, cuentas eliminadas e invitaciones de hace un mes.
pub fn sweep(db: &Database) {
    alerts::sweep();
    compose::sweep();
    for (k, v) in store().metas(DEAD).unwrap_or_default() {
        let before: Vec<Sight> = serde_json::from_str(&v).unwrap_or_default();
        let mut list = before.clone();
        list.retain(|s| !s.stale(db, &k[DEAD.len()..]));
        if list.is_empty() {
            erase(&k)
        } else if list.len() < before.len() {
            write(&k, &list)
        }
    }
}
#[cfg(test)]
mod tests;
