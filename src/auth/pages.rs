//! Las páginas de acceso: entrar, vincular la aplicación autenticadora, usar un enlace de invitación,
//! cambiar la contraseña y salir. Y lo que el resto del programa pregunta con las cabeceras de la
//! petición en la mano.
use super::*;
use axum::{Extension, extract::rejection::FormRejection};
use org::{InviteKind, Status};
use steps::{Ask, Door, Outcome, Screen, Typed};
use web::esc;

/// La cookie de la sesión.
const COOKIE: &str = "PulsePyme";
/// La señal de un navegador en el que ya se ha entrado.
const DEVICE: &str = "PulsePyme-Equipo";
/// El nombre completo de una cookie de acceso. Con ese prefijo, el navegador solo la guarda si llega por https.
/// En una instalación de prueba no hay https: lleva el puerto, para no pisar la de otra que haya en el mismo
/// ordenador. El nombre sin prefijo no vale en ningún otro caso.
fn named(name: &str) -> String {
    match org::port() {
        Some(port) => format!("{name}-{port}"),
        None => format!("__Secure-{name}"),
    }
}
const HERE: &str = "/crm/acceso";
/// Donde se vincula la aplicación que se dejó para luego.
const MOBILE: &str = "/crm/cuenta/movil";
/// Quién dice la red privada que hace esta petición. Lo pone la puerta; nada si se entra por internet.
#[derive(Clone)]
pub(crate) struct Net(pub Option<String>);
fn device(headers: &HeaderMap) -> String {
    let ua = headers
        .get("user-agent")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let system = [
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android"),
        ("Macintosh", "Mac"),
        ("Windows", "Windows"),
        ("Linux", "Linux"),
    ]
    .iter()
    .find(|(k, _)| ua.contains(k))
    .map_or("Dispositivo", |(_, v)| v);
    let browser = [
        ("Edg/", "Edge"),
        ("Firefox/", "Firefox"),
        ("Chrome/", "Chrome"),
        ("Safari/", "Safari"),
    ]
    .iter()
    .find(|(k, _)| ua.contains(k))
    .map_or("navegador", |(_, v)| v);
    format!("{system} · {browser}")
}
fn value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all("cookie")
        .iter()
        .filter_map(|h| h.to_str().ok())
        .flat_map(|s| s.split(';'))
        .filter_map(|s| s.trim().split_once('='))
        .find_map(|(k, v)| (k == name).then_some(v))
}
/// Huella de la sesión que trae la petición.
pub(crate) fn cookie(headers: &HeaderMap) -> Option<String> {
    value(headers, &named(COOKIE)).map(digest)
}
fn door(net: Net, headers: &HeaderMap) -> Door {
    Door {
        net: net.0,
        seen: (value(headers, &named(DEVICE)).unwrap_or_default()).to_owned(),
        device: device(headers),
    }
}
/// Sin la base o el cifrado no se entra: 503.
impl From<Unavailable> for StatusCode {
    fn from(_: Unavailable) -> Self {
        StatusCode::SERVICE_UNAVAILABLE
    }
}
impl Access {
    pub fn sessions(&self, headers: &HeaderMap) -> Vec<Open> {
        self.list(cookie(headers))
    }
    /// ¿Ha demostrado esta sesión su identidad hace poco? Con un código válido, la renueva. Quien no tiene
    /// aplicación, que solo puede pasar en una instalación de prueba, la demuestra con su contraseña.
    pub async fn elevated(&self, user: &str, headers: &HeaderMap, code: &str) -> bool {
        let Some(key) = cookie(headers) else {
            return false;
        };
        if self.alone(user) {
            return self.vouch(user, &key, code).await;
        }
        self.prove(user, &key, code)
    }
    pub fn active(&self, user: &str, headers: &HeaderMap) -> bool {
        value(headers, &named(COOKIE)).is_some_and(|token| self.seen(user, token))
    }
    /// De quién es la sesión abierta que trae la petición. Sin red privada, es quien identifica.
    pub fn visitor(&self, headers: &HeaderMap) -> Option<String> {
        self.whose(&cookie(headers)?)
    }
    /// ¿Se ha entrado antes con alguna cuenta en este navegador?
    pub fn familiar(&self, headers: &HeaderMap) -> bool {
        value(headers, &named(DEVICE)).is_some_and(|seen| self.whichever(seen).is_some())
    }
    /// ¿Ha demostrado su identidad hace tan poco que no hay que pedirle otro código?
    pub fn recent(&self, user: &str, headers: &HeaderMap) -> bool {
        cookie(headers).is_some_and(|key| self.proved(user, &key))
    }
}

