//! Avisar a otros programas de lo que pasa en el CRM: a n8n, a Make, a Zapier o a cualquiera que reciba
//! un webhook.
//!
//! No hay que acordarse de avisar en cada sitio que cambia algo: cada poco se mira qué hay de nuevo y se
//! compara con lo ya avisado. Lo pendiente se apunta por su número y el aviso se redacta al salir, así que
//! aquí no queda guardado ningún dato de nadie. Lo manda un proceso aparte (`salida`), que tiene red y no
//! ve la base.
use super::*;
use crate::states::choices;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use hmac::{Hmac, Mac};
use serde_json::{Value, json};
use sha2::Sha256;
use std::collections::{BTreeMap, BTreeSet};

mod pages;
mod salida;
mod store;
pub use pages::{HERE, change, page};
pub use salida::worker;
pub use store::STATE;

/// Cada cuánto se mira, en segundos.
const EVERY: u64 = 20;
/// A cuántos se puede avisar.
const MOST: usize = 5;
/// Si aparecen más de golpe, es que se ha importado algo: no se avisa de ellos uno a uno.
const BURST: usize = 50;
/// Lo que se espera tras cada fallo seguido, en segundos. Después, siempre lo último.
const WAITS: [i64; 5] = [60, 300, 1800, 7200, 21600];
/// El nombre del aviso inventado con el que se prueba.
const PROOF: &str = "prueba";
/// Lo que no se ha podido entregar en tres días ya no se entrega.
const STALE: i64 = 3 * 86400;

