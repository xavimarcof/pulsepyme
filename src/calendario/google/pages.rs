//! Conectar tu Google Calendar, ver cómo va y decir con quién es lo que apuntas allí.
use super::*;
use crate::web::esc;
use integraciones::apps::{self, Vendor};

pub const HERE: &str = "/crm/agenda/google";
/// Lo que se cuenta al volver a la pantalla.
const NEWS: &str = "google";

choices! {
    enum GoogleOp {
        Connect = "conectar",
        /// Canjear lo que ha devuelto Google.
        Finish = "terminar",
        Adjust = "ajustar",
        Now = "ahora",
        Leave = "quitar",
        /// Una cita de Google es de este contacto.
        Adopt = "ficha",
        /// No es de nadie del CRM: se deja de preguntar.
        Skip = "dejar",
    }
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Ask {
    op: GoogleOp,
    all: String,
    bare: String,
    state: String,
    code: String,
    cita: String,
    id: u64,
}
fn mine() -> Option<(u64, Option<Choice>)> {
    let live = org::live();
    let u = live.org.by_login(&team::login())?;
    Some((u.id, u.google.clone()))
}
fn form(op: GoogleOp, inside: &str, button: &str) -> String {
    format!(
        "<form method=post action='{HERE}'><input type=hidden name=op value={op}>{inside}{button}</form>"
    )
}
fn options(c: &Choice) -> String {
    let tick = |on| if on { " checked" } else { "" };
    format!(
        "<label class=wide><input type=checkbox name=all value=1{}> Todo lo que veo en la agenda, y no solo lo mío</label><label class=wide><input type=checkbox name=bare value=1{}> Sin detalles: solo se lee «Llamada», «Reunión» o «Seguimiento» y la hora, sin con quién ni para qué</label>",
        tick(c.all),
        tick(c.bare)
    )
}
/// Por qué no va, dicho para quien puede arreglarlo.
fn trouble(code: &str) -> String {
    match code {
        "" => String::new(),
        "auth" | "scope" => "Google ya no nos deja entrar en tu calendario. Vuelve a conectarlo.".into(),
        "disabled" => {
            "Falta activar «Google Calendar API» en el proyecto de Google con el que se conecta el CRM. Quien lo administra lo hace en Google Cloud, en «APIs y servicios», «Biblioteca».".into()
        }
        "lost" => {
            "Has borrado el calendario del CRM en Google. En el CRM no se ha tocado nada.".into()
        }
        "config" | "client" => {
            "Falta la aplicación de Google del CRM, o ya no vale. Se revisa en Ajustes → Integraciones.".into()
        }
        "storage" => "El servidor del CRM no puede guardar: mira si queda espacio en el disco.".into(),
        _ => "Google no contesta. Se vuelve a intentar solo.".into(),
    }
}
/// Si la persona tiene el suyo conectado, y si va bien.
pub(crate) async fn going(db: &Database) -> Option<bool> {
    let (user, _) = mine()?;
    let links = linked().await.ok()?;
    let link = links.into_iter().find(|l| l.user == user)?;
    let fine = store::read(db, user).unwrap_or_default().fault.is_empty();
    Some(link.state == "ok" && fine)
}
/// El bloque de la pantalla «Tu agenda en tu calendario».
pub(crate) async fn card(db: &Database) -> String {
    let Some((user, choice)) = mine() else {
        return String::new();
    };
    let head = format!(
        "<article id={NEWS}><h2>{}Google Calendar, en los dos sentidos</h2>",
        brand::logo("google-calendar", 20)
    );
    let what = "<p>Lo que apuntas en el CRM sale en tu Google Calendar en un minuto, y lo que mueves, cambias o borras allí se cambia aquí. El CRM crea un calendario para él, con el nombre de tu empresa, y no ve los demás.</p>";
    let link = linked().await.ok();
    let link = link.and_then(|l| l.into_iter().find(|l| l.user == user));
    let Some(link) = link else {
        let app = apps::current(Vendor::Google).await;
        if !app.is_ok_and(|a| a.ready) {
            let how = if ui::allowed("/crm/ajustes/integraciones/google") {
                format!(
                    "Antes hay que dar de alta el CRM en Google. Se hace una vez y vale para todo el equipo: <a class=und href='{}'>cómo se hace</a>.",
                    Vendor::Google.url()
                )
            } else {
                "Antes, quien administra el CRM tiene que darlo de alta en Google, en Ajustes → Integraciones.".into()
            };
            return format!("{head}{what}<p>{how}</p></article>");
        }
        return format!(
            "{head}{what}{}<p>Lo que lleve el calendario queda también en los servidores de Google. Cada cita lleva el nombre del contacto, su empresa, su teléfono y lo que hay que hacer. Si no quieres que salgan de aquí, marca la segunda casilla.</p></article>",
            form(
                GoogleOp::Connect,
                &options(&choice.unwrap_or_default()),
                "<button class=primary>Conectar con Google</button>"
            )
        );
    };
    let choice = choice.unwrap_or_default();
    let kept = store::read(db, user).unwrap_or_default();
    let fault = if link.state == "ok" {
        kept.fault.as_str()
    } else {
        "auth"
    };
    let (tone, state) = match (fault, kept.at) {
        ("", 0) => ("", "Preparando".to_owned()),
        ("", at) => (
            "ok",
            format!(
                "Al día · {}",
                chrono::DateTime::from_timestamp(at, 0)
                    .map_or_else(String::new, |t| ui::moment(&t.to_rfc3339()))
            ),
        ),
        _ => ("warn", "Requiere atención".into()),
    };
    let mut s = format!(
        "{head}<p>{} {}</p>",
        ui::badge(tone, &state),
        esc(&link.google)
    );
    let why = trouble(fault);
    if !why.is_empty() {
        s += &format!("<p class=warn>{why}</p>")
    }
    if kept.revived > 0 {
        s += &format!(
            "<p>De golpe desaparecieron {} citas de tu Google Calendar y, por si era un error, las hemos vuelto a poner. Para quitarlas, cancélalas en la agenda del CRM.</p>",
            kept.revived
        )
    }
    let again = match fault {
        "auth" | "scope" => form(
            GoogleOp::Connect,
            &format!("<div hidden>{}</div>", options(&choice)),
            "<button class=primary>Volver a conectar</button>",
        ),
        "lost" => form(
            GoogleOp::Now,
            "",
            "<button class=primary>Volver a crear el calendario</button>",
        ),
        _ => form(GoogleOp::Now, "", "<button>Sincronizar ahora</button>"),
    };
    s += &format!("<div class=links>{again}</div>");
    s += &format!(
        "<details><summary>Qué se ve</summary>{}</details>",
        form(
            GoogleOp::Adjust,
            &options(&choice),
            "<button>Guardar</button>"
        )
    );
    s += &format!(
        "<details><summary>Desconectar</summary><p>Se borra de tu Google Calendar el calendario del CRM, y nada más. En el CRM se queda todo.</p>{}</details></article>",
        form(
            GoogleOp::Leave,
            "",
            "<button class=danger>Desconectar</button>"
        )
    );
    s
}
/// Para la agenda: lo que se ha apuntado en Google y todavía no es de ningún contacto.
pub(crate) fn loose(db: &Database, rows: &directory::Rows) -> String {
    let Some((user, Some(_))) = mine() else {
        return String::new();
    };
    let list = store::read(db, user).unwrap_or_default().loose;
    if list.is_empty() || team::preview() {
        return String::new();
    }
    let all = with_whom(rows);
    let mut s = format!(
        "<article class=attn id=de-google><header><h2>De tu Google Calendar, sin contacto {}</h2></header><p>Solo las ves tú. Di con quién son y pasan a su ficha.</p>",
        ui::badge("", &list.len().to_string())
    );
    for l in &list {
        let hidden = format!("<input type=hidden name=cita value='{}'>", esc(&l.id));
        let likely = guess(l, &all);
        let likely = likely.and_then(|id| all.iter().find(|r| r.id == id));
        let quick = likely.map_or_else(String::new, |r| {
            form(
                GoogleOp::Adopt,
                &format!("{hidden}<input type=hidden name=id value={}>", r.id),
                &format!("<button class=sm>Es de {}</button>", esc(&r.name)),
            )
        });
        let pick = if all.is_empty() {
            String::new()
        } else {
            format!(
                "<a class='btn sm' href='{HERE}?cita={}'>Elegir contacto</a>",
                web::urlencode(&l.id)
            )
        };
        s += &format!(
            "<div class=row><div><span>{}</span><small>{}</small></div></div><div class=links>{quick}{pick}{}</div>",
            esc(name_of(l)),
            esc(&told(l)),
            form(
                GoogleOp::Skip,
                &hidden,
                "<button class='ghost sm'>De nadie</button>"
            )
        )
    }
    s + "</article>"
}
fn name_of(l: &Loose) -> &str {
    if l.title.is_empty() {
        "Sin título"
    } else {
        &l.title
    }
}
fn told(l: &Loose) -> String {
    let mut s = ui::date(&l.when.day);
    if !l.when.time.is_empty() {
        s += &format!(" · {} · {} min", l.when.time, l.when.minutes)
    }
    if !l.place.is_empty() {
        s += &format!(" · {}", l.place)
    }
    s
}
/// En qué fichas puede apuntar algo la persona, por orden alfabético.
fn with_whom(rows: &directory::Rows) -> Vec<&Arc<directory::Row>> {
    let mut all: Vec<_> = rows
        .iter()
        .filter(|r| {
            r.stage != Stage::Archived
                && team::reach(M::Seguimientos, A::Crear, &r.assigned, &r.shared)
        })
        .collect();
    all.sort_by_cached_key(|r| search::fold(&r.name));
    all
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Whose {
    cita: String,
    q: String,
}
/// Elegir de quién es una cita apuntada en Google.
pub async fn whose(
    State(db): State<Db>,
    Query(w): Query<Whose>,
) -> Result<Html<String>, StatusCode> {
    let broken = |_| StatusCode::INTERNAL_SERVER_ERROR;
    let (user, _) = mine().ok_or(StatusCode::FORBIDDEN)?;
    let list = store::read(&db, user).map_err(broken)?.loose;
    let Some(l) = list.iter().find(|l| l.id == w.cita) else {
        return Err(StatusCode::NOT_FOUND);
    };
    let rows = directory::visible(&db).map_err(broken)?;
    let mut all = with_whom(&rows);
    let crowd = all.len() > web::CHOICES;
    let q = search::Query::new(&w.q);
    if !q.is_empty() {
        all.retain(|r| r.found(&q))
    }
    let mut s = format!(
        "{}{}",
        ui::back("/crm/agenda", "Agenda"),
        ui::header(
            "",
            "¿Con quién es?",
            &esc(&format!("{} · {}", name_of(l), told(l))),
            ""
        )
    );
    if crowd || !q.is_empty() {
        s += &ui::finder(
            HERE,
            ("cita", &w.cita),
            "Buscar con quién",
            "Nombre, empresa o teléfono",
            &w.q,
        )
    }
    let (options, rest) = web::people(&all);
    s += &if all.is_empty() {
        format!(
            "<article>{}</article>",
            ui::empty(
                "search",
                "Sin coincidencias",
                "Ningún contacto coincide con la búsqueda. Los archivados no salen aquí.",
                ""
            )
        )
    } else {
        format!(
            "<article>{}</article>",
            form(
                GoogleOp::Adopt,
                &format!(
                    "<input type=hidden name=cita value='{}'><label class=wide>Con quién<select name=id required>{}{options}</select></label>{rest}",
                    esc(&w.cita),
                    if all.len() == 1 {
                        ""
                    } else {
                        "<option value=''>Elige con quién…</option>"
                    }
                ),
                "<button class=primary>Poner en su ficha</button>"
            )
        )
    };
    Ok(Html(web::page(&s)))
}
/// Con quién parece que es: alguien a quien ha invitado o a quien nombra. Nadie, si puede ser más de uno.
fn guess(l: &Loose, rows: &[&Arc<directory::Row>]) -> Option<u64> {
    let one = |hits: Vec<u64>| match hits[..] {
        [id] => Some(id),
        _ => None,
    };
    let invited = |r: &&&Arc<directory::Row>| {
        !r.email.is_empty() && l.people.contains(&r.email.to_ascii_lowercase())
    };
    let title = format!(" {} ", search::fold(&l.title));
    let named = |r: &&&Arc<directory::Row>| {
        let says = |name: &str| {
            let name = search::fold(name);
            name.chars().count() > 3 && title.contains(&format!(" {name} "))
        };
        says(&r.name) || says(&r.company)
    };
    // «Reunión Ortega»: basta el nombre o el apellido, si solo hay una persona que se llame así.
    let partly = |r: &&&Arc<directory::Row>| {
        let name = search::fold(&r.name);
        let long = |w: &&str| w.chars().count() > 3;
        name.split_whitespace()
            .filter(long)
            .any(|w| title.contains(&format!(" {w} ")))
    };
    let first = one(rows.iter().filter(invited).map(|r| r.id).collect());
    first
        .or_else(|| one(rows.iter().filter(named).map(|r| r.id).collect()))
        .or_else(|| one(rows.iter().filter(partly).map(|r| r.id).collect()))
}
/// La vuelta desde Google. No hace nada: devuelve lo que trae como un formulario, para canjearlo con la
/// sesión de quien lo empezó.
pub fn returned(code: &str, state: &str, error: &str) -> Option<Response> {
    state.starts_with("cal_").then(|| {
        integraciones::returned(
            code,
            state,
            error,
            HERE,
            &format!("<input type=hidden name=op value={}>", GoogleOp::Finish),
            "Si Google decía que la aplicación está en pruebas o que tu organización la ha bloqueado, díselo a quien administra el CRM.",
            &integraciones::Trip {
                what: "tu calendario",
                back: calendario::HERE,
            },
        )
    })
}
fn back(news: &str) -> Response {
    let to = if news.is_empty() {
        format!("{}#{NEWS}", calendario::HERE)
    } else {
        format!("{}?aviso={}#{NEWS}", calendario::HERE, web::urlencode(news))
    };
    Redirect::to(&to).into_response()
}
fn log(db: &Database, what: &str) {
    let draft = org::Draft::new(org::Action::Calendar, "Su agenda en Google Calendar");
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        draft.change("", what),
    )
}
pub async fn act(State(db): State<Db>, headers: HeaderMap, Form(f): Form<Ask>) -> Response {
    if team::preview() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some((user, choice)) = mine() else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let picked = Choice {
        all: !f.all.is_empty(),
        bare: !f.bare.is_empty(),
    };
    let me = team::login();
    let said = |f: &Fail| match f.code.as_str() {
        "state" => "La autorización ha caducado. Vuelve a empezar.".to_owned(),
        "scope" => {
            "Google no nos ha dado permiso para el calendario. Déjalo marcado cuando lo pregunte."
                .into()
        }
        "unsupported" => "Ya hay demasiados calendarios conectados.".into(),
        code => trouble(code),
    };
    match f.op {
        GoogleOp::Connect => {
            let Some(session) = auth::cookie(&headers) else {
                return StatusCode::FORBIDDEN.into_response();
            };
            if org::prefer(&db, &me, |u| u.google = Some(picked)).is_err() {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            match ask("cal_start", json!({"user": user, "session": session})).await {
                Ok(v) => match v["url"].as_str().filter(|u| mail::google::trusted(u)) {
                    Some(url) => integraciones::leave_with(
                        "Google",
                        "google",
                        url,
                        &integraciones::Trip {
                            what: "tu calendario",
                            back: calendario::HERE,
                        },
                    ),
                    None => StatusCode::BAD_GATEWAY.into_response(),
                },
                Err(e) => back(&said(&e)),
            }
        }
        GoogleOp::Finish => {
            let Some(session) = auth::cookie(&headers) else {
                return StatusCode::FORBIDDEN.into_response();
            };
            let done = ask(
                "finish",
                json!({"calendar": true, "session": session, "state": f.state, "code": f.code}),
            )
            .await;
            match done {
                Ok(_) => {
                    let _ = store::edit(&db, user, |l| {
                        (l.fails, l.next) = (0, 0);
                        l.fault.clear()
                    });
                    log(&db, "Conectada");
                    sync(&db, user).await;
                    back("Google Calendar conectado")
                }
                Err(e) => back(&said(&e)),
            }
        }
        GoogleOp::Adjust => {
            if choice.is_none() {
                return back("");
            }
            if org::prefer(&db, &me, |u| u.google = Some(picked)).is_err() {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            log(&db, "Ha cambiado lo que se ve");
            sync(&db, user).await;
            back("Guardado")
        }
        GoogleOp::Now => {
            let _ = store::edit(&db, user, |l| {
                (l.next, l.revived) = (0, 0);
                l.fault.clear()
            });
            sync(&db, user).await;
            back("")
        }
        GoogleOp::Leave => {
            let _one = ONE.lock().await;
            let gone = off(&db, user, true).await;
            if org::prefer(&db, &me, |u| u.google = None).is_err() {
                return StatusCode::INTERNAL_SERVER_ERROR.into_response();
            }
            log(&db, "Desconectada");
            back(match gone {
                Ok(true) => "Desconectado, y borrado el calendario del CRM en Google",
                _ => {
                    "Desconectado. No hemos podido borrar el calendario en Google: bórralo tú desde allí"
                }
            })
        }
        GoogleOp::Adopt => match adopt(&db, user, &f.cita, f.id) {
            Ok(()) => Redirect::to("/crm/agenda#de-google").into_response(),
            Err(why) => web::wrong("id", &why).into_response(),
        },
        GoogleOp::Skip => match store::edit(&db, user, |l| l.loose.retain(|x| x.id != f.cita)) {
            Ok(()) => Redirect::to("/crm/agenda").into_response(),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        GoogleOp::Unknown => StatusCode::BAD_REQUEST.into_response(),
    }
}
/// Una vuelta ahora mismo, para no esperar al minuto. Cómo ha ido se ve en la pantalla.
async fn sync(db: &Database, user: u64) {
    let _one = ONE.lock().await;
    let live = org::live();
    let Some(who) = live.grant(&team::login()) else {
        return;
    };
    if let Some(choice) = live.org.user(user).and_then(|u| u.google.clone()) {
        let _ = run(db, user, &who, &choice).await;
    }
}
