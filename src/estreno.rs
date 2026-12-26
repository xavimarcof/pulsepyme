//! La primera vez: qué se le pregunta a quien estrena la instalación, por dónde va y qué le queda.
//!
//! Tiene dos partes. Hasta que hay una cuenta se llega con el enlace creado en el servidor y manda
//! `auth`, que pide aquí qué enseñar. Después se sigue desde dentro, en `/crm/estreno`. Menos la cuenta
//! y el nombre de la empresa, todo se puede saltar, y en cada paso se guarda lo escrito para seguir otro
//! día. Lo que quede por hacer se recuerda en Inicio, y solo se da por hecho cuando lo está.
use super::*;
use nivel::Level;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::RwLock,
};

mod pages;
pub use pages::ia::{DOOR as AI, done as assisted};
pub use pages::{act, helper, home, opening, page, progress, starters, zones};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Step {
    #[serde(rename = "nivel")]
    Level,
    #[serde(rename = "cuenta")]
    Account,
    #[serde(rename = "movil")]
    Lock,
    #[serde(rename = "empresa")]
    Company,
    #[serde(rename = "datos")]
    Data,
    #[serde(rename = "correo")]
    Mail,
    #[serde(rename = "asistente")]
    Ai,
    #[serde(rename = "equipo")]
    Team,
}
impl Step {
    pub fn key(self) -> &'static str {
        match self {
            Step::Level => "nivel",
            Step::Account => "cuenta",
            Step::Lock => "movil",
            Step::Company => "empresa",
            Step::Data => "datos",
            Step::Mail => "correo",
            Step::Ai => "asistente",
            Step::Team => "equipo",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Step::Level => "Cómo quieres empezar",
            Step::Account => "Tu cuenta",
            Step::Lock => "Doble protección",
            Step::Company => "Tu empresa",
            Step::Data => "Tus datos",
            Step::Mail => "Tu correo",
            Step::Ai => "El asistente",
            Step::Team => "Tu equipo",
        }
    }
    /// Los que se hacen ya desde dentro.
    fn inside(self) -> bool {
        self >= Step::Company
    }
    pub fn parse(text: &str) -> Option<Self> {
        path(Level::Expert, false)
            .iter()
            .copied()
            .find(|s| s.key() == text)
    }
}
/// Los pasos de cada nivel, en orden. En el sencillo se entra cuanto antes: como mucho, cuatro pantallas.
/// Lo que falte espera en Inicio.
pub fn path(level: Level, local: bool) -> &'static [Step] {
    use Step::*;
    match level {
        nivel::Level::Simple if local => &[Level, Account, Data],
        nivel::Level::Simple => &[Level, Account, Lock],
        // En el propio ordenador no entra nadie más: todavía no hay equipo al que invitar.
        _ if local => &[Level, Account, Lock, Company, Data, Mail, Ai],
        _ => &[Level, Account, Lock, Company, Data, Mail, Ai, Team],
    }
}

/// Por dónde va la puesta en marcha. Se guarda con los ajustes de la empresa.
#[derive(Clone, Default, PartialEq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Start {
    /// El nivel con el que empieza quien no elige otro.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub level: Option<Level>,
    /// Lo escrito que todavía no está en su sitio. Nunca una contraseña.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    draft: BTreeMap<String, String>,
    /// Los pasos por los que se ha pasado, hechos o saltados.
    #[serde(skip_serializing_if = "BTreeSet::is_empty")]
    passed: BTreeSet<Step>,
    /// El paso desde el que se ha ido a otra pantalla, para ofrecer la vuelta.
    #[serde(skip_serializing_if = "Option::is_none")]
    away: Option<Step>,
    /// Se ha llegado al final.
    done: bool,
    /// Ya no quiere ver «Primeros pasos».
    hidden: bool,
    /// Ha visto la clave que abre las copias.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    key: bool,
    /// Lo que se ha cargado de ejemplo.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sample: Option<ejemplo::Sample>,
}
static LIVE: RwLock<Option<Arc<Start>>> = RwLock::new(None);

