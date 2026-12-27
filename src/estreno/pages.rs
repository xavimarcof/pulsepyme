//! Las pantallas de la primera vez: las de quien llega con el enlace, los pasos que se dan ya desde dentro y
//! la lista de lo que falta en Inicio.
use super::*;
use crate::states::choices;
use axum::extract::Path;
use dashboard::Refusal;
use web::esc;

pub(super) mod ia;

const HERE: &str = "/crm/estreno";

choices! {
    /// Lo que se pide en un paso.
    pub enum Way {
        /// Guardar y seguir.
        Next = "seguir",
        Skip = "saltar",
        Back = "atras",
        /// Dejarlo para otro día, con lo escrito guardado.
        Later = "luego",
        /// Ir a la pantalla donde se hace de verdad.
        Leave = "salir",
        /// Cargar los datos de ejemplo.
        Sample = "ejemplo",
        /// Dejar de ver «Primeros pasos».
        Hide = "ocultar",
    }
}

/// En qué paso se está y cuántos quedan. Antes de elegir el nivel todavía no se sabe.
pub fn progress(level: Option<Level>, step: Step) -> String {
    let steps = level.map_or(&[][..], |l| path(l, org::local()));
    let Some(at) = steps.iter().position(|s| *s == step) else {
        return "<p class=trail>Puesta en marcha</p>".into();
    };
    let (n, all) = (at + 1, steps.len());
    let left = match all - n {
        0 => "Es el último".to_owned(),
        1 => "Queda uno más".to_owned(),
        n => format!("Quedan {n} más"),
    };
    let marks: String = (1..=all)
        .map(|i| {
            if i <= n {
                "<i class=on></i>"
            } else {
                "<i></i>"
            }
        })
        .collect();
    format!(
        "<p class=trail><b>Paso {n} de {all}</b> · {} <span>{left}</span></p><div class=marks aria-hidden=true>{marks}</div>",
        step.label()
    )
}
/// Algo que ya está hecho.
fn ready(text: &str) -> String {
    format!(
        "<div class='note ok wide'>{}<p>{text}</p></div>",
        ui::icon("circle-check")
    )
}

// ── Con el enlace ──

/// Lo que se le pregunta a quien estrena: primero, cómo quiere empezar; después, su cuenta. `net`: quién dice
/// la red privada que es, que entonces no se pregunta.
pub fn opening(to: &str, net: Option<&str>, level: Option<Level>) -> String {
    match level {
        Some(level) => account(to, net, level),
        None => choose(to),
    }
}
fn choose(to: &str) -> String {
    let cards: String = Level::ALL
        .into_iter()
        .map(|l| {
            let steps = path(l, org::local()).len();
            format!(
                "<a href='{}?nivel={}'>{}</a>",
                esc(to),
                l.key(),
                nivel::face(l, &format!("<small>{steps} pasos</small>"))
            )
        })
        .collect();
    let trial = if org::local() {
        "<p>Esta instalación es de prueba: solo se puede abrir desde este ordenador.</p>"
    } else {
        ""
    };
    format!(
        "{}<h1>¿Cómo quieres empezar?</h1><p>Elige lo que más se parezca a ti. No te cierra ninguna puerta: está todo en los tres, y puedes cambiar cuando quieras.</p>{trial}<nav class=levels aria-label='Cómo quieres empezar'>{cards}</nav>",
        progress(None, Step::Level)
    )
}
fn account(to: &str, net: Option<&str>, level: Level) -> String {
    let s = current();
    let said = |key: &str| esc(s.typed(key));
    let email = match net {
        Some(login) => format!(
            "<label>Correo<input type=text name=correo readonly autocomplete=username value='{}'><small>Es la cuenta con la que estás en la red privada.</small></label>",
            esc(login)
        ),
        None => format!(
            "<label>Tu correo<input type=email name=correo required maxlength=254 autocomplete=username inputmode=email value='{}'><small>Con él entrarás. No te enviamos nada.</small></label>",
            said("correo")
        ),
    };
    let company = if level == Level::Simple {
        format!(
            "<h2>Tu empresa</h2><label>Cómo se llama<input name=empresa required maxlength=48 autocomplete=organization value='{}'></label><label>A qué se dedica<input name=actividad maxlength=160 placeholder='Reformas de cocinas y baños' value='{}'></label>",
            said("empresa"),
            said("actividad")
        )
    } else {
        String::new()
    };
    let next = match (level, org::local()) {
        (Level::Simple, true) => "",
        _ => {
            "<small class=wide>En el siguiente paso protegerás la cuenta con tu móvil. Tenlo a mano.</small>"
        }
    };
    format!(
        "{}<h1>Crea tu cuenta</h1><p>Serás quien tiene la propiedad de este CRM: decides quién entra y qué puede hacer.</p><form method=post action='{}'><input type=hidden name=nivel value={}><label>Tu nombre<input name=nombre required maxlength=80 autocomplete=name value='{}'></label>{email}<label>Contraseña<input type=password name=clave required minlength=10 maxlength=128 autocomplete=new-password><small>Al menos 10 caracteres. Tres o cuatro palabras seguidas valen.</small></label><label>Repítela<input type=password name=clave2 required minlength=10 maxlength=128 autocomplete=new-password></label>{company}{next}<div class='wide acts'><button class=primary name=ir value=seguir>Crear mi cuenta</button><button class=ghost name=ir value=atras formnovalidate>Atrás</button></div></form>",
        progress(Some(level), Step::Account),
        esc(to),
        level.key(),
        said("nombre")
    )
}

