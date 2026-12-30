//! La agenda de cada persona en su Google Calendar, en los dos sentidos: lo del CRM sale allí, y lo que
//! allí se mueve, se cambia o se borra, se cambia aquí.
//!
//! El CRM solo toca un calendario que crea él mismo, «PulsePyme», y Google no le deja ver los demás. La
//! autorización la guarda el conector de Google, un proceso aparte con red; aquí se decide qué escribir y
//! qué hacer con lo que llega.
//!
//! De cada cita se recuerda cómo quedó la última vez que las dos partes estaban de acuerdo (`Known`). Lo que
//! ha cambiado en Google se aplica en el CRM con los permisos de la persona; si aquí también se había
//! cambiado, vale lo del CRM. Después se escribe en Google lo que falte para que diga lo mismo.
use super::*;
use mail::provider::{self, Fail};
use mail::store::Operator;
use serde_json::{Value, json};
use sha2::Digest;
use std::collections::BTreeMap;

mod pages;
mod store;
pub use pages::{act, returned, whose};
pub(crate) use pages::{card, going, loose};
pub use store::STATE;

/// Cada cuánto se mira, en segundos.
const EVERY: u64 = 60;
/// Las citas de hace más tiempo se quedan en Google como estén.
const OLD: i64 = 30;
/// Las que caben en un calendario.
const ROOM: usize = 1000;
/// Si desaparecen más de golpe, no se cancelan: lo normal es que haya sido un error.
const CROWD: usize = 10;
/// Las que esperan a que se diga con quién son.
const WAITING: usize = 100;
/// Cuántas se escriben en cada petición, y cuántas peticiones en cada vuelta.
const BATCH: usize = 25;
const TURNS: usize = 12;