/// Se queda con unos ajustes recién leídos o guardados.
pub fn learn(s: &Start) {
    if let Ok(mut live) = LIVE.write() {
        *live = Some(Arc::new(s.clone()))
    }
}
pub fn current() -> Arc<Start> {
    let live = LIVE.read().ok().and_then(|l| l.clone());
    live.unwrap_or_default()
}
impl Start {
    fn path(&self) -> &'static [Step] {
        path(self.level.unwrap_or(Level::Expert), org::local())
    }
    /// ¿Está a medias?
    pub fn going(&self) -> bool {
        self.level.is_some() && !self.done
    }
    /// El paso que toca: el primero de los de dentro por el que no se ha pasado. Sin nombre de empresa no se
    /// pasa del suyo.
    fn next(&self, named: bool) -> Option<Step> {
        if !named {
            return Some(Step::Company);
        }
        let mut left = self.path().iter().copied().filter(|s| s.inside());
        left.find(|s| !self.passed.contains(s))
    }
    /// El que va delante de ese, si es de los de dentro.
    fn before(&self, step: Step) -> Option<Step> {
        let path = self.path();
        let at = path.iter().position(|s| *s == step)?;
        at.checked_sub(1).map(|i| path[i]).filter(|s| s.inside())
    }
    /// Qué número hace un paso y cuántos son. Sin nada, si no está en su camino.
    fn count(&self, step: Step) -> Option<(usize, usize)> {
        let path = self.path();
        let at = path.iter().position(|s| *s == step)?;
        Some((at + 1, path.len()))
    }
    pub fn typed(&self, key: &str) -> &str {
        self.draft.get(key).map_or("", String::as_str)
    }
    /// Apunta lo escrito. Lo que se deja en blanco se borra.
    fn note(&mut self, key: &str, value: &str) {
        let value: String = value.trim().chars().take(400).collect();
        if value.is_empty() {
            self.draft.remove(key);
        } else {
            self.draft.insert(key.into(), value);
        }
    }
}
/// Cambia la puesta en marcha y lo guarda.
fn change(db: &Database, f: impl FnOnce(&mut Start)) -> Res<()> {
    dashboard::begin(db, f)
}

/// Ha visto la clave de las copias: ya puede tenerla apuntada.
pub fn keyed(db: &Database) {
    if !current().key {
        let _ = change(db, |s| s.key = true);
    }
}

// ── Hasta tener cuenta ──

/// Lo que escribe quien estrena, sin su contraseña.
#[derive(Default)]
pub struct Told<'a> {
    pub level: &'a str,
    pub name: &'a str,
    pub email: &'a str,
    pub company: &'a str,
    pub activity: &'a str,
}
/// Apunta lo escrito al estrenar y dice qué falta. Con todo, quién estrena y si se deja para luego la
/// aplicación del móvil, que en una instalación de prueba no se le pide a quien quiere ir a lo sencillo.
pub fn told(db: &Database, t: &Told) -> Result<(org::Founder, bool), &'static str> {
    let saved = change(db, |s| {
        s.level = Level::parse(t.level).or(s.level);
        for (key, value) in [
            ("nombre", t.name),
            ("correo", t.email),
            ("empresa", t.company),
            ("actividad", t.activity),
        ] {
            s.note(key, value)
        }
    });
    if saved.is_err() {
        return Err("No se ha podido guardar. Vuelve a intentarlo.");
    }
    let Some(level) = Level::parse(t.level) else {
        return Err("Elige primero cómo quieres empezar.");
    };
    if t.name.trim().is_empty() {
        return Err("Escribe tu nombre.");
    }
    if t.name.trim().chars().count() > 80 {
        return Err("Ese nombre es demasiado largo.");
    }
    if level == Level::Simple {
        let company = t.company.trim();
        if company.is_empty() {
            return Err("Escribe el nombre de tu empresa. Si todavía no tiene, vale el tuyo.");
        }
        if company.chars().count() > 48 {
            return Err("El nombre de la empresa es demasiado largo: caben 48 letras.");
        }
    }
    let who = org::Founder {
        name: t.name.trim().to_owned(),
        level: Some(level),
    };
    Ok((who, level == Level::Simple && org::local()))
}
/// Ya hay cuenta: lo que se había dicho de la empresa pasa a su sitio. A dónde se va ahora: a seguir con los
/// pasos o, si no queda ninguno, dentro.
pub fn opened(db: &Database) -> bool {
    let s = current();
    let named = !control::current().name.is_empty()
        || !s.typed("empresa").is_empty()
            && control::amend(db, |key| match key {
                "name" => Some(s.typed("empresa").to_owned()),
                "activity" => Some(s.typed("actividad").to_owned()),
                // No se le pregunta: la más probable, y no la de un servidor cualquiera.
                "zone" => Some(dates::likely().to_owned()),
                _ => None,
            })
            .is_ok();
    let more = s.next(named).is_some();
    let _ = change(db, |s| {
        for key in ["nombre", "correo", "empresa", "actividad"] {
            s.draft.remove(key);
        }
        s.passed.extend([Step::Level, Step::Account, Step::Lock]);
        s.done = !more;
    });
    more
}

// ── Lo que queda por hacer ──

