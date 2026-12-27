//! Lo que cada persona tiene por arreglar: correos suyos que han rebotado, que no han salido o que no se sabe si
//! salieron. Dura hasta que lo vuelve a enviar, lo da por visto o pasa un mes.
use super::*;

/// Clave de `estado`: `fallo:<persona>|<correo>`. El correo es `m12` si está entre los enviados, `s7` si
/// no salió de la bandeja de salida o no se sabe, e `i5` si invitaba al equipo a la persona 5.
const FAIL: &str = "fallo:";
const LIFE: i64 = 30 * DAY;

#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
struct Alert {
    at: i64,
    /// Ya lo ha abierto.
    seen: bool,
    /// El aviso del servidor, si está en la bandeja.
    notice: u64,
    /// A quién y por qué, y la ficha desde la que se escribió: para quien no tiene el correo donde mirarlo.
    to: String,
    why: Why,
    card: u64,
    /// La invitación, si lo que se cuenta es que no ha salido o que no se sabe.
    out: u64,
}
/// Un correo por arreglar, contado a quien lo escribió.
pub struct News {
    pub key: String,
    /// «No ha llegado a ana@x.es: esa dirección no existe».
    pub text: String,
    /// Su asunto o, si no se puede ver, la ficha.
    pub about: String,
    pub url: String,
    pub at: i64,
    /// Aún no lo ha abierto.
    pub fresh: bool,
    pub kind: Trouble,
    notice: u64,
}
/// Qué le ha pasado a un correo por arreglar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// Salió y volvió.
    Bounced,
    /// No llegó a salir.
    Unsent,
    /// No se sabe si salió.
    Unsure,
}
fn set(login: &str, key: &str, a: &Alert) {
    if !login.is_empty() {
        write(&format!("{FAIL}{login}|{key}"), a)
    }
}
/// Un correo no le ha llegado a alguien: que lo sepa quien lo escribió.
pub(super) fn raise(l: &Letter, r: &Return, notice: u64) {
    if r.fate != Fate::Bounced {
        return;
    }
    let key = match (l.invites, l.msg) {
        (0, 0) => return,
        (0, m) => format!("m{m}"),
        // No está entre los enviados: se cuenta de la persona, no del correo.
        (u, _) => format!("i{u}"),
    };
    let a = Alert {
        at: r.at,
        notice,
        to: r.a.clone(),
        why: r.why,
        card: l.contact.unwrap_or(0),
        ..Default::default()
    };
    set(&l.by, &key, &a)
}
/// Un correo de la bandeja de salida se ha quedado sin salir, o no se sabe si ha salido.
pub fn stuck(o: &Out) {
    let mut a = Alert {
        at: now(),
        ..Default::default()
    };
    let mut key = format!("s{}", o.id);
    if o.invites != 0 {
        key = format!("i{}", o.invites);
        a.to = o.to.first().map(|p| p.a.clone()).unwrap_or_default();
        a.out = o.id
    }
    set(&o.author, &key, &a)
}
/// Quita lo que se contaba de los correos de un contacto que se borra.
pub(super) fn bury(t: &super::super::store::Trail, card: u64, address: &str) {
    forget(|key, a| {
        let of = |kind: char, list: &[u64]| {
            let n = key.strip_prefix(kind).and_then(|n| n.parse().ok());
            n.is_some_and(|n| list.contains(&n))
        };
        a.card == card
            || !address.is_empty() && a.to == address
            || of('m', &t.msgs)
            || of('s', &t.outs)
    })
}
/// Lo que ha pasado, en una frase. Nada si ya está arreglado.
pub(super) fn said(list: &[Return]) -> Option<String> {
    let open: Vec<&Return> = list.iter().filter(|r| r.open()).collect();
    let who: Vec<&str> = open.iter().map(|r| r.a.as_str()).collect();
    let text = match open.as_slice() {
        [] => return None,
        [r] => format!("No ha llegado a {}: {}", r.a, r.why.told()),
        // Todas por lo mismo: con decirlo una vez basta.
        [r, ..] if open.iter().all(|x| x.why == r.why) => {
            format!("No ha llegado a {}: {}", whom(&who), r.why.told_all())
        }
        _ => format!("No ha llegado a {}", whom(&who)),
    };
    Some(text)
}
/// «ana@x.es», «ana@x.es ni a luis@y.es» o «12 personas».
pub(super) fn whom(list: &[&str]) -> String {
    match list {
        [one] => (*one).to_owned(),
        [head @ .., last] if list.len() < 4 => format!("{} ni a {last}", head.join(", ")),
        many => format!("{} personas", many.len()),
    }
}
/// Uno que no ha salido, o que no se sabe.
fn left(o: &Out) -> (Trouble, String) {
    if o.state == OutState::Unsure {
        return (Trouble::Unsure, UNSURE.trim_end_matches('.').to_owned());
    }
    // De lo que se explica en el propio correo, aquí basta la primera frase.
    let first = || o.error.split(". ").next().unwrap_or_default().to_owned();
    let why = blamed(&o.returns).unwrap_or_else(first);
    let text = if why.contains("no ha salido") {
        why
    } else {
        format!("No se ha enviado. {why}")
    };
    (Trouble::Unsent, text)
}
/// De un envío del que no hay respuesta.
pub const UNSURE: &str =
    "No sabemos si este correo llegó a salir. Pulsa «Comprobar ahora» antes de repetirlo.";
