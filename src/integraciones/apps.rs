//! La aplicación con la que esta instalación se presenta ante Google o Microsoft. La registra quien
//! instala el programa, a su nombre, y aquí solo pasa de camino: el identificador y el secreto los
//! guarda cifrados el operario que atiende esas cuentas, y del secreto no vuelve nada.
use super::*;
use mail::provider::{self, Fail};
use serde_json::Value;

/// Con quién se entra. El nombre es el final de la dirección de su pantalla.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Vendor {
    Google,
    Microsoft,
}
impl Vendor {
    pub(super) fn parse(key: &str) -> Option<Vendor> {
        match key {
            "google" => Some(Vendor::Google),
            "microsoft" => Some(Vendor::Microsoft),
            _ => None,
        }
    }
    pub(super) fn key(self) -> &'static str {
        match self {
            Vendor::Google => "google",
            Vendor::Microsoft => "microsoft",
        }
    }
    pub(crate) fn name(self) -> &'static str {
        match self {
            Vendor::Google => "Google",
            Vendor::Microsoft => "Microsoft",
        }
    }
    /// Dónde se configura.
    pub(crate) fn url(self) -> String {
        format!("{PAGE}/{}", self.key())
    }
    fn operator(self) -> Operator {
        match self {
            Vendor::Google => Operator::Gmail,
            Vendor::Microsoft => Operator::Imap,
        }
    }
    async fn ask(self, op: &str, mut req: Value) -> Result<Value, Fail> {
        req["op"] = json!(op);
        if self == Vendor::Microsoft {
            req["brand"] = json!("microsoft");
        }
        provider::call(self.operator(), req, 15, 1 << 16).await
    }
}
/// Lo que se puede saber de la aplicación guardada.
#[derive(Default, Deserialize)]
#[serde(default)]
pub(crate) struct App {
    pub(crate) ready: bool,
    pub(super) id: String,
    /// Microsoft: a qué organización se limita. «common», a ninguna.
    pub(super) tenant: String,
    /// Google: su aplicación tiene también el permiso de modificar el buzón.
    pub(super) modify: bool,
    /// La dirección de retorno que hay que registrar, tal cual.
    pub(super) redirect: String,
    /// Cuentas de correo que entran con ella.
    pub(super) accounts: usize,
}
pub(crate) async fn current(v: Vendor) -> Result<App, Fail> {
    let r = v.ask("client_get", json!({})).await?;
    serde_json::from_value(r).map_err(|_| Fail::new("network"))
}
/// Lo que se escribe o se sube en la pantalla.
#[derive(Default)]
pub(super) struct Given {
    pub(super) id: String,
    pub(super) secret: String,
    pub(super) tenant: String,
    pub(super) modify: bool,
    /// El `client_secret.json` que descarga Google.
    pub(super) file: String,
}
/// El identificador y el secreto de un `client_secret.json`, y las direcciones de retorno que tenía
/// registradas al descargarlo.
fn unpack(text: &str) -> Result<(String, String, Vec<String>), &'static str> {
    let v: Value = serde_json::from_str(text)
        .map_err(|_| "Ese archivo no es el que descarga Google: tiene que ser un JSON con el identificador y el secreto")?;
    if v.get("installed").is_some() {
        return Err(
            "Esa aplicación es de tipo «Aplicación de escritorio». Crea otro cliente en Google, de tipo «Aplicación web»",
        );
    }
    let text = |k: &str| v["web"][k].as_str().unwrap_or_default().trim().to_owned();
    let (id, secret) = (text("client_id"), text("client_secret"));
    if id.is_empty() || secret.is_empty() {
        return Err(
            "A ese archivo le falta el identificador o el secreto. Google solo enseña el secreto al crearlo: añade uno nuevo al cliente y descarga el archivo entonces",
        );
    }
    let back = v["web"]["redirect_uris"].as_array();
    let back = back.map(|l| {
        l.iter()
            .filter_map(|u| u.as_str().map(String::from))
            .collect()
    });
    Ok((id, secret, back.unwrap_or_default()))
}
/// Guarda la aplicación. Devuelve lo que se cuenta a la persona, o qué tiene que corregir.
pub(super) async fn save(db: &Database, v: Vendor, mut g: Given) -> Result<String, String> {
    let before = current(v).await.map_err(|f| f.text().to_owned())?;
    let mut missing = false;
    if v == Vendor::Google && !g.file.trim().is_empty() {
        let (id, secret, back) = unpack(&g.file)?;
        missing = !back.contains(&before.redirect);
        (g.id, g.secret) = (id, secret);
    }
    let id = g.id.trim();
    let mut req = json!({"id": id, "secret": g.secret.trim()});
    match v {
        Vendor::Google => req["modify"] = json!(g.modify),
        Vendor::Microsoft => req["tenant"] = json!(g.tenant.trim()),
    }
    if let Err(f) = v.ask("client_set", req).await {
        return Err(if f.code != "invalid" {
            f.text().into()
        } else if id.is_empty() {
            "Escribe el identificador de la aplicación".into()
        } else {
            refused(v, &before, id, g.secret.trim()).into()
        });
    }
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(
            org::Action::MailSettings,
            format!("Aplicación de {}", v.name()),
        )
        .change(before.id.clone(), id.to_owned()),
    );
    mail::setup::discover().await;
    let mut text = format!("Aplicación de {} guardada. ", v.name());
    text += if before.ready && before.id != id && before.accounts > 0 {
        "Es otra distinta: vuelve a conectar las cuentas que ya tenías para que sigan funcionando"
    } else {
        "Ya puedes conectar cuentas con ella"
    };
    if missing {
        text += ". Ojo: en el archivo no está nuestra dirección de retorno. Añádela en Google o no te dejará volver"
    }
    Ok(text)
}
/// Cuál de los dos datos no vale. El operario no lo distingue con palabras.
fn refused(v: Vendor, before: &App, id: &str, secret: &str) -> &'static str {
    let bad = match v {
        Vendor::Google => !id.ends_with(".apps.googleusercontent.com"),
        Vendor::Microsoft => id.len() != 36,
    };
    if bad {
        match v {
            Vendor::Google => "Revisa el identificador: termina en «.apps.googleusercontent.com»",
            Vendor::Microsoft => {
                "Revisa el identificador: es el «Id. de aplicación (cliente)», con cinco grupos de letras y números separados por guiones"
            }
        }
    } else if secret.is_empty() {
        if before.ready {
            "Es otra aplicación: hace falta también su secreto"
        } else {
            "Falta el secreto de la aplicación"
        }
    } else {
        "Revisa los datos: cópialos enteros y sin espacios"
    }
}
/// Olvida la aplicación. Las cuentas que entraban con ella se quedan sin acceso; su correo, no.
pub(super) async fn forget(db: &Database, v: Vendor) -> Result<(), String> {
    let before = current(v).await.map_err(|f| f.text().to_owned())?;
    v.ask("client_drop", json!({}))
        .await
        .map_err(|f| f.text().to_owned())?;
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(
            org::Action::MailSettings,
            format!("Aplicación de {}", v.name()),
        )
        .change(before.id, "retirada"),
    );
    mail::setup::discover().await;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn el_archivo_de_google() {
        let ok = r#"{"web":{"client_id":"1-a.apps.googleusercontent.com","project_id":"crm","client_secret":" GOCSPX-ficticio ","redirect_uris":["https://crm.example/crm/ajustes/correo/google/retorno"]}}"#;
        let (id, secret, back) = unpack(ok).unwrap();
        assert_eq!(id, "1-a.apps.googleusercontent.com");
        assert_eq!(secret, "GOCSPX-ficticio");
        assert_eq!(
            back,
            ["https://crm.example/crm/ajustes/correo/google/retorno"]
        );
        for (bad, says) in [
            ("no es json", "JSON"),
            (
                r#"{"installed":{"client_id":"1-a.apps.googleusercontent.com","client_secret":"x"}}"#,
                "Aplicación web",
            ),
            (
                r#"{"web":{"client_id":"1-a.apps.googleusercontent.com"}}"#,
                "secreto",
            ),
            ("[]", "secreto"),
        ] {
            assert!(unpack(bad).unwrap_err().contains(says), "{bad}");
        }
    }
    #[test]
    fn se_dice_cual_de_los_datos_no_vale() {
        let none = App::default();
        let saved = App {
            ready: true,
            ..Default::default()
        };
        let good = "1-a.apps.googleusercontent.com";
        assert!(refused(Vendor::Google, &none, "1-a", "secreto").contains("identificador"));
        assert!(refused(Vendor::Google, &none, good, "").contains("Falta el secreto"));
        assert!(refused(Vendor::Google, &saved, good, "").contains("otra aplicación"));
        assert!(refused(Vendor::Google, &none, good, "a b").contains("enteros"));
        assert!(refused(Vendor::Microsoft, &none, "contoso", "x").contains("cinco grupos"));
    }
}
