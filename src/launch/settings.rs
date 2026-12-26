//! Lo que se elige al instalar. Casi todo sale de una sola cosa: la dirección con la que se abre.
use crate::Res;
use std::{env, net::IpAddr, path::PathBuf};

/// La dirección de quien solo quiere probarlo en su ordenador.
const TRIAL: &str = "http://localhost:8080";

/// Quién pone el HTTPS.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Https {
    /// Nadie: es una prueba en este mismo ordenador.
    None,
    /// Nosotros, con un certificado que se pide y se renueva solo.
    Own,
    /// Otro servidor web que ya estaba delante.
    Other,
}
#[derive(Clone, Debug)]
pub(crate) struct Settings {
    /// Todo lo que hay que conservar.
    pub data: PathBuf,
    /// Lo que solo sirve mientras está en marcha: sockets y estado.
    pub run: PathBuf,
    pub origin: String,
    /// El nombre o la IP de la dirección, sin puerto.
    pub host: String,
    pub https: Https,
    /// Quién es cada cual lo dice una red de Tailscale.
    pub tailscale: bool,
    /// Dónde se escucha: sin cifrar y, si el HTTPS es nuestro, cifrado.
    pub plain: String,
    pub secure: String,
}
fn var(name: &str) -> Option<String> {
    let value = env::var(name).ok()?.trim().to_owned();
    (!value.is_empty()).then_some(value)
}
impl Settings {
    pub fn load() -> Res<Self> {
        Self::read(&var)
    }
    fn read(var: &dyn Fn(&str) -> Option<String>) -> Res<Self> {
        let at = Address::parse(var("PULSEPYME_DIRECCION").as_deref().unwrap_or(TRIAL))?;
        let tailscale = match var("PULSEPYME_ACCESO").as_deref() {
            None => false,
            Some("tailscale") if !at.local => true,
            _ => {
                return Err(
                    "PULSEPYME_ACCESO solo puede ser «tailscale», y con una dirección https".into(),
                );
            }
        };
        let https = match (var("PULSEPYME_HTTPS").as_deref(), at.local) {
            (_, true) => Https::None,
            (None, _) if tailscale => Https::Other,
            (None | Some("automatico"), _) if !tailscale => Https::Own,
            (Some("otro"), _) => Https::Other,
            _ => return Err("PULSEPYME_HTTPS solo puede ser «automatico» u «otro»".into()),
        };
        if https == Https::Own && at.port.is_some() {
            return Err(
                "Con HTTPS automático la dirección no lleva puerto: tiene que ser el 443".into(),
            );
        }
        let data = match var("PULSEPYME_DATOS").or_else(|| var("STATE_DIRECTORY")) {
            Some(dir) => PathBuf::from(dir),
            None => home(var)?,
        };
        if !data.is_absolute() {
            return Err("PULSEPYME_DATOS tiene que ser una ruta completa".into());
        }
        let run = var("PULSEPYME_EN_MARCHA")
            .or_else(|| var("RUNTIME_DIRECTORY"))
            .map_or_else(|| data.join("en-marcha"), PathBuf::from);
        let plain = var("PULSEPYME_ESCUCHA").unwrap_or_else(|| match https {
            Https::Own => "[::]:80".into(),
            Https::None => format!("127.0.0.1:{}", at.port.unwrap_or(80)),
            Https::Other => "127.0.0.1:8080".into(),
        });
        let secure = var("PULSEPYME_ESCUCHA_HTTPS").unwrap_or_else(|| "[::]:443".into());
        for listen in [&plain, &secure] {
            if listen.parse::<std::net::SocketAddr>().is_err() {
                return Err(format!(
                    "«{listen}» no es una dirección donde escuchar, como 127.0.0.1:8080"
                ));
            }
        }
        Ok(Self {
            data,
            run,
            origin: at.origin(),
            host: at.host,
            https,
            tailscale,
            plain,
            secure,
        })
    }
    /// Cómo le dice el arranque al CRM desde dónde se entra.
    pub fn access(&self) -> &'static str {
        match self.https {
            Https::None => "local",
            _ if self.tailscale => "tailscale",
            _ => "internet",
        }
    }
    pub fn socket(&self, name: &str) -> PathBuf {
        self.run.join(format!("{name}.sock"))
    }
    /// La IP, si la dirección no es un dominio.
    pub fn ip(&self) -> Option<IpAddr> {
        self.host.trim_matches(['[', ']']).parse().ok()
    }
}
/// Sin decir dónde, los datos van a la carpeta de quien lo arranca.
fn home(var: &dyn Fn(&str) -> Option<String>) -> Res<PathBuf> {
    let base = var("XDG_DATA_HOME").or_else(|| Some(var("HOME")? + "/.local/share"));
    let base = base.ok_or("Di dónde se guardan los datos con PULSEPYME_DATOS")?;
    Ok(PathBuf::from(base).join("pulsepyme"))
}