/// Lo que ha elegido una persona para su Google Calendar.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Choice {
    /// Todo lo que ve, y no solo lo que lleva.
    all: bool,
    /// Sin nombres ni textos.
    bare: bool,
}
/// Cuándo es una cita, en hora local. Sin hora, es de todo el día.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
struct When {
    day: String,
    time: String,
    minutes: u16,
}
/// Una cita que está en los dos sitios, como quedó al coincidir. De sus textos solo se guarda la huella.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    id: String,
    etag: String,
    card: u64,
    #[serde(flatten)]
    when: When,
    title: String,
    place: String,
    /// Los detalles que se escribieron. Vacío, si solo lleva el enlace a la ficha.
    about: String,
    /// La persona la ha quitado de su calendario ya hecha: no se le vuelve a poner.
    hidden: bool,
}
/// Una cita apuntada en Google que todavía no es de ningún contacto.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Loose {
    id: String,
    etag: String,
    title: String,
    place: String,
    #[serde(flatten)]
    when: When,
    /// Los correos de quienes están invitados: ayudan a saber con quién es.
    people: Vec<String>,
}
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Link {
    cursor: String,
    /// Por el identificador de la actividad.
    known: BTreeMap<String, Known>,
    loose: Vec<Loose>,
    /// La última vez que fue bien.
    at: i64,
    /// Por qué no va, con el código del conector.
    fault: String,
    fails: u32,
    next: i64,
    /// Cuántas se han vuelto a poner porque desaparecieron de golpe.
    revived: usize,
    /// Cambia cuando un identificador ya no se puede volver a usar.
    salt: u32,
}
/// Lo que cuenta Google de una cita.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Told {
    id: String,
    etag: String,
    uid: String,
    gone: bool,
    title: String,
    place: String,
    repeats: bool,
    day: String,
    start: String,
    end: String,
    people: Vec<String>,
}
impl Told {
    fn when(&self) -> Option<When> {
        if self.start.is_empty() {
            let day = self.day.parse::<NaiveDate>().ok()?;
            return Some(When {
                day: day.to_string(),
                ..Default::default()
            });
        }
        let read = |v: &str| chrono::DateTime::parse_from_rfc3339(v).ok();
        let start = read(&self.start)?;
        let long = read(&self.end).map_or(30, |end| (end - start).num_minutes());
        let start = start.with_timezone(&Local);
        Some(When {
            day: start.date_naive().to_string(),
            time: start.format("%H:%M").to_string(),
            minutes: long.clamp(1, 1440) as u16,
        })
    }
}
/// Una actividad del CRM, como tiene que verse en Google.
struct Want {
    uid: String,
    card: u64,
    when: When,
    title: String,
    place: String,
    about: String,
}
impl Want {
    fn of(c: &Contact, t: &Task, bare: bool) -> Self {
        let slot = t.slot();
        Want {
            uid: t.uid.clone(),
            card: c.id,
            when: when(t),
            // Se corta aquí, y no al escribirla, para comparar luego con lo mismo que tiene Google.
            title: format!("{}{}", if t.done { "✓ " } else { "" }, title(c, t, bare))
                .chars()
                .take(TITLE)
                .collect(),
            place: if bare {
                String::new()
            } else {
                slot.place.into()
            },
            about: if bare { String::new() } else { super::about(c) },
        }
    }
    fn same(&self, k: &Known) -> bool {
        self.when == k.when
            && mark(&self.title) == k.title
            && mark(&self.place) == k.place
            && self.details() == k.about
    }
    /// La huella de los detalles. Sin ellos, nada: así no se reescribe lo que ya estaba.
    fn details(&self) -> String {
        if self.about.is_empty() {
            String::new()
        } else {
            mark(&self.about)
        }
    }
    fn known(&self, id: String, etag: String) -> Known {
        Known {
            id,
            etag,
            card: self.card,
            when: self.when.clone(),
            title: mark(&self.title),
            place: mark(&self.place),
            about: self.details(),
            hidden: false,
        }
    }
    /// Lo que se le pide al conector. `before`, si ya está en Google.
    fn item(&self, id: &str, before: Option<&Known>) -> Value {
        let mut v = json!({
            "id": id, "uid": self.uid, "title": self.title, "place": self.place,
            "new": before.is_none(), "etag": before.map_or("", |k| &k.etag),
            // Si ha invitado a alguien desde Google, que se entere de que cambia el día o el sitio; de lo
            // demás, no.
            "tell": before.is_some_and(|k| !k.when.day.is_empty() && (k.when != self.when || k.place != mark(&self.place))),
            // Al cambiar los detalles se renuevan los nuestros, sin tocar lo que haya escrito la persona.
            "renote": before.is_some_and(|k| k.about != self.details()),
            "note": format!("{}Ficha en el CRM: {}/crm/f/{}", self.about, origin(), self.card),
        });
        let day = self.when.day.parse::<NaiveDate>().unwrap_or_default();
        match span(day, &self.when) {
            Some((start, end)) => {
                let stamp = |t: NaiveDateTime| t.format("%Y-%m-%dT%H:%M:%SZ").to_string();
                (v["start"], v["end"]) = (json!(stamp(start)), json!(stamp(end)))
            }
            None => {
                let next = day.succ_opt().unwrap_or(day);
                (v["day"], v["until"]) = (json!(day.to_string()), json!(next.to_string()))
            }
        }
        v
    }
}
fn when(t: &Task) -> When {
    let slot = t.slot();
    When {
        day: t.date.clone(),
        time: slot
            .time
            .map_or_else(String::new, |t| t.format("%H:%M").to_string()),
        minutes: if slot.time.is_some() { slot.minutes } else { 0 },
    }
}
fn span(day: NaiveDate, w: &When) -> Option<(NaiveDateTime, NaiveDateTime)> {
    let time = NaiveTime::parse_from_str(&w.time, "%H:%M").ok()?;
    super::span(day, time, w.minutes)
}
/// La huella de un texto: basta para saber si ha cambiado y no dice nada de nadie.
fn mark(text: &str) -> String {
    // Google puede guardar los espacios de otra manera.
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let sum = Sha256::digest(text);
    URL_SAFE_NO_PAD.encode(&sum[..12])
}
/// El identificador de una actividad en Google, siempre el mismo: si se corta a medias, no sale dos veces.
fn place_of(uid: &str, salt: u32) -> String {
    const LETTERS: &[u8; 32] = b"0123456789abcdefghijklmnopqrstuv";
    let sum = Sha256::digest(format!("{uid}|{salt}"));
    sum.iter()
        .map(|b| char::from(LETTERS[usize::from(b % 32)]))
        .collect()
}
/// El texto de la actividad, de lo que alguien ha escrito como título de la cita. Si ha dejado delante lo que
/// pone el CRM, se quita.
fn text_of(title: &str, prefix: &str) -> String {
    let t = title.trim();
    let t = t.strip_prefix('✓').unwrap_or(t).trim_start();
    let t = t.strip_prefix(prefix.trim_end()).unwrap_or(t).trim();
    t.chars().take(1000).collect()
}