/// Lo que recuerda «Primeros pasos». Cada cosa está hecha solo si lo está de verdad: no basta con haber
/// pasado por su paso.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Task {
    Lock,
    Company,
    Data,
    Mail,
    Ai,
    Quote,
    Team,
    Key,
}
/// Las que se enseñan a cada nivel. La clave de las copias, solo donde las hay. En una instalación de prueba solo entra quien tiene el ordenador delante:
/// no hay equipo al que invitar, y se recuerda la aplicación que se ha dejado para luego.
fn tasks(level: Level, local: bool, copies: bool) -> Vec<Task> {
    let mut list = vec![Task::Data, Task::Quote, Task::Mail, Task::Ai];
    if level != Level::Simple || !local {
        list.insert(0, Task::Company)
    }
    if local {
        list.push(Task::Lock)
    } else {
        list.push(Task::Team)
    }
    if copies {
        list.push(Task::Key)
    }
    list
}
/// Lo que hay de verdad en la instalación, sin contar los ejemplos.
#[derive(Clone, Copy, Default)]
pub struct Facts {
    /// Están los datos que hacen falta para dar un presupuesto.
    pub company: bool,
    pub contacts: bool,
    pub quotes: bool,
    pub mail: bool,
    pub ai: bool,
    pub team: bool,
    pub locked: bool,
    pub key: bool,
}
impl Facts {
    fn has(&self, task: Task) -> bool {
        match task {
            Task::Lock => self.locked,
            Task::Company => self.company,
            Task::Data => self.contacts,
            Task::Mail => self.mail,
            Task::Ai => self.ai,
            Task::Quote => self.quotes,
            Task::Team => self.team,
            Task::Key => self.key,
        }
    }
    pub fn now(db: &Database) -> Self {
        let made = current().sample.as_ref().map(ejemplo::Sample::people);
        let (contacts, quotes) = directory::own(db, &made.unwrap_or_default()).unwrap_or_default();
        let live = org::live();
        let me = team::login();
        Facts {
            company: control::current().billable(),
            contacts,
            quotes,
            mail: mail::connected(),
            ai: assisted(),
            team: live.org.users.len() > 1,
            locked: auth::handle().is_none_or(|a| !a.alone(&me)),
            key: current().key,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn en_el_sencillo_se_esta_dentro_en_cuatro_pantallas() {
        // La doble protección son dos: vincular la aplicación y guardar los códigos.
        for local in [true, false] {
            let steps = path(Level::Simple, local);
            let screens = steps.len() + usize::from(steps.contains(&Step::Lock));
            assert!(screens <= 4, "{steps:?}");
        }
        assert!(!path(Level::Simple, true).contains(&Step::Lock));
        for level in [Level::Middle, Level::Expert] {
            assert_eq!(path(level, false).len(), 8);
            assert!(!path(level, true).contains(&Step::Team));
        }
    }
    #[test]
    fn se_sigue_por_donde_se_iba() {
        let mut s = Start {
            level: Some(Level::Middle),
            ..Default::default()
        };
        assert!(s.going());
        assert_eq!(s.next(false), Some(Step::Company));
        assert_eq!(s.next(true), Some(Step::Company));
        s.passed.insert(Step::Company);
        // Sin nombre no se pasa de la empresa, aunque se diga que ya se ha pasado.
        assert_eq!(s.next(false), Some(Step::Company));
        assert_eq!(s.next(true), Some(Step::Data));
        s.passed.extend([Step::Data, Step::Ai]);
        assert_eq!(s.next(true), Some(Step::Mail));
        s.passed.extend([Step::Mail, Step::Team]);
        assert_eq!(s.next(true), None);
        assert_eq!(s.before(Step::Data), Some(Step::Company));
        assert_eq!(s.before(Step::Company), None);
        assert_eq!(s.count(Step::Mail), Some((6, 8)));
    }
    #[test]
    fn lo_escrito_se_guarda_y_en_blanco_se_borra() {
        let mut s = Start::default();
        s.note("legal", "  Reformas Demo SL ");
        assert_eq!(s.typed("legal"), "Reformas Demo SL");
        let text = serde_json::to_string(&s).unwrap();
        assert_eq!(serde_json::from_str::<Start>(&text).unwrap(), s);
        s.note("legal", " ");
        assert_eq!(s.typed("legal"), "");
        assert!(s.draft.is_empty());
    }
    #[test]
    fn cada_paso_se_encuentra_por_su_nombre() {
        for s in path(Level::Expert, false) {
            assert_eq!(Step::parse(s.key()), Some(*s));
            assert_eq!(serde_json::to_value(s).unwrap(), s.key());
        }
        assert_eq!(Step::parse("otro"), None);
    }
    #[test]
    fn solo_esta_hecho_lo_que_lo_esta() {
        let none = Facts::default();
        for level in Level::ALL {
            for local in [true, false] {
                let list = tasks(level, local, true);
                assert!(list.iter().all(|t| !none.has(*t)));
                assert!(
                    list.contains(&Task::Key) && !tasks(level, local, false).contains(&Task::Key)
                );
                assert_eq!(list.contains(&Task::Team), !local);
                assert_eq!(list.contains(&Task::Lock), local);
            }
        }
        let some = Facts { mail: true, ..none };
        assert!(some.has(Task::Mail) && !some.has(Task::Ai));
    }
}