// ── Desde dentro ──

fn may() -> bool {
    !team::preview() && team::can(perms::M::Empresa, perms::A::Configurar)
}
fn named() -> bool {
    !control::current().name.is_empty()
}
/// Sigue por donde se iba o, si ya se ha llegado al final, enseña lo que falta.
pub async fn home(State(db): State<Db>) -> Result<Response, StatusCode> {
    if !may() {
        return Err(StatusCode::FORBIDDEN);
    }
    let s = current();
    if let Some(step) = s.next(named()).filter(|_| s.going() || !named()) {
        return Ok(Redirect::to(&format!("{HERE}/{}", step.key())).into_response());
    }
    let list = list(&db, &s, true);
    Ok(Html(web::settings_page(&format!(
        "{}{list}",
        ui::header(
            "Ajustes",
            "Primeros pasos",
            "Lo que conviene dejar preparado. Cada cosa se marca sola cuando está hecha.",
            ""
        )
    )))
    .into_response())
}
pub async fn page(State(db): State<Db>, Path(name): Path<String>) -> Result<Response, StatusCode> {
    if !may() {
        return Err(StatusCode::FORBIDDEN);
    }
    let step = Step::parse(&name).filter(|s| s.inside());
    let step = step.ok_or(StatusCode::NOT_FOUND)?;
    if !named() && step != Step::Company {
        return Ok(Redirect::to(&format!("{HERE}/{}", Step::Company.key())).into_response());
    }
    let s = current();
    let level = s.level.unwrap_or(Level::Expert);
    let (title, text, inner, go) = match step {
        Step::Data => data(&db),
        Step::Mail => letters(),
        Step::Ai => assistant(),
        Step::Team => people(),
        _ => company(&db, &s, level),
    };
    let last = s.count(step).is_some_and(|(n, all)| n == all);
    let mut acts = String::new();
    if go {
        let label = if last {
            "Entrar en el CRM"
        } else {
            "Continuar"
        };
        acts += &format!("<button class=primary name=ir value=seguir>{label}</button>");
    }
    // «En blanco» ya es la forma de saltarse los datos.
    let skip = match step {
        Step::Data => false,
        Step::Company => named(),
        _ => !go,
    };
    if skip {
        let label = if last {
            "Terminar sin hacerlo"
        } else {
            "Saltar este paso"
        };
        acts += &format!("<button name=ir value=saltar formnovalidate>{label}</button>");
    }
    if s.before(step).is_some() {
        acts += "<button class=ghost name=ir value=atras formnovalidate>Atrás</button>";
    }
    if !last {
        acts += "<button class='ghost later' name=ir value=luego formnovalidate>Seguir otro día</button>";
    }
    let html = format!(
        "{}<h1>{title}</h1><p>{text}</p><form method=post action='{HERE}/{}'>{inner}<div class='wide acts'>{acts}</div></form>",
        progress(s.level, step),
        step.key()
    );
    Ok(Html(ui::guide("Puesta en marcha", &html)).into_response())
}
/// Título, explicación, contenido y si tiene algo que guardar o ya está hecho.
type Screen = (&'static str, &'static str, String, bool);