// ── Lo que llega de Google ──

/// Lo que cabe en el título de una cita, contando letras. Es lo mismo que recorta el conector.
const TITLE: usize = 1000;
/// Con los permisos de la persona.
fn as_person<T>(who: &Arc<perms::Grant>, work: impl FnOnce() -> T) -> T {
    team::USER.sync_scope(team::Principal::User(who.clone()), work)
}
/// La ficha y la posición de una actividad que la persona ve.
fn locate(db: &Database, card: u64, uid: &str) -> Option<(Contact, usize)> {
    let c = contacts::find(db, card).ok()?;
    let i = c.tasks.iter().position(|t| t.uid == uid)?;
    Some((c, i))
}
/// De dónde viene el cambio, para el historial de la ficha.
const VIA: &str = " · desde Google Calendar";

/// Cambia en el CRM lo que la persona ha cambiado en Google. Si no puede, o no vale, se queda como estaba y
/// se le vuelve a escribir allí.
fn merge(db: &Database, k: &mut Known, told: &Told, uid: &str, bare: bool) {
    let Some(theirs) = told.when() else { return };
    if let Some((c, i)) = locate(db, k.card, uid) {
        let t = &c.tasks[i];
        let own = Want::of(&c, t, bare);
        let mut a = Action {
            op: Op::Reschedule,
            id: c.id,
            index: i,
            via: VIA,
            ..t.again()
        };
        let mut changed = false;
        if theirs != k.when && own.when == k.when {
            a.date = theirs.day.clone();
            a.hora = theirs.time.clone();
            a.duracion = if theirs.time.is_empty() {
                String::new()
            } else {
                theirs.minutes.to_string()
            };
            activities::fit(&mut a);
            changed = true
        }
        // Sin nombres ni textos, los de Google no dicen nada del CRM.
        if !bare {
            if mark(&told.place) != k.place && mark(&own.place) == k.place {
                a.lugar = told.place.chars().take(200).collect();
                changed = true
            }
            let said = text_of(&told.title, &prefix(&c, t));
            if mark(&told.title) != k.title
                && mark(&own.title) == k.title
                // Uno que no cabe entero en Google no se cambia desde allí: se perdería el final.
                && own.title.chars().count() < TITLE
                && !said.is_empty()
                && said != t.text
            {
                a.text = said;
                changed = true
            }
        }
        if changed && t.pending() {
            // Lo que no se admite, como una hora que no existe por el cambio horario, se deshace en Google.
            let _ = cards::change(db, a);
        }
    }
    k.etag = told.etag.clone();
    k.when = theirs;
    k.title = mark(&told.title);
    k.place = mark(&told.place);
}
/// Aplica lo que ha llegado. Quien llama ya actúa como la persona.
fn receive(db: &Database, link: &mut Link, told: Vec<Told>, whole: bool, bare: bool) {
    let old = window();
    let mut missing: Vec<String> = vec![];
    let mut homes: Option<BTreeMap<String, u64>> = None;
    let ids: BTreeMap<String, String> = link
        .known
        .iter()
        .map(|(uid, k)| (k.id.clone(), uid.clone()))
        .collect();
    if whole {
        // Lo que ya no está puede ser que Google lo haya olvidado: no se cancela, se vuelve a escribir.
        let there: std::collections::BTreeSet<&str> = told.iter().map(|e| e.id.as_str()).collect();
        link.known.retain(|_, k| there.contains(k.id.as_str()));
        link.loose.retain(|l| there.contains(l.id.as_str()));
    }
    for e in told {
        let mine = ids.get(&e.id).filter(|uid| link.known.contains_key(*uid));
        if let Some(uid) = mine {
            let Some(k) = link.known.get_mut(uid) else {
                continue;
            };
            if e.gone {
                if !k.hidden {
                    missing.push(uid.clone())
                }
            } else if e.etag != k.etag {
                k.hidden = false;
                merge(db, k, &e, uid, bare)
            }
            continue;
        }
        let Some(when) = e.when().filter(|_| !e.gone && !e.repeats) else {
            link.loose.retain(|l| l.id != e.id);
            continue;
        };
        if when.day < old {
            continue;
        }
        if !e.uid.is_empty() {
            // Una pendiente que se quedó muy atrás y que ahora se ha movido allí: se mueve también aquí.
            let homes = homes.get_or_insert_with(|| homes_of(db));
            let card = homes.get(&e.uid).copied().unwrap_or(0);
            if let Some((c, i)) = locate(db, card, &e.uid)
                && c.tasks[i].pending()
                && c.tasks[i].date < old
            {
                let own = Want::of(&c, &c.tasks[i], bare);
                let mut k = own.known(e.id.clone(), String::new());
                merge(db, &mut k, &e, &e.uid, bare);
                link.known.insert(e.uid, k);
                continue;
            }
            // La escribió el CRM y no nos acordamos: tras restaurar una copia, por ejemplo.
            let copy = Known {
                id: e.id,
                etag: e.etag,
                card,
                when,
                title: mark(&e.title),
                place: mark(&e.place),
                about: String::new(),
                hidden: false,
            };
            link.known.entry(e.uid).or_insert(copy);
            continue;
        }
        let one = Loose {
            id: e.id,
            etag: e.etag,
            title: e.title,
            place: e.place,
            when,
            people: e.people,
        };
        if let Some(l) = link.loose.iter_mut().find(|l| l.id == one.id) {
            *l = one
        } else if link.loose.len() < WAITING {
            link.loose.push(one)
        }
    }
    link.loose.retain(|l| l.when.day >= old);
    link.loose
        .sort_by(|a, b| (&a.when.day, &a.when.time).cmp(&(&b.when.day, &b.when.time)));
    let crowd = missing.len() > CROWD;
    if crowd {
        link.revived = missing.len()
    }
    for uid in missing {
        let Some(k) = link.known.get_mut(&uid) else {
            continue;
        };
        let found = locate(db, k.card, &uid);
        let pending = found.as_ref().is_some_and(|(c, i)| c.tasks[*i].pending());
        if found.is_some() && !pending {
            // Ya estaba hecha: la ha quitado de la vista, y nada más.
            k.hidden = true;
            continue;
        }
        let cancelled = !crowd
            && found.is_some_and(|(c, index)| {
                let cancel = Action {
                    op: Op::Cancel,
                    id: c.id,
                    index,
                    reference: uid.clone(),
                    status: "confirmar".into(),
                    via: VIA,
                    ..Default::default()
                };
                cards::change(db, cancel).is_ok()
            });
        if cancelled {
            link.known.remove(&uid);
        } else {
            // Se vuelve a poner: escribir en una borrada la recupera.
            k.etag.clear();
            k.when = When::default()
        }
    }
}
/// En qué ficha está cada actividad de las que ve la persona.
fn homes_of(db: &Database) -> BTreeMap<String, u64> {
    let all = super::each(db, "", |c, t| Some((t.uid.clone(), c.id)));
    all.unwrap_or_default().into_iter().collect()
}
fn window() -> String {
    (Local::now().date_naive() - Duration::days(OLD)).to_string()
}

