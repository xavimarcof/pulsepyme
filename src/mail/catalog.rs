//! Base local de proveedores de correo (`buzones/proveedores.json`). La comparte con el
//! operario de buzones: servidores, cifrado, tipo de acceso y ayuda para la persona.
use serde::Deserialize;
use std::sync::LazyLock;

#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Server {
    pub host: String,
    pub puerto: u16,
    pub tls: String,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Other {
    pub nombre: String,
    pub imap: Option<Server>,
    pub smtp: Option<Server>,
    pub pop3: Option<Server>,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Help {
    pub titulo: String,
    pub pasos: Vec<String>,
    pub url: String,
}
#[derive(Deserialize, Default, Clone)]
#[serde(default)]
pub struct Provider {
    pub clave: String,
    pub nombre: String,
    pub logo: String,
    /// Aparece como tarjeta en el primer paso del asistente.
    pub tarjeta: bool,
    pub dominios: Vec<String>,
    /// clave · app · oauth · google
    pub acceso: Vec<String>,
    /// direccion · parte_local · libre
    pub usuario: String,
    pub imap: Option<Server>,
    pub smtp: Option<Server>,
    pub pop3: Option<Server>,
    pub alternativas: Vec<Other>,
    pub enviados: String,
    /// Servidores que dependen del dominio del cliente: `{dominio}` y `{dominio_guiones}`.
    pub plantilla: serde_json::Value,
    pub ayuda: Help,
    /// Los pasos para la contraseña de aplicación, si la forma habitual de entrar es otra.
    pub ayuda_app: Help,
    pub avisos: Vec<String>,
    pub verificado: bool,
}
impl Provider {
    pub fn uses(&self, way: &str) -> bool {
        self.acceso.iter().any(|a| a == way)
    }
    /// ¿Puede leerse desde el servidor del CRM?
    pub fn readable(&self) -> bool {
        self.imap.is_some() || self.pop3.is_some() || self.plantilla.is_object()
    }
    /// Los datos con los servidores que dependen del dominio ya rellenos.
    pub fn filled(&self, address: &str) -> Provider {
        let mut p = self.clone();
        let domain = address.rsplit_once('@').map_or("", |x| x.1);
        let get = |k: &str| {
            let mut s: Server = serde_json::from_value(self.plantilla[k].clone()).ok()?;
            s.host = s
                .host
                .replace("{dominio_guiones}", &domain.replace('.', "-"))
                .replace("{dominio}", domain);
            Some(s)
        };
        if self.plantilla.is_object() && !domain.is_empty() {
            p.imap = p.imap.or_else(|| get("imap"));
            p.smtp = p.smtp.or_else(|| get("smtp"));
            p.pop3 = p.pop3.or_else(|| get("pop3"));
        }
        p
    }
}
#[derive(Deserialize)]
struct File {
    proveedores: Vec<Provider>,
}
pub static MAIL: LazyLock<Vec<Provider>> = LazyLock::new(|| {
    serde_json::from_str::<File>(include_str!("../../buzones/proveedores.json"))
        .map(|f| f.proveedores)
        .unwrap_or_default()
});
pub fn mail(key: &str) -> Option<&'static Provider> {
    MAIL.iter().find(|p| p.clave == key)
}
/// Proveedor al que pertenece un dominio de correo público (gmail.com, outlook.es…).
pub fn by_domain(address: &str) -> Option<&'static Provider> {
    let d = address.rsplit_once('@')?.1.to_ascii_lowercase();
    MAIL.iter().find(|p| p.dominios.iter().any(|x| *x == d))
}
#[cfg(test)]
mod tests {
    use super::*;
    /// El catálogo se lee entero y nunca propone una conexión sin cifrar ni un puerto raro.
    #[test]
    fn catalogo_valido() {
        let raw: File =
            serde_json::from_str(include_str!("../../buzones/proveedores.json")).unwrap();
        assert!(raw.proveedores.len() >= 7);
        for k in ["gmail", "outlook", "hostinger", "icloud", "yahoo", "zoho"] {
            assert!(mail(k).is_some(), "{k}");
        }
        let check = |s: &Option<Server>, ports: [(u16, &str); 2], who: &str| {
            if let Some(s) = s {
                assert!(ports.contains(&(s.puerto, s.tls.as_str())), "{who}");
                assert!(s.host.contains('.') && s.host.parse::<std::net::IpAddr>().is_err());
            }
        };
        for p in &raw.proveedores {
            let alts = p.alternativas.iter().map(|a| (&a.imap, &a.smtp, &a.pop3));
            for (i, s, o) in std::iter::once((&p.imap, &p.smtp, &p.pop3)).chain(alts) {
                check(i, [(993, "tls"), (143, "starttls")], &p.clave);
                check(s, [(465, "tls"), (587, "starttls")], &p.clave);
                check(o, [(995, "tls"), (110, "starttls")], &p.clave);
            }
            assert!(!p.nombre.is_empty() && !p.acceso.is_empty(), "{}", p.clave);
        }
        let c = mail("cdmon").unwrap().filled("ana@empresa.example");
        assert_eq!(c.imap.unwrap().host, "imap.empresa.example");
        assert!(!mail("proton").unwrap().readable());
        // Google se conecta con su botón o con una contraseña de aplicación, y dice cómo se crea.
        for k in ["gmail", "workspace"] {
            let g = mail(k).unwrap();
            assert!(g.uses("google") && g.uses("app") && !g.ayuda_app.pasos.is_empty());
        }
        assert_eq!(
            by_domain("ana@Gmail.com").map(|p| p.clave.as_str()),
            Some("gmail")
        );
        assert!(by_domain("ana@empresa-inventada.example").is_none());
    }
}
