//! Los datos de acceso a un buzón: de dónde salen y qué se admite.
use super::*;

/// Lo que se ha escrito en el formulario de acceso, para volver a enseñarlo si algo falla.
/// La contraseña no está: nunca se devuelve.
#[derive(Default, Clone)]
pub(super) struct Access {
    pub(super) p: String,
    pub(super) email: String,
    pub(super) user: String,
    pub(super) proto: String,
    pub(super) inn: (String, String, String),
    pub(super) out: (String, String, String),
    pub(super) out_user: String,
    pub(super) receive_only: bool,
    pub(super) method: String,
    pub(super) sent: String,
    pub(super) draft: String,
    pub(super) account: u64,
    pub(super) has_password: bool,
    pub(super) by: String,
}
fn server(s: &Option<catalog::Server>, def: (&str, &str)) -> (String, String, String) {
    s.as_ref()
        .map(|s| (s.host.clone(), s.puerto.to_string(), s.tls.clone()))
        .unwrap_or((String::new(), def.0.into(), def.1.into()))
}
impl Access {
    pub(super) fn of(p: Option<&Provider>, email: &str) -> Access {
        let k = &p.map(|p| p.filled(email)).unwrap_or_default();
        Access {
            p: p.map_or("otro".into(), |p| p.clave.clone()),
            email: email.into(),
            user: match k.usuario.as_str() {
                "parte_local" => email.split('@').next().unwrap_or_default().into(),
                _ => email.into(),
            },
            proto: if k.imap.is_none() && k.pop3.is_some() {
                "pop3"
            } else {
                "imap"
            }
            .into(),
            inn: if k.imap.is_none() && k.pop3.is_some() {
                server(&k.pop3, ("995", "tls"))
            } else {
                server(&k.imap, ("993", "tls"))
            },
            out: server(&k.smtp, ("465", "tls")),
            // Hay proveedores que solo publican la recepción cifrada.
            receive_only: p.is_some() && k.smtp.is_none() && k.imap.is_some(),
            method: "auto".into(),
            sent: if k.enviados.is_empty() {
                "auto".into()
            } else {
                k.enviados.clone()
            },
            ..Default::default()
        }
    }
    pub(super) fn read(f: &org::Fields) -> Access {
        let low = |k: &str| f.get(k).to_ascii_lowercase();
        Access {
            p: f.get("p").into(),
            email: low("email"),
            user: f.get("usuario").into(),
            proto: if f.get("proto") == "pop3" {
                "pop3"
            } else {
                "imap"
            }
            .into(),
            inn: (low("in_host"), f.get("in_port").into(), low("in_tls")),
            out: (low("out_host"), f.get("out_port").into(), low("out_tls")),
            out_user: f.get("out_usuario").into(),
            receive_only: f.get("solo_recibir") == "1",
            method: low("metodo"),
            sent: low("enviados"),
            draft: f.get("a").into(),
            account: f.id("cuenta"),
            has_password: false,
            by: String::new(),
        }
    }
    pub(super) fn from_json(v: &Value) -> Access {
        let side = |s: &Value| {
            (
                s["host"].as_str().unwrap_or_default().to_owned(),
                s["port"].as_u64().map_or(String::new(), |n| n.to_string()),
                s["tls"].as_str().unwrap_or("tls").to_owned(),
            )
        };
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        Access {
            p: text(&v["brand"]),
            email: text(&v["address"]),
            user: text(&v["in"]["user"]),
            proto: text(&v["in"]["proto"]),
            inn: side(&v["in"]),
            out: side(&v["out"]),
            out_user: text(&v["out"]["user"]),
            receive_only: v["out"].is_null(),
            method: v["in"]["method"].as_str().unwrap_or("auto").into(),
            sent: v["sent"].as_str().unwrap_or("auto").into(),
            has_password: v["has_password"] == true,
            ..Default::default()
        }
    }
    /// La Cuenta del contrato del operario. Comprueba lo que se puede comprobar sin red.
    pub(super) fn json(&self) -> Result<Value, String> {
        let side = |s: &(String, String, String),
                    user: &str,
                    ports: [(&str, &str); 2],
                    what: &str| {
            let (host, port, tls) = s;
            if host.is_empty() || host.len() > 253 || !host.contains('.') {
                return Err(format!("Escribe el nombre del servidor de {what}"));
            }
            if !host
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
            {
                return Err(format!("Revisa el nombre del servidor de {what}"));
            }
            if !ports.contains(&(port.as_str(), tls.as_str())) {
                return Err(format!(
                    "Para {what} usa el puerto {} con TLS o el {} con STARTTLS. No se admiten conexiones sin cifrar",
                    ports[0].0, ports[1].0
                ));
            }
            Ok(
                json!({"host": host, "port": port.parse::<u16>().unwrap_or(0), "tls": tls, "user": user, "method": self.method()}),
            )
        };
        if !address_ok(&self.email) {
            return Err("Escribe una dirección de correo completa".into());
        }
        let user = if self.user.is_empty() {
            &self.email
        } else {
            &self.user
        };
        if user.len() > 254 || user.chars().any(char::is_control) {
            return Err("Revisa el nombre de usuario".into());
        }
        let ports = if self.proto == "pop3" {
            [("995", "tls"), ("110", "starttls")]
        } else {
            [("993", "tls"), ("143", "starttls")]
        };
        let mut inn = side(&self.inn, user, ports, "entrada")?;
        inn["proto"] = json!(self.proto);
        let out = if self.receive_only {
            Value::Null
        } else {
            side(
                &self.out,
                if self.out_user.is_empty() {
                    user
                } else {
                    &self.out_user
                },
                [("465", "tls"), ("587", "starttls")],
                "salida",
            )?
        };
        Ok(
            json!({"address": self.email, "brand": if self.p.is_empty() { "otro" } else { &self.p }, "auth": "password", "in": inn, "out": out, "sent": if matches!(self.sent.as_str(), "append" | "server") { &self.sent } else { "auto" }}),
        )
    }
    pub(super) fn method(&self) -> &str {
        match self.method.as_str() {
            "plain" | "login" => &self.method,
            _ => "auto",
        }
    }
}
