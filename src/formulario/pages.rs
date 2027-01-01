//! El formulario que ve quien visita la web y la pantalla en la que la empresa lo pone.
use super::*;
use crate::web::esc;
use axum::extract::{Form as Fields, Path};

pub const HERE: &str = "/crm/ajustes/formulario";
static CSS: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| ui::minify(include_str!("formulario.css")));

// ── Lo que ve quien escribe ──

/// Una hoja suelta, que la web de la empresa puede meter en un marco.
fn sheet(code: StatusCode, title: &str, inner: &str) -> Response {
    let html = format!(
        "<!doctype html><html lang=es><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><meta name=robots content=noindex><title>{}</title><style>{}</style><body><main>{inner}</main></body></html>",
        esc(title),
        CSS.as_str()
    );
    (
        code,
        [
            ("cache-control", "no-store"),
            ("x-content-type-options", "nosniff"),
            ("referrer-policy", "no-referrer"),
            (
                "content-security-policy",
                "default-src 'none'; style-src 'unsafe-inline'; font-src 'self'; form-action 'self'; base-uri 'none'; frame-ancestors *",
            ),
        ],
        Html(html),
    )
        .into_response()
}
fn missing() -> Response {
    sheet(
        StatusCode::NOT_FOUND,
        "Formulario no disponible",
        "<h1>Este formulario ya no está disponible</h1><p>Vuelve a la página desde la que has llegado y busca otra forma de contacto.</p>",
    )
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Seen {
    gracias: String,
}
pub async fn show(
    State(db): State<Db>,
    Path(mark): Path<String>,
    Query(q): Query<Seen>,
) -> Response {
    let Some(form) = open(&db, &mark) else {
        return missing();
    };
    if q.gracias.is_empty() {
        return blank_form(&form, &Sent::default(), "");
    }
    sheet(
        StatusCode::OK,
        "Mensaje enviado",
        &format!(
            "<h1>Gracias, hemos recibido tu mensaje</h1><p>Te contestaremos lo antes posible.</p><p>{}</p>",
            esc(&control::brand())
        ),
    )
}
pub async fn receive(
    State(db): State<Db>,
    Path(mark): Path<String>,
    Fields(sent): Fields<Sent>,
) -> Response {
    let Some(form) = open(&db, &mark) else {
        return missing();
    };
    match take(&db, &form, &sent) {
        Ok(Outcome::Thanks) => Redirect::to(&format!("{}?gracias=1", form.path())).into_response(),
        Ok(Outcome::Wrong(why)) => blank_form(&form, &sent, why),
        // Lo escrito vuelve con él: que no lo tenga que repetir.
        Ok(Outcome::Full) => {
            let mut back = blank_form(&form, &sent, &full());
            *back.status_mut() = StatusCode::TOO_MANY_REQUESTS;
            back
        }
        Err(e) => {
            eprintln!("Formulario de la web: {e}");
            apology(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}
/// Han llegado demasiados mensajes seguidos.
fn full() -> String {
    let mail = control::current().sender;
    let other = if mail.is_empty() {
        String::new()
    } else {
        format!(", o escríbenos a {mail}")
    };
    format!(
        "Tu mensaje no se ha enviado: ahora mismo nos llegan demasiados. Prueba otra vez dentro de una hora{other}."
    )
}
/// No se ha podido guardar: que no crea que ha llegado.
fn apology(code: StatusCode) -> Response {
    let mail = control::current().sender;
    let other = if mail.is_empty() {
        "Prueba otra vez dentro de una hora.".into()
    } else {
        format!(
            "Escríbenos a <a href='mailto:{0}'>{0}</a> o prueba otra vez dentro de una hora.",
            esc(&mail)
        )
    };
    sheet(
        code,
        "Mensaje sin enviar",
        &format!("<h1>Ahora no podemos recoger tu mensaje</h1><p>{other}</p>"),
    )
}
/// El formulario, con lo que ya se había escrito y lo que hay que corregir.
fn blank_form(form: &Form, sent: &Sent, why: &str) -> Response {
    let brand = control::brand();
    let wrong = if why.is_empty() {
        String::new()
    } else {
        format!("<p class=mal role=alert>{}</p>", esc(why))
    };
    let line = |name: &str, label: &str, kind: &str, fill: &str, value: &str, rest: &str| {
        format!(
            "<label>{label}<input name={name} type={kind} autocomplete={fill} value='{}' {rest}></label>",
            esc(value)
        )
    };
    let fields = [
        line(
            "nombre",
            "Nombre",
            "text",
            "name",
            &sent.nombre,
            "maxlength=80 required",
        ),
        line(
            "correo",
            "<span>Correo <small>o teléfono, lo que prefieras</small></span>",
            "email",
            "email",
            &sent.correo,
            "maxlength=200",
        ),
        line(
            "telefono",
            "Teléfono",
            "tel",
            "tel",
            &sent.telefono,
            "maxlength=30",
        ),
        line(
            "empresa",
            "<span>Empresa <small>si quieres</small></span>",
            "text",
            "organization",
            &sent.empresa,
            "maxlength=80",
        ),
    ]
    .concat();
    let accept = if form.policy.is_empty() {
        String::new()
    } else {
        format!(
            "<label class=si><input type=checkbox name=acepto value=1 required{}><span>He leído y acepto la <a href='{}' target=_blank rel='noopener noreferrer'>política de privacidad</a></span></label>",
            if sent.acepto.is_empty() {
                ""
            } else {
                " checked"
            },
            esc(&form.policy)
        )
    };
    let code = if why.is_empty() {
        StatusCode::OK
    } else {
        StatusCode::BAD_REQUEST
    };
    sheet(
        code,
        &format!("Escribe a {brand}"),
        &format!(
            "<h1>Escríbenos</h1><p>{} recibirá tus datos para contestarte.</p>{wrong}<form method=post action='{}'>{fields}<label>Mensaje<textarea name=mensaje maxlength={LONG} required>{}</textarea></label>{TRAP}{accept}<button>Enviar</button></form>",
            esc(&brand),
            form.path(),
            esc(&sent.mensaje)
        ),
    )
}
/// La casilla que solo rellena una máquina.
const TRAP: &str = "<div class=nadie aria-hidden=true><label>No escribas aquí<input name=dejar_vacio tabindex=-1 autocomplete=off></label></div>";

// ── La pantalla de la empresa ──

/// Lo que se pega en la web para que el formulario salga dentro de ella.
fn frame(form: &Form) -> String {
    format!(
        "<iframe src=\"{}\" title=\"Formulario de contacto\" style=\"width:100%;height:720px;border:0\"></iframe>",
        form.address()
    )
}
/// Lo mismo sin marco, para darle el aspecto de la web.
fn markup(form: &Form) -> String {
    let accept = if form.policy.is_empty() {
        String::new()
    } else {
        format!(
            "  <label><input type=\"checkbox\" name=\"acepto\" value=\"1\" required> He leído y acepto la <a href=\"{}\">política de privacidad</a></label>\n",
            esc(&form.policy)
        )
    };
    format!(
        "<form method=\"post\" action=\"{}\" accept-charset=\"utf-8\">\n  <label>Nombre <input name=\"nombre\" maxlength=\"80\" required></label>\n  <label>Correo (o teléfono, lo que prefieras) <input type=\"email\" name=\"correo\" maxlength=\"200\"></label>\n  <label>Teléfono <input type=\"tel\" name=\"telefono\" maxlength=\"30\"></label>\n  <label>Mensaje <textarea name=\"mensaje\" maxlength=\"{LONG}\" required></textarea></label>\n  <input name=\"dejar_vacio\" tabindex=\"-1\" autocomplete=\"off\" aria-hidden=\"true\" style=\"position:absolute;left:-9999px\">\n{accept}  <button>Enviar</button>\n</form>",
        form.address()
    )
}
/// Desde dónde se llega, si no es desde cualquier sitio.
fn reach() -> String {
    let text = if org::local() {
        "Esta instalación es de prueba y solo se abre desde este ordenador: puedes ver cómo queda el formulario, pero quien visite tu web no llegará a él."
    } else if org::private() {
        "A este CRM solo se llega por tu red privada: quien visite tu web no podrá enviar el formulario. Para usarlo, el CRM tiene que estar abierto a internet."
    } else {
        return String::new();
    };
    format!(
        "<div class='note warn'>{}<div><p>{text}</p></div></div>",
        ui::icon("shield-alert")
    )
}
pub async fn page(State(db): State<Db>) -> Result<Html<String>, StatusCode> {
    let form = dashboard::read(&db)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .web;
    let holder = form.holder();
    let people: String = org::assignable()
        .iter()
        .map(|(login, name)| {
            format!(
                "<option value='{}'{}>{}</option>",
                esc(login),
                if *login == holder { " selected" } else { "" },
                esc(name)
            )
        })
        .collect();
    let options = format!(
        "<label>Quién se encarga<select name=owner><option value=''>Sin asignar</option>{people}</select></label><label>Tu política de privacidad<input type=url name=policy maxlength=300 value='{}' placeholder='https://tuempresa.es/privacidad'></label>",
        esc(&form.policy)
    );
    let ask = |op: &str, inside: &str, button: &str| {
        format!(
            "<form method=post action='{HERE}'><input type=hidden name=op value={op}>{inside}{button}</form>"
        )
    };
    let mut body = format!(
        "{}{}{}",
        ui::back("/crm/ajustes/integraciones#web", "Integraciones"),
        ui::header(
            "",
            "Formulario de tu web",
            "Quien te escriba desde tu web entra solo en el CRM.",
            ""
        ),
        reach()
    );
    if form.is_off() {
        body += &format!(
            "<article><h2>Crear el formulario</h2><p>Cada mensaje crea un contacto nuevo con un seguimiento para hoy. Si esa persona ya tiene ficha, se apunta en ella.</p>{}<p>Con la dirección de tu política de privacidad, el formulario pide aceptarla y lo deja apuntado en la ficha.</p></article>",
            ask(
                "crear",
                &options,
                "<button class=primary>Crear el formulario</button>"
            )
        );
        return Ok(Html(web::page(&body)));
    }
    let copy = |title: &str, text: &str| {
        format!(
            "<label class=wide>{title}<textarea readonly rows=4>{}</textarea></label>",
            esc(text)
        )
    };
    body += &format!(
        "<article><h2>Ponerlo en tu web</h2><p>Elige una de las tres formas. Si la web te la lleva otra persona, mándale la que prefiera.</p><label class=wide>Un enlace: ponlo en un botón de «Contacto»<input readonly value='{0}'></label>{1}{2}<div class=links><a class=btn target=_blank rel=noopener href='{0}'>Abrir el formulario</a></div></article>",
        esc(&form.address()),
        copy(
            "Dentro de una página: pega este código donde quieras que salga",
            &frame(&form)
        ),
        copy(
            "Con el aspecto de tu web: pega este otro y dale tu estilo",
            &markup(&form)
        ),
    );
    body += &format!(
        "<article><h2>Quién lo recibe</h2>{}</article>",
        ask("ajustar", &options, "<button>Guardar</button>")
    );
    body += &format!(
        "<article><h2>Cambiarlo o quitarlo</h2><p>Si te llega correo basura, cambia la dirección: la de ahora deja de funcionar y hay que poner la nueva en tu web. Nunca se recogen más de {HOURLY} mensajes por hora.</p><div class=links>{}{}</div></article>",
        ask("cambiar", "", "<button>Cambiar la dirección</button>"),
        ask("quitar", "", "<button class=danger>Quitarlo</button>")
    );
    Ok(Html(web::page(&body)))
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Change {
    op: FormOp,
    owner: String,
    policy: String,
}
pub async fn change(State(db): State<Db>, Fields(f): Fields<Change>) -> Response {
    if f.op == FormOp::Unknown {
        return StatusCode::BAD_REQUEST.into_response();
    }
    match apply(&db, f.op, &f.owner, &f.policy) {
        Ok(()) => Redirect::to(HERE).into_response(),
        Err(why) => web::wrong("policy", &why).into_response(),
    }
}
