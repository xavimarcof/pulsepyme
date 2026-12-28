//! El relevo: a qué proveedor se pregunta y a cuál se pasa cuando uno no puede contestar.
//!
//! La empresa pone sus proveedores en orden. Se pregunta al primero; si se ha quedado sin cuota o sin
//! saldo, o no responde, queda en pausa y contesta el siguiente. Cuando acaba la pausa se vuelve a
//! empezar por el primero, sin que nadie tenga que tocar nada.
use super::*;
use dashboard::control::{self, Room};

/// En un agente, que no tiene proveedor propio y sigue la lista de la empresa.
pub const COMPANY: &str = "empresa";
/// Cuántos proveedores caben en la lista de la empresa.
pub const PLACES: usize = 6;
/// Aunque un proveedor diga que vuelve dentro de días, se prueba antes: puede haberse recargado, y una
/// petición rechazada no cuesta nada.
const RETRY: i64 = 6 * 3600;
/// Pasado este tiempo desde la primera pregunta no se empieza con otro proveedor.
const PATIENCE: u64 = 120;

/// Por qué no ha contestado un proveedor y, si lo dice, cuándo volverá a hacerlo.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fault {
    pub state: KeyState,
    /// Segundos desde 1970. Cero si no lo dice.
    pub until: i64,
}
impl From<KeyState> for Fault {
    fn from(state: KeyState) -> Self {
        Fault { state, until: 0 }
    }
}
impl Fault {
    /// Lo que contesta un operario cuando falla: `{"error": código, "until": segundos}`.
    pub fn read(v: &Value) -> Self {
        let state = v["error"].as_str().and_then(KeyState::parse);
        Fault {
            state: state
                .filter(|s| !matches!(s, KeyState::Ok | KeyState::Unchecked))
                .unwrap_or(KeyState::Network),
            until: v["until"].as_i64().unwrap_or(0),
        }
    }
    /// Dicho para una persona, sin nombrar al proveedor.
    pub fn explain(self) -> String {
        self.pause("", Utc::now().timestamp()).explain()
    }
    fn pause(self, model: &str, now: i64) -> Pause {
        Pause {
            state: self.state,
            since: now,
            // Una hora que ya ha pasado no se anuncia.
            until: if self.until > now { self.until } else { 0 },
            retry: self.retry(now),
            model: model.to_owned(),
        }
    }
    /// Cuándo se le vuelve a preguntar. Cero: enseguida, el fallo era de esa respuesta.
    fn retry(self, now: i64) -> i64 {
        let wait = match self.state {
            KeyState::Limit | KeyState::Credit | KeyState::Network if self.until > now => {
                (self.until - now).clamp(30, RETRY)
            }
            KeyState::Limit => 15 * 60,
            KeyState::Credit => 3600,
            KeyState::Auth => RETRY,
            KeyState::Model => 1800,
            KeyState::Network => 120,
            KeyState::Format | KeyState::Ok | KeyState::Unchecked | KeyState::Other(_) => {
                return 0;
            }
        };
        now + wait
    }
}
/// Un proveedor al que no se pregunta por ahora.
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Pause {
    pub state: KeyState,
    pub since: i64,
    /// Cuándo dice el proveedor que volverá. Cero si no lo dice.
    pub until: i64,
    /// Cuándo se le vuelve a preguntar.
    pub retry: i64,
    /// Con qué modelo ha fallado. Solo cuenta si el fallo era ese: los demás sí se pueden usar.
    pub model: String,
}
impl Pause {
    /// En dos palabras, para una etiqueta.
    pub fn label(&self) -> &'static str {
        match self.state {
            KeyState::Limit => "Sin cuota",
            KeyState::Credit => "Sin saldo",
            KeyState::Auth => "Sin acceso",
            KeyState::Model => "Modelo no reconocido",
            _ => "No responde",
        }
    }
    /// Dicho para una persona: qué pasa y hasta cuándo.
    pub fn explain(&self) -> String {
        let what = match self.state {
            KeyState::Limit => "sin cuota",
            KeyState::Credit => "sin saldo",
            KeyState::Auth => "no acepta la clave",
            KeyState::Model if !self.model.is_empty() => {
                return format!("no reconoce el modelo «{}»", self.model);
            }
            KeyState::Model => "no reconoce el modelo",
            KeyState::Format => "ha dado una respuesta que no se entiende",
            _ => "no responde",
        };
        if self.until > 0 {
            format!("{what} hasta el {}", dates::said(self.until))
        } else {
            what.to_owned()
        }
    }
    /// Una espera más larga que la mayor que se pone es que el reloj ha ido hacia atrás: ya no vale.
    pub(super) fn active(&self, now: i64) -> bool {
        self.retry > now && self.retry - now <= RETRY
    }
    /// ¿Sigue valiendo esta, aunque quien ya la tenía haya vuelto a fallar? Si dura más y el fallo no
    /// cuenta nada nuevo: es de una petición anterior a ella, o ni siquiera dice hasta cuándo.
    fn outlasts(&self, new: &Pause, asked: i64) -> bool {
        let vague = new.until == 0 && (new.state == KeyState::Network || new.state == self.state);
        self.active(new.since) && self.retry > new.retry && (self.since > asked || vague)
    }
    pub(super) fn concerns(&self, model: &str) -> bool {
        self.state != KeyState::Model || self.model == model
    }
}
/// Un texto generado y quién lo ha escrito.
pub struct Reply {
    pub text: String,
    pub provider: String,
}
/// De dónde sale la petición.
#[derive(Clone, Copy)]
pub struct Source {
    /// Con qué nombre se apunta en el consumo del día.
    pub name: &'static str,
    /// Interesa contestar ya, aunque haya que probar con uno en pausa. Lo que se repite solo a cada rato
    /// puede esperar: insistir gastaría el límite del día sin que contestara nadie.
    pub waits: bool,
    /// Lleva texto de correos: solo sale mientras la empresa lo autorice.
    pub mail: bool,
}

