//! Direcciones escritas a mano: cuáles valen, qué les falta a las que no y qué erratas conocidas
//! conviene señalar. Aquí nunca se cambia nada: se dice y lo decide la persona.
use super::store::{Addr, fold};

/// Más destinatarios de los que caben en un campo.
const MOST: usize = 50;

/// ¿Es una dirección completa? La misma regla para las que se escriben, las que se guardan y las que se leen.
pub fn address_ok(s: &str) -> bool {
    let Some((name, domain)) = s.split_once('@') else {
        return false;
    };
    s.len() <= 254
        && (1..=64).contains(&name.len())
        && !name.starts_with('.')
        && !name.ends_with('.')
        && !name.contains("..")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._+-".contains(&b))
        && domain.contains('.')
        && domain.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}
/// Un trozo de lo escrito que no es una dirección, y por qué.
#[derive(Clone, Debug, PartialEq)]
pub struct Slip {
    /// Tal como se ha escrito, recortado.
    pub raw: String,
    /// «Falta el dominio después de la @».
    pub why: String,
    /// La que probablemente quería escribir.
    pub good: Option<String>,
}
/// Destinatarios escritos a mano: «Ana <ana@x.es>, b@y.es; c@z.es». Devuelve los que valen y los que no.
pub fn read(s: &str) -> (Vec<Addr>, Vec<Slip>) {
    let (mut out, mut bad): (Vec<Addr>, Vec<Slip>) = (vec![], vec![]);
    let mut parts = s
        .split([',', ';', '\n'])
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .peekable();
    while let Some(part) = parts.next() {
        let (name, raw) = match (part.rfind('<'), part.rfind('>')) {
            (Some(a), Some(b)) if a < b => (part[..a].trim(), part[a + 1..b].trim()),
            _ => ("", part),
        };
        let addr = raw.to_ascii_lowercase();
        if address_ok(&addr) {
            if !out.iter().any(|x| x.a == addr) {
                out.push(Addr::new(name, &addr))
            }
            continue;
        }
        // «pepe@empresa,com»: la coma ha partido la dirección en dos.
        let tail = parts
            .peek()
            .filter(|t| ending(t) && addr.contains('@') && !addr.ends_with('@'));
        let glued = tail
            .map(|t| format!("{addr}.{}", t.to_ascii_lowercase()))
            .filter(|a| address_ok(a));
        if let (Some(good), Some(tail)) = (glued, tail) {
            // Tal como está escrito, con el espacio que haya detrás de la coma.
            let at = |t: &str| t.as_ptr() as usize - s.as_ptr() as usize;
            let raw = &s[at(part)..at(tail) + tail.len()];
            bad.push(Slip {
                raw: raw.chars().take(80).collect(),
                why: "Hay una coma en lugar de un punto".into(),
                good: Some(good),
            });
            parts.next();
            continue;
        }
        bad.push(Slip {
            raw: part.chars().take(80).collect(),
            why: flaw(raw),
            good: mend(&addr),
        });
    }
    if out.len() > MOST {
        bad.push(Slip {
            raw: format!("{} direcciones", out.len()),
            why: format!("Demasiados destinatarios (máximo {MOST})"),
            good: None,
        });
        out.truncate(MOST);
    }
    (out, bad)
}
/// Parece el final de un dominio: «com», «es».
fn ending(s: &str) -> bool {
    (2..=4).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphabetic())
}
/// Qué le pasa a una dirección que no vale.
pub fn flaw(raw: &str) -> String {
    let s = raw.trim();
    let mut halves = s.split('@');
    let (name, domain) = (halves.next().unwrap_or_default(), halves.next());
    let odd = |c: &char| !(c.is_ascii_alphanumeric() || "._+-@".contains(*c));
    let said = match domain {
        None => "Falta la @",
        Some(_) if halves.next().is_some() => "Hay más de una @",
        Some(_) if name.is_empty() => "Falta el nombre antes de la @",
        Some("") => "Falta el dominio después de la @",
        _ if s.contains(char::is_whitespace) => "Sobra un espacio",
        _ if s.chars().any(|c| odd(&c)) => {
            let c = s.chars().find(odd).unwrap_or_default();
            return format!("«{}» no puede ir en una dirección", c.escape_debug());
        }
        Some(d) if s.contains("..") || d.starts_with('.') || d.ends_with('.') => {
            "Hay un punto de más"
        }
        _ if name.starts_with('.') || name.ends_with('.') => "Hay un punto de más",
        Some(d) if !d.contains('.') => "Falta el final del dominio (.com, .es…)",
        Some(d) if d.split('.').any(|l| l.starts_with('-') || l.ends_with('-')) => {
            "Hay un guion de más"
        }
        _ if s.len() > 254 => "Es demasiado larga",
        _ => "No es una dirección de correo válida",
    };
    said.into()
}