choices! {
    /// De qué se puede avisar.
    enum Kind {
        Contact = "contacto.nuevo",
        Client = "cliente.nuevo",
        Accepted = "presupuesto.aceptado",
        Invoice = "factura.registrada",
        Paid = "factura.cobrada",
    }
}
impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Contact => "Contacto nuevo",
            Kind::Client => "Alguien pasa a ser cliente",
            Kind::Accepted => "Presupuesto aceptado",
            Kind::Invoice => "Factura registrada",
            Kind::Paid => "Factura cobrada",
            Kind::Unknown => "Prueba",
        }
    }
}
/// Un programa al que se avisa.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Target {
    id: u64,
    name: String,
    url: String,
    /// De qué se le avisa, por el nombre de cada aviso.
    kinds: BTreeSet<String>,
    /// Con lo que se firma cada aviso: quien lo recibe comprueba que sale de aquí.
    secret: String,
}
/// Algo que ha pasado. Su clave lo distingue para siempre: de cada cosa se avisa una vez.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct News {
    kind: &'static str,
    /// El número de la ficha, el del presupuesto o el del presupuesto y la referencia de su factura.
    what: String,
}
impl News {
    fn new(kind: Kind, what: String) -> Self {
        Self {
            kind: kind.text(),
            what,
        }
    }
    fn key(&self) -> String {
        format!("{} {}", self.kind, self.what)
    }
    fn read(key: &str) -> Option<Self> {
        let (kind, what) = key.split_once(' ')?;
        match Kind::parse(kind) {
            Kind::Unknown => None,
            kind => Some(Self::new(kind, what.into())),
        }
    }
}
/// Un aviso por entregar.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
struct Item {
    target: u64,
    key: String,
    /// El mismo en cada intento, para que quien lo recibe no lo cuente dos veces.
    id: String,
    at: i64,
}
/// Cómo ha ido la última entrega a un programa.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
struct Last {
    at: i64,
    code: u16,
    /// De qué era. Con la hora sola no se sabe si lo que se acaba de hacer ya ha salido.
    kind: String,
    /// Fallos seguidos.
    fails: usize,
    /// Hasta cuándo no se vuelve a probar.
    next: i64,
}
impl Last {
    fn after(before: Option<&Last>, code: u16, now: i64) -> Self {
        // Si contesta que no quiere ese, es que está en marcha.
        let fails = match good(code) || refused(code) {
            true => 0,
            false => before.map_or(0, |l| l.fails) + 1,
        };
        let wait = fails
            .checked_sub(1)
            .map_or(0, |n| WAITS[n.min(WAITS.len() - 1)]);
        Last {
            at: now,
            code,
            fails,
            next: now + wait,
            ..Default::default()
        }
    }
    /// Tras una prueba: si contesta, lo que esperaba sale en la próxima vuelta. Si no, los avisos de verdad
    /// siguen con sus intentos como si no se hubiera probado.
    fn tried(before: Option<&Last>, code: u16, now: i64) -> Self {
        match before {
            _ if good(code) => Last::after(None, code, now),
            Some(l) => Last {
                at: now,
                code,
                ..l.clone()
            },
            None => Last {
                at: now,
                code,
                next: now,
                ..Default::default()
            },
        }
    }
}
fn good(code: u16) -> bool {
    (200..300).contains(&code)
}
/// Ese aviso no lo va a querer nunca: insistir con él solo retrasa los demás.
fn refused(code: u16) -> bool {
    matches!(code, 400 | 413 | 415 | 422)
}
/// Lo que ha pasado con una entrega, dicho para una persona.
fn told(code: u16) -> String {
    match code {
        200..300 => "Recibido".into(),
        salida::UNREACHED => "No contesta".into(),
        300..400 => "Contesta desde otra dirección: pon la definitiva".into(),
        401 | 403 => "No nos deja entrar".into(),
        404 | 410 => "Esa dirección ya no existe o el flujo no está activo".into(),
        429 => "Dice que son demasiados avisos".into(),
        400 | 413 | 415 | 422 => "No ha aceptado el aviso".into(),
        _ => format!("Ha fallado al recibirlo (error {code})"),
    }
}
fn random(n: usize) -> Res<String> {
    let mut bytes = vec![0u8; n];
    getrandom::getrandom(&mut bytes).map_err(err)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
/// Para el centro de integraciones: si se avisa a alguien y, entonces, si a todos les llega.
pub fn health(db: &Database) -> Option<bool> {
    let targets = dashboard::read(db).ok()?.targets;
    let last = store::last(db).unwrap_or_default();
    let fine = |t: &Target| last.get(&t.id).is_none_or(|l| good(l.code));
    (!targets.is_empty()).then(|| targets.iter().all(fine))
}

// ── Qué hay de nuevo ──

/// Todo lo que ha pasado hasta ahora de lo que se puede avisar.
fn so_far(db: &Database) -> Res<BTreeSet<News>> {
    let mut all = BTreeSet::new();
    for row in everything(|| directory::visible(db))? {
        all.insert(News::new(Kind::Contact, row.id.to_string()));
        if row.stage == Stage::Client {
            all.insert(News::new(Kind::Client, row.id.to_string()));
        }
        let accepted = row
            .accepted
            .iter()
            .map(|n| News::new(Kind::Accepted, n.to_string()));
        all.extend(accepted);
    }
    for b in dashboard::read(db)?.bills() {
        let what = format!("{} {}", b.quote, b.reference);
        if b.paid {
            all.insert(News::new(Kind::Paid, what.clone()));
        }
        all.insert(News::new(Kind::Invoice, what));
    }
    Ok(all)
}
/// Con los ojos de la empresa entera: quien pone un aviso elige de qué, no de quién.
fn everything<T>(work: impl FnOnce() -> T) -> T {
    team::USER.sync_scope(team::Principal::agent(), work)
}
/// De lo que hay, lo que no se había visto, sin lo que llega de golpe.
fn fresh(all: &BTreeSet<News>, seen: &BTreeSet<String>) -> Vec<News> {
    let mut new: Vec<_> = all
        .iter()
        .filter(|n| !seen.contains(&n.key()))
        .cloned()
        .collect();
    let mut many = BTreeMap::<_, usize>::new();
    for n in &new {
        *many.entry(n.kind).or_default() += 1
    }
    new.retain(|n| many[n.kind] <= BURST);
    new
}
/// Lo que acaba de pasar y aún no se ha apuntado a nadie: también está en camino.
fn coming(db: &Database) -> Res<Vec<News>> {
    Ok(match store::seen(db)? {
        Some(seen) => fresh(&so_far(db)?, &seen),
        None => vec![],
    })
}
/// Apunta lo nuevo a cada programa que lo ha pedido.
fn look(db: &Database, targets: &[Target]) -> Res<()> {
    let all = so_far(db)?;
    let Some(mut seen) = store::seen(db)? else {
        // Recién puesto, o recién restaurada una copia: se empieza a contar desde aquí.
        return store::see(db, &all.iter().map(News::key).collect(), &store::queue(db)?);
    };
    let before = seen.len();
    let new = fresh(&all, &seen);
    seen.extend(all.iter().map(News::key));
    if seen.len() == before {
        return Ok(());
    }
    let mut queue = store::queue(db)?;
    let now = org::now();
    for n in new {
        for t in targets.iter().filter(|t| t.kinds.contains(n.kind)) {
            queue.push(Item {
                target: t.id,
                key: n.key(),
                id: random(12)?,
                at: now,
            })
        }
    }
    store::see(db, &seen, &queue)
}

// ── El aviso ──

fn contact(c: &Contact) -> Value {
    json!({
        "id": c.id, "nombre": c.name, "empresa": c.company, "correo": c.email, "telefono": c.phone,
        "fase": c.stage.text(), "responsable": c.assigned, "origen": c.profile.source,
        "enlace": format!("{}/crm/f/{}", origin(), c.id),
    })
}
fn origin() -> String {
    env::var("CRM_ORIGIN").unwrap_or_default()
}
fn euros(cents: i64) -> f64 {
    cents as f64 / 100.0
}
/// Lo que se manda de algo que ha pasado. Nada, si ya no existe.
fn facts(db: &Database, n: &News) -> Res<Option<Value>> {
    let owner = |number: &str| -> Res<Option<Contact>> {
        let found = directory::holding(db, number)?.pop();
        Ok(found.filter(|c| !c.erased))
    };
    Ok(match Kind::parse(n.kind) {
        Kind::Contact | Kind::Client => {
            let id = n.what.parse().unwrap_or(0);
            let c = everything(|| contacts::find(db, id)).ok();
            c.filter(|c| !c.erased).map(|c| json!({"contacto": contact(&c)}))
        }
        Kind::Accepted => owner(&n.what)?.and_then(|c| {
            let q = c.quotes.iter().find(|q| q.number == n.what)?;
            Some(json!({
                "contacto": contact(&c),
                "presupuesto": {"numero": q.number, "fecha": q.date, "concepto": q.item, "total": euros(q.total)},
            }))
        }),
        Kind::Invoice | Kind::Paid => {
            let settings = dashboard::read(db)?;
            let bill = settings
                .bills()
                .find(|b| n.what == format!("{} {}", b.quote, b.reference));
            match bill {
                None => None,
                Some(b) => Some(json!({
                    "contacto": owner(b.quote)?.as_ref().map(contact),
                    "factura": {
                        "referencia": b.reference, "presupuesto": b.quote, "fecha": b.date,
                        "vencimiento": b.due, "total": euros(b.total), "cobrada": b.paid,
                    },
                })),
            }
        }
        Kind::Unknown => None,
    })
}
/// `at`: cuándo pasó. En cada intento sale igual.
fn letter(kind: &str, id: &str, at: i64, facts: &Value) -> String {
    json!({
        "evento": kind, "id": id, "fecha": local(at).map(|t| t.format("%Y-%m-%dT%H:%M:%S%:z").to_string()),
        "datos": facts,
    })
    .to_string()
}
fn local(at: i64) -> Option<chrono::DateTime<chrono::Local>> {
    Some(chrono::DateTime::from_timestamp(at, 0)?.with_timezone(&chrono::Local))
}
fn sign(secret: &str, body: &str) -> Res<String> {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret.as_bytes()).map_err(err)?;
    mac.update(body.as_bytes());
    let mac = mac.finalize().into_bytes();
    Ok(mac.iter().map(|b| format!("{b:02x}")).collect())
}
async fn send(t: &Target, kind: &str, id: &str, at: i64, facts: &Value) -> Res<u16> {
    let body = letter(kind, id, at, facts);
    let sign = sign(&t.secret, &body)?;
    Ok(salida::hand(&salida::Parcel {
        url: t.url.clone(),
        event: kind.into(),
        id: id.into(),
        sign,
        body,
    })
    .await)
}