// ── Lo que sale hacia Google ──

/// Lo que tiene que haber en su calendario.
fn wants(db: &Database, choice: &Choice, link: &Link) -> Res<Vec<Want>> {
    let old = window();
    let mut all = super::each(db, &old, |c, t| Some(Want::of(c, t, choice.bare)))?;
    // Lo que sigue pendiente no se olvida por viejo: si se mueve en Google a otro día, hay que reconocerlo.
    if team::can(M::Agenda, A::Ver) {
        let late = link.known.iter().filter(|(_, k)| k.when.day < old);
        all.extend(late.filter_map(|(uid, k)| {
            let (c, i) = locate(db, k.card, uid)?;
            let t = &c.tasks[i];
            let mine = team::reach(M::Seguimientos, A::Ver, &c.assigned, &c.shared);
            (mine && t.pending() && t.date < old && c.stage != Stage::Archived)
                .then(|| Want::of(&c, t, choice.bare))
        }))
    }
    let today = Local::now().date_naive();
    let far = |w: &Want| {
        let day = w.when.day.parse::<NaiveDate>().unwrap_or_default();
        (day - today).num_days().abs()
    };
    all.sort_by_key(far);
    all.truncate(ROOM);
    Ok(all)
}
/// Un cambio por escribir y lo que se recordará si sale bien. Nada, si es quitarla.
struct Step {
    uid: String,
    item: Value,
    after: Option<Known>,
}
/// Qué hay que escribir para que Google diga lo mismo que el CRM. Olvida de paso lo que ya es viejo.
fn steps(link: &mut Link, wants: &[Want]) -> Vec<Step> {
    let mut out = vec![];
    for w in wants {
        match link.known.get(&w.uid) {
            Some(k) if k.hidden || w.same(k) => {}
            Some(k) => out.push(Step {
                uid: w.uid.clone(),
                item: w.item(&k.id, Some(k)),
                after: Some(w.known(k.id.clone(), String::new())),
            }),
            None => {
                let id = place_of(&w.uid, link.salt);
                out.push(Step {
                    uid: w.uid.clone(),
                    item: w.item(&id, None),
                    after: Some(w.known(id, String::new())),
                })
            }
        }
    }
    let there: std::collections::BTreeSet<&str> = wants.iter().map(|w| w.uid.as_str()).collect();
    let old = window();
    link.known.retain(|uid, k| {
        there.contains(uid.as_str()) || k.when.day >= old || k.when.day.is_empty()
    });
    for (uid, k) in &link.known {
        if !there.contains(uid.as_str()) {
            out.push(Step {
                uid: uid.clone(),
                item: json!({"id": k.id, "drop": true, "tell": true}),
                after: None,
            })
        }
    }
    out
}
/// Apunta cómo ha ido cada cambio.
fn settle(link: &mut Link, steps: Vec<Step>, done: &[Value]) {
    for (step, r) in steps.into_iter().zip(done) {
        match (r["ok"] == true, step.after) {
            (true, None) => {
                link.known.remove(&step.uid);
            }
            (true, Some(k)) => {
                let etag = r["etag"].as_str().unwrap_or_default().to_owned();
                link.known.insert(step.uid, Known { etag, ..k });
            }
            (false, after) => match (r["error"].as_str(), after) {
                // Google ya no la conoce: la próxima vez, con otro identificador.
                (Some("gone"), _) => {
                    link.known.remove(&step.uid);
                    link.salt += 1
                }
                // Ha cambiado allí entretanto. Lo suyo llega en la vuelta siguiente; si no, manda el CRM.
                (Some("conflict"), _) => {
                    if let Some(k) = link.known.get_mut(&step.uid) {
                        k.etag.clear()
                    }
                }
                // No la admite: insistir no sirve de nada hasta que se cambie.
                (_, Some(k)) => {
                    link.known.insert(step.uid, k);
                }
                (_, None) => {
                    link.known.remove(&step.uid);
                }
            },
        }
    }
}