/// Lo que tiene por arreglar esta persona, de lo más reciente a lo más antiguo. Solo de los correos, los
/// envíos y las fichas que puede abrir hoy.
pub fn news(me: &Me) -> Vec<News> {
    if me.login.is_empty() || team::preview() {
        return vec![];
    }
    let prefix = format!("{FAIL}{}|", me.login);
    let mut list: Vec<News> = store()
        .metas(&prefix)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| {
            let a: Alert = serde_json::from_str(&v).ok()?;
            tell(me, k[prefix.len()..].to_owned(), a)
        })
        .collect();
    list.sort_by_key(|n| std::cmp::Reverse(n.at));
    list
}
/// Lo mismo, para Inicio.
pub fn mine(db: &Database) -> Vec<News> {
    if ready() { news(&me(db)) } else { vec![] }
}
impl News {
    /// De qué correo habla y cuándo se supo.
    pub fn context(&self) -> String {
        match self.about.trim() {
            "" => when(self.at),
            about => format!("{about} · {}", when(self.at)),
        }
    }
}
fn tell(me: &Me, key: String, a: Alert) -> Option<News> {
    let (kind, id) = (key.get(..1)?, key.get(1..)?.parse::<u64>().ok()?);
    if a.at < now() - LIFE {
        return None;
    }
    let mut trouble = Trouble::Bounced;
    let (text, about, url) = match kind {
        "m" => {
            let m = me.msg(id);
            let own = || {
                store()
                    .outs()
                    .ok()?
                    .into_iter()
                    .find(|o| o.sent == id && wrote(me, &o.author))
            };
            let url = match &m {
                Some(_) => Some(format!("/crm/buzon?v=enviados&m={id}")),
                None => own().map(|o| format!("/crm/buzon/salida#s{}", o.id)),
            };
            let m = m.or_else(|| store().msg(id).ok().flatten())?;
            let text = said(&m.returns)?;
            match url {
                Some(url) => (text, m.subject, url),
                // Escrito a una ficha desde un buzón que no puede consultar.
                None => on_card(me, a.card, &a)?,
            }
        }
        "s" => {
            let o = store().out(id).ok().flatten()?;
            if o.author != me.login || !stopped(&o) {
                return None;
            }
            let text;
            (trouble, text) = left(&o);
            let url = match trouble {
                Trouble::Unsure => format!("/crm/buzon/salida#s{id}"),
                _ => format!("/crm/buzon/redactar?b={id}"),
            };
            (text, o.subject, url)
        }
        "i" => {
            let stopped = store().out(a.out).ok().flatten().filter(stopped);
            if a.out != 0 && stopped.is_none() {
                return None;
            }
            trouble = stopped.as_ref().map_or(trouble, |o| left(o).0);
            invitation(id, &a, stopped)?
        }
        _ => return None,
    };
    let text = text.trim_end_matches('.').to_owned();
    Some(News {
        key,
        text,
        about,
        url,
        at: a.at,
        fresh: !a.seen,
        kind: trouble,
        notice: a.notice,
    })
}
/// ¿Se ha quedado por el camino?
fn stopped(o: &Out) -> bool {
    matches!(o.state, OutState::Failed | OutState::Unsure)
}
/// Contado con lo que ya sabe quien ve la ficha, mientras siga teniendo esa dirección.
fn on_card(me: &Me, id: u64, a: &Alert) -> Option<(String, String, String)> {
    let c = me.people.get(&id).filter(|c| c.email == a.to)?;
    let text = format!("No ha llegado a {}: {}", a.to, a.why.told());
    Some((text, c.name.clone(), format!("/crm/f/{id}")))
}
/// Una invitación al equipo, mientras haga falta: ni ha entrado ni se le ha corregido la dirección.
/// `o`: la que se ha quedado sin salir.
fn invitation(id: u64, a: &Alert, o: Option<Out>) -> Option<(String, String, String)> {
    let live = org::live();
    let u = live
        .org
        .user(id)
        .filter(|u| u.email.eq_ignore_ascii_case(&a.to))?;
    let still = u.status == org::Status::Pending && team::can(M::Usuarios, A::Ver);
    let to = &a.to;
    still.then(|| {
        (
            match o {
                None => format!("La invitación no ha llegado a {to}: {}", a.why.told()),
                Some(o) if o.state == OutState::Unsure => {
                    format!("No sabemos si la invitación a {to} llegó a salir")
                }
                Some(o) => match blamed(&o.returns) {
                    Some(why) => format!("La invitación no ha salido. {why}"),
                    None => format!("La invitación a {to} no ha salido"),
                },
            },
            u.full(),
            format!("/crm/ajustes/equipo/usuarios/{id}"),
        )
    })
}
/// La invitación que no le ha llegado a esta persona del equipo, para quien la mandó y está viendo su ficha.
pub fn uninvited(db: &Database, id: u64) -> Option<String> {
    let me = ready().then(|| me(db))?;
    let key = format!("i{id}");
    let n = news(&me).into_iter().find(|n| n.key == key)?;
    seen(&me, &key);
    Some(n.text)
}
/// Cuántos le quedan por abrir, sin contar aquellos cuyo aviso ya cuenta como correo sin leer.
pub fn unseen(me: &Me) -> usize {
    let counted = |id: u64| {
        me.msg(id).is_some_and(|m| {
            m.is(crate::mail::store::UNREAD) && m.folder == crate::mail::store::INBOX
        })
    };
    news(me)
        .iter()
        .filter(|n| n.fresh && !counted(n.notice))
        .count()
}
/// La persona ha abierto este correo.
pub fn seen(me: &Me, key: &str) {
    let key = format!("{FAIL}{}|{key}", me.login);
    if team::preview() {
        return;
    }
    if let Some(mut a) = read::<Alert>(&key).filter(|a| !a.seen) {
        a.seen = true;
        write(&key, &a)
    }
}
/// La persona está viendo esta ficha, y lo que solo se cuenta en ella.
pub(super) fn seen_card(me: &Me, id: u64) {
    let here = format!("/crm/f/{id}");
    let list = news(me).into_iter().filter(|n| n.fresh && n.url == here);
    list.for_each(|n| seen(me, &n.key))
}
/// La persona está viendo todo lo que tiene por arreglar.
pub fn seen_all(me: &Me) {
    news(me)
        .iter()
        .filter(|n| n.fresh)
        .for_each(|n| seen(me, &n.key))
}
/// La persona lo da por visto: no se le vuelve a recordar.
pub fn dismiss(me: &Me, key: &str) {
    erase(&format!("{FAIL}{}|{key}", me.login))
}
/// `copy` vuelve a enviar a estas personas lo que no les llegó con `first`. Lo de las demás sigue por arreglar.
pub fn resent(first: u64, copy: u64, who: &[String]) {
    let edited = store().edit(first, |m| {
        let ours = |r: &&mut Return| r.open() && who.contains(&r.a);
        for r in m.returns.iter_mut().filter(ours) {
            r.again = copy;
        }
    });
    if edited.is_ok() {
        settled(first)
    }
}
/// Deja de recordar un correo en el que ya no queda nadie por arreglar.
pub(super) fn settled(msg: u64) {
    if matches!(store().msg(msg), Ok(Some(m)) if !m.returns.iter().any(Return::open)) {
        forget(|key, _| key == format!("m{msg}"))
    }
}
/// Ha escrito alguien desde esta dirección: la invitación que se le mandó sí le llega.
pub(super) fn reached(address: &str, at: i64) {
    forget(|key, a| key.starts_with('i') && a.out == 0 && a.to == address && a.at <= at)
}
/// Ha salido otra invitación para esta persona del equipo: lo que pasó con la anterior ya no importa.
pub fn invited(user: u64) {
    if ready() {
        forget(|key, _| key == format!("i{user}"))
    }
}
fn forget(which: impl Fn(&str, &Alert) -> bool) {
    for (k, v) in store().metas(FAIL).unwrap_or_default() {
        let key = k.rsplit('|').next().unwrap_or_default();
        let a = serde_json::from_str(&v).unwrap_or_default();
        if which(key, &a) {
            erase(&k)
        }
    }
}
/// Olvida lo que ya no se enseña: lo de hace un mes y lo que habla de un correo que ya no está.
pub(super) fn sweep() {
    let gone = |what: &str| {
        let (kind, id) = what.split_at(what.len().min(1));
        let id = id.parse().unwrap_or(0);
        match kind {
            "m" => matches!(store().msg(id), Ok(None)),
            "s" => !matches!(store().out(id), Ok(Some(o)) if stopped(&o)),
            _ => false,
        }
    };
    for (k, v) in store().metas(FAIL).unwrap_or_default() {
        let old = serde_json::from_str::<Alert>(&v).map_or(true, |a| a.at < now() - LIFE);
        if old || gone(k.rsplit('|').next().unwrap_or_default()) {
            erase(&k)
        }
    }
}
