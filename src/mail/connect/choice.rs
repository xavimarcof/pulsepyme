//! Lo que se elige sobre un buzón: cómo se usa dentro del CRM y quién lo ve.
use super::*;

/// Lo que se elige sobre una cuenta y no es secreto. Sirve para el asistente y para la
/// pantalla de configuración.
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Choice {
    pub name: String,
    pub color: String,
    pub aliases: Vec<String>,
    pub first: bool,
    pub signature: String,
    pub personal: bool,
    pub owner: String,
    pub everyone: bool,
    pub users: Vec<String>,
    pub groups: Vec<u64>,
    pub every: u16,
    pub auto: bool,
    pub window: u16,
    pub cap: u32,
    pub lot: u16,
    pub gap: u16,
    pub folders: Vec<String>,
    pub files: Download,
    pub start: bool,
}
pub fn color(s: &str) -> String {
    let s = s.trim().to_ascii_lowercase();
    if s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit()) {
        s
    } else {
        String::new()
    }
}
pub fn visible_name(s: &str) -> String {
    s.chars()
        .filter(|c| !c.is_control() && !"<>\"".contains(*c))
        .take(80)
        .collect()
}
/// Alias escritos uno por línea o separados por comas.
pub fn aliases(s: &str, address: &str) -> Result<Vec<String>, String> {
    let mut out: Vec<String> = vec![];
    for a in s
        .split([',', ';', '\n', ' '])
        .map(str::trim)
        .filter(|a| !a.is_empty())
    {
        let a = a.to_ascii_lowercase();
        if !address_ok(&a) {
            return Err(format!("«{a}» no es una dirección de correo válida"));
        }
        if a != address && !out.contains(&a) {
            out.push(a)
        }
    }
    if out.len() > 20 {
        return Err("Como mucho 20 alias por cuenta".into());
    }
    Ok(out)
}
/// Qué falta por elegir, para decirlo ahí mismo.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Gap {
    Aliases,
    Kind,
    Owner,
    People,
    Sync,
}
impl Choice {
    /// Lo elegido tal como llega, valga o no: es lo que se vuelve a enseñar.
    pub(super) fn sketch(f: &org::Fields, known: &[Folder]) -> Choice {
        let live = org::live();
        let num = |k: &str, hi: u64| f.get(k).parse::<u64>().unwrap_or(0).min(hi);
        let every = num("cada", 1440) as u16;
        let personal = f.get("tipo") == "personal";
        let everyone = !personal && f.get("todos") == "1";
        Choice {
            name: visible_name(f.get("nombre")),
            color: if f.get("color_propio") == "1" {
                color(f.get("color"))
            } else {
                String::new()
            },
            aliases: f.get("alias").lines().map(String::from).collect(),
            first: f.get("predeterminada") == "1",
            signature: f.get("firma").chars().take(2000).collect(),
            personal,
            owner: if personal {
                f.get("titular").into()
            } else {
                String::new()
            },
            everyone,
            users: if personal || everyone {
                vec![]
            } else {
                setup::chosen_people(f, &live)
            },
            groups: if personal || everyone {
                vec![]
            } else {
                setup::chosen_groups(f, &live)
            },
            every,
            auto: every > 0,
            window: num("ventana", 365) as u16,
            cap: num("tope", 500_000) as u32,
            lot: match num("lote", 100) as u16 {
                0 => 0,
                n => n.max(5),
            },
            gap: num("espera", 600) as u16,
            folders: folders(f, known),
            files: Download::parse(f.get("archivos")).unwrap_or_default(),
            start: f.get("empezar") == "1",
        }
    }
    pub(super) fn read(
        f: &org::Fields,
        address: &str,
        known: &[Folder],
    ) -> Result<Choice, (Gap, String)> {
        let c = Choice::sketch(f, known);
        let no = |at: Gap, text: &str| Err((at, text.to_owned()));
        let aliases = aliases(f.get("alias"), address).map_err(|e| (Gap::Aliases, e))?;
        if c.personal && !setup::is_active(&org::live(), &c.owner) {
            return no(Gap::Owner, "Elige quién es el titular del buzón personal");
        }
        if !c.personal && f.get("tipo") != "compartido" {
            return no(Gap::Kind, "Indica si el buzón es personal o compartido");
        }
        if !c.personal && !c.everyone && c.users.is_empty() && c.groups.is_empty() {
            return no(
                Gap::People,
                "Elige qué personas o equipos pueden ver este buzón",
            );
        }
        if c.every != 0 && !sync::INTERVALS.iter().any(|(m, _)| *m == c.every) {
            return no(Gap::Sync, "Elige una frecuencia de la lista");
        }
        if !sync::WINDOWS.iter().any(|(d, _)| *d == c.window) {
            return no(Gap::Sync, "Elige un periodo de la lista");
        }
        if c.window == 0 && f.get("todo_ok") != "1" {
            return no(
                Gap::Sync,
                "Para traer todo el historial marca la casilla de confirmación",
            );
        }
        Ok(Choice { aliases, ..c })
    }
    /// Lleva lo elegido a la cuenta.
    pub(super) fn apply(&self, a: &mut Account) {
        a.name = self.name.clone();
        a.color = self.color.clone();
        a.aliases = self.aliases.clone();
        if !self.signature.trim().is_empty() {
            a.signature = clean::compose_html(&clean::typed_html(&self.signature));
        }
        // Un buzón personal que ya existía no cambia de manos al volver a conectarlo.
        if !a.personal || a.owner.is_empty() {
            a.personal = self.personal;
            a.owner = self.owner.clone();
            a.everyone = self.everyone;
            a.users = self.users.clone();
            a.groups = self.groups.clone();
        }
        a.sync.every = self.every;
        a.sync.auto = self.auto;
        a.sync.window = self.window;
        a.sync.cap = self.cap;
        a.sync.lot = self.lot;
        a.sync.gap = self.gap;
        a.sync.resume = self.start;
        a.sync.paused = false;
        a.sync.next = if self.start || self.every > 0 {
            now()
        } else {
            0
        };
        a.folders = self.folders.clone();
        a.files = self.files;
    }
}
/// Carpetas elegidas; si están todas marcadas se guarda «todas», para que entren las nuevas.
pub fn folders(f: &org::Fields, known: &[Folder]) -> Vec<String> {
    let picked: Vec<String> = f
        .list("carpeta")
        .into_iter()
        .filter(|p| known.iter().any(|k| k.path == *p))
        .map(String::from)
        .collect();
    if picked.len() == known.len() {
        vec![]
    } else {
        picked
    }
}
pub fn known_folders(v: &Value) -> Vec<Folder> {
    v.as_array()
        .map(|l| {
            l.iter()
                .filter_map(|x| serde_json::from_value(x.clone()).ok())
                .take(300)
                .collect()
        })
        .unwrap_or_default()
}
fn default_choice(email: &str) -> Choice {
    let every = sync::proposed(store().account_by_address(email).as_ref());
    Choice {
        every,
        auto: every > 0,
        window: 30,
        start: true,
        owner: org::live()
            .org
            .by_login(email)
            .map(|u| u.login.clone())
            .unwrap_or_default(),
        ..Default::default()
    }
}
pub(super) fn load_choice(draft: &str, email: &str) -> Choice {
    store()
        .meta(&key(draft))
        .filter(|s| !s.is_empty())
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_else(|| default_choice(email))
}
/// Lo elegido se guarda con el alta hasta que se conecta el buzón.
pub(super) fn save_choice(draft: &str, c: &Choice) -> Res<()> {
    store().set_meta(&key(draft), &serde_json::to_string(c).unwrap_or_default())
}
