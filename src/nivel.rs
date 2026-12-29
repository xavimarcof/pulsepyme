//! Cuánto explica el programa a cada persona y qué le enseña primero: sencillo, intermedio o experto.
//!
//! El nivel no es un permiso. No quita nada: lo que no sale de entrada está detrás de «Más», una
//! dirección escrita a mano funciona igual, y un error, un aviso o un importe pendiente se ven siempre.
//! Lo que la empresa ya usa tampoco se esconde, sea del nivel que sea.
use super::*;
use std::{
    collections::BTreeSet,
    sync::{
        RwLock,
        atomic::{AtomicBool, Ordering},
    },
};

mod pages;
pub use pages::{card, change, face, link, page};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Level {
    /// No ha usado nunca un CRM.
    #[serde(rename = "sencillo")]
    Simple,
    /// Ha usado alguno.
    #[serde(rename = "intermedio")]
    Middle,
    /// Lo quiere ver y decidir todo.
    #[serde(rename = "experto")]
    Expert,
}
impl Level {
    pub const ALL: [Level; 3] = [Level::Simple, Level::Middle, Level::Expert];
    pub fn key(self) -> &'static str {
        match self {
            Level::Simple => "sencillo",
            Level::Middle => "intermedio",
            Level::Expert => "experto",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Level::Simple => "Sencillo",
            Level::Middle => "Intermedio",
            Level::Expert => "Experto",
        }
    }
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.key() == text)
    }
}

/// Lo que hay que saber de los ajustes en cada página, para no leerlos enteros cada vez.
#[derive(Default)]
struct Known {
    /// El nivel con el que empieza quien no ha elegido otro.
    level: Option<Level>,
    projects: bool,
    money: bool,
    /// Las fichas y los productos de ejemplo, que no cuentan como uso.
    cards: BTreeSet<u64>,
    products: BTreeSet<u64>,
}
static KNOWN: RwLock<Option<Known>> = RwLock::new(None);
static AGENTS: AtomicBool = AtomicBool::new(false);

/// Se queda con lo que interesa de unos ajustes recién leídos o guardados.
pub fn learn(s: &dashboard::Settings) {
    estreno::learn(&s.start);
    let sample = s.start.sample.as_ref();
    let known = Known {
        level: s.start.level,
        projects: s
            .projects()
            .keys()
            .any(|k| !sample.is_some_and(|m| m.projects.contains_key(k))),
        money: s
            .invoiced()
            .any(|k| !sample.is_some_and(|m| m.invoices.contains_key(k))),
        cards: sample.map(ejemplo::Sample::people).unwrap_or_default(),
        products: sample
            .map(|m| m.products.keys().copied().collect())
            .unwrap_or_default(),
    };
    if let Ok(mut k) = KNOWN.write() {
        *k = Some(known)
    }
}
/// ¿Trabaja o ha trabajado algún agente?
pub fn agents(some: bool) {
    AGENTS.store(some, Ordering::Relaxed)
}
/// El nivel con el que empieza quien no ha elegido otro. Sin decidir, se enseña todo.
pub fn usual() -> Level {
    let known = KNOWN.read().ok();
    let level = known.as_ref().and_then(|k| k.as_ref()?.level);
    level.unwrap_or(Level::Expert)
}
/// El nivel de una persona.
pub fn of(u: &org::User) -> Level {
    u.level.unwrap_or_else(usual)
}
/// El nivel con el que se pinta la página: el de quien mira o, en una vista previa, el de esa persona.
pub fn current() -> Level {
    let live = org::live();
    let login = team::login();
    let user = live.org.by_login(&login).filter(|_| !login.is_empty());
    user.map_or_else(usual, of)
}
pub fn simple() -> bool {
    current() == Level::Simple
}

// ── El menú ──

/// Los apartados que salen de entrada, en su orden, cuando el menú es corto.
pub const SHORT: [&str; 6] = [
    "/crm",
    "/crm/contactos",
    "/crm/agenda",
    "/crm/documentos",
    "/crm/buzon",
    "/crm/chat",
];
/// Los que se suman en el intermedio.
const MIDDLE: [&str; 6] = [
    "/crm/tablero",
    "/crm/proyectos",
    "/crm/cobros",
    "/crm/contratos",
    "/crm/catalogo",
    "/crm/informe",
];
/// Lo que la empresa ya usa, visto por la persona que mira.
#[derive(Default)]
pub struct Used {
    projects: bool,
    money: bool,
    products: bool,
    deals: bool,
    contracts: bool,
    agents: bool,
}
impl Used {
    pub fn now(db: &Database) -> Self {
        let Ok(known) = KNOWN.read() else {
            return Self::default();
        };
        let Some(known) = known.as_ref() else {
            return Self::default();
        };
        let (deals, contracts) = directory::uses(db, &known.cards).unwrap_or_default();
        let products = sales::catalog(db).unwrap_or_default();
        Used {
            projects: known.projects,
            money: known.money,
            products: products.iter().any(|p| !known.products.contains(&p.id)),
            deals,
            contracts,
            agents: AGENTS.load(Ordering::Relaxed),
        }
    }
    fn has(&self, href: &str) -> bool {
        match href {
            "/crm/proyectos" => self.projects,
            "/crm/cobros" => self.money,
            "/crm/catalogo" => self.products,
            "/crm/tablero" => self.deals,
            "/crm/contratos" => self.contracts,
            "/crm/agentes" | "/crm/equipo-ia" => self.agents,
            // Solo está en el menú si se usa.
            "/crm/whatsapp" => true,
            _ => false,
        }
    }
}
/// ¿Sale este apartado de entrada en ese nivel? `waiting`: tiene algo pendiente de mirar.
pub fn upfront(level: Level, href: &str, used: &Used, waiting: bool) -> bool {
    match level {
        Level::Expert => true,
        _ if waiting || used.has(href) || SHORT.contains(&href) => true,
        Level::Middle => MIDDLE.contains(&href),
        Level::Simple => false,
    }
}

