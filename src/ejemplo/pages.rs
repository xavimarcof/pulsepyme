//! Cargar y borrar los datos de ejemplo, y el aviso de que son inventados mientras estén.
use super::*;
use import::wizard::plural;
use web::esc;

const HERE: &str = "/crm/datos/ejemplo";

/// El aviso que acompaña a todas las páginas mientras haya datos inventados.
pub fn bar() -> String {
    if !loaded() {
        return String::new();
    }
    let way = if may() {
        format!(" <a href='{HERE}'>Borrarlos</a>")
    } else {
        String::new()
    };
    format!(
        "<p>{}Hay datos de ejemplo, inventados para probar.{way}</p>",
        ui::icon("circle-help")
    )
}
/// Su sitio en «Importar y exportar».
pub fn tile() -> String {
    if !may() {
        return String::new();
    }
    let (title, hint) = if loaded() {
        (
            "Borrar los datos de ejemplo",
            "Quita de una vez los contactos, presupuestos y facturas inventados",
        )
    } else {
        (
            "Cargar datos de ejemplo",
            "Una empresa inventada, para probar el CRM con algo dentro",
        )
    };
    format!(
        "<h2>Datos de ejemplo</h2><div class=tiles><a href='{HERE}'>{}<b>{title}</b><small>{hint}</small></a></div>",
        ui::icon("sticky-note")
    )
}
fn form(what: &str, inner: &str) -> String {
    format!(
        "<form method=post action='{HERE}'><input type=hidden name=que value={what}>{inner}</form>"
    )
}
pub async fn page(State(db): State<Db>) -> Result<Html<String>, StatusCode> {
    if !may() {
        return Err(StatusCode::FORBIDDEN);
    }
    let body = if loaded() {
        let plan = plan(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        goodbye(&plan)
    } else {
        format!(
            "{}<article><p>Se añaden doce contactos en distintas fases, un catálogo de servicios, presupuestos, seguimientos, tres proyectos y dos facturas de una empresa de reformas que no existe. Las direcciones de correo son falsas: no se le puede escribir a nadie por error.</p><p>Lo que ya tengas en el CRM se queda como está, y los ejemplos se borran de una vez cuando quieras.</p>{}</article>",
            ui::header(
                "Importar y exportar",
                "Cargar datos de ejemplo",
                "Una empresa inventada para ver cómo queda todo antes de meter lo tuyo.",
                ""
            ),
            form(
                "cargar",
                "<button class=primary>Cargar los datos de ejemplo</button>"
            )
        )
    };
    Ok(Html(web::page(&format!(
        "{}{body}",
        ui::back("/crm/datos", "Importar y exportar")
    ))))
}
fn names(list: &BTreeMap<u64, String>) -> String {
    let mut names: Vec<String> = list.values().take(6).map(|n| esc(n)).collect();
    if list.len() > 6 {
        names.push(format!("y {} más", list.len() - 6))
    }
    names.join(", ")
}
fn goodbye(p: &Plan) -> String {
    let what = [
        plural(p.cards, "contacto", "contactos"),
        plural(
            p.products,
            "servicio del catálogo",
            "servicios del catálogo",
        ),
        plural(p.projects, "proyecto", "proyectos"),
        plural(p.invoices, "factura", "facturas"),
    ];
    let mine = if p.touched.is_empty() && p.edited.is_empty() {
        String::new()
    } else {
        let mut said = vec![];
        if !p.touched.is_empty() {
            said.push(format!("en estos contactos: <b>{}</b>", names(&p.touched)))
        }
        if !p.edited.is_empty() {
            said.push(format!("en estos servicios: <b>{}</b>", names(&p.edited)))
        }
        format!(
            "<fieldset class='wide modo'><legend>Has cambiado o añadido algo {}</legend><label><input type=radio name=tocadas value=quedan checked> <span><b>Quedármelos</b><small>Se quedan con lo que has hecho en ellos, y dejan de ser de ejemplo.</small></span></label><label><input type=radio name=tocadas value=fuera> <span><b>Borrarlos también</b><small>Se borran con todo lo que les hayas añadido.</small></span></label></fieldset>",
            said.join(" y ")
        )
    };
    format!(
        "{}<article><p>Se borran {}, con sus presupuestos y seguimientos. No se puede deshacer, pero puedes volver a cargarlos.</p><p>Lo que has creado tú se queda.</p>{}</article>",
        ui::header(
            "Importar y exportar",
            "Borrar los datos de ejemplo",
            "Lo inventado se va de una vez y te quedas con lo tuyo.",
            ""
        ),
        what.join(", "),
        form(
            "borrar",
            &format!("{mine}<button class=danger>Borrar los datos de ejemplo</button>")
        )
    )
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Ask {
    que: String,
    tocadas: String,
}
pub async fn act(State(db): State<Db>, Form(f): Form<Ask>) -> Response {
    if !may() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let done = match f.que.as_str() {
        "cargar" => load(&db),
        "borrar" => remove(&db, f.tocadas == "fuera"),
        _ => return StatusCode::BAD_REQUEST.into_response(),
    };
    match done {
        Ok(()) if f.que == "cargar" => Redirect::to("/crm/contactos").into_response(),
        Ok(()) => Redirect::to("/crm").into_response(),
        Err(why) => web::wrong("", &why).into_response(),
    }
}
