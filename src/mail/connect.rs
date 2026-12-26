//! Asistente para conectar un buzón por IMAP, POP3 y SMTP, o con OAuth.
//!
//! La contraseña pasa por aquí una sola vez, camino del operario de buzones, que la guarda
//! cifrada fuera del CRM y responde con el número de un alta provisional ligada a la sesión.
//! Desde ese momento el asistente solo maneja ese número: nada secreto vuelve al navegador
//! ni se guarda en las bases del CRM.
use super::catalog::{self, Provider};
use super::store::{Account, AccountState, Download, Folder, Operator, Proto};
use super::*;
use crate::states::choices;
use serde_json::{Value, json};

mod access;
mod choice;
mod ops;
mod pages;
use access::Access;
pub use choice::{Choice, aliases, color, folders, known_folders, visible_name};
use choice::{Gap, load_choice, save_choice};
use integraciones::apps::{self, Vendor};
use ops::{Halt, NoExit, commit, editing, oauth_start, open_draft, recognize, send_test};
pub use pages::{checks, color_field, page, save, session, sync_fields};

choices! {
    /// Lo que se envía en cada paso del asistente.
    enum WizardOp {
        Address = "direccion",
        /// Autorizar en Microsoft.
        OAuth = "oauth",
        /// Servidores y contraseña.
        Access = "datos",
        Test = "probar",
        /// Enviar un mensaje de prueba.
        TestMessage = "mensaje",
        /// Cómo se usa el buzón dentro del CRM.
        Choose = "elegir",
        Connect = "conectar",
    }
}
choices! {
    /// Con qué se entra en una cuenta de Google.
    enum GoogleWay {
        /// Con el botón de Google, que pide la aplicación de esta instalación.
        Button = "google",
        /// Con una contraseña de aplicación.
        Password = "app",
    }
}

pub fn may() -> bool {
    !team::preview()
        && !team::agent()
        && (team::can(M::CorreoCuentas, A::Configurar) || team::can(M::Buzon, A::Configurar))
}
fn key(draft: &str) -> String {
    use sha2::{Digest, Sha256};
    format!("alta|{:x}", Sha256::digest(draft))
}
/// Por qué no se puede dar de alta ahora esta dirección, si hay algún motivo.
pub fn taken(email: &str) -> Option<String> {
    let a = store().account_by_address(email)?;
    if a.state == AccountState::Wiping {
        return Some(
            "Todavía se están eliminando del CRM los mensajes anteriores de esa cuenta. Espera a que termine y vuelve a intentarlo.".into(),
        );
    }
    a.active().then(|| {
        format!(
            "{} ya está conectada. Puedes cambiar su configuración en Ajustes → Correo.",
            a.address
        )
    })
}
/// Por dónde se empieza a conectar un buzón: la clave de cada proveedor, su logotipo y su nombre.
pub fn doors() -> Vec<(&'static str, &'static str, &'static str)> {
    let known = catalog::MAIL.iter().filter(|p| p.tarjeta);
    let mut list: Vec<_> = known
        .map(|p| (p.clave.as_str(), p.logo.as_str(), p.nombre.as_str()))
        .collect();
    list.push(("otro", "imap", "Otro"));
    list
}
/// Los operarios que atienden un buzón por contraseña u OAuth están en marcha.
pub fn ready() -> bool {
    provider::available(Operator::Imap)
}
/// Una contraseña puede empezar o acabar en espacio: aquí no se recorta.
fn raw<'a>(f: &'a org::Fields, k: &str) -> &'a str {
    f.0.iter().find(|(n, _)| n == k).map_or("", |(_, v)| v)
}
/// Solo se sale del CRM hacia el inicio de sesión del proveedor (o hacia el propio CRM en
/// las pruebas, donde el proveedor es un simulador).
pub fn oauth_url(url: &str) -> bool {
    let origin = env::var("CRM_ORIGIN").unwrap_or_default();
    url.starts_with("https://login.microsoftonline.com/")
        || (!origin.is_empty()
            && url.starts_with(&format!("{origin}/crm/ajustes/integraciones/retorno?")))
}
#[cfg(test)]
mod tests {
    use super::*;
    pub(super) fn fields(v: &[(&str, &str)]) -> org::Fields {
        org::Fields(
            v.iter()
                .map(|(a, b)| (a.to_string(), b.to_string()))
                .collect(),
        )
    }
    #[test]
    fn nunca_sin_cifrar_ni_puertos_ajenos() {
        let base = [
            ("p", "otro"),
            ("email", "hola@empresa.example"),
            ("proto", "imap"),
            ("in_host", "imap.empresa.example"),
            ("out_host", "smtp.empresa.example"),
        ];
        let with = |more: &[(&str, &str)]| {
            let mut v = base.to_vec();
            v.extend_from_slice(more);
            Access::read(&fields(&v)).json()
        };
        assert!(
            with(&[
                ("in_port", "993"),
                ("in_tls", "tls"),
                ("out_port", "587"),
                ("out_tls", "starttls")
            ])
            .is_ok()
        );
        for (ip, it, op, ot) in [
            ("143", "tls", "465", "tls"),
            ("143", "none", "465", "tls"),
            ("993", "", "465", "tls"),
            ("22", "tls", "465", "tls"),
            ("993", "tls", "25", "starttls"),
            ("993", "tls", "465", "starttls"),
        ] {
            assert!(
                with(&[
                    ("in_port", ip),
                    ("in_tls", it),
                    ("out_port", op),
                    ("out_tls", ot)
                ])
                .is_err()
            );
        }
        let v = with(&[("in_port", "993"), ("in_tls", "tls"), ("solo_recibir", "1")]).unwrap();
        assert!(v["out"].is_null());
        assert!(v.get("password").is_none());
    }
    #[test]
    fn alias_y_color() {
        assert_eq!(
            aliases("Ventas@x.es, info@x.es\nhola@x.es", "hola@x.es").unwrap(),
            ["ventas@x.es", "info@x.es"]
        );
        assert!(aliases("no-es-correo", "a@b.es").is_err());
        assert_eq!(color("#0B614E"), "#0b614e");
        assert_eq!(color("red;background:url(x)"), "");
    }
}
