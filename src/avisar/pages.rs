//! La pantalla en la que se dice a qué programas se avisa y de qué.
use super::*;
use crate::web::esc;

pub const HERE: &str = "/crm/ajustes/avisar";

fn ticks(on: &BTreeSet<String>) -> String {
    let rows: String = Kind::ALL
        .iter()
        .map(|k| {
            format!(
                "<label class=wide><input type=checkbox name={} value=1{}> {}</label>",
                k.text(),
                if on.contains(k.text()) {
                    " checked"
                } else {
                    ""
                },
                k.label()
            )
        })
        .collect();
    format!("<fieldset class=wide><legend>De qué se le avisa</legend>{rows}</fieldset>")
}
fn fields(t: &Target) -> String {
    format!(
        "<label>Nombre<input name=name required maxlength=60 value='{}' placeholder='n8n'></label><label class=wide>Su dirección (webhook)<input name=url required maxlength=600 inputmode=url value='{}' placeholder='https://…'></label>{}",
        esc(&t.name),
        esc(&t.url),
        ticks(&t.kinds)
    )
}
fn form(op: HookOp, id: u64, inside: &str, button: &str) -> String {
    format!(
        "<form method=post action='{HERE}'><input type=hidden name=op value={op}><input type=hidden name=id value={id}>{inside}{button}</form>"
    )
}
fn state(url: &str, last: Option<&Last>, waiting: usize) -> String {
    let (tone, text) = match last {
        None => ("", "Sin avisos todavía".into()),
        Some(l) => {
            let when = chrono::DateTime::from_timestamp(l.at, 0)
                .map_or_else(String::new, |t| ui::moment(&t.to_rfc3339()));
            (
                if good(l.code) { "ok" } else { "warn" },
                format!("{} · {when}", told(l.code)),
            )
        }
    };
    let failing = last.is_some_and(|l| l.fails > 0);
    let again = last.filter(|l| l.fails > 0 && l.next > org::now());
    let again = again.and_then(|l| local(l.next)).map_or_else(
        || "Se vuelve a intentar enseguida".into(),
        |t| format!("Próximo intento, a las {}", t.format("%H:%M")),
    );
    let queue = match waiting {
        0 => "<p class=fine>Lo que pasa en el CRM tarda hasta un minuto en salir.</p>".into(),
        1 if !failing => "<p>Hay 1 aviso en camino. Sale en menos de un minuto.</p>".into(),
        n if !failing => {
            format!("<p>Hay {n} avisos en camino. Salen en los próximos minutos.</p>")
        }
        1 => format!("<p>Hay 1 aviso esperando. {again}, y así durante tres días.</p>"),
        n => format!("<p>Hay {n} avisos esperando. {again}, y así durante tres días.</p>"),
    };
    let hint = match last {
        Some(l) if l.code == salida::UNREACHED && url.starts_with("http://") => {
            "<p>Con http:// solo se llega a un programa de vuestra red. Si está en internet, su dirección tiene que empezar por https://.</p>"
        }
        _ => "",
    };
    let what = last
        .filter(|l| !l.kind.is_empty())
        .map_or_else(String::new, |l| {
            format!(
                " Lo último: {}.",
                Kind::parse(&l.kind).label().to_lowercase()
            )
        });
    format!("<p>{}{what}</p>{hint}{queue}", ui::badge(tone, &text))
}
pub async fn page(State(db): State<Db>) -> Result<Html<String>, StatusCode> {
    let broken = |_| StatusCode::INTERNAL_SERVER_ERROR;
    let targets = dashboard::read(&db).map_err(broken)?.targets;
    let (queue, last) = (
        store::queue(&db).map_err(broken)?,
        store::last(&db).map_err(broken)?,
    );
    let coming = if targets.is_empty() {
        vec![]
    } else {
        coming(&db).map_err(broken)?
    };
    let mut body = format!(
        "{}{}",
        ui::back(
            "/crm/ajustes/integraciones#automatizaciones",
            "Integraciones"
        ),
        ui::header(
            "",
            "Avisar a otros programas",
            "Cuando pase algo en el CRM, que lo sepan n8n, Make, Zapier o el programa que quieras.",
            ""
        )
    );
    for t in &targets {
        let waiting = queue.iter().filter(|i| i.target == t.id).count()
            + coming.iter().filter(|n| t.kinds.contains(n.kind)).count();
        body += &format!(
            "<article id=p{0}><h2>{1}</h2>{2}{3}<details><summary>Comprobar que el aviso es nuestro</summary><p>Cada aviso lleva en la cabecera <code>x-pulsepyme-firma</code> su HMAC-SHA256 con esta clave. No hace falta usarla para que funcione.</p><label class=wide>Clave<input readonly value='{4}'></label></details><div class=links>{5}{6}</div></article>",
            t.id,
            esc(&t.name),
            state(&t.url, last.get(&t.id), waiting),
            form(HookOp::Edit, t.id, &fields(t), "<button>Guardar</button>"),
            esc(&t.secret),
            form(HookOp::Test, t.id, "", "<button>Mandar una prueba</button>"),
            form(
                HookOp::Remove,
                t.id,
                "",
                "<button class=danger>Quitar</button>"
            ),
        );
    }
    if targets.len() < MOST {
        let blank = Target {
            kinds: Kind::ALL.iter().map(|k| k.text().to_owned()).collect(),
            ..Default::default()
        };
        body += &format!(
            "<article><h2>{}</h2><p>En el otro programa, empieza un flujo con un webhook y copia aquí la dirección que te da: en n8n es el nodo «Webhook», con el método POST; en Make, «Custom webhook»; en Zapier, «Catch Hook».</p>{}<p>Cada aviso lleva el nombre, el correo y el teléfono del contacto, y el importe si es un presupuesto o una factura. Ese programa los guardará según sus propias condiciones.</p></article>",
            if targets.is_empty() {
                "Avisar a un programa"
            } else {
                "Avisar a otro más"
            },
            form(
                HookOp::Create,
                0,
                &fields(&blank),
                "<button class=primary>Empezar a avisar</button>"
            )
        );
    }
    Ok(Html(web::page(&body)))
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Change {
    op: HookOp,
    id: u64,
    name: String,
    url: String,
    /// Las casillas, por el nombre de cada aviso.
    #[serde(flatten)]
    rest: BTreeMap<String, String>,
}
pub async fn change(State(db): State<Db>, Form(f): Form<Change>) -> Response {
    let id = f.id;
    let draft = Draft {
        name: f.name,
        url: f.url,
        kinds: f
            .rest
            .into_keys()
            .filter(|k| Kind::parse(k) != Kind::Unknown)
            .collect(),
    };
    let done = match f.op {
        HookOp::Create => put(&db, None, draft),
        HookOp::Edit => put(&db, Some(id), draft),
        HookOp::Test => test(&db, id).await.map_err(|e| ("", e)),
        HookOp::Remove => remove(&db, id).map_err(|e| ("", e)),
        HookOp::Unknown => return StatusCode::BAD_REQUEST.into_response(),
    };
    match done {
        Ok(()) if matches!(f.op, HookOp::Edit | HookOp::Test) => {
            Redirect::to(&format!("{HERE}#p{id}")).into_response()
        }
        Ok(()) => Redirect::to(HERE).into_response(),
        Err((field, why)) => web::wrong(field, &why).into_response(),
    }
}
