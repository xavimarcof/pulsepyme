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
pub const PROGRAM: &str = "Mostrador";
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
    pub(super) spent: i64,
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
        }
        if day != self.day {
            self.day = day;
            self.counts.clear();
            self.blocked = 0;
        }
    }
    pub(super) fn used(&self) -> u32 {
        self.counts.values().sum()
    }
    /// ¿Cabe otra petición? Con `refresh` ya hecho.
    fn room(&self) -> Room {
        if self.used() >= self.limit {
            Room::Day
        } else if self.spent.saturating_add(self.rate.max(1)) > self.budget {
            Room::Budget
        } else {
            Room::Open
        }
    }
    fn take(&mut self, source: &str, paid: bool) -> Result<(), &'static str> {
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
        if paid {
            self.spent += self.rate.max(1)
        }
        *self.counts.entry(source.into()).or_default() += 1;
        Ok(())
    }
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
        spent: u.spent,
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
pub fn reserve(db: &Database, source: &str, paid: bool) -> Result<(), &'static str> {
    let taken = spend(db, source, paid);
    if taken.is_err() {
        blocked(db)
    }
    taken
}
/// Como `reserve`, para quien puede preguntar a otro: que esta no quepa no quiere decir que la petición
/// se quede sin respuesta. Si se queda, lo dice él con `blocked`.
pub fn spend(db: &Database, source: &str, paid: bool) -> Result<(), &'static str> {
    const FAIL: &str = "No se ha podido reservar cuota de IA";
    let mut s = read(db).map_err(|_| FAIL)?;
    s.usage.take(source, paid)?;
    save(db, &s).map_err(|_| FAIL)
}
/// Una petición se ha quedado sin respuesta por los límites.
pub fn blocked(db: &Database) {
    if let Ok(mut s) = read(db) {
        s.usage.refresh();
        s.usage.blocked += 1;
        let _ = save(db, &s);
    }
}
/// Las piezas del programa que no van bien, según el tablón del arranque.
fn faults(rows: Option<BTreeMap<String, launch::Row>>) -> Vec<String> {
    let Some(rows) = rows else {
        return vec!["No hay noticias de los servicios en segundo plano · no se sabe si se hacen las copias de seguridad".into()];
    };
    let said = |r: &launch::Row| match r.note.is_empty() {
        true => format!("{} · no va bien", r.name),
        false => format!("{} · {}", r.name, r.note),
    };
    rows.values().filter(|r| !r.fine).map(said).collect()
}
pub(super) fn issues(hub: &bots::Hub, s: &Usage) -> Vec<String> {
    // Antes la causa que el efecto: sin nadie que conteste, fallan los agentes.
    let mut out = ia::alerts(s.room(), &hub.providers());
    // La bandeja sigue funcionando igual: si no se dice, no se nota.
    if mail::rules::ai_stopped() {
        out.push("La IA no lee el correo · hay que volver a autorizarla en Ajustes → Correo".into())
    }
    out.extend(hub.failures());
    out.extend(faults(launch::board()));
    if let Some(r) = launch::latest() {
        out.push(format!(
            "Ha salido la versión {} · cómo instalarla, en Ajustes → Automatizaciones",
            r.version
        ))
    }
    if s.used() * 5 >= s.limit * 4 {
        out.push(format!("Cuota diaria · {} de {}", s.used(), s.limit))
    }
    if s.budget > 0 && s.spent * 5 >= s.budget * 4 {
        out.push(format!(
            "Gasto de IA de este mes · {} de {}",
            money(s.spent),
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
        let all = |rows: Vec<_>| faults(Some(rows.into_iter().collect()));
        assert!(all(vec![row("Correo", true, "En marcha")]).is_empty());
        assert_eq!(
            all(vec![
                row("Copia", false, "Falta espacio"),
                row("Correo", true, ""),
                row("Google", false, "")
            ]),
            ["Copia · Falta espacio", "Google · no va bien"]
        );
        assert_eq!(faults(None).len(), 1);
    }
}