impl Data {
    /// ¿Está conectado este proveedor?
    pub(super) fn has(&self, key: &str) -> bool {
        self.keys.contains_key(key)
    }
    /// Después de conectar o retirar una clave. En la lista solo hay proveedores conectados y, mientras
    /// quede alguno, no está vacía: contesta el que antes se conectó. Los demás no entran solos, que una
    /// clave puede ser para otra cosa y quien está en la lista recibe lo que se pregunta.
    pub(super) fn settle(&mut self) {
        let keys = &self.keys;
        self.order.retain(|p| keys.contains_key(&p.provider));
        self.uses.retain(|_, p| keys.contains_key(&p.provider));
        if self.order.is_empty()
            && let Some((first, _)) = keys.iter().min_by_key(|(_, k)| k.saved)
        {
            self.order.push(Pick {
                provider: first.clone(),
                ..Default::default()
            })
        }
    }
    /// A quién se pregunta, por orden: primero `own`, si lo hay, y detrás la lista de la empresa.
    pub(super) fn chain(&self, own: Option<Pick>) -> Vec<Pick> {
        let own = own.filter(|p| self.has(&p.provider));
        let mut out: Vec<Pick> = vec![];
        for p in own.into_iter().chain(self.order.iter().cloned()) {
            // Uno sin modelo y otro con el predeterminado de su clave son el mismo.
            let same = |x: &Pick| x.provider == p.provider && self.model(x) == self.model(&p);
            if !out.iter().any(same) {
                out.push(p)
            }
        }
        out
    }
    /// El modelo que se le pide de verdad: el de su puesto o, si no dice ninguno, el de su clave.
    fn model<'a>(&'a self, pick: &'a Pick) -> &'a str {
        match self.keys.get(&pick.provider) {
            Some(k) if pick.model.is_empty() => &k.model,
            _ => &pick.model,
        }
    }
    /// Lo elegido para una función. Nada, si sigue la lista de la empresa.
    pub(super) fn own(&self, u: Use) -> Option<Pick> {
        self.uses.get(u.key()).cloned()
    }
    fn paused(&self, key: &str, now: i64) -> Option<&Pause> {
        self.pauses.get(key).filter(|p| p.active(now))
    }
    /// Han cambiado los modelos: a los que fallaban por eso se les vuelve a preguntar.
    pub(super) fn remodel(&mut self) {
        self.pauses.retain(|_, p| p.state != KeyState::Model)
    }
    pub(super) fn standing(&self, pick: &Pick, now: i64) -> Standing {
        let key = pick.provider.as_str();
        if self.model(pick).is_empty() {
            Standing::NoModel
        } else if let Some(p) = self
            .paused(key, now)
            .filter(|p| p.concerns(self.model(pick)))
        {
            Standing::Paused(p.clone())
        } else if let Some(p) = self.pauses.get(key).filter(|p| p.until > now) {
            Standing::Due(p.clone())
        } else {
            Standing::Ready
        }
    }
    /// El primero de la cadena al que se preguntaría ahora.
    pub(super) fn next<'a>(&self, chain: &'a [Pick], room: Room, now: i64) -> Option<&'a Pick> {
        chain.iter().find(|p| {
            let ready = matches!(self.standing(p, now), Standing::Ready | Standing::Due(_));
            ready && room.admits(!self.free(p))
        })
    }
}
/// Cómo está un proveedor, para enseñarlo.
pub enum Standing {
    Ready,
    Paused(Pause),
    /// Ha acabado su pausa, pero él dijo que tardaría más: está por ver si contesta.
    Due(Pause),
    /// Falta decir qué modelo se le pide.
    NoModel,
}
/// Pide el texto al primero que pueda darlo.
pub(crate) async fn ask(
    db: &Database,
    source: Source,
    own: Option<Pick>,
    prompt: &str,
) -> Result<Reply, String> {
    let chain = data().chain(own.clone());
    let mut round = Round {
        db,
        source,
        prompt,
        chain: &chain,
        failed: vec![],
        blocked: None,
        over: false,
        sent: false,
    };
    let start = std::time::Instant::now();
    // Los que no dijeron cuándo volverían, por si no queda nadie más.
    let mut last: Vec<(i64, &Pick)> = vec![];
    for pick in &chain {
        if start.elapsed().as_secs() > PATIENCE {
            round.block("No ha dado tiempo a preguntar a los demás");
            break;
        }
        let (d, now) = (data(), Utc::now().timestamp());
        // Mientras contestaba el anterior, a este pueden haberlo quitado de la lista.
        if !d.chain(own.clone()).contains(pick) {
            continue;
        }
        let pause = d.paused(&pick.provider, now);
        if let Some(p) = pause.filter(|p| p.concerns(d.model(pick)))
            && !(source.waits && chain.len() == 1)
        {
            if source.waits && p.until <= now {
                last.push((p.retry, pick))
            }
            round.failed.push((pick.provider.clone(), p.clone()));
            continue;
        }
        match round.attempt(pick).await {
            Step::Told(reply) => return Ok(reply),
            Step::Next => {}
            Step::Stop => {
                last.clear();
                break;
            }
        }
    }
    // Nadie ha llegado a recibir la petición. Uno de ellos quizá ya pueda: primero, el que antes se
    // podría volver a probar.
    last.sort_by_key(|(retry, _)| *retry);
    for (_, pick) in last {
        if round.sent {
            break;
        }
        match round.attempt(pick).await {
            Step::Told(reply) => return Ok(reply),
            Step::Next => {}
            Step::Stop => break,
        }
    }
    if round.over {
        control::blocked(db)
    }
    Err(excuse(&round.failed, round.blocked.as_deref()))
}
/// Lo que lleva hecho una petición con su cadena.
struct Round<'a> {
    db: &'a Database,
    source: Source,
    prompt: &'a str,
    chain: &'a [Pick],
    /// A quién se ha preguntado sin éxito, o se ha saltado por estar en pausa.
    failed: Vec<(String, Pause)>,
    /// Lo primero que ha impedido preguntar a alguno.
    blocked: Option<String>,
    /// Los límites de la empresa no han dejado preguntar a alguno.
    over: bool,
    /// Ha llegado a salir hacia alguien.
    sent: bool,
}
enum Step {
    Told(Reply),
    Next,
    /// Lo que lo impide vale para todos.
    Stop,
}
impl Round<'_> {
    fn block(&mut self, why: impl Into<String>) {
        self.blocked.get_or_insert_with(|| why.into());
    }
    /// Por quién contesta: el primero de los que van delante que no ha podido.
    fn instead(&self, pick: &Pick) -> Option<&str> {
        let ahead = self.chain.iter().take_while(|p| *p != pick);
        ahead
            .map(|p| p.provider.as_str())
            .find(|k| self.failed.iter().any(|(f, _)| f == k))
    }
    async fn attempt(&mut self, pick: &Pick) -> Step {
        let key = pick.provider.as_str();
        // La autorización puede haberse retirado mientras contestaba el anterior.
        if self.source.mail && !mail::rules::ai_open() {
            self.block("La empresa ya no autoriza que la IA lea el correo");
            return Step::Stop;
        }
        // Lo que falla aquí es de la configuración: ni gasta ni pone en pausa.
        let api = match resolve(key, &pick.model) {
            Ok(api) => api,
            Err(e) => {
                self.block(format!("{}: {e}", name_of(key)));
                return Step::Next;
            }
        };
        // El gasto del mes solo corta a los de pago: detrás puede haber uno que no cueste nada. El máximo
        // del día es de todos.
        let paid = !data().free(pick);
        let held = match control::spend(self.db, self.source.name, paid) {
            Ok(held) => held,
            Err(e) => {
                self.block(e);
                self.over = true;
                return if paid && control::room(self.db) == Room::Budget {
                    Step::Next
                } else {
                    Step::Stop
                };
            }
        };
        self.sent = true;
        // Si estaba en pausa y se le pregunta igual, cuenta lo que diga ahora.
        self.failed.retain(|(k, _)| k != key);
        let (d, asked) = (data(), Utc::now().timestamp());
        let model = d.model(pick);
        let known = d.pauses.get(key).filter(|p| p.concerns(model));
        match bots::send(&api, self.prompt).await {
            Ok((text, used)) => {
                let cost = precios::cost(provider(key), &api.model, &used);
                control::settle(self.db, held, &used, cost);
                resume(key, known, self.instead(pick));
                Step::Told(Reply {
                    text,
                    provider: key.to_owned(),
                })
            }
            Err(fault) => {
                let now = Utc::now().timestamp();
                // Si entretanto se ha cambiado la clave o la dirección, el fallo era de la anterior.
                let stale = resolve(key, &pick.model)
                    .map_or(true, |x| (x.secret, x.url) != (api.secret, api.url));
                let pause = if stale {
                    fault.pause(model, now)
                } else {
                    hold(key, model, fault, asked, now)
                };
                self.failed.push((key.to_owned(), pause));
                Step::Next
            }
        }
    }
}
/// Deja a un proveedor en pausa y lo apunta, si no lo estaba ya por lo mismo. `asked` es cuándo se le
/// preguntó.
pub(super) fn hold(key: &str, model: &str, fault: Fault, asked: i64, now: i64) -> Pause {
    // El modelo solo importa si el fallo es suyo: por lo demás, el proveedor es el mismo con todos.
    let model = if fault.state == KeyState::Model {
        model
    } else {
        ""
    };
    keep(key, fault.pause(model, now), asked)
}
fn keep(key: &str, pause: Pause, asked: i64) -> Pause {
    if pause.retry > 0 {
        let _ = edit(|d| {
            let before = d.pauses.get(key).filter(|p| p.concerns(&pause.model));
            if before.is_some_and(|p| p.outlasts(&pause, asked)) {
                return Ok(());
            }
            let known = before.filter(|p| p.state == pause.state);
            let since = known.map_or(pause.since, |p| p.since);
            if known.is_none() {
                d.note(
                    pause.since,
                    format!("{}: {}", name_of(key), pause.explain()),
                )
            }
            d.pauses.insert(
                key.into(),
                Pause {
                    since,
                    ..pause.clone()
                },
            );
            Ok(())
        });
    }
    pause
}
/// Ha contestado: si estaba en pausa, ya no. `known` es la que tenía al preguntarle, e `instead`, el
/// primero al que se ha preguntado sin éxito.
fn resume(key: &str, known: Option<&Pause>, instead: Option<&str>) {
    let d = data();
    // Una pausa posterior a la pregunta es más reciente que esta respuesta: se queda.
    let back = known.is_some_and(|k| d.pauses.get(key).is_some_and(|p| p.retry == k.retry));
    let covering =
        instead.filter(|k| *k != key && d.covering.get(*k).map(String::as_str) != Some(key));
    let over = d.covering.contains_key(key);
    if !back && covering.is_none() && !over {
        return;
    }
    let now = Utc::now().timestamp();
    let _ = edit(|d| {
        if back {
            d.pauses.remove(key);
            d.note(now, format!("{} vuelve a responder", name_of(key)))
        }
        d.covering.remove(key);
        if let Some(k) = covering {
            d.note(now, format!("{} contesta por {}", name_of(key), name_of(k)));
            d.covering.insert(k.into(), key.into());
        }
        Ok(())
    });
}
/// Quita la pausa de un proveedor, porque alguien ha recargado el saldo o quiere probar ya.
pub(super) fn release(key: &str) -> Check<()> {
    edit(|d| {
        d.pauses.remove(key);
        Ok(())
    })
}
/// Lo que se dice cuando no ha podido contestar nadie.
fn excuse(failed: &[(String, Pause)], blocked: Option<&str>) -> String {
    let mut who: Vec<String> = failed
        .iter()
        .map(|(k, p)| format!("{}: {}", name_of(k), p.explain()))
        .collect();
    // El mismo proveedor puede estar dos veces en la lista, con dos modelos.
    who.dedup();
    match (who.is_empty(), blocked) {
        (true, Some(e)) => format!("{e}."),
        (true, None) => {
            "Todavía no hay ninguna IA conectada. Se conecta en Ajustes → Inteligencia artificial."
                .into()
        }
        (false, e) => format!(
            "Ahora no puede contestar la IA. {}.{}",
            who.join(". "),
            e.map_or(String::new(), |e| format!(" {e}."))
        ),
    }
}
/// Proveedores en pausa, para los avisos: cuál y qué le pasa. El que dijo hasta cuándo sigue aquí aunque
/// ya se le pueda volver a preguntar: si no, el aviso se iría sin que nada hubiera cambiado.
fn paused() -> Vec<(String, Pause)> {
    let (d, now) = (data(), Utc::now().timestamp());
    d.pauses
        .iter()
        .filter(|(k, p)| p.retry.max(p.until) > now && d.has(k))
        .map(|(k, p)| (k.clone(), p.clone()))
        .collect()
}
/// La pausa de un proveedor, si no se le pregunta por ahora.
pub fn pause(key: &str) -> Option<Pause> {
    data().paused(key, Utc::now().timestamp()).cloned()
}
/// Una línea por cada proveedor en pausa que se use para algo, con quién contesta en su lugar. `agents`
/// son los proveedores elegidos en los agentes.
pub fn alerts(room: Room, agents: &[String]) -> Vec<String> {
    let (d, now) = (data(), Utc::now().timestamp());
    // La cadena en la que está: la de la empresa o la de aquello para lo que se ha elegido.
    let chain = |key: &str| {
        if d.order.iter().any(|p| p.provider == key) {
            return Some(d.chain(None));
        }
        let own = USES.iter().filter_map(|u| d.own(u.0));
        own.chain(agents.iter().map(|k| Pick {
            provider: k.clone(),
            ..Default::default()
        }))
        .find(|p| p.provider == key)
        .map(|p| d.chain(Some(p)))
    };
    paused()
        .into_iter()
        .filter_map(|(key, pause)| {
            let mut chain = chain(&key)?;
            chain.retain(|p| p.provider != key);
            let who = match d.next(&chain, room, now) {
                Some(p) => format!("contesta {}", name_of(&p.provider)),
                None => "nadie contesta en su lugar".into(),
            };
            Some(format!("{} {} · {who}", name_of(&key), pause.explain()))
        })
        .collect()
}
/// A quién se preguntaría ahora para una función. Si no puede ninguno, el primero; nada, si no hay
/// ninguno conectado.
pub fn answering(u: Use, room: Room) -> Option<String> {
    let d = data();
    let chain = d.chain(d.own(u));
    d.next(&chain, room, Utc::now().timestamp())
        .or(chain.first())
        .map(|p| p.provider.clone())
}
/// La lista de la empresa, en una frase: «OpenAI → Mistral AI».
pub fn order_names() -> String {
    let d = data();
    let names: Vec<_> = d.order.iter().map(|p| name_of(&p.provider)).collect();
    names.join(" → ")
}
/// Todos los que podrían recibir lo que se pregunte para una función, por orden.
pub fn candidates(u: Use) -> Vec<String> {
    let d = data();
    let mut out: Vec<String> = vec![];
    for p in d.chain(d.own(u)) {
        if !out.contains(&p.provider) {
            out.push(p.provider)
        }
    }
    out
}
/// ¿Puede usarlo un agente con este modelo?
pub(crate) fn usable(key: &str, model: &str) -> Check<()> {
    if key != COMPANY {
        return resolve(key, model).map(|_| ());
    }
    if model.is_empty() {
        Ok(())
    } else {
        Err("La lista de la empresa ya dice el modelo de cada proveedor. Déjalo vacío")
    }
}
/// Varios nombres en una frase: «OpenAI, Mistral AI y Google Gemini».
pub fn names(keys: &[String]) -> String {
    phrase(keys.iter().map(|k| name_of(k).to_owned()))
}
pub(super) fn phrase(names: impl Iterator<Item = String>) -> String {
    let mut v: Vec<String> = vec![];
    for name in names {
        if !v.contains(&name) {
            v.push(name)
        }
    }
    match v.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} y {last}", rest.join(", ")),
        _ => v.concat(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pick(provider: &str) -> Pick {
        Pick {
            provider: provider.into(),
            ..Default::default()
        }
    }
    fn datos(order: &[&str]) -> Data {
        Data {
            keys: ["anthropic", "gemini", "openai"]
                .map(|k| (k.to_owned(), Key::default()))
                .into(),
            order: order.iter().map(|k| pick(k)).collect(),
            ..Default::default()
        }
    }
    fn nombres(chain: &[Pick]) -> Vec<&str> {
        chain.iter().map(|p| p.provider.as_str()).collect()
    }
    #[test]
    fn la_lista_solo_tiene_conectados_y_no_se_queda_vacia() {
        let mut d = Data::default();
        d.settle();
        assert!(d.chain(None).is_empty());
        let clave = |saved| Key {
            saved,
            ..Default::default()
        };
        // El primero que se conecta contesta a todo. El segundo no entra en la lista por su cuenta.
        for (k, saved) in [("openai", 1), ("anthropic", 2), ("gemini", 3)] {
            d.keys.insert(k.into(), clave(saved));
            d.settle();
            assert_eq!(nombres(&d.order), ["openai"]);
        }
        d.uses.insert(Use::Assistant.key().into(), pick("openai"));
        d.keys.remove("openai");
        d.settle();
        assert_eq!(nombres(&d.order), ["anthropic"]);
        assert_eq!(d.own(Use::Assistant), None);
        // Si quedan otros en la lista, no se añade a nadie.
        d.order = vec![pick("gemini"), pick("anthropic")];
        d.keys.remove("anthropic");
        d.settle();
        assert_eq!(nombres(&d.order), ["gemini"]);
    }
    #[test]
    fn el_elegido_va_primero_y_detras_la_lista() {
        let mut d = datos(&["anthropic", "openai"]);
        assert_eq!(nombres(&d.chain(None)), ["anthropic", "openai"]);
        for (own, esperado) in [
            ("openai", &["openai", "anthropic"][..]),
            ("gemini", &["gemini", "anthropic", "openai"]),
            // El elegido ya no tiene clave: contesta la lista.
            ("mistral", &["anthropic", "openai"]),
        ] {
            assert_eq!(nombres(&d.chain(Some(pick(own)))), esperado);
        }
        // El mismo proveedor con otro modelo es otro intento; con el predeterminado escrito, no.
        d.keys.get_mut("openai").expect("clave").model = "a".into();
        for (modelo, veces) in [("a", 1), ("b", 2)] {
            let own = Pick {
                model: modelo.into(),
                ..pick("openai")
            };
            let chain = d.chain(Some(own));
            let suyos = chain.iter().filter(|p| p.provider == "openai").count();
            assert_eq!((suyos, chain[0].model.as_str()), (veces, modelo));
        }
    }
    #[test]
    fn contesta_el_primero_que_puede() {
        let now = 1_798_000_000;
        let mut d = datos(&["openai", "anthropic"]);
        let next = |d: &Data, room| {
            let who = d.chain(None);
            d.next(&who, room, now).map(|p| p.provider.clone())
        };
        // Con clave, pero sin modelo que pedirles, no contesta ninguno.
        assert_eq!(next(&d, Room::Open), None);
        assert!(matches!(
            d.standing(&pick("openai"), now),
            Standing::NoModel
        ));
        for k in d.keys.values_mut() {
            k.model = "modelo-1".into()
        }
        assert_eq!(next(&d, Room::Open).as_deref(), Some("openai"));
        let pause = |retry| Pause {
            state: KeyState::Credit,
            since: now - 60,
            until: now + 7 * 86400,
            retry,
            ..Default::default()
        };
        d.pauses.insert("openai".into(), pause(now + 60));
        assert_eq!(next(&d, Room::Open).as_deref(), Some("anthropic"));
        // Acabada la espera se le pregunta otra vez, aunque dijera que tardaría más.
        d.pauses.insert("openai".into(), pause(now));
        assert_eq!(next(&d, Room::Open).as_deref(), Some("openai"));
        assert!(matches!(d.standing(&pick("openai"), now), Standing::Due(_)));
        for room in [Room::Day, Room::Budget] {
            assert_eq!(next(&d, room), None);
        }
    }
    #[test]
    fn una_pausa_mas_larga_solo_la_quita_lo_que_dice_algo_nuevo() {
        let now = 1_798_000_000;
        let nueva = |state, until| Fault { state, until }.pause("", now);
        let vieja = |state, until| Pause {
            since: now - 600,
            ..Fault { state, until }.pause("", now - 60)
        };
        use KeyState::{Auth, Credit, Limit, Network};
        let queda = |v: Pause, n: Pause| v.outlasts(&n, now - 30);
        // Un corte no borra que la cuota se ha acabado hasta mañana, ni otro «sin cuota» sin fecha.
        assert!(queda(vieja(Limit, now + 86400), nueva(Network, 0)));
        assert!(queda(vieja(Limit, now + 86400), nueva(Limit, 0)));
        // Se cambió la clave y ahora dice cuándo vuelve, o que no hay saldo: eso es lo que pasa.
        assert!(!queda(vieja(Auth, 0), nueva(Limit, now + 1200)));
        assert!(!queda(vieja(Auth, 0), nueva(Credit, 0)));
        assert!(!queda(vieja(Limit, now + 86400), nueva(Limit, now + 1200)));
        // La respuesta es de antes de la pausa.
        assert!(vieja(Auth, 0).outlasts(&nueva(Limit, now + 1200), now - 900));
        // Y la que dura menos no se queda nunca.
        assert!(!queda(vieja(Network, 0), nueva(Limit, 0)));
    }
    #[test]
    fn contesta_por_quien_va_delante() {
        let db = Database::builder()
            .create_with_backend(redb::backends::InMemoryBackend::new())
            .expect("base");
        let chain = [pick("anthropic"), pick("openai"), pick("gemini")];
        let round = |failed: &[&str]| Round {
            db: &db,
            source: Source {
                name: "Asistente",
                waits: true,
                mail: false,
            },
            prompt: "",
            chain: &chain,
            failed: failed
                .iter()
                .map(|k| (k.to_string(), Pause::default()))
                .collect(),
            blocked: None,
            over: false,
            sent: true,
        };
        // El principal, en el último intento, no contesta por su reserva.
        assert_eq!(round(&["gemini", "openai"]).instead(&chain[0]), None);
        assert_eq!(
            round(&["gemini", "openai"]).instead(&chain[2]),
            Some("openai")
        );
        assert_eq!(
            round(&["openai", "anthropic"]).instead(&chain[2]),
            Some("anthropic")
        );
    }
    #[test]
    fn cada_fallo_tiene_su_espera() {
        let now = 1_798_000_000;
        let espera = |state, until| Fault { state, until }.retry(now) - now;
        assert_eq!(espera(KeyState::Limit, now + 600), 600);
        // Una semana sin cuota: se dice, pero se prueba antes por si se recarga.
        assert_eq!(espera(KeyState::Limit, now + 7 * 86400), RETRY);
        assert_eq!(espera(KeyState::Limit, 0), 900);
        assert_eq!(espera(KeyState::Limit, now - 5), 900);
        assert_eq!(espera(KeyState::Credit, 0), 3600);
        assert_eq!(espera(KeyState::Network, 0), 120);
        assert_eq!(espera(KeyState::Network, now + 900), 900);
        assert_eq!(Fault::from(KeyState::Format).retry(now), 0);
    }
    #[test]
    fn una_pausa_no_dura_de_mas_ni_afecta_a_otro_modelo() {
        let now = 1_798_000_000;
        let pausa = |state| Fault { state, until: 0 }.pause("a", now);
        assert!(pausa(KeyState::Limit).active(now) && !pausa(KeyState::Limit).active(now + 900));
        // El reloj estaba adelantado un día al ponerla, y lo han corregido.
        assert!(!pausa(KeyState::Limit).active(now - 86400));
        assert!(pausa(KeyState::Limit).concerns("b") && !pausa(KeyState::Model).concerns("b"));
        assert!(pausa(KeyState::Model).explain().contains("«a»"));
        let tarde = Fault {
            state: KeyState::Limit,
            until: now - 5,
        };
        assert_eq!(tarde.pause("", now).explain(), "sin cuota");
    }
    #[test]
    fn se_entiende_lo_que_dice_un_operario() {
        assert_eq!(
            Fault::read(&json!({"error":"limit","until":1798369454})),
            Fault {
                state: KeyState::Limit,
                until: 1798369454
            }
        );
        for raro in [
            json!({}),
            json!({"error":"ok"}),
            json!({"error":"?"}),
            Value::Null,
        ] {
            assert_eq!(Fault::read(&raro), KeyState::Network.into());
        }
    }
    #[test]
    fn el_motivo_nombra_a_todos() {
        let p = |state, until| Pause {
            state,
            until,
            ..Default::default()
        };
        let texto = excuse(
            &[
                ("anthropic".into(), p(KeyState::Limit, 1_798_369_454)),
                ("openai".into(), p(KeyState::Credit, 0)),
            ],
            Some("Se ha llegado al gasto máximo de IA de este mes"),
        );
        let hasta = format!("hasta el {}", dates::said(1_798_369_454));
        for x in [
            hasta.as_str(),
            "Anthropic (Claude): sin cuota hasta el 27 dic",
            "OpenAI",
            "sin saldo",
            "gasto máximo",
        ] {
            assert!(texto.contains(x), "{x}: {texto}");
        }
        assert_eq!(excuse(&[], Some("Límite")), "Límite.");
    }
}