fn company(db: &Database, s: &Start, level: Level) -> Screen {
    let c = control::current();
    let value = |key: &str| match s.typed(key) {
        "" => esc(&c.field(key)),
        text => esc(text),
    };
    let field = |key: &str, label: &str, more: &str, hint: &str| {
        let hint = if hint.is_empty() {
            String::new()
        } else {
            format!("<small>{hint}</small>")
        };
        format!(
            "<label>{label}<input name={key} {more} value='{}'>{hint}</label>",
            value(key)
        )
    };
    let mut h = field(
        "name",
        "Nombre de la empresa",
        "required maxlength=48 autocomplete=organization",
        "",
    ) + &field(
        "activity",
        "A qué se dedica",
        "maxlength=160 placeholder='Reformas de cocinas y baños'",
        "",
    );
    if level == Level::Simple {
        return (
            "Tu empresa",
            "Con el nombre basta para empezar. Lo demás lo podrás poner en Ajustes.",
            h,
            true,
        );
    }
    h += &field(
        "legal",
        "Nombre con el que facturas",
        "maxlength=160",
        "La razón social o, si trabajas por tu cuenta, tu nombre y apellidos.",
    );
    h += &field("tax", "NIF", "maxlength=160", "");
    h += &field(
        "address",
        "Dirección",
        "maxlength=160 autocomplete=street-address",
        "",
    );
    h += &field(
        "site",
        "Página web",
        "maxlength=160 inputmode=url autocomplete=url placeholder='https://'",
        "",
    );
    if level == Level::Expert {
        let zone = match s.typed("zone") {
            "" if c.zone.is_empty() => dates::likely().to_owned(),
            "" => c.zone.clone(),
            zone => zone.to_owned(),
        };
        h += &field(
            "signer",
            "Persona de contacto",
            "maxlength=160",
            "Firma los presupuestos y los correos de la empresa.",
        );
        h += &format!(
            "<label>Zona horaria<select name=zone>{}</select></label>",
            zones(&zone)
        );
        let (limit, budget, rate) = control::caps(db);
        let typed = |key: &str, now: String| match s.typed(key) {
            "" => esc(&now),
            text => esc(text),
        };
        h += &format!(
            "<fieldset class=wide><legend>Límites de la inteligencia artificial</legend><label>Peticiones al día<input name=limit type=number min=0 max=10000 required value='{}'></label><label>Gasto al mes (€)<input name=budget inputmode=decimal required value='{}'></label><label>Coste de cada petición (€)<input name=rate inputmode=decimal required value='{}'></label><small>Con el gasto o el coste a cero no sale ninguna petición de pago.</small></fieldset>",
            typed("limit", limit.to_string()),
            typed("budget", dashboard::facturas::decimal(budget)),
            typed("rate", dashboard::facturas::decimal(rate))
        );
    }
    (
        "Tu empresa",
        "Es lo que sale en tus presupuestos y contratos. Solo el nombre es obligatorio: el resto puedes ponerlo cuando lo tengas a mano.",
        h,
        true,
    )
}
/// Las zonas horarias que conoce este servidor, con la elegida marcada.
pub fn zones(now: &str) -> String {
    let known = |z: &&(&str, &str)| dates::zoned(z.0);
    let mut list: Vec<(&str, String)> = (dates::ZONES.iter().filter(known))
        .map(|(zone, name)| (*zone, (*name).to_owned()))
        .collect();
    if !list.iter().any(|(zone, _)| *zone == now) {
        list.insert(0, (now, dates::place(now)))
    }
    let option = |(zone, name): &(&str, String)| {
        let on = if *zone == now { " selected" } else { "" };
        format!("<option value='{}'{on}>{}</option>", esc(zone), esc(name))
    };
    list.iter().map(option).collect()
}
fn data(db: &Database) -> Screen {
    let title = "¿Con qué quieres empezar?";
    let sample = ejemplo::loaded();
    if sample || Facts::now(db).contacts {
        let text = if sample {
            "Ya están los datos de ejemplo. Puedes tocarlos sin miedo: se borran de una vez en «Importar y exportar»."
        } else {
            "Ya tienes contactos en el CRM."
        };
        return (
            title,
            "Tus contactos, tus precios y tus presupuestos.",
            ready(text),
            true,
        );
    }
    let card = |way: Way, icon: &str, name: &str, hint: &str| {
        format!(
            "<button name=ir value={way} class=choice>{}<b>{name}</b><span>{hint}</span></button>",
            ui::icon(icon)
        )
    };
    let h = format!(
        "<div class='wide levels'>{}{}{}</div>",
        card(
            Way::Sample,
            "sticky-note",
            "Con datos de ejemplo",
            "Una empresa inventada, con contactos, presupuestos y proyectos, para probarlo todo. Se borra de una vez."
        ),
        card(
            Way::Leave,
            "file-spreadsheet",
            "Con mis clientes, desde un Excel",
            "Te guiamos para traer la lista que ya tienes. No hace falta prepararla antes."
        ),
        card(
            Way::Skip,
            "square",
            "En blanco",
            "Empiezas de cero y vas metiendo tus contactos según te lleguen."
        )
    );
    (
        title,
        "Elige una. Las otras seguirán ahí, en «Importar y exportar».",
        h,
        false,
    )
}
fn letters() -> Screen {
    let title = "Conecta tu correo";
    let text = "Leerás y contestarás desde el CRM, y cada mensaje quedará en la ficha de su cliente. No se borra ni se cambia nada en tu buzón.";
    if mail::connected() {
        return (title, text, ready("Tu correo ya está conectado."), true);
    }
    let doors: String = mail::connect::doors()
        .into_iter()
        .map(|(key, logo, name)| {
            format!(
                "<button name=correo value={key} class=doorway>{}<b>{}</b></button>",
                brand::logo(logo, 28),
                esc(name)
            )
        })
        .collect();
    let h = format!(
        "<div class='wide doors'>{doors}</div><small class=wide>¿No sabes cuál es el tuyo? Elige «Otro»: lo buscamos a partir de tu dirección.</small>"
    );
    (title, text, h, false)
}
fn assistant() -> Screen {
    (
        "Conecta el asistente",
        "Es una inteligencia artificial que trabaja con lo que hay en tu CRM: le preguntas qué tienes pendiente, le pides un borrador o que apunte algo. No envía ni cambia nada sin que lo confirmes.",
        ia::block(),
        ia::done(),
    )
}
fn people() -> Screen {
    let title = "Invita a tu equipo";
    let live = org::live();
    let others = live.org.users.len().saturating_sub(1);
    if others > 0 {
        let text = format!(
            "Ya has añadido a {}.",
            import::wizard::plural(others, "persona", "personas")
        );
        return (
            title,
            "Cada persona entra con su cuenta y ve solo lo que tú decidas.",
            ready(&text),
            true,
        );
    }
    (
        title,
        "Cada persona entra con su cuenta y ve solo lo que tú decidas. Le llega un enlace de un solo uso con el que elige su contraseña.",
        "<div class='wide levels'><button name=ir value=salir class=choice>".to_owned()
            + &ui::icon("user-plus")
            + "<b>Añadir a alguien</b><span>Pones su nombre y su correo, eliges qué puede hacer y te damos su enlace.</span></button></div>",
        false,
    )
}
/// A qué pantalla se va para hacer de verdad lo de un paso.
fn door(step: Step, f: &org::Fields) -> String {
    match step {
        Step::Data => "/crm/datos/importar?tipo=clientes".into(),
        Step::Mail => {
            let asked = f.get("correo");
            let known = mail::connect::doors().iter().any(|(key, ..)| *key == asked);
            let base = "/crm/ajustes/correo/conectar";
            if known {
                format!("{base}?paso=2&p={asked}")
            } else {
                base.into()
            }
        }
        Step::Ai => ia::DOOR.into(),
        _ => "/crm/ajustes/equipo/usuarios/nuevo".into(),
    }
}
const COMPANY: [&str; 8] = [
    "name", "activity", "legal", "tax", "address", "site", "signer", "zone",
];
const LIMITS: [&str; 3] = ["limit", "budget", "rate"];

