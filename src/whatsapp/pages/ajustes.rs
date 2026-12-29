//! La pantalla en la que se conecta el número de la empresa, con los pasos que hay que dar en Meta.
use super::*;
use setup::{Asked as Given, SetupOp};

pub const HERE: &str = "/crm/ajustes/whatsapp";

fn form(op: SetupOp, inside: &str) -> String {
    format!(
        "<form method=post action='{HERE}'><input type=hidden name=op value={op}>{inside}</form>"
    )
}
fn fields(k: &Keys) -> String {
    let set = !k.phone.is_empty();
    let secret = |name: &str, label: &str, help: &str| {
        let hint = if set {
            "Guardada. Escribe otra solo para cambiarla"
        } else {
            ""
        };
        format!(
            "<label class=wide>{label}<input name={name} type=password autocomplete=off maxlength=2000 placeholder='{hint}'{}><small>{help}</small></label>",
            if set { "" } else { " required" }
        )
    };
    format!(
        "<label>Identificador del número de teléfono<input name=phone required inputmode=numeric maxlength=25 value='{}'><small>En Meta, «Phone number ID». No es el teléfono.</small></label><label>Identificador de la cuenta de WhatsApp<input name=waba required inputmode=numeric maxlength=25 value='{}'><small>En Meta, «WhatsApp Business Account ID».</small></label>{}{}",
        esc(&k.phone),
        esc(&k.waba),
        secret(
            "token",
            "Clave de acceso",
            "La del usuario del sistema («access token»), sin caducidad."
        ),
        secret(
            "secret",
            "Clave secreta de la aplicación",
            "En Meta, «App secret», en la configuración básica de la aplicación."
        ),
    )
}
const STEPS: &str = "<ol class=steps>\
<li><b>Un número que no esté en la aplicación de WhatsApp.</b> El que ya se usa en el móvil no vale mientras siga allí: usa uno nuevo o bórralo antes de la aplicación. Sirve un fijo, si puede recibir la llamada con el código.</li>\
<li><b>Crea una aplicación en Meta.</b> Entra en <a href='https://developers.facebook.com/apps' rel='noreferrer noopener' target=_blank>developers.facebook.com</a>, pulsa en crear una y elige el uso de WhatsApp. Te pedirá la cuenta de empresa de Meta; si no la tienes, se crea ahí mismo.</li>\
<li><b>Añade el número.</b> En el apartado de WhatsApp de la aplicación, en la configuración de la API, añade el número y verifícalo con el código. En esa misma pantalla están los dos identificadores que se piden abajo.</li>\
<li><b>Saca la clave de acceso.</b> En la <a href='https://business.facebook.com/settings/system-users' rel='noreferrer noopener' target=_blank>configuración de la empresa</a>, en usuarios del sistema, crea uno, dale control total de la aplicación y de la cuenta de WhatsApp, y genera su clave sin caducidad con los permisos <code>whatsapp_business_messaging</code> y <code>whatsapp_business_management</code>. La que enseña la pantalla de pruebas caduca enseguida.</li>\
<li><b>Pon una forma de pago</b> en la cuenta de WhatsApp de Meta. Los mensajes los cobra Meta, no este programa.</li>\
</ol>";