// ── Las palabras ──

/// Palabras del oficio que quien no ha usado nunca un CRM no tiene por qué conocer, y cómo se dicen en el nivel
/// sencillo. Por orden: primero las frases, después las palabras sueltas.
const PLAIN: [(&str, &str); 18] = [
    ("Nuevo lead", "Nuevo contacto"),
    ("Crear un lead", "Crear un contacto"),
    ("Crear lead", "Crear contacto"),
    ("Tu primer lead", "Tu primer contacto"),
    ("tu primer lead", "tu primer contacto"),
    ("Nuevos leads", "Posibles clientes"),
    ("Integraciones MCP", "Conectar otros programas"),
    ("una aplicación conectada (MCP)", "una aplicación conectada"),
    ("con su clave (webhook)", "con su clave"),
    ("Claves de API", "Claves"),
    ("Automatizaciones y API", "Automatizaciones"),
    ("clave de API", "clave"),
    ("Leads", "Posibles clientes"),
    ("leads", "posibles clientes"),
    ("Lead", "Posible cliente"),
    ("lead", "posible cliente"),
    ("Razón social", "Nombre con el que facturas"),
    ("Domicilio fiscal", "Dirección"),
];
pub fn plain(text: &str) -> String {
    let mut out = text.to_owned();
    for (from, to) in PLAIN {
        if out.contains(from) {
            out = out.replace(from, to)
        }
    }
    out
}
/// Cómo tiene que explicar las cosas el asistente a quien pregunta.
pub fn manner() -> &'static str {
    match current() {
        Level::Simple => {
            "Quien pregunta no ha usado nunca un CRM. Explica con palabras corrientes, sin jerga ni siglas; di «posible cliente» y no «lead». Da un solo camino, el más corto, y acaba proponiendo el paso siguiente.\n"
        }
        Level::Middle => "",
        Level::Expert => "Quien pregunta conoce el programa: ve al grano.\n",
    }
}
/// Un texto del programa, con las palabras de quien mira. Nunca con algo que haya escrito una persona.
pub fn say(text: &str) -> String {
    if simple() {
        plain(text)
    } else {
        text.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [&str; 15] = [
        "/crm",
        "/crm/agenda",
        "/crm/revisar",
        "/crm/contactos",
        "/crm/tablero",
        "/crm/documentos",
        "/crm/contratos",
        "/crm/catalogo",
        "/crm/proyectos",
        "/crm/cobros",
        "/crm/informe",
        "/crm/chat",
        "/crm/agentes",
        "/crm/buzon",
        "/crm/ajustes",
    ];
    fn seen(level: Level, used: &Used, waiting: &[&str]) -> Vec<&'static str> {
        let on = |h: &&str| upfront(level, h, used, waiting.contains(h));
        ALL.into_iter().filter(on).collect()
    }
    #[test]
    fn cada_nivel_ensena_lo_suyo_y_uno_mas_alto_nunca_menos() {
        let none = Used::default();
        let [simple, middle, expert] = Level::ALL.map(|l| seen(l, &none, &[]));
        assert_eq!(simple.len(), SHORT.len());
        assert_eq!(middle.len(), SHORT.len() + MIDDLE.len());
        assert_eq!(expert, ALL);
        assert!(simple.iter().all(|h| middle.contains(h)));
    }
    #[test]
    fn lo_que_ya_se_usa_o_espera_algo_no_se_esconde() {
        let used = Used {
            projects: true,
            agents: true,
            ..Default::default()
        };
        let simple = seen(Level::Simple, &used, &["/crm/revisar"]);
        for href in ["/crm/proyectos", "/crm/agentes", "/crm/revisar"] {
            assert!(simple.contains(&href), "{href}");
        }
        assert!(!simple.contains(&"/crm/cobros"));
    }
    #[test]
    fn los_ejemplos_no_cuentan_como_uso() {
        let mut s = dashboard::Settings::default();
        s.projects_mut().insert("1".into(), Default::default());
        learn(&s);
        assert!(KNOWN.read().unwrap().as_ref().unwrap().projects);
        let mut sample = crate::ejemplo::Sample::default();
        sample.projects.insert("1".into(), String::new());
        s.start.sample = Some(sample);
        learn(&s);
        assert!(!KNOWN.read().unwrap().as_ref().unwrap().projects);
    }
    #[test]
    fn en_el_sencillo_se_dice_sin_jerga() {
        assert_eq!(plain("Nuevo lead"), "Nuevo contacto");
        assert_eq!(
            plain("Los leads y un lead"),
            "Los posibles clientes y un posible cliente"
        );
        assert_eq!(plain("Presupuestos"), "Presupuestos");
        // Quien no ha elegido nada lo ve como siempre.
        assert_eq!(say("Nuevo lead"), "Nuevo lead");
    }
    #[test]
    fn un_nivel_se_guarda_con_su_nombre() {
        for l in Level::ALL {
            assert_eq!(serde_json::to_string(&l).unwrap(), format!("{:?}", l.key()));
            assert_eq!(Level::parse(l.key()), Some(l));
        }
        assert_eq!(Level::parse("otro"), None);
    }
}