/// Guarda los datos de la empresa y los límites. Lo que no se pregunta en su nivel se queda como estaba.
fn settle(db: &Database, f: &org::Fields) -> Result<(), web::again::Wrong> {
    let fresh = control::current().zone.is_empty();
    let done = control::amend(db, |key| match f.has(key) {
        true => Some(f.get(key).to_owned()),
        // Quien no la elige se queda con la más probable, y no con la hora de un servidor cualquiera.
        false if key == "zone" && fresh => Some(dates::likely().to_owned()),
        false => None,
    });
    done.map_err(|e| match e {
        Refusal::Invalid => web::wrong(
            "name",
            "Falta el nombre, o es demasiado largo: caben 48 letras, y 160 en los demás datos",
        ),
        _ => web::wrong("", "No se ha podido guardar. Vuelve a intentarlo"),
    })?;
    if f.has("limit") {
        let (budget, rate) = (f.get("budget"), f.get("rate"));
        let limit = f.get("limit").parse().unwrap_or(u32::MAX);
        // Se marca el que está mal y no los tres.
        control::cap(db, limit, budget, rate).map_err(|_| {
            for (field, typed) in [("budget", budget), ("rate", rate)] {
                match sales::cents(typed) {
                    Ok(0..=100_000_000) => {}
                    Ok(_) => return web::wrong(field, "Es demasiado: hasta un millón de euros"),
                    Err(e) => return web::wrong(field, &e.to_string()),
                }
            }
            web::wrong("limit", "Hasta 10.000 peticiones al día")
        })?;
    }
    Ok(())
}
pub async fn act(
    State(db): State<Db>,
    Path(name): Path<String>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Response {
    if !may() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let f = org::Fields(pairs);
    // Elegir un buzón es ir a conectarlo.
    let way = match f.get("correo") {
        "" => Way::parse(f.get("ir")),
        _ => Way::Leave,
    };
    if way == Way::Hide {
        return finish(change(&db, |s| s.hidden = true), "/crm");
    }
    let Some(step) = Step::parse(&name).filter(|s| s.inside()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Lo escrito se guarda siempre, también al volver atrás o al dejarlo para otro día.
    let note = |s: &mut Start| {
        for key in COMPANY.iter().chain(&LIMITS).filter(|k| f.has(k)) {
            s.note(key, f.get(key))
        }
        s.away = None;
    };
    let before = current().before(step);
    match way {
        Way::Back => {
            let to = before.unwrap_or(step).key();
            finish(change(&db, note), &format!("{HERE}/{to}"))
        }
        Way::Later => {
            let saved = change(&db, note);
            if named() {
                return finish(saved, "/crm");
            }
            let html = "<h1>Lo tienes guardado</h1><p>Puedes cerrar esta página. Cuando vuelvas a entrar, seguirás por donde ibas.</p>";
            Html(ui::guide("Puesta en marcha", html)).into_response()
        }
        Way::Leave => {
            let to = door(step, &f);
            finish(change(&db, |s| s.away = Some(step)), &to)
        }
        Way::Sample => match ejemplo::load(&db) {
            Ok(()) => forward(&db, step),
            Err(why) => web::wrong("", &why).into_response(),
        },
        Way::Next if step == Step::Company => {
            if change(&db, note).is_err() {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            if let Err(why) = settle(&db, &f) {
                return why.into_response();
            }
            let _ = change(&db, |s| s.draft.clear());
            forward(&db, step)
        }
        Way::Next => forward(&db, step),
        Way::Skip if step != Step::Company || named() => {
            if change(&db, note).is_err() {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            forward(&db, step)
        }
        _ => StatusCode::BAD_REQUEST.into_response(),
    }
}
fn finish(done: Res<()>, to: &str) -> Response {
    match done {
        Ok(()) => Redirect::to(to).into_response(),
        Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
/// Da un paso por visto y va al que sigue en el camino. Al terminar el último, dentro.
fn forward(db: &Database, step: Step) -> Response {
    let mut to = "/crm".to_owned();
    let done = change(db, |s| {
        s.away = None;
        s.passed.insert(step);
        let path = s.path();
        let at = path.iter().position(|p| *p == step);
        match at.and_then(|i| path.get(i + 1)) {
            Some(next) => to = format!("{HERE}/{}", next.key()),
            None => s.done = true,
        }
    });
    finish(done, &to)
}
/// La vuelta a los pasos, mientras se está haciendo uno en su pantalla.
pub fn helper() -> String {
    let s = current();
    let Some(step) = s.away.filter(|_| s.going() && may()) else {
        return String::new();
    };
    format!(
        "<div class=resume>{}<p>Estás preparando el CRM: <b>{}</b></p><a class='btn sm' href='{HERE}/{}'>Volver a los pasos</a></div>",
        ui::icon("list-checks"),
        step.label(),
        step.key()
    )
}

// ── Lo que falta, en Inicio ──

/// Cómo se enseña cada cosa: icono, título, explicación y dónde se hace.
fn told(task: Task) -> (&'static str, &'static str, &'static str, &'static str) {
    let simple = nivel::simple();
    match task {
        Task::Company => (
            "building-2",
            "Completa los datos de tu empresa",
            "NIF, dirección y el nombre con el que facturas. Salen en tus presupuestos.",
            "/crm/ajustes/empresa",
        ),
        Task::Data if simple => (
            "users",
            "Añade tu primer cliente",
            "Escríbelo a mano o trae los que tengas en un Excel.",
            "/crm/datos",
        ),
        Task::Data => (
            "users",
            "Trae tus contactos",
            "Impórtalos de un Excel o añade el primero a mano.",
            "/crm/datos",
        ),
        Task::Quote => (
            "file-text",
            "Haz tu primer presupuesto",
            "Desde la ficha de un contacto. Sale en PDF, listo para enviar.",
            "/crm/contactos",
        ),
        Task::Mail => (
            "mail",
            "Conecta tu correo",
            "Para leer y contestar desde aquí, con cada mensaje en su ficha.",
            "/crm/ajustes/correo/conectar",
        ),
        Task::Ai => (
            "sparkles",
            "Conecta el asistente",
            "Le preguntas con tus palabras y busca, resume y prepara borradores.",
            ia::DOOR,
        ),
        Task::Team => (
            "user-plus",
            "Añade a tu equipo",
            "Cada persona, con su cuenta y viendo solo lo que tú decidas.",
            "/crm/ajustes/equipo/usuarios/nuevo",
        ),
        Task::Lock => (
            "shield-check",
            "Protege tu cuenta con el móvil",
            "Hará falta para pasar el CRM a internet. Son dos minutos.",
            "/crm/cuenta/movil",
        ),
        Task::Key => (
            "key-round",
            "Apunta la clave de tus copias",
            "Si este equipo se rompe, con ella y una copia lo recuperas todo. Sin ella, no.",
            "/crm/ajustes/copias#clave",
        ),
    }
}
fn list(db: &Database, s: &Start, whole: bool) -> String {
    let facts = Facts::now(db);
    let level = nivel::current();
    let tasks = tasks(level, org::local(), copias::state().is_some());
    let done = tasks.iter().filter(|t| facts.has(**t)).count();
    let all = tasks.len();
    let hide = format!(
        "<form method=post action='{HERE}/{}'><button class='sm ghost' name=ir value={}>{}</button></form>",
        Step::Company.key(),
        Way::Hide,
        if done == all { "Cerrar" } else { "Ocultar" }
    );
    // En Inicio, con todo hecho, basta con decirlo: la pantalla es para lo que queda por hacer.
    if done == all && !whole {
        return format!(
            "<article class='starters over'><header><h2>{}Ya lo tienes todo preparado</h2>{hide}</header></article>",
            ui::icon("circle-check")
        );
    }
    let (mut left, mut later, mut past) = (String::new(), String::new(), String::new());
    // En sencillo, de tres en tres: seis cosas de golpe parecen deberes. Por una sola no se pliega nada.
    let short = !whole && level == Level::Simple && all - done > 4;
    let mut shown = 0;
    for t in &tasks {
        let (icon, title, text, href) = told(*t);
        if facts.has(*t) {
            past += &format!(
                "<li class=done>{}<b>{title}</b></li>",
                ui::icon("circle-check")
            )
        } else {
            shown += 1;
            let list = if short && shown > 3 {
                &mut later
            } else {
                &mut left
            };
            *list += &format!(
                "<li><a href='{href}'>{}<div><b>{title}</b><small>{text}</small></div>{}</a></li>",
                ui::icon(icon),
                ui::icon("chevron-right")
            )
        }
    }
    if !left.is_empty() {
        left = format!("<ul>{left}</ul>")
    }
    if !later.is_empty() {
        left +=
            &format!("<details><summary>Lo que puede esperar</summary><ul>{later}</ul></details>")
    }
    if done < all && ejemplo::loaded() {
        left = format!(
            "<p><small>Los datos de ejemplo no cuentan: aquí se marca lo que hagas tú.</small></p>{left}"
        )
    }
    if done > 0 {
        past = format!(
            "<details{}><summary>Lo que ya está hecho</summary><ul>{past}</ul></details>",
            if whole { " open" } else { "" }
        )
    }
    let more = if s.going() {
        format!("<a class='btn sm' href='{HERE}'>Seguir con los pasos</a>")
    } else {
        String::new()
    };
    let hide = if whole { "" } else { &hide };
    let head = if done == all {
        "Ya lo tienes todo preparado".to_owned()
    } else {
        format!("{done} de {all} hechos")
    };
    format!(
        "<article class=starters><header><div><h2>Primeros pasos</h2><small>{head}</small></div><div class=acts>{more}{hide}</div></header>{left}{past}</article>"
    )
}
/// La lista de Inicio. Solo la ve quien prepara la instalación, y hasta que la oculta.
pub fn starters(db: &Database) -> String {
    let s = current();
    if !may() || s.level.is_none() || s.hidden {
        return String::new();
    }
    list(db, &s, false)
}