// ── Las vueltas ──

async fn ask(op: &str, mut req: Value) -> Result<Value, Fail> {
    req["op"] = json!(op);
    provider::call(Operator::Gmail, req, 90, 16 << 20).await
}
/// Una persona cuyo calendario está conectado en Google.
#[derive(Clone, Deserialize)]
struct Linked {
    user: u64,
    google: String,
    state: String,
}
async fn linked() -> Result<Vec<Linked>, Fail> {
    let v = ask("cal_links", json!({})).await?;
    serde_json::from_value(v["links"].clone()).map_err(|_| Fail::new("network"))
}
/// Solo uno a la vez: la vuelta de cada minuto y quien pulsa «Sincronizar ahora» no se pisan.
static ONE: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// Pone de acuerdo a los dos con una persona. Entre leer lo guardado y escribirlo no se espera a nadie: lo
/// que la persona haga mientras Google contesta no se pierde.
async fn round(
    db: &Database,
    user: u64,
    who: &Arc<perms::Grant>,
    choice: &Choice,
) -> Result<(), Fail> {
    let broken = |_: String| Fail::new("storage");
    let who = if choice.all {
        who.clone()
    } else {
        Arc::new(who.narrowed())
    };
    let cursor = store::read(db, user).map_err(broken)?.cursor;
    let v = ask(
        "cal_pull",
        json!({"user": user, "cursor": cursor, "title": control::brand(), "zone": dates::zone()}),
    )
    .await?;
    let told: Vec<Told> =
        serde_json::from_value(v["events"].clone()).map_err(|_| Fail::new("network"))?;
    let next = v["cursor"].as_str().unwrap_or_default().to_owned();
    let whole = v["whole"] == true;
    store::edit(db, user, |link| {
        as_person(&who, || receive(db, link, told, whole, choice.bare));
        link.cursor = next
    })
    .map_err(broken)?;
    for _ in 0..TURNS {
        let link = store::read(db, user).map_err(broken)?;
        let wants = as_person(&who, || wants(db, choice, &link)).map_err(broken)?;
        let mut steps = store::edit(db, user, |link| steps(link, &wants)).map_err(broken)?;
        if steps.is_empty() {
            break;
        }
        steps.truncate(BATCH);
        let items: Vec<&Value> = steps.iter().map(|s| &s.item).collect();
        let v = ask("cal_push", json!({"user": user, "items": items})).await?;
        let done = v["done"].as_array().cloned().unwrap_or_default();
        let clash = done.iter().any(|r| r["error"] == "conflict");
        store::edit(db, user, |link| settle(link, steps, &done)).map_err(broken)?;
        if clash || done.is_empty() {
            break;
        }
    }
    Ok(())
}
/// Una vuelta con una persona, y cómo ha ido.
async fn run(db: &Database, user: u64, who: &Arc<perms::Grant>, choice: &Choice) -> Res<()> {
    let r = round(db, user, who, choice).await;
    let now = org::now();
    store::edit(db, user, |link| match r {
        Ok(()) => {
            link.at = now;
            link.fault.clear();
            (link.fails, link.next) = (0, 0)
        }
        Err(f) => {
            if f.code == "lost" {
                // Ha borrado el calendario entero. Sus citas no se tocan aquí, y se le pregunta.
                *link = Link::default()
            }
            link.fault = f.code;
            link.fails += 1;
            let wait = 60i64 << link.fails.min(6);
            link.next = now + wait.max(f.retry as i64)
        }
    })
}
/// Quien ya no entra en el CRM no se queda con la agenda en su cuenta.
async fn off(db: &Database, user: u64, force: bool) -> Result<bool, Fail> {
    let v = ask("cal_off", json!({"user": user, "force": force})).await?;
    store::forget(db, user).map_err(|_| Fail::new("storage"))?;
    Ok(v["cleared"] == true)
}
pub async fn monitor(db: Db) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(EVERY)).await;
        if !provider::available(Operator::Gmail) || disk::tight() {
            continue;
        }
        // Que Google no conteste se ve en la pantalla de cada cual, no aquí.
        let Ok(links) = linked().await else { continue };
        for l in links {
            let _one = ONE.lock().await;
            let live = org::live();
            let person = live.org.user(l.user);
            let person = person.filter(|u| live.org.standing(u) == org::Status::Active);
            let choice = person.and_then(|u| u.google.clone());
            let grant = person.and_then(|u| live.grant(&u.login));
            let (Some(choice), Some(who)) = (choice, grant) else {
                let _ = off(&db, l.user, false).await;
                continue;
            };
            let due = store::read(&db, l.user)
                .is_ok_and(|link| link.next <= org::now() && link.fault != "lost");
            if l.state == "ok"
                && due
                && let Err(e) = run(&db, l.user, &who, &choice).await
            {
                eprintln!("Google Calendar: {e}")
            }
        }
    }
}

