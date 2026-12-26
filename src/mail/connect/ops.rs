//! Lo que hace cada paso del asistente: lo que se pide al operario de buzones y lo que cambia en
//! las cuentas. La contraseña va directa al operario: aquí ni se guarda ni se devuelve.
use super::*;

/// Reconoce el proveedor de una dirección. Devuelve también cómo se ha sabido, si no es porque
/// lo haya elegido la persona.
pub(super) async fn recognize(p: &str, email: &str) -> (Option<&'static Provider>, &'static str) {
    // Un dominio público no engaña: gmail.com es de Google aunque se elija otro.
    if let Some(k) = catalog::by_domain(email) {
        (Some(k), "dominio")
    } else if let Some(k) = catalog::mail(p) {
        (Some(k), "")
    } else {
        let found = provider::setup(json!({"op": "detect", "email": email}), 15).await;
        let k = found
            .as_ref()
            .ok()
            .and_then(|v| v["brand"].as_str())
            .and_then(catalog::mail);
        (k, if k.is_some() { "mx" } else { "" })
    }
}
/// Por qué no se puede ir al inicio de sesión del proveedor.
pub(super) enum NoExit {
    /// Se explica con estas palabras, en el mismo paso.
    Because(String),
    /// La dirección que ha dado el operario no es la del proveedor.
    Untrusted,
}
/// Pide al operario la dirección en la que se autoriza el acceso a este buzón de Microsoft.
pub(super) async fn oauth_start(session: &str, email: &str) -> Result<String, NoExit> {
    let edit = store()
        .account_by_address(email)
        .filter(|a| a.provider == Operator::Imap && a.state != AccountState::Wiping)
        .is_some();
    if let Some(why) = taken(email).filter(|_| !edit) {
        return Err(NoExit::Because(why));
    }
    let mut req =
        json!({"op": "oauth_start", "session": session, "brand": "microsoft", "email": email});
    if edit {
        req["edit"] = json!(email);
    }
    match provider::setup(req, 20).await {
        Ok(v) => match v["url"].as_str().filter(|u| oauth_url(u)) {
            Some(url) => Ok(url.to_owned()),
            None => Err(NoExit::Untrusted),
        },
        Err(e) => Err(NoExit::Because(e.text().into())),
    }
}
/// Servidores y contraseña: pasan al operario, que abre el alta provisional y devuelve su
/// número. Si algo no vale, dice qué hay que corregir; `x` queda como hay que volver a enseñarlo.
pub(super) async fn open_draft(
    session: &str,
    f: &org::Fields,
    x: &mut Access,
) -> Result<String, String> {
    let edit = (x.account != 0)
        .then(|| store().account(x.account))
        .flatten()
        .filter(|a| a.provider == Operator::Imap);
    if let Some(a) = &edit {
        x.email = a.address.clone();
    } else {
        x.account = 0;
    }
    if catalog::mail(&x.p).is_none() {
        x.p = "otro".into();
    }
    x.has_password = edit.is_some() || !x.draft.is_empty();
    // La dirección puede haber cambiado desde el paso anterior: se vuelve a mirar.
    if edit.is_none()
        && let Some(why) = taken(&x.email)
        && !lost(session, &x.email).await
    {
        return Err(why);
    }
    let account = x.json()?;
    let grouped = catalog::mail(&x.p).is_some_and(|p| p.uses("google"));
    let clean = |k| {
        if grouped {
            ungroup(raw(f, k))
        } else {
            raw(f, k).to_owned()
        }
    };
    let (pass, out_pass) = (clean("clave"), clean("out_clave"));
    if pass.is_empty() && !x.has_password {
        return Err("Escribe la contraseña".into());
    }
    let mut req = json!({"op": "draft", "session": session, "account": account});
    for (k, v) in [("password", pass), ("out_password", out_pass)] {
        if !v.is_empty() {
            req[k] = json!(v);
        }
    }
    if !x.draft.is_empty() {
        req["draft"] = json!(x.draft);
    }
    if let Some(a) = &edit {
        req["edit"] = json!(a.address);
    }
    match provider::setup(req, 20).await {
        Ok(v) => Ok(v["draft"].as_str().unwrap_or_default().to_owned()),
        Err(e) => Err(if e.code == "invalid" {
            "Al cambiar el servidor o el usuario hay que volver a escribir la contraseña."
        } else {
            e.text()
        }
        .into()),
    }
}
/// Google enseña sus contraseñas de aplicación en cuatro grupos de cuatro letras, y así se copian.
fn ungroup(pass: &str) -> String {
    let groups: Vec<&str> = pass.split_whitespace().collect();
    let four = |g: &&str| g.len() == 4 && g.bytes().all(|b| b.is_ascii_lowercase());
    if groups.len() == 4 && groups.iter().all(four) {
        groups.concat()
    } else {
        pass.to_owned()
    }
}
/// Una cuenta que el operario ha perdido (una restauración) sí se da de alta otra vez.
async fn lost(session: &str, email: &str) -> bool {
    store()
        .account_by_address(email)
        .is_some_and(|a| a.provider == Operator::Imap && a.active())
        && provider::setup(
            json!({"op": "account_get", "session": session, "account": email}),
            15,
        )
        .await
        .is_err_and(|f| f.code == "account")
}
/// Envía un único correo real, con texto fijo, desde el buzón de este alta. Queda anotado, haya
/// salido o no.
pub(super) async fn send_test(
    db: &Database,
    session: &str,
    draft: &str,
    v: &Value,
    to: &str,
) -> Result<(), provider::Fail> {
    let r = provider::setup(
        json!({"op": "test_send", "session": session, "draft": draft, "to": to, "from_name": control::brand()}),
        60,
    )
    .await;
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(
            org::Action::MailTest,
            v["address"].as_str().unwrap_or_default().to_owned(),
        )
        .change("", format!("mensaje de prueba a {to}"))
        .result(if r.is_ok() { "enviado" } else { "sin enviar" }),
    );
    r.map(|_| ())
}
/// ¿Es un alta que solo cambia la conexión de una cuenta que ya existe?
pub(super) fn editing(v: &Value) -> bool {
    v["edit"].as_str().is_some_and(|e| !e.is_empty())
}
/// Por qué no se ha conectado el buzón.
pub(super) enum Halt {
    /// Se ha pedido eliminarlo mientras se preparaba el alta: se explica con estas palabras.
    Wiping(String),
    /// Falta decidir cómo se usa dentro del CRM.
    Unchosen,
    /// El operario pide volver a comprobar la conexión.
    Untested,
    /// El operario no hace firme el alta, por este motivo.
    Refused(&'static str),
    /// No se ha podido guardar.
    Storage,
}
/// Último paso: el operario hace firme el alta y la cuenta queda guardada en el CRM.
pub(super) async fn commit(
    db: &Database,
    session: &str,
    draft: &str,
    v: &Value,
) -> Result<Account, Halt> {
    let email = v["address"].as_str().unwrap_or_default().to_owned();
    // Se ha pedido eliminarla mientras se preparaba el alta: primero termina el borrado.
    if store()
        .account_by_address(&email)
        .is_some_and(|a| a.state == AccountState::Wiping)
    {
        return Err(Halt::Wiping(taken(&email).unwrap_or_default()));
    }
    let chosen = store().meta(&key(draft)).is_some_and(|s| !s.is_empty());
    if !chosen && !editing(v) {
        return Err(Halt::Unchosen);
    }
    let choice = chosen.then(|| load_choice(draft, &email));
    let req = json!({"op": "commit", "session": session, "draft": draft});
    let done = match provider::setup(req, 30).await {
        Ok(v) => v,
        Err(e) if e.code == "invalid" => return Err(Halt::Untested),
        Err(e) => return Err(Halt::Refused(e.text())),
    };
    let previous = store().account_by_address(&email);
    let link = Link::of(v, &done, previous.as_ref());
    let a = keep(&email, previous.as_ref(), &link, choice.as_ref())?;
    if link.moved {
        while store().unseat_all(a.id).unwrap_or(0) > 0 {
            tokio::task::yield_now().await;
        }
    }
    if choice.is_some_and(|c| c.first) {
        let mut set = settings();
        set.default_account = a.id;
        let _ = save_settings(&set);
    }
    let _ = store().set_meta(&key(draft), "");
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(org::Action::MailAccount, email).change(
            previous.map_or(String::new(), |p| provider::label(p.mark()).to_owned()),
            format!(
                "conectada · {} · {}",
                provider::label(a.mark()),
                if a.proto == Proto::Pop3 {
                    "POP3"
                } else {
                    "IMAP"
                }
            ),
        ),
    );
    Ok(a)
}
/// La conexión que el operario acaba de hacer firme.
struct Link {
    brand: String,
    proto: Proto,
    caps: store::Caps,
    known: Vec<Folder>,
    /// La cuenta la atendía otro operario, o por otro protocolo.
    moved: bool,
}
impl Link {
    fn of(draft: &Value, done: &Value, previous: Option<&Account>) -> Link {
        let proto = if draft["in"]["proto"] == "pop3" {
            Proto::Pop3
        } else {
            Proto::Usual
        };
        Link {
            brand: draft["brand"].as_str().unwrap_or("otro").to_owned(),
            proto,
            caps: serde_json::from_value(done["caps"].clone()).unwrap_or_default(),
            known: known_folders(if done["folders"].is_array() {
                &done["folders"]
            } else {
                &draft["folders"]
            }),
            moved: previous.is_some_and(|a| a.provider != Operator::Imap || a.proto != proto),
        }
    }
    fn apply(&self, a: &mut Account) {
        a.provider = Operator::Imap;
        a.brand = self.brand.clone();
        a.proto = self.proto;
        a.caps = self.caps.clone();
        a.known = self.known.clone();
        a.state = AccountState::Ok;
        a.archive = false;
        a.sync.error.clear();
        a.sync.why.clear();
        a.sync.fails = 0;
        a.sync.quota_until = 0;
        if self.moved {
            // Otro operario: su posición no vale, pero los mensajes guardados sí.
            a.sync.cursor.clear();
            a.sync.ready = false;
            a.sync.done = 0;
            a.sync.cut = false;
        }
    }
}
/// Guarda la cuenta. `choice` falta si solo se ha cambiado la conexión.
fn keep(
    email: &str,
    previous: Option<&Account>,
    link: &Link,
    choice: Option<&Choice>,
) -> Result<Account, Halt> {
    let set = |a: &mut Account| {
        link.apply(a);
        if let Some(c) = choice {
            c.apply(a)
        }
    };
    let _ = store().retire(email, false);
    match previous {
        // El almacén relee la cuenta al guardar: así no se pisa nada que haya cambiado entretanto.
        Some(old) => store().edit_account(old.id, set),
        None => {
            let mut a = Account {
                address: email.into(),
                created: now(),
                ..Default::default()
            };
            set(&mut a);
            store().save_account(a)
        }
    }
    .map_err(|_| Halt::Storage)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn la_contrasena_de_aplicacion_de_google_se_pega_como_sale() {
        assert_eq!(ungroup("abcd efgh ijkl mnop"), "abcdefghijklmnop");
        assert_eq!(ungroup(" abcd\u{a0}efgh ijkl mnop "), "abcdefghijklmnop");
        // Lo que no tiene esa forma se deja como está: un espacio puede ser parte de la contraseña.
        assert_eq!(ungroup("mi clave de siempre"), "mi clave de siempre");
    }
}