pub async fn page(State(db): State<Db>) -> Html<String> {
    let k = keys();
    let set = !k.phone.is_empty();
    let mut body = format!(
        "{}{}",
        ui::back("/crm/ajustes/integraciones#whatsapp", "Integraciones"),
        ui::header(
            "",
            "WhatsApp de la empresa",
            "Los clientes escriben a vuestro número y se les contesta desde el CRM, con la conexión oficial de Meta.",
            ""
        )
    );
    if set {
        body += &status(&db);
        body += &address(&db);
        body += &models(&db);
        body += &format!(
            "<article><h2>Cambiar la conexión</h2><details><summary>Cambiar los datos</summary>{}</details><details><summary>Desconectar</summary><p>Deja de llegar y de salir nada, y se borran las claves. Lo hablado se queda en el CRM.</p>{}</details></article>",
            form(
                SetupOp::Save,
                &(fields(&k) + "<button class=primary>Guardar</button>")
            ),
            form(SetupOp::Remove, "<button class=danger>Desconectar</button>")
        );
    } else {
        body += &format!("<article><h2>Antes, en Meta</h2>{STEPS}</article>");
        if !setup::hook().reachable {
            body += &far()
        }
        body += &format!(
            "<article><h2>Conectar el número</h2>{}</article>",
            form(
                SetupOp::Save,
                &(fields(&k) + "<button class=primary>Conectar</button>")
            )
        );
        body += "<article><h2>Qué hay que saber</h2><ul><li>Solo se puede escribir a quien ha dado permiso para recibir vuestros mensajes.</li><li>Durante las 24 horas que siguen a cada mensaje del cliente se le contesta lo que se quiera. Después hay que empezar con una plantilla aprobada por Meta.</li><li>Meta cobra las plantillas y, a partir de cierto número al mes, también las respuestas. Los precios están en su web.</li><li>Los mensajes pasan por Meta y se guardan también aquí. Dilo en vuestra política de privacidad.</li></ul></article>";
    }
    Html(web::settings_page(&body))
}
fn far() -> String {
    "<p role=status><span>Este CRM no se abre desde internet, y Meta tiene que poder llamar a su dirección. Sin eso se puede escribir, y no llega nada de lo que contesten. <a href='/crm/ayuda/pasar-de-la-prueba-a-internet'>Cómo abrirlo a internet</a></span></p>".into()
}
fn status(db: &Database) -> String {
    let now = setup::standing(db);
    let mut s = format!("<article><h2>{}</h2>", esc(&setup::state_line()));
    s += &match setup::fault(db) {
        Some(f) => format!(
            "<p>{}</p><p>{}. Pasó el {}.</p>",
            ui::badge("warn", "No funciona bien"),
            esc(f.why.trim_end_matches('.')),
            dates::said(f.at)
        ),
        None => format!("<p>{}</p>", ui::badge("ok", "Conectado")),
    };
    s += &match now.quality.as_str() {
        "GREEN" => "<p>Meta considera buena la calidad de vuestros mensajes.</p>",
        "YELLOW" => "<p>Hay quien se ha quejado de vuestros mensajes. Si sigue pasando, Meta limitará cuántos podéis mandar.</p>",
        "RED" => "<p><b>Mucha gente se queja de vuestros mensajes o os bloquea.</b> Meta puede parar el número.</p>",
        _ => "",
    }
    .to_owned();
    if !now.status.is_empty() && now.status != "CONNECTED" {
        s += &format!(
            "<h3>Falta activar el número</h3><p>Meta dice que está «{}». Elige un PIN de 6 cifras y guárdalo: es el de la verificación en dos pasos, y Meta lo pedirá si se vuelve a activar. Si el número ya tenía uno, escribe ese.</p>{}",
            esc(&now.status),
            form(
                SetupOp::Register,
                "<label>PIN<input name=pin required inputmode=numeric autocomplete=off pattern='[0-9]{6}' maxlength=6></label><button>Activar el número</button>"
            )
        )
    }
    s + &form(SetupOp::Check, "<button>Comprobar ahora</button>") + "</article>"
}
/// Lo que hay que copiar en Meta para que lleguen los mensajes.
fn address(db: &Database) -> String {
    let h = setup::hook();
    let heard = setup::heard(db);
    let mut s = String::from("<article id=recibir><h2>Recibir mensajes</h2>");
    s += &match heard {
        0 => format!(
            "<p>{}</p>",
            ui::badge("warn", "Meta todavía no ha mandado nada")
        ),
        at => format!(
            "<p>{}</p>",
            ui::badge("ok", &format!("Lo último llegó el {}", dates::said(at)))
        ),
    };
    if !h.reachable {
        s += &far()
    }
    if inbox::forged() > heard {
        s += "<p role=status>Ha llegado algo sin la firma buena. Si es Meta, la clave secreta de la aplicación no es la de esa aplicación: vuelve a copiarla.</p>"
    }
    if !setup::standing(db).linked {
        s += "<p role=status>Meta no ha dejado apuntar la aplicación a la cuenta de WhatsApp, y puede que no mande los mensajes. Comprueba que el usuario del sistema tenga control total de las dos, y pulsa en «Comprobar ahora».</p>"
    }
    let inside = format!(
        "<p>En Meta, dentro de vuestra aplicación, abre la configuración de WhatsApp, pulsa en editar los webhooks y copia estos dos datos. Después, en la lista de campos, activa <code>messages</code>, y pon la aplicación en modo activo.</p><label class=wide>Dirección («Callback URL»)<input readonly value='{}'></label><label class=wide>Clave para comprobarla («Verify token»)<input readonly value='{}'></label>",
        esc(&h.url),
        esc(&h.verify)
    );
    s += &if heard == 0 {
        inside
    } else {
        format!("<details><summary>Datos para Meta</summary>{inside}</details>")
    };
    s + "</article>"
}
fn models(db: &Database) -> String {
    let shelf = templates::shelf(db);
    let mut s = String::from(
        "<article id=plantillas><h2>Plantillas</h2><p>Los mensajes con los que se puede empezar una conversación. Se escriben en el <a href='https://business.facebook.com/wa/manage/message-templates/' rel='noreferrer noopener' target=_blank>administrador de WhatsApp</a> y, cuando Meta los aprueba, salen aquí en menos de una hora.</p>",
    );
    if !shelf.fault.is_empty() {
        s += &format!(
            "<p role=status>{}.</p>",
            esc(shelf.fault.trim_end_matches('.'))
        )
    }
    if shelf.list.is_empty() {
        s += "<p>No hay ninguna aprobada.</p>"
    }
    for t in &shelf.list {
        let kind = match (t.odd, t.promo) {
            (true, _) => ui::badge("warn", "No se puede usar desde aquí"),
            (_, true) => ui::badge("", "Publicidad"),
            _ => String::new(),
        };
        s += &format!(
            "<div class=row><div><b>{}</b><small>{} · {}</small></div>{kind}</div>",
            esc(&t.name.replace('_', " ")),
            esc(&t.lang),
            esc(&t.whole().replace('\n', " "))
        )
    }
    if shelf.list.iter().any(|t| t.odd) {
        s += "<p class=fine>Las que llevan una foto o un documento en la cabecera, o un botón con un dato que cambia, se mandan desde Meta.</p>"
    }
    s + "</article>"
}
pub async fn change(State(db): State<Db>, Form(f): Form<Given>) -> Result<Redirect, Halt> {
    match f.op {
        SetupOp::Save => setup::connect(&db, f).await?,
        SetupOp::Register => setup::register(&db, &f.pin).await?,
        SetupOp::Check => setup::check(&db).await?,
        SetupOp::Remove => setup::disconnect(&db).await?,
        SetupOp::Unknown => return no("", "Esa operación no existe"),
    }
    Ok(Redirect::to(HERE))
}
