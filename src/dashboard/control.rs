//! La identidad de la empresa, el consumo de inteligencia artificial con sus límites y los
//! avisos de lo que falla.
use super::*;
use std::sync::RwLock;

pub use pages::alerts::{banner, limits, panel};
pub use pages::company::{company, setup};

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Company {
    pub name: String,
    pub(super) legal: String,
    pub(super) tax: String,
    pub(super) address: String,
    /// Dirección que ha elegido para escribir y que sale en presupuestos y contratos (`mail::house`).
    pub sender: String,
    pub site: String,
    /// A qué se dedica, con sus palabras. Se lo cuenta al asistente.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub activity: String,
    /// Su zona horaria. Vacía, la del servidor.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub zone: String,
}
impl Company {
    /// ¿Está lo que tiene que llevar un presupuesto?
    pub fn billable(&self) -> bool {
        [&self.name, &self.legal, &self.tax, &self.address]
            .iter()
            .all(|v| !v.is_empty())
    }
    /// Los datos por el nombre de su campo.
    fn fields(&mut self) -> [(&'static str, &mut String); 7] {
        [
            ("name", &mut self.name),
            ("legal", &mut self.legal),
            ("tax", &mut self.tax),
            ("address", &mut self.address),
            ("site", &mut self.site),
            ("activity", &mut self.activity),
            ("zone", &mut self.zone),
        ]
    }
    pub fn field(&self, key: &str) -> String {
        let mut c = self.clone();
        let found = c.fields().into_iter().find(|(k, _)| *k == key);
        found.map_or_else(String::new, |(_, v)| v.clone())
    }
    pub fn issuer(&self) -> String {
        [&self.legal, &self.tax, &self.address, &self.sender]
            .into_iter()
            .filter(|v| !v.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" · ")
    }
    /// Quién emite un presupuesto o un contrato y cómo se le encuentra, en líneas. Sin las que falten.
    pub fn letterhead(&self) -> Vec<String> {
        let join = |a: &str, b: &str| match (a, b) {
            ("", b) => b.to_owned(),
            (a, "") => a.to_owned(),
            (a, b) => format!("{a} · {b}"),
        };
        let tax = if self.tax.is_empty() {
            String::new()
        } else {
            format!("NIF {}", self.tax)
        };
        let site = self.site.trim_start_matches("https://");
        let mut lines = vec![
            join(&self.legal, &tax),
            self.address.clone(),
            join(&self.sender, site.trim_end_matches('/')),
        ];
        lines.retain(|l| !l.is_empty());
        lines
    }
}
/// Cómo se llama el programa. Cambiarlo aquí lo cambia en todas las pantallas.
pub const PROGRAM: &str = "PulsePyme";
static COMPANY: RwLock<Option<Company>> = RwLock::new(None);
pub fn current() -> Company {
    COMPANY
        .read()
        .ok()
        .and_then(|v| v.clone())
        .unwrap_or_default()
}
pub fn brand() -> String {
    let n = current().name;
    if n.is_empty() { PROGRAM.into() } else { n }
}
/// El nombre de la app: «Talleres Demo CRM», o el del programa mientras la empresa no tenga nombre.
pub fn product() -> String {
    let n = current().name;
    if n.is_empty() {
        PROGRAM.into()
    } else {
        n + " CRM"
    }
}
pub fn init(db: &Database) -> Res<()> {
    let s = read(db)?;
    nivel::learn(&s);
    dates::settle(&s.company.zone);
    *COMPANY.write().map_err(err)? = Some(s.company);
    Ok(())
}
#[derive(Serialize, Deserialize)]
pub struct Usage {
    day: String,
    month: String,
    pub(super) limit: u32,
    pub(super) budget: i64,
    pub(super) rate: i64,
    /// Céntimos enteros de lo gastado este mes. Lo que no llega a uno, en `rest`.
    spent: i64,
    /// Millonésimas de euro que hay que sumar a `spent`: de 0 a 9.999.
    #[serde(default)]
    rest: i64,
    /// De lo gastado, en millonésimas, lo que se sabe de verdad. Lo demás es una estimación.
    #[serde(default)]
    known: i64,
    /// Tokens leídos y escritos este mes.
    #[serde(default)]
    pub(super) tokens: [u64; 2],
    pub(super) counts: BTreeMap<String, u32>,
    blocked: u64,
}
/// De fábrica se puede usar la IA sin configurar nada y sin sustos: como mucho cien peticiones al día y
/// quinientas de pago al mes, a un céntimo cada una.
impl Default for Usage {
    fn default() -> Self {
        Self {
            day: String::new(),
            month: String::new(),
            limit: 100,
            budget: 500,
            rate: 1,
            spent: 0,
            rest: 0,
            known: 0,
            tokens: [0; 2],
            counts: BTreeMap::new(),
            blocked: 0,
        }
    }
}
impl Usage {
    pub(super) fn refresh(&mut self) {
        let now = chrono::Local::now();
        let day = now.format("%Y-%m-%d").to_string();
        let month = now.format("%Y-%m").to_string();
        if month != self.month {
            self.month = month;
            self.spent = 0;
            self.rest = 0;
            self.known = 0;
            self.tokens = [0; 2];
        }
        if day != self.day {
            self.day = day;
            self.counts.clear();
            self.blocked = 0;
        }
    }
    /// Lo gastado este mes, en millonésimas de euro.
    fn total(&self) -> i64 {
        self.spent.saturating_mul(CENT).saturating_add(self.rest)
    }
    fn add(&mut self, micros: i64) {
        let total = self.total().saturating_add(micros).max(0);
        self.spent = total / CENT;
        self.rest = total % CENT;
    }
    /// Lo gastado, en céntimos y hacia arriba: por poco que sea, no se enseña un cero.
    pub(super) fn shown(&self) -> i64 {
        up(self.total())
    }
    /// De lo que se enseña, los céntimos que son una estimación.
    pub(super) fn guessed(&self) -> i64 {
        up(self.total().saturating_sub(self.known))
    }
    pub(super) fn used(&self) -> u32 {
        self.counts.values().sum()
    }
    /// ¿Cabe otra petición? Con `refresh` ya hecho.
    fn room(&self) -> Room {
        if self.used() >= self.limit {
            Room::Day
        } else if self.total().saturating_add(self.rate.max(1) * CENT)
            > self.budget.saturating_mul(CENT)
        {
            Room::Budget
        } else {
            Room::Open
        }
    }
    fn take(&mut self, source: &str, paid: bool) -> Result<Held, &'static str> {
        self.refresh();
        match self.room() {
            Room::Day => {
                return Err(
                    "Se ha llegado al máximo de peticiones de IA de hoy. Se cambia en Ajustes → Alertas y límites",
                );
            }
            Room::Budget if paid => {
                return Err(
                    "Se ha llegado al gasto máximo de IA de este mes. Se cambia en Ajustes → Alertas y límites",
                );
            }
            Room::Budget | Room::Open => {}
        }
        let micros = if paid { self.rate.max(1) * CENT } else { 0 };
        self.add(micros);
        *self.counts.entry(source.into()).or_default() += 1;
        Ok(Held {
            month: self.month.clone(),
            micros,
        })
    }
    /// Ha contestado: lo apartado se cambia por lo que ha costado, si se sabe.
    fn settle(&mut self, held: &Held, used: &ia::Used, cost: Option<i64>) {
        self.refresh();
        // Si entretanto ha cambiado el mes, su gasto se quedó en el anterior.
        if held.month != self.month {
            return;
        }
        for (n, more) in self.tokens.iter_mut().zip([used.read, used.wrote]) {
            *n = n.saturating_add(more)
        }
        if let Some(cost) = cost.filter(|_| held.micros > 0) {
            self.add(cost.saturating_sub(held.micros));
            self.known = self.known.saturating_add(cost)
        }
    }
}
/// Un céntimo, en millonésimas de euro.
const CENT: i64 = 10_000;
fn up(micros: i64) -> i64 {
    micros.max(0).saturating_add(CENT - 1) / CENT
}
/// Lo que se ha apartado para una petición antes de hacerla. Si nadie dice lo que ha costado, se queda así.
#[must_use]
pub struct Held {
    month: String,
    micros: i64,
}
/// Lo que dejan los límites de «Alertas y límites».
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Room {
    /// Una petición saldría ahora.
    Open,
    /// Se ha llegado al máximo del día.
    Day,
    /// Otra de pago pasaría del gasto máximo del mes. Las que no cuestan nada sí salen.
    Budget,
}
impl Room {
    pub fn admits(self, paid: bool) -> bool {
        self == Room::Open || self == Room::Budget && !paid
    }
}
/// Lo gastado y lo que se puede gastar: peticiones de hoy y su máximo, y céntimos del mes y su máximo.
pub struct Spending {
    pub today: u32,
    pub limit: u32,
    pub spent: i64,
    pub budget: i64,
}
pub fn spending(db: &Database) -> Spending {
    let mut u = read(db).map(|s| s.usage).unwrap_or_default();
    u.refresh();
    Spending {
        today: u.used(),
        limit: u.limit,
        spent: u.shown(),
        budget: u.budget,
    }
}
/// Lo mismo que mira `reserve`, sin gastar nada.
pub fn room(db: &Database) -> Room {
    let mut u = read(db).map(|s| s.usage).unwrap_or_default();
    u.refresh();
    u.room()
}
/// Apunta una petición antes de que salga; si es de pago, también su gasto. Si no cabe, la cuenta como
/// bloqueada.
pub fn reserve(db: &Database, source: &str, paid: bool) -> Result<Held, &'static str> {
    let taken = spend(db, source, paid);
    if taken.is_err() {
        blocked(db)
    }
    taken
}
/// Como `reserve`, para quien puede preguntar a otro: que esta no quepa no quiere decir que la petición
/// se quede sin respuesta. Si se queda, lo dice él con `blocked`.
pub fn spend(db: &Database, source: &str, paid: bool) -> Result<Held, &'static str> {
    const FAIL: &str = "No se ha podido reservar cuota de IA";
    let mut s = read(db).map_err(|_| FAIL)?;
    let held = s.usage.take(source, paid)?;
    save(db, &s).map_err(|_| FAIL)?;
    Ok(held)
}
/// Apunta lo que ha costado una petición que ha contestado, en millonésimas de euro. `None`, no se sabe:
/// vale lo que se apartó.
pub(crate) fn settle(db: &Database, held: Held, used: &ia::Used, cost: Option<i64>) {
    if let Ok(mut s) = read(db) {
        s.usage.settle(&held, used, cost);
        let _ = save(db, &s);
    }
}
/// Una petición se ha quedado sin respuesta por los límites.
pub fn blocked(db: &Database) {
    if let Ok(mut s) = read(db) {
        s.usage.refresh();
        s.usage.blocked += 1;
        let _ = save(db, &s);
    }
}
/// Las piezas del programa que no van bien, según el tablón del arranque. `mail`: hay buzones conectados.
/// Sin ellos, lo que les falte no es una avería.
fn faults(rows: Option<BTreeMap<String, launch::Row>>, mail: bool) -> Vec<String> {
    let Some(rows) = rows else {
        return vec!["No hay noticias de los servicios en segundo plano · no se sabe si se hacen las copias de seguridad".into()];
    };
    let said = |r: &launch::Row| match r.note.is_empty() {
        true => format!("{} · no va bien", r.name),
        false => format!("{} · {}", r.name, r.note),
    };
    let wrong = |r: &&launch::Row| !r.fine && (mail || !r.lacks);
    rows.values().filter(wrong).map(said).collect()
}
pub(super) fn issues(hub: &bots::Hub, s: &Usage) -> Vec<String> {
    // Antes la causa que el efecto: sin nadie que conteste, fallan los agentes.
    let mut out = ia::alerts(s.room(), &hub.providers());
    // La bandeja sigue funcionando igual: si no se dice, no se nota.
    if mail::rules::ai_stopped() {
        out.push("La IA no lee el correo · hay que volver a autorizarla en Ajustes → Correo".into())
    }
    out.extend(hub.failures());
    out.extend(faults(launch::board(), mail::connected()));
    if let Some(r) = launch::latest() {
        out.push(format!(
            "Ha salido la versión {} · cómo instalarla, en Ajustes → Automatizaciones",
            r.version
        ))
    }
    if s.used() * 5 >= s.limit * 4 {
        out.push(format!("Cuota diaria · {} de {}", s.used(), s.limit))
    }
    if s.budget > 0 && s.shown() * 5 >= s.budget * 4 {
        out.push(format!(
            "Gasto de IA de este mes · {} de {}",
            money(s.shown()),
            money(s.budget)
        ))
    }
    if s.blocked > 0 {
        out.push(import::wizard::plural(
            s.blocked as usize,
            "petición bloqueada hoy",
            "peticiones bloqueadas hoy",
        ))
    }
    out
}
#[derive(Deserialize)]
pub struct Limits {
    limit: u32,
    budget: String,
    rate: String,
}
/// Cambia los límites de consumo de inteligencia artificial.
pub(super) fn set_limits(db: &Database, f: Limits) -> Result<(), Refusal> {
    let mut s = read(db).map_err(|_| Refusal::Failed)?;
    let parse = |v: &str| {
        cents(v)
            .ok()
            .filter(|n| (0..=100000000).contains(n))
            .ok_or(Refusal::Invalid)
    };
    if f.limit > 10000 {
        return Err(Refusal::Invalid);
    }
    s.usage.limit = f.limit;
    // Sin un gasto por petición no habría tope: el mínimo es un céntimo.
    s.usage.rate =
        parse(&f.rate).and_then(|n| if n > 0 { Ok(n) } else { Err(Refusal::Invalid) })?;
    s.usage.budget = parse(&f.budget)?;
    s.record(format!(
        "IA · {} al día · {} al mes · {} por llamada",
        s.usage.limit,
        money(s.usage.budget),
        money(s.usage.rate)
    ));
    save(db, &s).map_err(|_| Refusal::Failed)
}
/// Los límites que hay puestos: peticiones al día y, en céntimos, lo que se gasta al mes y por llamada.
pub(crate) fn caps(db: &Database) -> (u32, i64, i64) {
    let u = read(db).map(|s| s.usage).unwrap_or_default();
    (u.limit, u.budget, u.rate)
}
pub(crate) fn cap(db: &Database, limit: u32, budget: &str, rate: &str) -> Result<(), Refusal> {
    let (budget, rate) = (budget.to_owned(), rate.to_owned());
    set_limits(
        db,
        Limits {
            limit,
            budget,
            rate,
        },
    )
}
/// Cambia solo los datos de la empresa que se dan, por el nombre de su campo.
pub(crate) fn amend(db: &Database, value: impl Fn(&str) -> Option<String>) -> Result<(), Refusal> {
    let mut c = current();
    for (key, slot) in c.fields() {
        if let Some(v) = value(key) {
            *slot = v.trim().to_owned()
        }
    }
    set_company(db, c)
}
/// Cambia la identidad de la empresa.
pub(super) fn set_company(db: &Database, mut c: Company) -> Result<(), Refusal> {
    c.name = c.name.trim().to_owned();
    if c.name.is_empty()
        || c.name.chars().count() > 48
        || c.fields()
            .iter()
            .any(|(_, v)| v.chars().any(char::is_control) || v.chars().count() > 160)
        || !dates::zoned(&c.zone)
        || (!c.sender.is_empty() && !mail::senders().iter().any(|a| a.address == c.sender))
    {
        return Err(Refusal::Invalid);
    }
    let mut s = read(db).map_err(|_| Refusal::Failed)?;
    s.company = c.clone();
    s.record(format!("Perfil de empresa · {}", c.name));
    save(db, &s).map_err(|_| Refusal::Failed)?;
    dates::settle(&c.zone);
    *COMPANY.write().map_err(|_| Refusal::Failed)? = Some(c);
    Ok(())
}
#[test]
fn hard_limits() {
    // De fábrica funciona, y con tope: cien al día y, de pago, quinientas al mes.
    let mut u = Usage::default();
    for _ in 0..100 {
        assert!(u.take("Asistente", true).is_ok())
    }
    assert!(u.take("Asistente", true).is_err() && u.take("Asistente", false).is_err());
    assert_eq!((u.room(), u.spent, u.used()), (Room::Day, 100, 100));
    u.limit = 10_000;
    let more = (0..)
        .take_while(|_| u.take("Agentes", true).is_ok())
        .count();
    assert_eq!((more, u.spent, u.room()), (400, 500, Room::Budget));
    // Las que no cuestan nada siguen saliendo, y no gastan.
    assert!(u.take("Agentes", false).is_ok() && u.spent == 500);
    // Con cero no sale ninguna de pago, y un gasto por petición de cero no abre la puerta.
    let mut u = Usage {
        budget: 0,
        rate: 0,
        ..Default::default()
    };
    assert!(u.take("Asistente", true).is_err() && u.take("Asistente", false).is_ok());
    u.budget = 3;
    let some = (0..)
        .take_while(|_| u.take("Asistente", true).is_ok())
        .count();
    assert_eq!(some, 3);
}
#[test]
fn lo_apartado_se_cambia_por_lo_que_ha_costado() {
    let mut u = Usage {
        limit: 1000,
        budget: 5,
        ..Default::default()
    };
    let used = |read, wrote| ia::Used {
        read,
        wrote,
        cost: None,
    };
    let held = u.take("Asistente", true).expect("cabe");
    assert_eq!((u.shown(), u.guessed()), (1, 1));
    u.settle(&held, &used(900, 100), Some(400));
    // Por poco que sea, no es un cero; y ya no es una estimación.
    assert_eq!((u.total(), u.shown(), u.guessed()), (400, 1, 0));
    assert_eq!(u.tokens, [900, 100]);
    // A cuatro centésimas de céntimo cada una, en cinco céntimos caben muchas más que cinco.
    for _ in 0..90 {
        let held = u.take("Asistente", true).expect("cabe");
        u.settle(&held, &used(900, 100), Some(400));
    }
    assert_eq!((u.total(), u.shown()), (36_400, 4));
    // Una cara cuenta entera, aunque pase del máximo: la siguiente ya no sale.
    let held = u.take("Asistente", true).expect("cabe");
    u.settle(&held, &used(9000, 9000), Some(90_000));
    assert_eq!((u.total(), u.room()), (126_400, Room::Budget));
    // Si no se sabe lo que ha costado, se queda lo apartado. Lo que es gratis no suma, diga lo que diga.
    u.budget = 500;
    let held = u.take("Asistente", true).expect("cabe");
    u.settle(&held, &used(5, 5), None);
    assert_eq!((u.total(), u.guessed()), (136_400, 1));
    let held = u.take("Asistente", false).expect("cabe");
    u.settle(&held, &used(5, 5), Some(70_000));
    assert_eq!(u.total(), 136_400);
    // La que contesta cuando ya es otro mes no toca el gasto del nuevo.
    let mut old = u.take("Asistente", true).expect("cabe");
    old.month = "2020-01".into();
    u.settle(&old, &used(5, 5), Some(0));
    assert_eq!(u.total(), 146_400);
    // Los datos de una versión anterior: todo lo gastado era una estimación.
    let mut v = serde_json::to_value(&u).expect("json");
    let campos = v.as_object_mut().expect("objeto");
    for nuevo in ["rest", "known", "tokens"] {
        campos.remove(nuevo);
    }
    let antes: Usage = serde_json::from_value(v).expect("datos de antes");
    assert_eq!(
        (antes.shown(), antes.guessed(), antes.tokens),
        (14, 14, [0; 2])
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn se_avisa_de_lo_que_no_va_y_de_no_saberlo() {
        let row = |name: &str, fine, note: &str| {
            let row = launch::Row {
                name: name.into(),
                fine,
                note: note.into(),
                ..Default::default()
            };
            (name.to_lowercase(), row)
        };
        let all = |rows: Vec<_>| faults(Some(rows.into_iter().collect()), false);
        assert!(all(vec![row("Correo", true, "En marcha")]).is_empty());
        assert_eq!(
            all(vec![
                row("Copia", false, "Falta espacio"),
                row("Correo", true, ""),
                row("Google", false, "")
            ]),
            ["Copia · Falta espacio", "Google · no va bien"]
        );
        assert_eq!(faults(None, false).len(), 1);
        // A quien no usa el correo no se le avisa de lo que solo hace falta para el correo.
        let mut buzones = row("Buzones", false, "falta Python");
        buzones.1.lacks = true;
        let rows = || Some([buzones.clone()].into());
        assert_eq!(
            (faults(rows(), false).len(), faults(rows(), true).len()),
            (0, 1)
        );
    }
}