/// ¿Demuestra quién es con su contraseña, porque todavía no tiene aplicación?
fn by_word() -> bool {
    handle().is_some_and(|a| a.alone(&team::login()))
}
/// Lo que se dice cuando lo que se ha escrito en `proof` no vale.
pub fn unproven() -> &'static str {
    if by_word() {
        "No es tu contraseña."
    } else {
        "El código no es válido, o ya se ha usado. Espera al siguiente."
    }
}
/// Lo que se pide para demostrar quién se es antes de algo delicado: el código de la aplicación o, a quien no la
/// tiene todavía, su contraseña. `label`: cómo se llama el código en esa pantalla. `hint`: cuándo hace falta; si
/// no lo dice, siempre.
pub fn proof(label: &str, hint: &str) -> String {
    let (need, hint) = if hint.is_empty() {
        (" required", String::new())
    } else {
        ("", format!("<small>{hint}</small>"))
    };
    if by_word() {
        return format!(
            "<label>Tu contraseña<input type=password name=codigo autocomplete=current-password maxlength=128{need}>{hint}</label>"
        );
    }
    format!(
        "<label>{label}<input name=codigo inputmode=numeric autocomplete=one-time-code maxlength=6 pattern='[0-9]{{6}}' placeholder='6 cifras'{need}>{hint}</label>"
    )
}

// ── Piezas ──

const SIX: &str = "name=code inputmode=numeric autocomplete=one-time-code maxlength=7 pattern='[0-9]{3} ?[0-9]{3}'";
const NEW: &str = "<label>Contraseña nueva<input type=password name=clave required minlength=10 maxlength=128 autocomplete=new-password><small>Al menos 10 caracteres. Tres o cuatro palabras seguidas valen.</small></label><label>Repítela<input type=password name=clave2 required minlength=10 maxlength=128 autocomplete=new-password></label>";