// ── Lo que hace la persona ──

/// Pone una cita de Google en la ficha de un contacto: desde ahí es una actividad más.
fn adopt(db: &Database, user: u64, id: &str, card: u64) -> Res<()> {
    let link = store::read(db, user)?;
    let one = link.loose.iter().find(|l| l.id == id);
    let one = one.ok_or("Esa cita ya no está en tu calendario, o ya tiene ficha")?;
    let text: String = one.title.trim().chars().take(1000).collect();
    let mut a = Action {
        op: Op::Task,
        id: card,
        tipo: if one.when.time.is_empty() {
            activities::Kind::FollowUp
        } else {
            activities::Kind::Meeting
        }
        .to_string(),
        text: if text.is_empty() { "Cita".into() } else { text },
        date: one.when.day.clone(),
        hora: one.when.time.clone(),
        duracion: if one.when.minutes == 0 {
            String::new()
        } else {
            one.when.minutes.to_string()
        },
        lugar: one.place.chars().take(200).collect(),
        via: VIA,
        ..Default::default()
    };
    activities::fit(&mut a);
    let before: Vec<String> = contacts::find(db, card)
        .map(|c| c.tasks.iter().map(|t| t.uid.clone()).collect())
        .unwrap_or_default();
    cards::change(db, a)?;
    let c = contacts::find(db, card).map_err(|_| "Ficha inexistente")?;
    let new = c.tasks.iter().find(|t| !before.contains(&t.uid));
    let uid = new.ok_or("No se ha podido apuntar")?.uid.clone();
    store::edit(db, user, |link| {
        let Some(at) = link.loose.iter().position(|l| l.id == id) else {
            return;
        };
        let l = link.loose.remove(at);
        link.known.insert(
            uid,
            Known {
                id: l.id,
                etag: l.etag,
                card,
                when: l.when,
                title: mark(&l.title),
                place: mark(&l.place),
                about: String::new(),
                hidden: false,
            },
        );
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn want(uid: &str, day: &str, title: &str) -> Want {
        Want {
            uid: uid.into(),
            card: 1,
            when: When {
                day: day.into(),
                ..Default::default()
            },
            title: title.into(),
            place: String::new(),
            about: String::new(),
        }
    }
    fn written(link: &mut Link, wants: &[Want]) -> usize {
        let steps = steps(link, wants);
        let n = steps.len();
        let done: Vec<Value> = steps
            .iter()
            .map(|_| json!({"ok": true, "etag": "e"}))
            .collect();
        settle(link, steps, &done);
        n
    }
    #[test]
    fn al_cambiar_el_titulo_se_quita_lo_que_pone_el_crm() {
        let p = "Llamada · Marta: ";
        assert_eq!(text_of("Llamada · Marta: el precio", p), "el precio");
        assert_eq!(text_of("✓ Llamada · Marta: el precio", p), "el precio");
        assert_eq!(text_of("  Hablar del local ", p), "Hablar del local");
        assert_eq!(text_of("Llamada · Marta:", p), "");
    }
    #[test]
    fn el_identificador_es_siempre_el_mismo_y_lo_admite_google() {
        let id = place_of("seguimiento-1", 0);
        assert_eq!(id, place_of("seguimiento-1", 0));
        assert_ne!(id, place_of("seguimiento-1", 1));
        assert!(id.len() == 32 && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'v')));
    }
    #[test]
    fn solo_se_escribe_lo_que_falta() {
        let soon = Local::now().date_naive().to_string();
        let mut link = Link::default();
        let mut all = vec![want("a", &soon, "Uno"), want("b", &soon, "Dos")];
        assert_eq!(written(&mut link, &all), 2);
        assert_eq!(written(&mut link, &all), 0);
        all[0].title = "Uno  ".into();
        assert_eq!(written(&mut link, &all), 0, "los espacios no cuentan");
        all[0].title = "Otro".into();
        assert_eq!(written(&mut link, &all), 1);
        all.pop();
        let gone = steps(&mut link, &all);
        assert!(gone.len() == 1 && gone[0].item["drop"] == true);
    }
    #[test]
    fn lo_que_google_rechaza_no_se_repite_sin_fin() {
        let soon = Local::now().date_naive().to_string();
        let all = [want("a", &soon, "Uno")];
        let mut link = Link::default();
        let first = steps(&mut link, &all);
        settle(
            &mut link,
            first,
            &[json!({"ok": false, "error": "invalid"})],
        );
        assert!(steps(&mut link, &all).is_empty());
        // Si ya no la conoce, se vuelve a escribir con otro identificador.
        let before = link.known["a"].id.clone();
        let changed = [want("a", &soon, "Dos")];
        let again = steps(&mut link, &changed);
        settle(&mut link, again, &[json!({"ok": false, "error": "gone"})]);
        assert_ne!(steps(&mut link, &changed)[0].item["id"], json!(before));
    }
}
