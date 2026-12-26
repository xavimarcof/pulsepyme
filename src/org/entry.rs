//! Quién puede entrar según su correo: los dominios de la empresa y las empresas de fuera, cada
//! una con su tope de permisos. Estar en un dominio admitido no da acceso a nadie: a cada persona
//! hay que darla de alta. Esto decide a quién se puede dar de alta y quién deja de poder entrar.
use super::*;

/// Una empresa de fuera cuya gente entra solo a lo que se le ha abierto.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Partner {
    pub id: u64,
    pub name: String,
    /// Dominios («gestoria.es») y correos sueltos («ana@gmail.com») de su gente.
    pub addresses: Vec<String>,
    /// El rol con el que entran. Es también su tope: ningún ajuste personal lo pasa.
    pub role: String,
}
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Debug)]
#[serde(default)]
pub struct Entry {
    /// Los dominios de la empresa. Sin ninguno se admite cualquiera.
    pub domains: Vec<String>,
    pub partners: Vec<Partner>,
}
impl Entry {
    pub(super) fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
/// De parte de quién viene una dirección de correo.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Place<'a> {
    /// De la empresa.
    House,
    /// De una empresa de fuera con acceso limitado.
    Partner(&'a Partner),
    /// De un dominio que no se admite.
    Outside,
}
fn domain(address: &str) -> &str {
    address.rsplit_once('@').map_or("", |(_, d)| d)
}
/// ¿Cubre esta entrada, un dominio o un correo suelto, esa dirección? El dominio tiene que ser
/// el mismo: `empresa.es` no admite `otra.empresa.es`.
fn matches(entry: &str, address: &str) -> bool {
    let what = if entry.contains('@') {
        address
    } else {
        domain(address)
    };
    !entry.is_empty() && entry.eq_ignore_ascii_case(what)
}
pub fn valid_domain(text: &str) -> bool {
    let labels: Vec<&str> = text.split('.').collect();
    let sound = |l: &&str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
    };
    let last = labels.last().copied().unwrap_or_default();
    text.len() <= 253
        && labels.len() >= 2
        && labels.iter().all(sound)
        && last.len() >= 2
        && !last.bytes().all(|b| b.is_ascii_digit())
}
/// Dominios de los que cualquiera puede tener un correo.
const PUBLIC: [&str; 24] = [
    "gmail.com",
    "googlemail.com",
    "hotmail.com",
    "hotmail.es",
    "outlook.com",
    "outlook.es",
    "live.com",
    "msn.com",
    "yahoo.com",
    "yahoo.es",
    "ymail.com",
    "icloud.com",
    "me.com",
    "mac.com",
    "aol.com",
    "gmx.com",
    "gmx.es",
    "proton.me",
    "protonmail.com",
    "telefonica.net",
    "movistar.es",
    "terra.es",
    "ono.com",
    "mail.com",
];
pub fn public_domain(text: &str) -> bool {
    PUBLIC.contains(&text)
}
/// Lo que puede escribirse en un cuadro de direcciones, separado por comas, espacios o líneas.
/// Con `people`, también correos sueltos.
pub(super) fn parse(text: &str, people: bool) -> Out<Vec<String>> {
    let mut out: Vec<String> = vec![];
    for word in text.split(|c: char| c.is_whitespace() || matches!(c, ',' | ';')) {
        let word = word.trim_start_matches('@').to_lowercase();
        if word.is_empty() || out.contains(&word) {
            continue;
        }
        let person = word.contains('@');
        let sound = if person {
            valid_login(&word) && valid_domain(domain(&word))
        } else {
            valid_domain(&word)
        };
        if !sound {
            let word = clean(&word, 80);
            return bad(format!(
                "«{word}» no es un dominio válido. Escríbelo como en un correo, detrás de la arroba: empresa.es"
            ));
        }
        if person && !people {
            return bad(format!(
                "«{word}» es un correo. Aquí van dominios, como {}",
                domain(&word)
            ));
        }
        out.push(word);
    }
    if out.len() > 50 {
        return bad("No caben más de 50 direcciones.");
    }
    Ok(out)
}
/// Los módulos que se pueden abrir a una empresa de fuera. La administración del CRM, nunca.
pub fn lendable(m: M) -> bool {
    let kept = matches!(m, M::Agentes | M::CorreoCuentas | M::CorreoReglas);
    !kept && (m.info().group != "Administración" || m == M::Datos)
}
/// Quita de una matriz lo que no se abre a nadie de fuera.
pub fn lent(cells: &Cells) -> Cells {
    let mut c = cells.clone();
    for m in perms::MODULES.iter().filter(|m| !lendable(**m)) {
        for a in perms::ACTIONS {
            c.set(*m, *a, NONE)
        }
    }
    c.normalized()
}
impl Org {
    /// De parte de quién viene quien entra con ese correo. Quien tiene la propiedad de la
    /// instalación es siempre de la empresa: ninguna lista lo puede dejar fuera.
    pub fn place(&self, login: &str) -> Place<'_> {
        if !login.is_empty() && login == self.root {
            return Place::House;
        }
        // Un correo suelto manda sobre el dominio al que pertenece.
        for whole in [true, false] {
            let ours = |a: &String| a.contains('@') == whole && matches(a, login);
            let mut partners = self.entry.partners.iter();
            if let Some(p) = partners.find(|p| p.addresses.iter().any(ours)) {
                return Place::Partner(p);
            }
        }
        let domains = &self.entry.domains;
        if domains.is_empty() || domains.iter().any(|d| matches(d, login)) {
            Place::House
        } else {
            Place::Outside
        }
    }
    pub fn partner(&self, id: u64) -> Option<&Partner> {
        self.entry.partners.iter().find(|p| p.id == id)
    }
    /// El tope de permisos de una persona, si es de una empresa de fuera.
    pub(super) fn ceiling(&self, u: &User) -> Option<(Cells, u8)> {
        match self.place(&u.login) {
            Place::Partner(p) => {
                let cells = self.role(&p.role).map(|r| Cells::from_map(&r.cells));
                Some((lent(&cells.unwrap_or_default()), self.role_hidden(&p.role)))
            }
            _ => None,
        }
    }
    /// Estado con el que se atiende a una persona: quien es de un dominio que ya no se admite no
    /// entra, aunque su cuenta siga activa.
    pub fn standing(&self, u: &User) -> Status {
        match u.status {
            Status::Active | Status::Pending if self.place(&u.login) == Place::Outside => {
                Status::Suspended
            }
            s => s,
        }
    }
    /// Personas en activo de una empresa de fuera.
    pub fn people_of(&self, id: u64) -> Vec<&User> {
        self.users
            .iter()
            .filter(|u| u.status != Status::Archived)
            .filter(|u| matches!(self.place(&u.login), Place::Partner(p) if p.id == id))
            .collect()
    }
}