fn form(to: &str, action: Ask, inner: &str) -> String {
    let what = if action == Ask::Unknown {
        String::new()
    } else {
        format!("<input type=hidden name=action value={action}>")
    };
    format!(
        "<form method=post action='{}'>{what}{inner}</form>",
        esc(to)
    )
}
/// El correo con el que entra, para que el gestor de contraseñas sepa de quién es la que se guarda.
fn owner(login: &str) -> String {
    format!(
        "<label>Correo<input type=email name=correo readonly autocomplete=username value='{}'></label>",
        esc(login)
    )
}
fn email(typed: &str) -> String {
    let start = if typed.is_empty() { " autofocus" } else { "" };
    format!(
        "<label>Correo<input type=email name=correo required maxlength=254 autocomplete=username value='{}'{start}></label>",
        esc(typed)
    )
}
/// Lo que ve quien está entrando. `to`: a dónde van sus formularios; `typed`: el correo que ha escrito.
struct View<'a> {
    door: &'a Door,
    to: &'a str,
    typed: &'a str,
    /// Lo que pide el enlace con el que ha llegado.
    invite: String,
    /// Está estrenando la instalación, con este nivel.
    founder: Option<nivel::Level>,
}
/// La aplicación del móvil, para quien no sabe qué es.
const WHAT: &str = "Además de la contraseña, para entrar hará falta un código que enseña tu móvil y que cambia cada 30 segundos. Así, aunque alguien averigüe tu contraseña, no podrá entrar.";
impl View<'_> {
    fn screen(&self, screen: &Screen) -> String {
        let net = self.door.net.as_deref();
        match screen {
            Screen::Enter => {
                let typed = if self.typed.is_empty() {
                    net.unwrap_or_default()
                } else {
                    self.typed
                };
                let focus = if typed.is_empty() { "" } else { " autofocus" };
                let hint = net.map_or(String::new(), |n| {
                    format!(
                        "<small>En este dispositivo solo puede entrar <b>{}</b>, que es la cuenta con la que está conectado a la red privada.</small>",
                        esc(n)
                    )
                });
                // En una de prueba la aplicación se puede dejar para luego, y aquí aún no se sabe quién entra.
                let then = if org::local() {
                    "Si ya has vinculado tu móvil, después te pediremos el código de su aplicación."
                } else {
                    "Después te pediremos el código de tu aplicación autenticadora."
                };
                format!(
                    "<h1>Entra en el CRM</h1><p>Con tu correo y tu contraseña. {then}</p>{}{hint}<p><a class=link href='{HERE}?olvido=1'>He olvidado la contraseña</a></p>",
                    form(
                        HERE,
                        Ask::Enter,
                        &format!(
                            "{}<label>Contraseña<input type=password name=clave required autocomplete=current-password{focus}></label><button>Continuar</button>",
                            email(typed)
                        )
                    )
                )
            }
            Screen::Create => {
                let inner = format!(
                    "{}{NEW}<button>Continuar</button>",
                    owner(net.unwrap_or_default())
                );
                format!(
                    "<h1>Crea tu contraseña</h1><p>Se entra con tres cosas: tu correo, una contraseña y el código de una aplicación autenticadora. Elige la contraseña; en el siguiente paso vincularás la aplicación.</p>{}",
                    form(HERE, Ask::Create, &inner)
                )
            }
            Screen::Forgot => {
                let typed = if self.typed.is_empty() {
                    net.unwrap_or_default()
                } else {
                    self.typed
                };
                let inner = format!(
                    "{}<label>Código que enseña ahora tu aplicación<input {SIX} required></label><label>Uno de tus códigos de recuperación<input name=recuperacion autocomplete=off required></label>{NEW}<button>Cambiarla y entrar</button>",
                    email(typed)
                );
                format!(
                    "<h1>Elige otra contraseña</h1><p>Para saber que eres tú hacen falta tu aplicación autenticadora y uno de los códigos de recuperación que guardaste al vincularla. Si no los tienes, pide un enlace a quien administra el CRM; si eres tú, créalo en el servidor o en el ordenador donde está instalado con «pulsepyme enlace».</p>{}<p><a class=link href='{HERE}?otra=1'>Volver</a></p>",
                    form(HERE, Ask::Forgot, &inner)
                )
            }
            Screen::Code { ticket } => {
                let ticket = format!("<input type=hidden name=ticket value='{}'>", esc(ticket));
                let code = format!(
                    "{ticket}<label>Código de seis cifras<input {SIX} required autofocus></label><button>Entrar</button>"
                );
                let lost = format!(
                    "{ticket}<label>Código de recuperación<input name=code autocomplete=off required></label><button>Vincular otra aplicación</button>"
                );
                format!(
                    "<h1>Código de verificación</h1><p>Abre tu aplicación autenticadora y escribe el código de seis cifras que enseña ahora.</p>{}<details><summary>He perdido el móvil</summary><p>Escribe uno de los códigos de recuperación que guardaste. Cada uno sirve una vez.</p>{}</details><p><a class=link href='{HERE}?otra=1'>Volver a empezar</a></p>",
                    form(HERE, Ask::Unknown, &code),
                    form(HERE, Ask::Replace, &lost)
                )
            }
            Screen::Link {
                ticket,
                svg,
                secret,
                url,
                later,
            } => {
                let ticket = format!("<input type=hidden name=ticket value=\"{}\">", esc(ticket));
                let simple = self.founder.unwrap_or_else(nivel::usual) == nivel::Level::Simple;
                let head = if simple {
                    format!(
                        "<h1>Protege tu cuenta con el móvil</h1><p>{WHAT}</p><ol class=how><li>Instala en el móvil <b>Google Authenticator</b> o <b>Microsoft Authenticator</b>. Son gratis.<li>Ábrela, pulsa <b>+</b> y escanea este dibujo.<li>Escribe aquí debajo el número de seis cifras que aparece.</ol>"
                    )
                } else {
                    "<h1>Vincula tu aplicación</h1><p>Instala en el móvil Google Authenticator, Microsoft Authenticator u otra parecida y escanea con ella este código. Si estás en el mismo móvil, usa la clave manual.</p>".into()
                };
                let confirm = form(
                    self.to,
                    Ask::Unknown,
                    &format!(
                        "{ticket}<label>Código de seis cifras que enseña la aplicación<input {SIX} required></label><button>Verificar y activar</button>"
                    ),
                );
                let wait = if *later {
                    format!(
                        "<div class=wait><p>Este CRM es de prueba y solo se abre desde este ordenador: de momento puedes entrar solo con la contraseña. Te lo volveremos a pedir cuando lo pases a internet.</p>{}</div>",
                        form(
                            self.to,
                            Ask::Later,
                            &format!("{ticket}<button class=plain>Dejarlo para luego</button>")
                        )
                    )
                } else {
                    String::new()
                };
                format!(
                    "{head}{svg}<details><summary>Ver clave manual</summary><p>Si estás en ese mismo móvil, <a href='{}'>ábrelo en la aplicación</a> o copia en ella esta clave.</p><code id=seed>{secret}</code></details>{confirm}<small>El código QR caduca en 10 minutos. No lo compartas.</small>{wait}",
                    esc(url)
                )
            }
            Screen::Invite => self.invite.clone(),
        }
    }
    fn page(&self, html: &str) -> Response {
        if self.founder.is_some() {
            return Html(ui::guide("Puesta en marcha", html)).into_response();
        }
        let kicker = match &self.door.net {
            Some(user) => format!("CRM privado · {user}"),
            None => "CRM privado".into(),
        };
        Html(ui::plain("Acceso", &kicker, html)).into_response()
    }
    fn show(&self, screen: &Screen, why: Option<&str>) -> Response {
        let mut html = self.screen(screen);
        if self.founder.is_some() && matches!(screen, Screen::Link { .. }) {
            html = estreno::progress(self.founder, estreno::Step::Lock) + &html
        }
        let Some(why) = why else {
            return self.page(&html);
        };
        // El motivo va detrás del título, antes de volver a pedir los datos.
        let note = format!(
            "</h1><div class='note bad' role=alert>{}<p>{}</p></div>",
            ui::icon("circle-alert"),
            esc(why)
        );
        let mut r = self.page(&html.replacen("</h1>", &note, 1));
        *r.status_mut() = StatusCode::UNAUTHORIZED;
        r
    }
    fn reply(&self, outcome: Outcome) -> Result<Response, StatusCode> {
        let (token, trust, recovery) = match outcome {
            Outcome::Paused => {
                // Quien llega con un enlace vuelve a él: en la entrada no tiene nada que hacer.
                let back = match self.to {
                    HERE => format!("{HERE}?otra=1"),
                    link => link.to_owned(),
                };
                let mut r = self.page(&format!(
                    "<h1>Acceso en pausa</h1><p>Ha habido demasiados intentos seguidos. Espera cinco minutos antes de volver a intentarlo.</p><a href='{back}'>Volver</a>"
                ));
                *r.status_mut() = StatusCode::TOO_MANY_REQUESTS;
                return Ok(r);
            }
            Outcome::Show(screen, why) => return Ok(self.show(&screen, why)),
            Outcome::Enter {
                token,
                trust,
                recovery,
            } => (token, trust, recovery),
        };
        // Quien estrena puede tener todavía pasos por delante.
        let more =
            self.founder.is_some() && crate::store::DB.get().is_some_and(|db| estreno::opened(db));
        let to = if more { "/crm/estreno" } else { "/crm" };
        let mut r = if recovery.is_empty() {
            Redirect::to(to).into_response()
        } else {
            let label = if more {
                "Los he guardado"
            } else {
                "Entrar al CRM"
            };
            let top = (self.founder).map_or(String::new(), |l| {
                estreno::progress(Some(l), estreno::Step::Lock)
            });
            self.page(&(top + &spare_codes(&recovery, to, label)))
        };
        leave_cookie(&mut r, COOKIE, &token, TTL)?;
        leave_cookie(&mut r, DEVICE, &trust, KNOWN as u64)?;
        Ok(r)
    }
}
fn leave_cookie(r: &mut Response, name: &str, value: &str, age: u64) -> Answer<()> {
    let text = web::cookie(&named(name), value, "Strict", age);
    let text = HeaderValue::from_str(&text).map_err(|_| Unavailable)?;
    r.headers_mut().append("set-cookie", text);
    Ok(())
}
fn spare_codes(codes: &[String], to: &str, label: &str) -> String {
    format!(
        "<h1>Guarda tus códigos</h1><p>Se muestran una sola vez. Guarda estos ocho códigos de recuperación donde no los pierdas, y no en el mismo móvil: son lo que te permite entrar si lo pierdes o si olvidas la contraseña. Cada uno sirve una vez.</p><div class=codes><code>{}</code></div><a class='btn primary' href='{to}'>{label}</a>",
        codes.join("</code><code>")
    )
}

