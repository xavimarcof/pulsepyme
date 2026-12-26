//! A qué direcciones se puede llamar. A un proveedor de internet, solo por HTTPS y en una dirección pública.
//! A un servidor propio, solo en la dirección que ha escrito quien administra: ni a otro puerto, ni a otro
//! nombre, ni a otra máquina de la red.
use super::*;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};

const BAD: &str =
    "Usa una URL HTTPS pública completa, sin claves, parámetros ni puerto personalizado";

/// URL HTTPS pública y completa: la misma regla para generar, listar modelos y ver el saldo.
pub(crate) fn url_ok(url: &str) -> bool {
    public(url).is_ok()
}
pub(super) fn public(url: &str) -> Result<(), &'static str> {
    let uri = url.parse::<ureq::http::Uri>().map_err(|_| BAD)?;
    let host = uri.host().ok_or(BAD)?;
    let good = url.starts_with("https://")
        && url.len() <= 600
        && !url.contains(['?', '#', '@', '\\'])
        && host.contains('.')
        && uri.authority().is_some_and(|a| a.as_str() == host)
        && host.parse::<IpAddr>().is_err()
        && plain(host);
    if good { Ok(()) } else { Err(BAD) }
}
fn plain(host: &str) -> bool {
    !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
}

/// Un servidor de la propia empresa: máquina y puerto.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Home {
    host: String,
    port: u16,
    /// Va cifrado. Solo así puede estar en internet.
    sealed: bool,
}
impl Home {
    /// Lee la dirección que ha escrito quien administra, como `http://localhost:11434/v1`. Sin cifrar, solo
    /// se usará si la máquina está en este equipo o en su red.
    pub fn read(url: &str) -> Option<Home> {
        let uri = url.parse::<ureq::http::Uri>().ok()?;
        let (host, path) = (uri.host()?, uri.path());
        let port = match uri.scheme_str()? {
            "http" => uri.port_u16().unwrap_or(80),
            "https" => uri.port_u16().unwrap_or(443),
            _ => return None,
        };
        let good = url.len() <= 300
            && !url.contains(['?', '#', '@', '\\'])
            && plain(host)
            && host.parse::<Ipv4Addr>().map_or(true, near)
            && port > 0
            && !path.contains("..")
            && !url.ends_with('/')
            && path
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"/-_.".contains(&b));
        good.then(|| Home {
            host: host.to_owned(),
            port,
            sealed: uri.scheme_str() == Some("https"),
        })
    }
    /// ¿Puede estar en internet? Entonces puede cobrar.
    pub fn may_be_far(&self) -> bool {
        self.sealed && self.port == 443 && self.host.parse::<Ipv4Addr>().is_err()
    }
    fn admits(&self, ip: Ipv4Addr) -> bool {
        near(ip) || self.may_be_far() && wide(ip)
    }
}

/// Una dirección de internet.
fn wide(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !ip.is_private()
        && !ip.is_loopback()
        && !ip.is_link_local()
        && !ip.is_documentation()
        && a > 0
        && a < 224
        && !matches!(
            (a, b, c),
            (100, 64..=127, _) | (198, 18..=19, _) | (192, 0, 0) | (192, 88, 99)
        )
}
/// Una de este equipo, de su red o de su red privada virtual. Quedan fuera las direcciones por las que las
/// nubes dan a cada máquina sus credenciales: 169.254.169.254 y, en Alibaba, 100.100.100.200.
fn near(ip: Ipv4Addr) -> bool {
    let shared = matches!(ip.octets(), [100, 64..=127, _, _]);
    (ip.is_loopback() || ip.is_private() || shared) && ip != Ipv4Addr::new(100, 100, 100, 200)
}

