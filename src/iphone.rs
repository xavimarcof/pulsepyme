//! El CRM en el móvil: los dispositivos que reciben avisos y qué se le avisa a cada persona.
use super::*;
use crate::states::choices;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

mod pages;
mod store;
pub use pages::{SCRIPT, asset, dock, head, logo, panel, update};
pub use store::DEVICES;
use store::{devices, save};

use push::service;
/// Clases de aviso, en el orden en que se guardan: contactos, correo, seguimientos y WhatsApp.
const TOPICS: usize = 4;
/// Lo que hay que avisar de cada clase, con una clave por novedad.
type News = [BTreeSet<String>; TOPICS];

/// Una casilla por clase. Lo guardado antes de que hubiera la última, o lo que manda una página abierta desde
/// entonces, trae menos: las que faltan están sin marcar.
fn each<'de, D, T>(d: D) -> Result<[T; TOPICS], D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    let mut list = Vec::<T>::deserialize(d)?.into_iter();
    Ok(std::array::from_fn(|_| list.next().unwrap_or_default()))
}
#[derive(Serialize, Deserialize, Clone)]
struct Device {
    owner: String,
    sub: Value,
    #[serde(deserialize_with = "each")]
    topics: [bool; TOPICS],
    #[serde(deserialize_with = "each")]
    seen: News,
    failed: bool,
    /// Solo lo que lleva la persona, aunque vea más.
    mine: bool,
}
/// Retira los dispositivos de una persona que pierde el acceso.
pub fn forget(db: &Database, login: &str) {
    if let Ok(mut list) = devices(db) {
        let before = list.len();
        list.retain(|d| d.owner != login);
        if list.len() != before {
            let _ = save(db, &list);
        }
    }
}
fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text))
}
/// Lo que hay que avisar a una persona: solo lo que sus permisos le dejan ver y, con `mine`, solo lo suyo.
/// Un aviso no puede revelar la existencia de una ficha, una tarea o un correo ajenos.
pub(crate) fn events(db: &Database, who: &Arc<perms::Grant>, mine: bool) -> Res<News> {
    use perms::{A, M};
    let who = if mine {
        Arc::new(who.narrowed())
    } else {
        who.clone()
    };
    team::USER.sync_scope(team::Principal::User(who), || {
        let mut out = News::default();
        let now = chrono::Local::now();
        // El índice en memoria: se mira cada poco y para cada persona.
        for c in directory::visible(db)? {
            if c.stage == Stage::Archived {
                continue;
            }
            out[0].insert(format!("{}-{}", c.id, c.stage == Stage::Client));
            if team::reach(M::Seguimientos, A::Ver, &c.assigned, &c.shared) {
                out[2].extend(c.bells.iter().filter_map(|b| b.due(now)))
            }
        }
        if crate::mail::ready() {
            // Solo lo que la persona ha pedido en sus preferencias y de los buzones que
            // puede ver; el aviso no lleva remitente, asunto ni texto.
            for key in crate::mail::link::alerts(db, mine) {
                out[1].insert(digest(&key));
            }
        }
        if whatsapp::on() {
            for key in whatsapp::news(db)? {
                out[3].insert(digest(&key));
            }
        }
        Ok(out)
    })
}
/// Qué se le puede avisar a quien pregunta, según lo que ve con su perfil.
struct Offer {
    topics: [bool; TOPICS],
    /// ¿Tiene bandeja? Quien solo envía desde las fichas recibe el aviso de los suyos que no llegan.
    inbox: bool,
    /// ¿Ve algo que no es suyo? Entonces puede pedir que se le avise solo de lo suyo.
    wide: bool,
}
fn inbox(who: &perms::Grant) -> bool {
    use perms::{A, M};
    who.can(M::Buzon, A::Ver) || who.can(M::BuzonPersonal, A::Ver)
}
impl Offer {
    fn of(who: &perms::Grant) -> Offer {
        use perms::{A, M};
        let sees = |m: M| who.can(m, A::Ver);
        let cards = sees(M::Leads) || sees(M::Contactos);
        let inbox = inbox(who);
        let sends = [M::Correo, M::CorreoRespuestas, M::CorreoReenvios];
        let sends = crate::mail::ready() && sends.iter().any(|m| who.can(*m, A::Enviar));
        let wide = [
            M::Leads,
            M::Contactos,
            M::Seguimientos,
            M::Buzon,
            M::Whatsapp,
        ];
        Offer {
            topics: [
                cards,
                inbox || sends,
                cards && sees(M::Seguimientos),
                whatsapp::on() && sees(M::Whatsapp),
            ],
            inbox,
            wide: wide.iter().any(|m| who.scope(*m, A::Ver) > perms::SHARED),
        }
    }
}
/// Permisos vigentes del dueño de un dispositivo, si su cuenta sigue activa.
fn holder(login: &str) -> Option<Arc<perms::Grant>> {
    let (grant, status) = org::lookup(login)?;
    (status == org::Status::Active).then_some(grant)
}
async fn deliver(sub: &Value, topic: &str) -> u16 {
    let path = admin::run_dir().join("push.sock");
    let job = async {
        let mut s = tokio::net::UnixStream::connect(path).await.ok()?;
        let msg = serde_json::to_vec(&(sub, topic)).ok()?;
        s.write_all(&msg).await.ok()?;
        s.shutdown().await.ok()?;
        let mut status = String::new();
        s.take(8).read_to_string(&mut status).await.ok()?;
        status.trim().parse::<u16>().ok()
    };
    tokio::time::timeout(std::time::Duration::from_secs(17), job)
        .await
        .ok()
        .flatten()
        .unwrap_or(500)
}
fn next(d: &Device, now: &News) -> Option<&'static str> {
    let mut added = (0..TOPICS).filter(|i| d.topics[*i] && !now[*i].is_subset(&d.seen[*i]));
    let first = added.next()?;
    Some(if added.next().is_some() {
        "mixed"
    } else {
        ["contact", "mail", "task", "chat"][first]
    })
}
async fn tick(db: &Database) -> Res<()> {
    let mut list = devices(db)?;
    if list.is_empty() {
        return Ok(());
    }
    // Quien ha perdido el acceso deja de recibir avisos y su dispositivo se olvida.
    let before = list.len();
    list.retain(|d| holder(&d.owner).is_some());
    if list.len() != before {
        save(db, &list)?
    }
    let mut cache: HashMap<(String, bool), News> = HashMap::new();
    let mut inboxes = BTreeSet::new();
    let (mut quiet, mut loud) = (vec![], vec![]);
    for d in list {
        let key = (d.owner.clone(), d.mine);
        if !cache.contains_key(&key) {
            let Some(grant) = holder(&d.owner) else {
                continue;
            };
            cache.insert(key.clone(), events(db, &grant, d.mine)?);
            if inbox(&grant) {
                inboxes.insert(d.owner.clone());
            }
            // Entre una persona y otra se atiende a quien esté esperando.
            tokio::task::yield_now().await;
        }
        let now = &cache[&key];
        if d.seen == *now {
            continue;
        }
        match next(&d, now) {
            // Ese aviso abre la bandeja: a quien no tiene se le lleva a Inicio.
            Some("mail") if !inboxes.contains(&d.owner) => loud.push((d, key, "mixed")),
            Some(topic) => loud.push((d, key, topic)),
            None => quiet.push((d, key)),
        }
    }
    // Lo que no hay que avisar se apunta de una vez: la lista se guarda entera.
    if !quiet.is_empty() {
        let mut latest = devices(db)?;
        for (d, key) in &quiet {
            if let Some(i) = latest.iter().position(|v| v.unchanged(d)) {
                latest[i].seen = cache[key].clone();
                latest[i].failed = false
            }
        }
        save(db, &latest)?
    }
    for (d, key, topic) in loud {
        // Antes de que saliera, y mientras salía, la persona puede haberlo cambiado, retirado o perdido
        // el acceso.
        if !devices(db)?.iter().any(|v| v.unchanged(&d)) {
            continue;
        }
        let code = deliver(&d.sub, topic).await;
        let mut latest = devices(db)?;
        let Some(i) = latest.iter().position(|v| v.unchanged(&d)) else {
            continue;
        };
        if matches!(code, 404 | 410) {
            latest.remove(i);
        } else {
            latest[i].failed = !(200..300).contains(&code);
            if !latest[i].failed {
                latest[i].seen = cache[&key].clone()
            } else if d.failed {
                continue;
            }
        }
        save(db, &latest)?
    }
    Ok(())
}
impl Device {
    /// ¿Sigue siendo el mismo dispositivo, con lo mismo pedido y lo mismo avisado?
    fn unchanged(&self, before: &Device) -> bool {
        self.owner == before.owner
            && self.sub == before.sub
            && self.topics == before.topics
            && self.mine == before.mine
            && self.seen == before.seen
    }
}
pub async fn monitor(db: Db) {
    loop {
        tokio::time::sleep(std::time::Duration::from_secs(90)).await;
        if tick(&db).await.is_err() {
            eprintln!("Avisos móviles no disponibles")
        }
    }
}
choices! {
    /// Lo que pide `iphone/app.js` para el dispositivo en el que se ejecuta.
    enum PushOp {
        Status = "status",
        /// Activar los avisos o cambiar cuáles se reciben.
        Save = "save",
        Test = "test",
        Remove = "remove",
    }
}
#[derive(Deserialize)]
pub struct Action {
    op: PushOp,
    sub: Value,
    #[serde(deserialize_with = "each")]
    topics: [bool; TOPICS],
    /// Solo lo suyo, para quien ve más.
    #[serde(default)]
    mine: bool,
}
/// Lo que se le contesta al dispositivo.
enum Reply {
    /// Si tiene los avisos activados, cuáles y si son solo de lo suyo.
    Status(Option<([bool; TOPICS], bool)>),
    Done,
}
/// Por qué no se puede hacer lo que pide.
enum Refusal {
    /// La suscripción o la petición no valen.
    Invalid,
    /// No hay ninguna persona detrás de la petición, o está mirando el CRM con los ojos de otra.
    Nobody,
    /// Falla la base.
    Broken,
    /// Ya tiene todos los dispositivos que puede tener.
    Full,
    /// El servicio de avisos ya no reconoce el dispositivo.
    Gone,
    /// El aviso de prueba no ha salido.
    Undelivered,
}
/// Activa, consulta, prueba o retira el dispositivo desde el que se pide.
async fn attend(db: &Database, a: Action) -> Result<Reply, Refusal> {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    let endpoint = a.sub["endpoint"]
        .as_str()
        .filter(|v| service(v))
        .ok_or(Refusal::Invalid)?;
    for (k, n) in [("auth", 16), ("p256dh", 65)] {
        if !a.sub["keys"][k]
            .as_str()
            .is_some_and(|s| URL_SAFE_NO_PAD.decode(s).is_ok_and(|v| v.len() == n))
        {
            return Err(Refusal::Invalid);
        }
    }
    let sub = json!({"endpoint":endpoint,"keys":{"auth":a.sub["keys"]["auth"],"p256dh":a.sub["keys"]["p256dh"]}});
    if team::agent() || team::preview() {
        return Err(Refusal::Nobody);
    }
    let grant = team::grant().ok_or(Refusal::Nobody)?;
    let owner = grant.login.clone();
    // Cada persona gestiona solo sus dispositivos; los de las demás se conservan.
    let (mut list, mut others): (Vec<Device>, Vec<Device>) = devices(db)
        .map_err(|_| Refusal::Broken)?
        .into_iter()
        .partition(|d| d.owner == owner);
    let i = list.iter().position(|v| v.sub == sub);
    match a.op {
        PushOp::Status => {
            return Ok(Reply::Status(i.map(|j| (list[j].topics, list[j].mine))));
        }
        PushOp::Remove => {
            if let Some(i) = i {
                list.remove(i);
            }
        }
        PushOp::Save if env::var_os("CRM_PUSH_PUBLIC").is_some() => {
            // Lo que la persona no ve no se le ofrece ni se le guarda.
            let offer = Offer::of(&grant);
            let topics = std::array::from_fn(|i| a.topics[i] && offer.topics[i]);
            if !topics.contains(&true) {
                return Err(Refusal::Invalid);
            }
            let mine = a.mine && offer.wide;
            list.retain(|v| v.sub["endpoint"] != endpoint);
            if list.len() >= 8 {
                return Err(Refusal::Full);
            }
            // Un móvil o un navegador compartido avisa a quien lo activó el último, no a dos personas.
            others.retain(|v| v.sub != sub);
            list.push(Device {
                owner,
                sub,
                topics,
                seen: events(db, &grant, mine).map_err(|_| Refusal::Broken)?,
                failed: false,
                mine,
            });
        }
        PushOp::Test if i.is_some() => {
            let code = deliver(&sub, "test").await;
            if matches!(code, 404 | 410) {
                return Err(Refusal::Gone);
            }
            if !(200..300).contains(&code) {
                return Err(Refusal::Undelivered);
            }
            return Ok(Reply::Done);
        }
        _ => return Err(Refusal::Invalid),
    }
    list.extend(others);
    save(db, &list).map_err(|_| Refusal::Broken)?;
    Ok(Reply::Done)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perms::{A, M};

    fn device() -> Device {
        Device {
            owner: "demo".into(),
            sub: Value::Null,
            topics: [true, false, true, false],
            seen: Default::default(),
            failed: false,
            mine: false,
        }
    }
    fn role(name: &str) -> Arc<perms::Grant> {
        match team::Principal::role("ana", name) {
            team::Principal::User(g) => g,
            team::Principal::Agent(_) => unreachable!(),
        }
    }

    #[test]
    fn respects_preferences() {
        let mut d = device();
        let mut state = d.seen.clone();
        state[1].insert("mail".into());
        assert_eq!(next(&d, &state), None);
        state[2].insert("today".into());
        assert_eq!(next(&d, &state), Some("task"));
        state[0].insert("lead".into());
        assert_eq!(next(&d, &state), Some("mixed"));
        d.seen = state.clone();
        assert_eq!(next(&d, &state), None)
    }
    #[test]
    fn se_ofrece_solo_lo_que_ve_cada_perfil() {
        let offer = |name: &str| {
            let o = Offer::of(&role(name));
            (o.topics, o.inbox, o.wide)
        };
        assert_eq!(
            offer("propietario"),
            ([true, true, true, false], true, true)
        );
        // Sin bandeja no hay casilla de correo (en las pruebas tampoco hay correo que enviar).
        assert_eq!(
            offer("comercial"),
            ([true, false, true, false], false, false)
        );
        assert_eq!(offer("trabajador"), ([false; 4], false, false));
        assert!(!offer("contabilidad").0[2]);
    }
    #[test]
    fn lo_guardado_con_menos_casillas_se_lee() {
        let old = json!({"owner":"ana","sub":null,"topics":[true,false,true],
            "seen":[["1-false"],[],["x"]],"failed":false,"mine":true});
        let d: Device = serde_json::from_value(old).expect("dispositivo");
        assert_eq!(d.topics, [true, false, true, false]);
        assert!(d.seen[0].contains("1-false") && d.seen[3].is_empty());
    }
    #[test]
    fn solo_lo_mio_recorta_el_alcance_y_no_lo_amplia() {
        for name in [
            "propietario",
            "director-comercial",
            "comercial",
            "trabajador",
        ] {
            let (all, own) = (role(name), role(name).narrowed());
            assert!(all.cells.covers(&own.cells), "{name}");
            for m in [M::Leads, M::Contactos, M::Seguimientos, M::Buzon] {
                assert_eq!(own.can(m, A::Ver), all.can(m, A::Ver), "{name}");
                assert!(!own.reaches(m, A::Ver, "otra", &[]), "{name}");
                assert_eq!(
                    own.reaches(m, A::Ver, "ana", &[]),
                    all.can(m, A::Ver),
                    "{name}"
                );
            }
        }
    }
}
