//! El formulario de contacto de la web de la empresa: quien lo rellena entra como lead, con lo que ha
//! escrito apuntado para contestarle hoy.
//!
//! Lo abre cualquiera, así que no enseña nada de lo que hay en el CRM ni dice si a quien escribe ya se le
//! conocía. Al correo basura lo paran una casilla que las personas no ven, los enlaces contados y un tope
//! por hora.
use super::*;
use crate::states::choices;
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use std::{
    collections::VecDeque,
    sync::Mutex,
    time::{Duration, Instant},
};

mod pages;
pub use pages::{HERE, change, page, receive, show};

/// Los que se recogen en una hora. Más son de una máquina.
const HOURLY: usize = 30;
/// Cuántas letras caben en el mensaje: va entero en el seguimiento, con lo que se le pone delante.
const LONG: usize = 900;
/// Los enlaces que puede llevar. Quien pide un presupuesto no manda más.
const LINKS: usize = 2;

/// Cómo está puesto. Sin marca, no hay formulario.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    /// Lo que distingue su dirección. No es un secreto: la lleva la web.
    mark: String,
    /// Quién se queda los leads que llegan. Vacío, nadie.
    owner: String,
    /// La página con la política de privacidad de la empresa.
    policy: String,
}
impl Form {
    pub fn is_off(&self) -> bool {
        self.mark.is_empty()
    }
    fn path(&self) -> String {
        format!("/crm/formulario/{}", self.mark)
    }
    fn address(&self) -> String {
        env::var("CRM_ORIGIN").unwrap_or_default() + &self.path()
    }
    /// Quién se los queda, si sigue en el equipo.
    fn holder(&self) -> String {
        let here = |(login, _): &(String, String)| *login == self.owner;
        org::assignable()
            .into_iter()
            .find(here)
            .map_or_else(String::new, |(login, _)| login)
    }
}
fn mark() -> Res<String> {
    let mut bytes = [0u8; 12];
    getrandom::getrandom(&mut bytes).map_err(err)?;
    Ok(URL_SAFE_NO_PAD.encode(bytes))
}
/// ¿Hay uno puesto? Para el centro de integraciones.
pub fn on(db: &Database) -> bool {
    dashboard::read(db).is_ok_and(|s| !s.web.is_off())
}
/// El que tiene esa dirección.
fn open(db: &Database, mark: &str) -> Option<Form> {
    let form = dashboard::read(db).ok()?.web;
    (!form.is_off() && form.mark == mark).then_some(form)
}
choices! {
    enum FormOp {
        Create = "crear",
        Adjust = "ajustar",
        /// Otra dirección, con lo mismo elegido.
        Renew = "cambiar",
        Remove = "quitar",
    }
}
/// Una página de internet, tal como se escribe en el navegador. Vacía también vale.
fn link(text: &str) -> Res<String> {
    let text = text.trim();
    let odd = |c: char| c.is_whitespace() || c.is_control() || "'\"<>\\".contains(c);
    let rest = text
        .strip_prefix("https://")
        .or_else(|| text.strip_prefix("http://"));
    if text.is_empty()
        || text.len() <= 300 && !text.contains(odd) && rest.is_some_and(|r| r.contains('.'))
    {
        Ok(text.into())
    } else {
        Err(
            "Escribe la dirección completa de tu política de privacidad, empezando por https://"
                .into(),
        )
    }
}
fn apply(db: &Database, op: FormOp, owner: &str, policy: &str) -> Res<()> {
    let mut s = dashboard::read(db)?;
    let was = s.web.clone();
    let what = match op {
        FormOp::Create | FormOp::Adjust if op == FormOp::Create || !was.is_off() => {
            s.web.policy = link(policy)?;
            s.web.owner = owner.into();
            if s.web.holder() != owner {
                return Err("Elige a alguien del equipo.".into());
            }
            if was.is_off() {
                s.web.mark = mark()?;
                "Creado"
            } else {
                "Cambiado"
            }
        }
        FormOp::Renew if !was.is_off() => {
            s.web.mark = mark()?;
            "Con otra dirección"
        }
        FormOp::Remove => {
            s.web = Form::default();
            "Quitado"
        }
        _ => return Ok(()),
    };
    if s.web == was {
        return Ok(());
    }
    let tx = db.begin_write().map_err(err)?;
    dashboard::put(&tx, &s)?;
    let draft = org::Draft::new(org::Action::WebForm, "Formulario de la web").change("", what);
    org::note(&tx, &team::login(), org::Origin::Interface, draft)?;
    tx.commit().map_err(err)
}

