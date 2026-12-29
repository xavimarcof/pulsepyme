//! La página que lo pregunta: qué se va, qué se queda y la palabra que hay que escribir.
use super::*;
use axum::Extension;
use import::wizard::plural;
use web::esc;

/// Lo que hay que escribir para borrarlo.
const WORD: &str = "BORRAR";

/// El enlace de la ficha, para quien puede.
pub fn link(c: &Contact) -> String {
    if !may() {
        return String::new();
    }
    format!(
        "<p><a class='btn ghost' href='/crm/f/{}/borrar'>{}Borrar este contacto</a></p>",
        c.id,
        ui::icon("trash-2")
    )
}
fn goodbye(c: &Contact, t: &Tally) -> String {
    let mut list: Vec<String> = vec!["La ficha, con sus notas y su actividad".into()];
    for (n, one, many) in [
        (t.quotes, "presupuesto", "presupuestos"),
        (t.contracts, "contrato", "contratos"),
        (t.tasks, "seguimiento", "seguimientos"),
        (t.projects, "proyecto", "proyectos"),
        (t.mails, "correo", "correos"),
        (t.chats, "mensaje de WhatsApp", "mensajes de WhatsApp"),
    ] {
        if n > 0 {
            list.push(plural(n, one, many))
        }
    }
    let gone: String = list.iter().map(|x| format!("<li>{x}</li>")).collect();
    let kept = if t.invoices > 0 {
        format!(
            "<article><h2>Lo que se queda</h2><p><b>{}</b>, con sus conceptos, sus cobros y los datos fiscales de quien la recibió. La ley obliga a guardar las facturas unos años: tu gestoría te dirá cuántos.</p></article>",
            plural(t.invoices, "factura", "facturas")
        )
    } else {
        String::new()
    };
    let mails = if t.mails > 0 {
        "<li><b>El correo se borra de este CRM, también de los buzones personales, pero no de tu buzón</b> (Gmail, Outlook…). Si además tiene que desaparecer de ahí, bórralo allí. El CRM no lo volverá a traer. Los que se mandaron a varias personas se quedan.</li>"
    } else {
        ""
    };
    format!(
        "{}{}<article><h2>Lo que se borra</h2><ul>{gone}</ul></article>{kept}<article><h2>Antes de seguir</h2><ul>{mails}<li><b>Las copias de seguridad ya hechas lo conservan</b> hasta que caducan: 30 días, si no lo has cambiado. Las tres últimas se guardan siempre. Si restauras una de esas, el contacto vuelve.</li><li>El registro de actividad del equipo no se puede cambiar: si alguien vinculó un correo suyo a mano, ahí sigue escrita su dirección.</li><li>Si pidió que no le escribierais más, su dirección se queda en esa lista, para respetarlo.</li></ul><p>Si solo has dejado de trabajar con esta persona, mejor archívala: se quita de en medio y puedes recuperarla.</p><form method=post action='/crm/f/{}/borrar'><label class=wide>Para borrarlo, escribe {WORD}<input name=confirmar required maxlength=20 autocomplete=off autocapitalize=characters spellcheck=false></label><div class='wide acts'><button class=danger data-busy='Borrando…'>Borrar para siempre</button><a class=btn href='/crm/f/{}'>Cancelar</a></div></form></article>",
        ui::back(&format!("/crm/f/{}", c.id), "Volver a la ficha"),
        ui::header(
            "Contactos",
            &format!("Borrar a {}", esc(&c.name)),
            "No se puede deshacer.",
            ""
        ),
        c.id,
        c.id,
    )
}
pub async fn page(State(db): State<Db>, Path(id): Path<u64>) -> Result<Html<String>, StatusCode> {
    if !may() {
        return Err(StatusCode::FORBIDDEN);
    }
    let c = web::find(&db, id)?;
    let t = tally(&db, &c).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Html(web::page(&goodbye(&c, &t))))
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Ask {
    confirmar: String,
}
pub async fn act(
    State(db): State<Db>,
    Extension(hub): Extension<Arc<bots::Hub>>,
    Path(id): Path<u64>,
    Form(f): Form<Ask>,
) -> Response {
    if !may() {
        return StatusCode::FORBIDDEN.into_response();
    }
    if !f.confirmar.trim().eq_ignore_ascii_case(WORD) {
        return web::wrong("confirmar", &format!("Escribe {WORD} para borrarlo")).into_response();
    }
    match erase(&db, &hub, id).await {
        Ok(()) => Redirect::to("/crm/contactos?borrado=1").into_response(),
        Err(Halt::Missing) => StatusCode::NOT_FOUND.into_response(),
        Err(Halt::Wait(why)) => web::wrong("", why).into_response(),
        Err(Halt::Broken) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}