// ── Las entregas ──

/// Entrega lo pendiente, por orden. Quien falla espera, y los demás no lo notan.
async fn deliver(db: &Database) -> Res<()> {
    let mut held = BTreeSet::new();
    loop {
        // Mientras salía el anterior pueden haber quitado un programa o cambiado su dirección.
        let targets = dashboard::read(db)?.targets;
        let (mut queue, mut last) = (store::queue(db)?, store::last(db)?);
        let now = org::now();
        let before = queue.len();
        queue.retain(|i| now - i.at < STALE && targets.iter().any(|t| t.id == i.target));
        if queue.len() != before {
            store::line_up(db, &queue)?
        }
        let ready = |i: &&Item| {
            !held.contains(&i.target) && last.get(&i.target).is_none_or(|l| l.next <= now)
        };
        let Some(item) = queue.iter().find(ready).cloned() else {
            return Ok(());
        };
        let Some(target) = targets.iter().find(|t| t.id == item.target) else {
            return Ok(());
        };
        let news = News::read(&item.key);
        let facts = match &news {
            Some(n) => facts(db, n)?,
            None => None,
        };
        let code = match (&news, facts) {
            (Some(n), Some(facts)) => Some(send(target, n.kind, &item.id, item.at, &facts).await?),
            // Se ha borrado antes de que saliera.
            _ => None,
        };
        let mut queue = store::queue(db)?;
        if code.is_none_or(|c| good(c) || refused(c)) {
            queue.retain(|i| i.id != item.id)
        }
        if let Some(code) = code {
            last = store::last(db)?;
            let known = last.get(&item.target);
            let mark = Last {
                kind: news.map_or_else(String::new, |n| n.kind.into()),
                ..Last::after(known, code, org::now())
            };
            if mark.fails > 0 {
                held.insert(item.target);
            }
            last.insert(item.target, mark);
        }
        store::settle(db, &queue, &last)?;
    }
}
pub async fn monitor(db: Db) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(EVERY)).await;
        if disk::tight() {
            continue;
        }
        let work = async {
            let targets = dashboard::read(&db)?.targets;
            if targets.is_empty() {
                return Ok(());
            }
            look(&db, &targets)?;
            deliver(&db).await
        };
        let done: Res<()> = work.await;
        if let Err(e) = done {
            eprintln!("Avisos a otros programas: {e}")
        }
    }
}