/// Lo que ha rellenado alguien de fuera.
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Sent {
    nombre: String,
    correo: String,
    telefono: String,
    empresa: String,
    mensaje: String,
    acepto: String,
    /// La casilla que no se ve. Quien la rellena no es una persona.
    dejar_vacio: String,
}
/// Lo que pasa con lo que llega.
#[derive(PartialEq, Debug)]
enum Outcome {
    /// Se da las gracias, se haya guardado o no.
    Thanks,
    Wrong(&'static str),
    /// Han llegado demasiados en la última hora.
    Full,
}
impl Sent {
    /// Lo que falta o sobra, dicho a quien lo rellena.
    fn check(&self, policy: bool) -> Result<cards::Visitor, &'static str> {
        let [name, email, phone, company] =
            [&self.nombre, &self.correo, &self.telefono, &self.empresa].map(|v| tidy(v));
        let text = self.mensaje.trim();
        let long = |v: &str, most| contacts::letters(v) > most;
        if name.is_empty() {
            return Err("Escribe tu nombre.");
        }
        if email.is_empty() && phone.is_empty() {
            return Err("Escribe tu correo o tu teléfono, para poder contestarte.");
        }
        if !email.is_empty() && !mailbox(&email) {
            return Err("Revisa tu correo: no parece una dirección completa.");
        }
        if !phone.is_empty() && phone.chars().filter(char::is_ascii_digit).count() < 6 {
            return Err("Revisa tu teléfono: faltan números.");
        }
        if text.is_empty() {
            return Err("Escribe tu mensaje.");
        }
        if long(text, LONG) {
            return Err("El mensaje es demasiado largo. Cuéntalo en menos de 900 letras.");
        }
        if long(&name, 80) || long(&company, 80) || long(&phone, 30) || email.len() > 200 {
            return Err("Hay un dato demasiado largo. Escríbelo más corto.");
        }
        let links = |v: &str| v.to_lowercase().matches("://").count();
        if links(text) > LINKS || links(&name) + links(&company) > 0 {
            return Err("El mensaje lleva demasiados enlaces. Quita alguno.");
        }
        if policy && self.acepto.is_empty() {
            return Err("Para enviarlo hay que aceptar la política de privacidad.");
        }
        Ok(cards::Visitor {
            name,
            email: email.to_lowercase(),
            phone,
            company,
            text: text.into(),
            ..Default::default()
        })
    }
}
/// Un dato de una línea, sin espacios de más.
fn tidy(text: &str) -> String {
    let clean: String = text
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ")
}
fn mailbox(text: &str) -> bool {
    let good = |c: char| c.is_alphanumeric() || "._%+-'".contains(c);
    text.split_once('@').is_some_and(|(who, at)| {
        !who.is_empty()
            && who.chars().all(good)
            && at.split('.').count() > 1
            && at
                .split('.')
                .all(|p| !p.is_empty() && p.chars().all(|c| c.is_alphanumeric() || c == '-'))
    })
}
static LATELY: Mutex<VecDeque<Instant>> = Mutex::new(VecDeque::new());
/// Cuenta uno más. No, si ya han llegado los de una hora.
fn room(list: &mut VecDeque<Instant>, now: Instant) -> bool {
    let hour = Duration::from_secs(3600);
    while list
        .front()
        .is_some_and(|t| now.saturating_duration_since(*t) >= hour)
    {
        list.pop_front();
    }
    let fits = list.len() < HOURLY;
    if fits {
        list.push_back(now)
    }
    fits
}
fn take(db: &Database, form: &Form, sent: &Sent) -> Res<Outcome> {
    if !sent.dejar_vacio.is_empty() {
        return Ok(Outcome::Thanks);
    }
    let visitor = match sent.check(!form.policy.is_empty()) {
        Ok(v) => v,
        Err(why) => return Ok(Outcome::Wrong(why)),
    };
    if !room(&mut *LATELY.lock().map_err(err)?, Instant::now()) {
        return Ok(Outcome::Full);
    }
    let visitor = cards::Visitor {
        owner: form.holder(),
        policy: form.policy.clone(),
        ..visitor
    };
    cards::walk_in(db, visitor)?;
    Ok(Outcome::Thanks)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn sent(correo: &str, telefono: &str, mensaje: &str) -> Sent {
        Sent {
            nombre: " Rosa \n Gil ".into(),
            correo: correo.into(),
            telefono: telefono.into(),
            mensaje: mensaje.into(),
            ..Default::default()
        }
    }
    #[test]
    fn se_puede_contestar_a_quien_escribe() {
        let v = sent(" Rosa@Taller.example ", "", " Hola ").check(false);
        assert!(v.is_ok_and(
            |v| (&*v.name, &*v.email, &*v.text) == ("Rosa Gil", "rosa@taller.example", "Hola")
        ));
        assert!(sent("", "600 11 22 33", "Hola").check(false).is_ok());
        for malo in [
            "rosa",
            "rosa@",
            "@taller.example",
            "rosa@taller",
            "ro sa@taller.example",
            "rosa@taller..example",
            "a@b.example,c@d.example",
            "rosa@taller.example>",
        ] {
            assert!(
                sent(malo, "600112233", "Hola").check(false).is_err(),
                "{malo}"
            );
        }
        assert!(sent("", "", "Hola").check(false).is_err());
        assert!(sent("", "llámame", "Hola").check(false).is_err());
        assert!(sent("", "600112233", "Hola").check(true).is_err());
    }
    #[test]
    fn el_mensaje_cabe_entero_y_sin_ristras_de_enlaces() {
        let con = |text: &str| sent("a@b.example", "", text).check(false);
        assert!(con(&"ñ".repeat(LONG)).is_ok() && con(&"ñ".repeat(LONG + 1)).is_err());
        assert!(con("https://a.example http://b.example").is_ok());
        assert!(con("https://a.example http://b.example HTTPS://c.example").is_err());
    }
    #[test]
    fn a_la_hora_vuelve_a_haber_sitio() {
        let (mut list, start) = (VecDeque::new(), Instant::now());
        assert_eq!(
            (0..HOURLY * 2).filter(|_| room(&mut list, start)).count(),
            HOURLY
        );
        assert!(!room(&mut list, start + Duration::from_secs(3599)));
        assert!(room(&mut list, start + Duration::from_secs(3600)));
    }
    #[test]
    fn la_politica_es_una_pagina() {
        for bien in [
            "",
            "https://taller.example/privacidad",
            " http://taller.example ",
        ] {
            assert!(link(bien).is_ok(), "{bien}");
        }
        for mal in [
            "taller.example",
            "javascript:alert(1)",
            "https://",
            "https://a.example/' onclick='x",
            "https://a.example/ b",
        ] {
            assert!(link(mal).is_err(), "{mal}");
        }
    }
}