/// Resuelve el nombre y se queda solo con las direcciones a las que se puede llamar. Se conecta con esas
/// mismas: si el nombre cambia de dirección entretanto, no sirve de nada.
#[derive(Debug)]
struct Guarded(Option<Home>);
impl Guarded {
    fn allows(&self, host: Option<&str>, a: &SocketAddr) -> bool {
        let IpAddr::V4(ip) = a.ip() else {
            return false;
        };
        match &self.0 {
            None => wide(ip) && a.port() == 443,
            Some(home) => home.admits(ip) && a.port() == home.port && host == Some(&home.host),
        }
    }
}
impl Resolver for Guarded {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let resolved = DefaultResolver::default().resolve(uri, config, timeout)?;
        let mut out = self.empty();
        for a in resolved.iter().filter(|a| self.allows(uri.host(), a)) {
            out.push(*a)
        }
        if out.is_empty() {
            return Err(ureq::Error::HostNotFound);
        }
        Ok(out)
    }
}
/// Quien hace la petición. No sigue redirecciones: llevarían la clave y el texto a otra parte.
pub(super) fn agent(secs: u64, home: Option<Home>) -> ureq::Agent {
    let config = ureq::Agent::config_builder()
        .max_redirects(0)
        .proxy(None)
        .timeout_global(Some(std::time::Duration::from_secs(secs)))
        .http_status_as_error(false)
        .build();
    ureq::Agent::with_parts(config, DefaultConnector::default(), Guarded(home))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn ip(s: &str) -> Ipv4Addr {
        s.parse().expect("ip")
    }
    #[test]
    fn a_internet_solo_se_sale_a_direcciones_publicas() {
        let web = Guarded(None);
        for s in [
            "127.0.0.1",
            "169.254.169.254",
            "10.0.0.1",
            "100.100.100.100",
            "172.20.1.1",
            "192.168.10.1",
            "0.0.0.0",
        ] {
            assert!(!wide(ip(s)));
            assert!(!web.allows(Some("api.example.org"), &(ip(s), 443).into()));
        }
        let out = |port| web.allows(Some("api.example.org"), &(ip("8.8.8.8"), port).into());
        assert!(out(443) && !out(80) && !out(11434));
    }
    #[test]
    fn un_servidor_propio_abre_solo_su_puerta() {
        let home = Home::read("http://ia.oficina.example:11434/v1").expect("dirección");
        let own = Guarded(Some(home));
        let to = |host: &str, s: &str, port| own.allows(Some(host), &(ip(s), port).into());
        assert!(to("ia.oficina.example", "192.168.1.20", 11434));
        assert!(to("ia.oficina.example", "127.0.0.1", 11434));
        // Otro puerto de la misma máquina, otro nombre, o el mismo nombre fuera de la red.
        assert!(!to("ia.oficina.example", "192.168.1.20", 22));
        assert!(!to("ia.oficina.example", "192.168.1.20", 443));
        assert!(!to("otra.oficina.example", "192.168.1.20", 11434));
        assert!(!to("ia.oficina.example", "8.8.8.8", 11434));
        // Las credenciales de la nube, nunca.
        assert!(!to("ia.oficina.example", "169.254.169.254", 11434));
        assert!(!to("ia.oficina.example", "100.100.100.200", 11434));
        assert!(!own.allows(None, &(ip("127.0.0.1"), 11434).into()));
        // Con HTTPS puede estar en internet, y solo en su puerto de siempre.
        let https = |url: &str, s: &str, port| {
            Guarded(Home::read(url)).allows(Some("ia.oficina.example"), &(ip(s), port).into())
        };
        assert!(https("https://ia.oficina.example/v1", "8.8.8.8", 443));
        assert!(https("https://ia.oficina.example/v1", "192.168.1.20", 443));
        assert!(!https(
            "https://ia.oficina.example/v1",
            "169.254.169.254",
            443
        ));
        assert!(!https(
            "https://ia.oficina.example:8443/v1",
            "8.8.8.8",
            8443
        ));
        assert!(!https("http://ia.oficina.example:443/v1", "8.8.8.8", 443));
    }
    #[test]
    fn direcciones_de_un_servidor_propio() {
        for u in [
            "http://localhost:11434/v1",
            "http://127.0.0.1:1234/v1",
            "http://host.docker.internal:9931/v1",
            "http://192.168.1.20:8000",
            "https://ia.oficina.example/v1",
        ] {
            assert!(Home::read(u).is_some(), "{u}");
        }
        for u in [
            "",
            "localhost:11434/v1",
            "ftp://localhost/v1",
            "file:///etc/passwd",
            "http://8.8.8.8:11434/v1",
            "http://169.254.169.254/latest",
            "http://100.100.100.200/latest",
            "http://0.0.0.0:11434/v1",
            "http://[::1]:11434/v1",
            "http://a@localhost:11434/v1",
            "http://localhost:11434/v1?x=1",
            "http://localhost:11434/v1#x",
            "http://localhost:11434/../v1",
            "http://localhost:11434/v1/",
            "http://localhost:0/v1",
        ] {
            assert!(Home::read(u).is_none(), "{u}");
        }
    }
    #[test]
    fn cuando_puede_estar_en_internet() {
        let far = |u: &str| Home::read(u).expect(u).may_be_far();
        assert!(far("https://ia.oficina.example/v1") && far("https://ia.oficina.example:443/v1"));
        for u in [
            "http://ia.oficina.example/v1",
            "http://ia.oficina.example:443/v1",
            "https://ia.oficina.example:8443/v1",
            "https://192.168.1.20/v1",
        ] {
            assert!(!far(u), "{u}");
        }
    }
    #[test]
    fn destinos_de_internet() {
        assert!(url_ok("https://api.example.org/v1/models"));
        for u in [
            "http://api.example.org/v1/models",
            "https://127.0.0.1/models",
            "https://[::1]/models",
            "https://localhost/models",
            "https://api.example.org:8443/models",
            "https://a@api.example.org/models",
            "https://api.example.org/models?key=1",
        ] {
            assert!(!url_ok(u), "{u}");
        }
    }
    /// De verdad, contra un servidor en este equipo: contesta en su puerta y no lleva a otra.
    #[test]
    fn solo_contesta_la_direccion_escrita() {
        use std::io::{Read, Write};
        let server = |reply: &'static str| {
            let l = std::net::TcpListener::bind("127.0.0.1:0").expect("puerto");
            let port = l.local_addr().expect("puerto").port();
            std::thread::spawn(move || {
                for mut s in l.incoming().flatten() {
                    let mut b = [0; 2048];
                    let _ = s.read(&mut b);
                    let _ = s.write_all(reply.as_bytes());
                }
            });
            port
        };
        let own = server("HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}");
        let url = |port: u16| format!("http://127.0.0.1:{port}/v1");
        let get = |home: Option<Home>, port| {
            agent(5, home)
                .get(url(port))
                .call()
                .map(|r| r.status().as_u16())
        };
        assert_eq!(get(Home::read(&url(own)), own).ok(), Some(200));
        // Sin haberla escrito, o habiendo escrito otra, no se llega.
        assert!(get(None, own).is_err());
        assert!(get(Home::read(&url(own.wrapping_add(1).max(1))), own).is_err());
        // Una redirección no se sigue: se queda en la respuesta.
        let away = server(
            "HTTP/1.1 302 Found\r\nlocation: http://127.0.0.1:1/v1\r\ncontent-length: 0\r\nconnection: close\r\n\r\n",
        );
        assert_eq!(get(Home::read(&url(away)), away).ok(), Some(302));
    }
}