// ── Entrar y salir ──

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Way {
    /// Ha olvidado la contraseña.
    olvido: String,
    /// Quiere entrar otra vez aunque haya una sesión abierta.
    otra: String,
}
pub async fn login(
    Extension(a): Extension<Arc<Access>>,
    Extension(net): Extension<Net>,
    headers: HeaderMap,
    Query(way): Query<Way>,
) -> Result<Response, StatusCode> {
    let door = door(net, &headers);
    let inside = a.visitor(&headers).is_some_and(|u| door.fits(&u));
    if inside && way.otra.is_empty() && way.olvido.is_empty() {
        return Ok(Redirect::to("/crm").into_response());
    }
    let screen = match a.first(&door)? {
        Screen::Enter if !way.olvido.is_empty() => Screen::Forgot,
        screen => screen,
    };
    let view = View {
        door: &door,
        to: HERE,
        typed: "",
        invite: String::new(),
        founder: None,
    };
    Ok(view.show(&screen, None))
}
pub async fn verify(
    Extension(a): Extension<Arc<Access>>,
    Extension(net): Extension<Net>,
    headers: HeaderMap,
    form: Result<Form<Typed>, FormRejection>,
) -> Result<Response, StatusCode> {
    let Form(f) = form.map_err(|e| e.status())?;
    let door = door(net, &headers);
    let done = a.answer(&door, &f).await?;
    let view = View {
        door: &door,
        to: HERE,
        typed: f.correo.trim(),
        invite: String::new(),
        founder: None,
    };
    view.reply(done)
}