#[derive(Debug, PartialEq)]
struct Address {
    host: String,
    port: Option<u16>,
    local: bool,
}
impl Address {
    /// Admite lo que se escribiría a mano: con «https://» o sin él, con la barra o con «/crm» detrás.
    fn parse(text: &str) -> Res<Self> {
        let bad = || {
            format!(
                "«{text}» no es una dirección válida. Escribe algo como https://crm.tuempresa.com o {TRIAL}"
            )
        };
        let clean = text.trim().to_lowercase();
        let (scheme, rest) = match clean.split_once("://") {
            Some((s @ ("http" | "https"), rest)) => (Some(s), rest),
            Some(_) => return Err(bad()),
            None => (None, clean.as_str()),
        };
        let rest = rest.trim_end_matches('/');
        let rest = rest.strip_suffix("/crm").unwrap_or(rest);
        let uri: axum::http::uri::Authority = rest.parse().map_err(|_| bad())?;
        let (host, port) = (uri.host().to_owned(), uri.port_u16());
        if rest.contains('@') || rest.rsplit(']').next().is_some_and(|p| p.ends_with(':')) {
            return Err(bad());
        }
        let ip = host.trim_matches(['[', ']']).parse::<IpAddr>().ok();
        let local = host == "localhost" || ip.is_some_and(|ip| ip.is_loopback());
        if !local && ip.is_none() && !domain(&host) {
            return Err(bad());
        }
        match (scheme, local) {
            (Some("https"), true) => Err("En tu ordenador se abre con http, no con https".into()),
            (Some("http"), false) => Err(
                "Fuera de tu ordenador, PulsePyme solo se abre por https: escribe la dirección con https://"
                    .into(),
            ),
            _ => Ok(Self { host, port, local }),
        }
    }
    fn origin(&self) -> String {
        let (scheme, usual) = if self.local {
            ("http", 80)
        } else {
            ("https", 443)
        };
        match self.port.filter(|p| *p != usual) {
            Some(port) => format!("{scheme}://{}:{port}", self.host),
            None => format!("{scheme}://{}", self.host),
        }
    }
}
/// Un nombre de dominio con al menos un punto, tal como lo admite un certificado.
fn domain(host: &str) -> bool {
    let label = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    let last = host.rsplit('.').next().unwrap_or_default();
    host.len() <= 253
        && host.contains('.')
        && host.split('.').all(label)
        && !last.bytes().all(|b| b.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn with(pairs: &[(&str, &str)]) -> Res<Settings> {
        Settings::read(&|name| match name {
            "HOME" => Some("/home/ana".into()),
            _ => (pairs.iter().find(|p| p.0 == name)).map(|p| p.1.to_owned()),
        })
    }
    fn at(address: &str) -> Res<Settings> {
        with(&[("PULSEPYME_DIRECCION", address)])
    }
    #[test]
    fn one_address_decides_the_rest() {
        let s = with(&[]).unwrap();
        assert_eq!((s.origin.as_str(), s.access()), (TRIAL, "local"));
        assert_eq!((s.https, s.plain.as_str()), (Https::None, "127.0.0.1:8080"));
        assert_eq!(s.data, PathBuf::from("/home/ana/.local/share/pulsepyme"));
        for text in [
            "crm.demo.example",
            "https://CRM.demo.example/",
            " https://crm.demo.example/crm ",
        ] {
            let s = at(text).unwrap();
            assert_eq!(
                (s.origin.as_str(), s.https),
                ("https://crm.demo.example", Https::Own)
            );
            assert_eq!((s.access(), s.plain.as_str()), ("internet", "[::]:80"));
        }
        let s = at("203.0.113.5").unwrap();
        assert_eq!(
            (s.origin.as_str(), s.ip().is_some()),
            ("https://203.0.113.5", true)
        );
        assert!(at("https://[2001:db8::1]").unwrap().ip().is_some());
        assert_eq!(
            at("localhost:9000").unwrap().origin,
            "http://localhost:9000"
        );
        assert_eq!(at("http://127.0.0.1").unwrap().plain, "127.0.0.1:80");
    }
    #[test]
    fn refuses_what_would_not_be_safe_or_would_not_work() {
        for bad in [
            "http://crm.demo.example",
            "https://localhost:8080",
            "https://crm.demo.example:8443",
            "https://ana@crm.demo.example",
            "ftp://crm.demo.example",
            "servidor",
            "https://crm..example",
            "https://-crm.example",
            "https://crm.example/otra",
            "http://192.168.1.10:8080",
            "https://300.1.1.1",
            "https://crm.example:",
        ] {
            assert!(at(bad).is_err(), "{bad}");
        }
        assert!(with(&[("PULSEPYME_DATOS", "datos")]).is_err());
        assert!(with(&[("PULSEPYME_ACCESO", "tailscale")]).is_err());
        assert!(
            with(&[
                ("PULSEPYME_HTTPS", "no"),
                ("PULSEPYME_DIRECCION", "crm.demo.example")
            ])
            .is_err()
        );
    }
    #[test]
    fn behind_another_server() {
        let s = with(&[
            ("PULSEPYME_HTTPS", "otro"),
            ("PULSEPYME_DIRECCION", "https://crm.demo.example:8443"),
        ])
        .unwrap();
        assert_eq!(
            (s.https, s.plain.as_str()),
            (Https::Other, "127.0.0.1:8080")
        );
        assert_eq!(s.origin, "https://crm.demo.example:8443");
        let s = with(&[
            ("PULSEPYME_ACCESO", "tailscale"),
            ("PULSEPYME_DIRECCION", "https://crm.demo.ts.net"),
        ])
        .unwrap();
        assert_eq!((s.https, s.access()), (Https::Other, "tailscale"));
    }
}