// ── Poner y quitar ──

choices! {
    enum HookOp {
        Create = "crear",
        Edit = "guardar",
        Test = "probar",
        Remove = "quitar",
    }
}
/// Lo que se escribe de un programa.
struct Draft {
    name: String,
    url: String,
    kinds: BTreeSet<String>,
}
impl Draft {
    fn check(self) -> Result<Self, (&'static str, &'static str)> {
        let name = self.name.trim().to_owned();
        let url = self.url.trim().to_owned();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(("name", "Ponle un nombre de hasta 60 letras"));
        }
        if !salida::allowed(&url) {
            return Err((
                "url",
                "Copia entera la dirección que te da el otro programa: empieza por https:// o, si está en tu red, por http://",
            ));
        }
        if self.kinds.is_empty() {
            return Err(("", "Marca de qué quieres que se le avise"));
        }
        Ok(Self { name, url, ..self })
    }
}
fn note(tx: &redb::WriteTransaction, name: &str, what: &str) -> Res<()> {
    let draft = org::Draft::new(org::Action::Hook, name).change("", what);
    org::note(tx, &team::login(), org::Origin::Interface, draft)
}
/// Da de alta un programa, o cambia el que tiene ese número.
fn put(db: &Database, id: Option<u64>, draft: Draft) -> Result<(), (&'static str, String)> {
    let bad = |(field, why): (&'static str, &'static str)| (field, why.to_owned());
    let broken = |e: String| ("", e);
    let d = draft.check().map_err(bad)?;
    let mut s = dashboard::read(db).map_err(broken)?;
    let what = match id {
        None => {
            if s.targets.len() >= MOST {
                return Err(("", format!("Como mucho se puede avisar a {MOST} programas")));
            }
            let id = s.targets.iter().map(|t| t.id).max().unwrap_or(0) + 1;
            // Lo que ya había pasado antes de ponerlo no se le cuenta.
            if s.targets.is_empty() {
                let all = so_far(db).map_err(broken)?;
                store::see(db, &all.iter().map(News::key).collect(), &[]).map_err(broken)?;
            } else {
                look(db, &s.targets).map_err(broken)?
            }
            s.targets.push(Target {
                id,
                name: d.name.clone(),
                url: d.url,
                kinds: d.kinds,
                secret: random(32).map_err(broken)?,
            });
            "Se le empieza a avisar"
        }
        Some(id) => {
            let Some(t) = s.targets.iter_mut().find(|t| t.id == id) else {
                return Ok(());
            };
            (t.name, t.url, t.kinds) = (d.name.clone(), d.url, d.kinds);
            // Con otra dirección se vuelve a probar enseguida.
            let mut last = store::last(db).map_err(broken)?;
            if last.remove(&id).is_some() {
                store::settle(db, &store::queue(db).map_err(broken)?, &last).map_err(broken)?
            }
            "Se ha cambiado a dónde o de qué se le avisa"
        }
    };
    store::save(db, |tx| {
        dashboard::put(tx, &s)?;
        note(tx, &d.name, what)
    })
    .map_err(broken)
}
fn remove(db: &Database, id: u64) -> Res<()> {
    let mut s = dashboard::read(db)?;
    let Some(i) = s.targets.iter().position(|t| t.id == id) else {
        return Ok(());
    };
    let gone = s.targets.remove(i);
    store::forget(db, id, s.targets.is_empty())?;
    store::save(db, |tx| {
        dashboard::put(tx, &s)?;
        note(tx, &gone.name, "Se le deja de avisar")
    })
}
/// Manda un aviso inventado y apunta qué ha contestado.
async fn test(db: &Database, id: u64) -> Res<()> {
    let targets = dashboard::read(db)?.targets;
    let Some(t) = targets.iter().find(|t| t.id == id) else {
        return Ok(());
    };
    let demo = json!({
        "contacto": {
            "id": 0, "nombre": "Persona de prueba", "empresa": "Empresa de prueba", "correo": "prueba@example.com",
            "telefono": "600000000", "fase": Stage::Lead.text(), "responsable": "", "origen": "Prueba",
            "enlace": format!("{}/crm", origin()),
        },
    });
    let code = send(t, PROOF, &random(12)?, org::now(), &demo).await?;
    let mut last = store::last(db)?;
    let mark = Last {
        kind: PROOF.into(),
        ..Last::tried(last.get(&id), code, org::now())
    };
    last.insert(id, mark);
    store::settle(db, &store::queue(db)?, &last)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn news(kind: Kind, n: usize) -> BTreeSet<News> {
        (0..n).map(|i| News::new(kind, i.to_string())).collect()
    }
    #[test]
    fn de_cada_cosa_se_avisa_una_vez_y_de_una_importacion_ninguna() {
        let mut all = news(Kind::Contact, BURST);
        assert_eq!(fresh(&all, &BTreeSet::new()).len(), BURST);
        let seen = all.iter().map(News::key).collect();
        assert!(fresh(&all, &seen).is_empty());
        all.extend(news(Kind::Contact, 2 * BURST + 1));
        all.insert(News::new(Kind::Accepted, "P-0001-001".into()));
        let new: Vec<_> = fresh(&all, &seen).iter().map(News::key).collect();
        assert_eq!(new, ["presupuesto.aceptado P-0001-001"]);
    }
    #[test]
    fn la_clave_se_vuelve_a_leer() {
        let n = News::new(Kind::Paid, "P-0001-001 F-2026/014 bis".into());
        assert_eq!(News::read(&n.key()), Some(n));
        assert_eq!(News::read("otra.cosa 1"), None);
    }
    #[test]
    fn quien_falla_espera_cada_vez_mas_y_al_contestar_se_olvida() {
        let mut last = None;
        let waits: Vec<_> = (0..7)
            .map(|_| {
                let l = Last::after(last.as_ref(), 500, 1000);
                let wait = l.next - 1000;
                last = Some(l);
                wait
            })
            .collect();
        assert_eq!(waits, [60, 300, 1800, 7200, 21600, 21600, 21600]);
        let ok = Last::after(last.as_ref(), 204, 1000);
        assert_eq!((ok.fails, ok.next), (0, 1000));
        assert_eq!(Last::after(last.as_ref(), 422, 1000).fails, 0);
        // Una prueba que falla no gasta ningún intento ni cambia cuándo toca el siguiente.
        let first = Last::after(Some(&Last::tried(None, 500, 1000)), 500, 1000);
        assert_eq!(first.next, 1060);
        let same = Last::tried(Some(&first), 500, 1010);
        assert_eq!((same.fails, same.next, same.at), (1, 1060, 1010));
        assert_eq!(Last::tried(Some(&first), 200, 1010).next, 1010);
    }
    #[test]
    fn la_firma_es_la_de_siempre() {
        // El ejemplo de la documentación de GitHub, que firma igual.
        assert_eq!(
            sign("It's a Secret to Everybody", "Hello, World!").as_deref(),
            Ok("757107ea0eb2509fc211221cce984b8a37570b6d7586c22c46f4379c8b043e17")
        );
    }
}