pub async fn logout(Extension(a): Extension<Arc<Access>>) -> Result<Response, StatusCode> {
    // En la vista previa sale quien mira, no la persona a la que mira.
    let u = team::grant().map_or_else(team::actor, |g| match &g.observer {
        Some(real) => real.login.clone(),
        None => g.login.clone(),
    });
    a.leave(&u)?;
    let mut r = Redirect::to("/crm/acceso").into_response();
    leave_cookie(&mut r, COOKIE, "", 0)?;
    people::leave_preview(&mut r);
    Ok(r)
}

// ── Con un enlace ──

fn valid(token: &str) -> bool {
    token.len() == 64 && token.bytes().all(|b| b.is_ascii_hexdigit())
}
fn unknown() -> Response {
    (
        StatusCode::NOT_FOUND,
        Html(ui::plain(
            "Invitación",
            "CRM privado",
            "<h1>Enlace no válido</h1><p>El enlace no existe, ya se ha usado, ha caducado o no es para la cuenta con la que has entrado. Pide uno nuevo a quien administra el CRM.</p>",
        )),
    )
        .into_response()
}
/// Quien abre un enlace que no le sirve y ya puede entrar, a su sitio; los demás no saben por qué falla.
fn elsewhere(a: &Access, door: &Door, headers: &HeaderMap) -> Response {
    let known = door.net.clone().or_else(|| a.visitor(headers));
    match known.and_then(|login| org::lookup(&login)) {
        Some((_, Status::Active)) => Redirect::to("/crm").into_response(),
        _ => unknown(),
    }
}
/// Lo que dice el enlace, según para qué se dio.
fn greeting(user: &org::User, kind: InviteKind, to: &str) -> String {
    let live = org::live();
    let (title, text) = match kind {
        InviteKind::Password => (
            "Elige otra contraseña",
            "Para confirmar que eres tú hace falta también el código que enseña ahora tu aplicación autenticadora.".to_owned(),
        ),
        InviteKind::Root => (
            "Prepara tu acceso",
            "Eres quien tiene la propiedad de esta instalación. Elige la contraseña con la que vas a entrar; en el siguiente paso vincularás tu aplicación autenticadora.".to_owned(),
        ),
        InviteKind::Reset => (
            "Vuelve a preparar tu acceso",
            "Elige otra contraseña; en el siguiente paso vincularás de nuevo tu aplicación autenticadora.".to_owned(),
        ),
        InviteKind::Join | InviteKind::Found | InviteKind::Other(_) => (
            "Te han invitado al CRM",
            format!(
                "Vas a entrar como <b>{}</b>. Elige una contraseña; en el siguiente paso vincularás una aplicación autenticadora en tu móvil. Siempre te pediremos las dos cosas.",
                esc(&live.org.role_name(&user.role))
            ),
        ),
    };
    let (code, label) = if kind == InviteKind::Password {
        (
            format!("<label>Código que enseña ahora tu aplicación<input {SIX} required></label>"),
            "Guardar y entrar",
        )
    } else {
        (String::new(), "Continuar")
    };
    let inner = format!(
        "{}{NEW}{code}<button class=primary>{label}</button>",
        owner(&user.login)
    );
    format!(
        "<h1>{title}</h1><p>Hola, {}. {text}</p>{}",
        esc(&user.name),
        form(to, Ask::Unknown, &inner)
    )
}
/// Quien tiene la cuenta pendiente y llega sin su enlace.
pub async fn pending(
    Extension(a): Extension<Arc<Access>>,
    Extension(net): Extension<Net>,
    headers: HeaderMap,
) -> Response {
    let door = door(net, &headers);
    let known = door.net.clone().or_else(|| a.visitor(&headers));
    match known.and_then(|login| org::lookup(&login)) {
        Some((_, Status::Active)) => Redirect::to("/crm").into_response(),
        _ => Html(ui::plain(
            "Invitación",
            "CRM privado",
            "<h1>Tu acceso está pendiente</h1><p>Abre el enlace de invitación que te han enviado. Es de un solo uso y solo sirve para tu cuenta. Si lo has perdido o ha caducado, pide uno nuevo.</p>",
        ))
        .into_response(),
    }
}
/// Abrir el enlace no lo gasta: así una vista previa del correo no lo deja sin valor.
pub async fn invitation(
    Extension(a): Extension<Arc<Access>>,
    Extension(net): Extension<Net>,
    headers: HeaderMap,
    Path(token): Path<String>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Response {
    let door = door(net, &headers);
    let to = format!("/crm/unirse/{token}");
    if founding(&token) {
        let level = q.get("nivel").and_then(|l| nivel::Level::parse(l));
        let view = View {
            door: &door,
            to: &to,
            typed: "",
            invite: estreno::opening(&to, door.net.as_deref(), level),
            founder: Some(level.unwrap_or(nivel::Level::Expert)),
        };
        return view.show(&Screen::Invite, None);
    }
    let found = org::invitation(&token).filter(|(u, _)| valid(&token) && door.fits(&u.login));
    let Some((user, kind)) = found else {
        return elsewhere(&a, &door, &headers);
    };
    let view = View {
        door: &door,
        to: &to,
        typed: "",
        invite: greeting(&user, kind, &to),
        founder: None,
    };
    view.show(&Screen::Invite, None)
}
pub async fn accept(
    Extension(a): Extension<Arc<Access>>,
    Extension(net): Extension<Net>,
    headers: HeaderMap,
    Path(token): Path<String>,
    form: Result<Form<Typed>, FormRejection>,
) -> Result<Response, StatusCode> {
    let Form(f) = form.map_err(|e| e.status())?;
    let door = door(net, &headers);
    if founding(&token) {
        return found_by(&a, &door, &token, &f).await;
    }
    let found = org::invitation(&token).filter(|(u, _)| valid(&token) && door.fits(&u.login));
    let Some((user, kind)) = found else {
        return Ok(unknown());
    };
    let done = a.join(&door, (&user.login, kind), &token, &f, None).await?;
    let to = format!("/crm/unirse/{token}");
    let view = View {
        door: &door,
        to: &to,
        typed: "",
        invite: greeting(&user, kind, &to),
        founder: None,
    };
    view.reply(done)
}
/// ¿Es el enlace con el que se estrena la instalación, y nadie la ha estrenado todavía?
fn founding(token: &str) -> bool {
    valid(token) && org::invitation(token).is_some_and(|(_, kind)| kind == InviteKind::Found)
}
/// Quien estrena la instalación: dice cómo quiere empezar y quién es, y sigue como con cualquier otro enlace.
async fn found_by(a: &Access, door: &Door, token: &str, f: &Typed) -> Result<Response, StatusCode> {
    let db = crate::store::DB
        .get()
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let to = format!("/crm/unirse/{token}");
    let level = nivel::Level::parse(&f.nivel).or(estreno::current().level);
    let told = f.ticket.is_empty().then(|| {
        estreno::told(
            db,
            &estreno::Told {
                level: &f.nivel,
                name: &f.nombre,
                email: &f.correo,
                company: &f.empresa,
                activity: &f.actividad,
            },
        )
    });
    if f.ir == "atras" {
        return Ok(Redirect::to(&to).into_response());
    }
    let view = View {
        door,
        to: &to,
        typed: "",
        invite: estreno::opening(&to, door.net.as_deref(), level),
        founder: Some(level.unwrap_or(nivel::Level::Expert)),
    };
    let founder = match told {
        Some(Err(why)) => return Ok(view.show(&Screen::Invite, Some(why))),
        Some(Ok(founder)) => Some(founder),
        None => None,
    };
    // En la red privada entra con la cuenta que dice la red, escriba lo que escriba.
    let login = door.net.as_deref().unwrap_or(f.correo.trim());
    if founder.is_some() && door.net.is_none() && !org::valid_login(login) {
        let why = "Escribe tu correo completo, como nombre@tuempresa.es.";
        return Ok(view.show(&Screen::Invite, Some(why)));
    }
    let who = (login, InviteKind::Found);
    let done = a.join(door, who, token, f, founder).await?;
    view.reply(done)
}

// ── Desde «Mi cuenta» ──

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Own {
    /// `codigos`: otros códigos de recuperación. Si no, otra contraseña.
    que: String,
    actual: String,
    clave: String,
    clave2: String,
    codigo: String,
}
pub async fn own(
    Extension(a): Extension<Arc<Access>>,
    headers: HeaderMap,
    form: Result<Form<Own>, FormRejection>,
) -> Result<Response, StatusCode> {
    let Form(f) = form.map_err(|e| e.status())?;
    let user = team::actor();
    let key = cookie(&headers).ok_or(StatusCode::UNAUTHORIZED)?;
    // A quien entra sin aplicación le basta su contraseña actual, que ya se le pide.
    let alone = a.alone(&user);
    if !alone && !a.elevated(&user, &headers, &f.codigo).await {
        let why = "Escribe el código que enseña ahora tu aplicación autenticadora";
        return Ok(web::wrong("codigo", why).into_response());
    }
    if f.que == "codigos" {
        if alone {
            return Ok(Redirect::to(MOBILE).into_response());
        }
        let codes = a.respare(&user)?;
        let html = spare_codes(&codes, "/crm/cuenta", "Volver a mi cuenta");
        return Ok(Html(ui::plain("Códigos", "Mi cuenta", &html)).into_response());
    }
    let chosen = [f.clave.as_str(), f.clave2.as_str()];
    if let Err((field, why)) = a.change(&user, &key, f.actual, chosen).await? {
        return Ok(web::wrong(field, why).into_response());
    }
    let text = "Contraseña cambiada. Si tenías el CRM abierto en otros dispositivos, tendrás que volver a entrar en ellos.";
    people::flash(&user, text, vec![], false);
    let mut r = Redirect::to("/crm/cuenta").into_response();
    // Los navegadores de antes dejan de ser conocidos; este, no.
    leave_cookie(&mut r, DEVICE, &a.sign(&user)?, KNOWN as u64)?;
    Ok(r)
}
/// Vincular la aplicación que se dejó para luego. Antes hay que demostrar quién se es: si no, quien se
/// encontrara la sesión abierta podría poner la suya.
pub async fn protect(
    Extension(a): Extension<Arc<Access>>,
    Extension(net): Extension<Net>,
    headers: HeaderMap,
    form: Result<Form<Own>, FormRejection>,
) -> Result<Response, StatusCode> {
    let user = team::actor();
    if team::preview() || !a.alone(&user) {
        return Ok(Redirect::to("/crm/cuenta").into_response());
    }
    let sent = form.map(|Form(f)| f.codigo).unwrap_or_default();
    if !a.elevated(&user, &headers, &sent).await {
        if !sent.is_empty() {
            return Ok(web::wrong("codigo", "No es tu contraseña").into_response());
        }
        let html = format!(
            "{}<h1>Protege tu cuenta con el móvil</h1><p>{WHAT}</p><p>Hace falta para pasar este CRM a internet. Primero, dinos que eres tú.</p><form method=post action='{MOBILE}'>{}<button>Continuar</button></form>",
            ui::back("/crm/cuenta", "Mi cuenta"),
            proof("Tu contraseña", "")
        );
        return Ok(Html(ui::plain("Doble protección", "Mi cuenta", &html)).into_response());
    }
    let Some(outcome) = a.protect(&user)? else {
        return Ok(Redirect::to("/crm/cuenta").into_response());
    };
    let view = View {
        door: &door(net, &headers),
        to: HERE,
        typed: "",
        invite: String::new(),
        founder: None,
    };
    view.reply(outcome)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn view(net: Option<&str>) -> Door {
        Door {
            net: net.map(str::to_owned),
            seen: String::new(),
            device: String::new(),
        }
    }
    #[test]
    fn cada_formulario_pide_un_paso_que_se_atiende() {
        let door = view(None);
        let v = View {
            door: &door,
            to: HERE,
            typed: "<b>",
            invite: String::new(),
            founder: None,
        };
        let ticket = || "t".to_owned();
        for (screen, action) in [
            (Screen::Enter, Ask::Enter),
            (Screen::Create, Ask::Create),
            (Screen::Forgot, Ask::Forgot),
            (Screen::Code { ticket: ticket() }, Ask::Replace),
        ] {
            let html = v.screen(&screen);
            assert!(html.contains(&format!("name=action value={action}>")));
            assert!(!html.contains("<b>'"), "{html}");
        }
        assert!(
            v.screen(&Screen::Code { ticket: ticket() })
                .contains("name=ticket value='t'")
        );
    }
    #[test]
    fn solo_se_dice_quien_puede_entrar_en_la_red_privada() {
        let html = |net: Option<&str>| {
            let door = view(net);
            let v = View {
                door: &door,
                to: HERE,
                typed: "",
                invite: String::new(),
                founder: None,
            };
            v.screen(&Screen::Enter)
        };
        assert!(html(Some("ana@empresa.es")).contains("ana@empresa.es"));
        assert!(!html(None).contains("red privada"));
    }
    #[test]
    fn un_enlace_de_invitacion_mal_formado_no_se_busca() {
        assert!(valid(&"a1".repeat(32)));
        for t in [
            "",
            "a1",
            &"g".repeat(64),
            &"a".repeat(63),
            &"a".repeat(65),
            "../../etc/passwd",
        ] {
            assert!(!valid(t), "{t}");
        }
    }
}