/// Cambia en lo escrito una dirección por otra, sin tocar lo demás.
pub fn swap(text: &str, bad: &str, good: &str) -> String {
    let at = text.to_ascii_lowercase().find(&bad.to_ascii_lowercase());
    match at.filter(|_| !bad.is_empty() && address_ok(good)) {
        Some(i) => format!("{}{good}{}", &text[..i], &text[i + bad.len()..]),
        None => text.to_owned(),
    }
}

// ── Erratas conocidas ──

/// Proveedores que usa medio mundo.
struct Common {
    host: &'static str,
    ends: &'static [&'static str],
    /// No hay más terminaciones que esas.
    only: bool,
}
const fn common(host: &'static str, ends: &'static [&'static str], only: bool) -> Common {
    Common { host, ends, only }
}
const COMMON: [Common; 9] = [
    common("gmail", &["com"], true),
    common("googlemail", &["com"], true),
    common("icloud", &["com"], true),
    common("hotmail", &["com", "es"], false),
    common("outlook", &["com", "es"], false),
    common("yahoo", &["com", "es"], false),
    common("movistar", &["es"], false),
    common("telefonica", &["net"], false),
    common("protonmail", &["com"], false),
];
/// Se parecen a uno de esos y son otros de verdad.
const REAL: [&str; 3] = ["mail", "email", "ymail"];
/// Terminaciones que no existen y quieren decir «.com».
const NOT_COM: [&str; 9] = [
    "con", "cmo", "ocm", "comm", "coom", "vom", "xom", "cpm", "cim",
];
/// La dirección que probablemente se quería escribir, si esta parece una errata conocida.
pub fn typo(address: &str) -> Option<String> {
    let (name, domain) = address.split_once('@')?;
    let (host, end) = domain.split_once('.')?;
    let (sub, last) = end.rsplit_once('.').unwrap_or(("", end));
    let right = if let Some(k) = COMMON.iter().find(|k| k.host == host) {
        // «gmail.es» no existe; «hotmail.fr», sí.
        let slip = NOT_COM.contains(&end) || ["c", "co", "cm", "om"].contains(&end);
        let wrong = !k.ends.contains(&end) && (k.only || slip);
        wrong.then(|| format!("{host}.{}", k.ends[0]))?
    } else if let Some(k) = COMMON
        .iter()
        .find(|k| !REAL.contains(&host) && near(host, k.host))
    {
        let end = k.ends.iter().find(|e| **e == end).unwrap_or(&k.ends[0]);
        format!("{}.{end}", k.host)
    } else if NOT_COM.contains(&last) {
        // «empresa.con»
        let dot = if sub.is_empty() { "" } else { "." };
        format!("{host}.{sub}{dot}com")
    } else {
        return None;
    };
    let good = format!("{name}@{right}");
    address_ok(&good).then_some(good)
}
/// A una letra de distancia: una de más, una de menos, una cambiada o dos en otro orden. La primera
/// tiene que estar: «wmail» no es «gmail».
fn near(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[head..], &b[head..]);
    let swapped =
        a.len() == b.len() && a.len() > 1 && a[0] == b[1] && a[1] == b[0] && a[2..] == b[2..];
    let one = match (a, b) {
        ([], [_]) | ([_], []) => true,
        ([_, x @ ..], [_, y @ ..]) if x == y => true,
        ([_, x @ ..], y) if x == y => true,
        (x, [_, y @ ..]) if x == y => true,
        _ => false,
    };
    swapped || (head > 0 && one)
}
/// Lo que se propone para una dirección que no vale.
fn mend(addr: &str) -> Option<String> {
    let tight: String = addr.split_whitespace().collect();
    let plain = fold(tight.trim_matches(|c: char| ".,:'\"()[]<>".contains(c)));
    let mut good = plain.clone();
    if let Some((name, domain)) = plain.split_once('@') {
        // «pepe@gmail» o «pepe@gmial»
        if !domain.is_empty() && !domain.contains('.') {
            let mut hosts = COMMON.iter();
            let k = hosts.find(|k| k.host == domain || near(domain, k.host))?;
            good = format!("{name}@{}.{}", k.host, k.ends[0]);
        }
    } else {
        // «pepegmail.com»: solo falta la arroba.
        let host = COMMON.iter().find_map(|k| {
            let mut hosts = k.ends.iter().map(|e| format!("{}.{e}", k.host));
            hosts.find(|h| plain.ends_with(h.as_str()))
        })?;
        good = format!("{}@{host}", plain.strip_suffix(host.as_str())?);
    }
    // Un texto cualquiera con espacios no es una dirección que arreglar.
    let one = addr.split_whitespace().count() <= 2;
    (one && address_ok(&good)).then(|| typo(&good).unwrap_or(good))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn se_dice_que_le_pasa_a_cada_una() {
        for (raw, why) in [
            ("pepe", "Falta la @"),
            ("pepe@", "Falta el dominio después de la @"),
            ("@empresa.es", "Falta el nombre antes de la @"),
            ("pepe@@empresa.es", "Hay más de una @"),
            ("pepe@empresa", "Falta el final del dominio (.com, .es…)"),
            ("pepe garcia@empresa.es", "Sobra un espacio"),
            ("pepe@empresa..es", "Hay un punto de más"),
            ("pepe.@empresa.es", "Hay un punto de más"),
            ("peña@empresa.es", "«ñ» no puede ir en una dirección"),
            ("pepe@-empresa.es", "Hay un guion de más"),
        ] {
            let (ok, bad) = read(raw);
            assert!(ok.is_empty(), "{raw}");
            assert_eq!(bad[0].why, why, "{raw}");
        }
        assert_eq!(
            read(&format!("{}@x.es", "a".repeat(70))).1[0].why,
            "No es una dirección de correo válida"
        );
    }
    #[test]
    fn las_buenas_se_leen_aunque_haya_una_mala() {
        let (ok, bad) = read("Ana <ana@x.es>; pepe@ , luis@y.es\nana@x.es");
        assert_eq!(
            ok.iter().map(|a| a.a.as_str()).collect::<Vec<_>>(),
            ["ana@x.es", "luis@y.es"]
        );
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].raw, "pepe@");
        assert_eq!(bad[0].good, None);
        let many = (0..60).map(|n| format!("a{n}@x.es,")).collect::<String>();
        assert_eq!((read(&many).0.len(), read(&many).1.len()), (50, 1));
    }
    #[test]
    fn lo_que_no_vale_a_veces_se_sabe_que_era() {
        for (raw, good) in [
            ("pepe@empresa,com", "pepe@empresa.com"),
            ("pepe@empresa, com", "pepe@empresa.com"),
            ("pepe@gmail", "pepe@gmail.com"),
            ("pepe @gmail.com", "pepe@gmail.com"),
            ("pepegmail.com", "pepe@gmail.com"),
            ("josé@empresa.es", "jose@empresa.es"),
            ("pepe@empresa.es.", "pepe@empresa.es"),
        ] {
            assert_eq!(read(raw).1[0].good.as_deref(), Some(good), "{raw}");
        }
        for raw in ["esto no es una dirección", "pepe@", "pepe@empresa", "@x.es"] {
            assert_eq!(read(raw).1[0].good, None, "{raw}");
        }
        // Lo que sigue a una coma y no es un final de dominio es otra dirección.
        assert_eq!(read("pepe@empresa, luis@y.es").0.len(), 1);
    }
    #[test]
    fn se_cambia_solo_la_que_se_pide() {
        assert_eq!(
            swap(
                "Ana <Ana@Gmial.com>, b@y.es",
                "ana@gmial.com",
                "ana@gmail.com"
            ),
            "Ana <ana@gmail.com>, b@y.es"
        );
        assert_eq!(swap("a@x.es", "b@x.es", "c@x.es"), "a@x.es");
        assert_eq!(swap("a@x.es", "a@x.es", "no vale"), "a@x.es");
        assert_eq!(swap("ñ@x.es", "ñ@x.es", "n@x.es"), "n@x.es");
    }
    #[test]
    fn erratas_conocidas_y_nada_mas() {
        for (bad, good) in [
            ("a@gmial.com", "a@gmail.com"),
            ("a@gmal.com", "a@gmail.com"),
            ("a@gmaill.com", "a@gmail.com"),
            ("a@gnail.com", "a@gmail.com"),
            ("a@gmail.con", "a@gmail.com"),
            ("a@gmail.es", "a@gmail.com"),
            ("a@gmail.co", "a@gmail.com"),
            ("a@hotmail.con", "a@hotmail.com"),
            ("a@hotmial.es", "a@hotmail.es"),
            ("a@outlok.com", "a@outlook.com"),
            ("a@yaho.es", "a@yahoo.es"),
            ("a@iclud.com", "a@icloud.com"),
            ("a@empresa.con", "a@empresa.com"),
            ("a@tienda.empresa.con", "a@tienda.empresa.com"),
            ("a@mgail.com", "a@gmail.com"),
        ] {
            let got = typo(bad);
            assert_eq!(got.as_deref(), Some(good), "{bad}");
        }
        for fine in [
            "a@gmail.com",
            "a@hotmail.es",
            "a@hotmail.fr",
            "a@outlook.cl",
            "a@hotmail.be",
            "a@protonmail.ch",
            "a@telefonica.com",
            "a@wmail.com",
            "a@cloud.com",
            "a@mail.com",
            "a@email.com",
            "a@ymail.com",
            "a@yahoo.com.mx",
            "a@empresa.co",
            "a@cliente1.example",
            "a@telefonica.net",
            "a@me.com",
            "sin arroba",
        ] {
            assert_eq!(typo(fine), None, "{fine}");
        }
    }
}
