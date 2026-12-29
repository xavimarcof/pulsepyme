//! La pantalla donde se pega, o se sube, la aplicación de Google o de Microsoft, con los pasos para
//! registrarla y la dirección de retorno lista para copiar.
use super::*;
use apps::{App, Given, Vendor, current, forget, save};
use axum::extract::{Multipart, Path};

/// Dónde se cuenta todo esto con más detalle.
const GOOGLE_HELP: &str = "https://developers.google.com/workspace/guides/configure-oauth-consent";
const MICROSOFT_HELP: &str =
    "https://learn.microsoft.com/es-es/entra/identity-platform/quickstart-register-app";
/// Un `client_secret.json` no llega a un kilobyte.
const FILE_MAX: usize = 64 * 1024;

fn out(url: &str, text: &str) -> String {
    format!("<a class=und href='{url}' target=_blank rel='noopener noreferrer'>{text}</a>")
}
/// Algo que hay que copiar sin equivocarse. Sin JavaScript se selecciona a mano.
fn copy(label: &str, value: &str) -> String {
    format!(
        "<span class=wcopy><input readonly aria-label='{label}' value='{}'><button type=button class=sm data-copy>Copiar</button></span>",
        esc(value)
    )
}
fn google_steps(back: &str) -> String {
    let console = "https://console.cloud.google.com";
    format!(
        "<ol>\
         <li>{} y ponle un nombre, por ejemplo «CRM». Si ya tienes uno para esto, elígelo arriba.</li>\
         <li>{} pulsando «Habilitar». Si alguien va a conectar su calendario, {} también.</li>\
         <li>{}: nombre de la aplicación, tu correo y a quién va dirigida. Elige <b>Interno</b> si tu empresa usa Google Workspace y solo vas a conectar sus cuentas; si no, <b>Externo</b>.</li>\
         <li>{} y añade estos permisos. Para el correo, dos: {}{} Para el calendario, uno: {}Con él, el CRM solo ve el calendario que crea él mismo.</li>\
         <li>Si has elegido Externo, {} y pulsa «Publicar aplicación». Mientras esté en pruebas, Google corta el acceso a los siete días.</li>\
         <li>{}. Tipo: <b>Aplicación web</b>. En «URI de redireccionamiento autorizados» pega esta dirección, tal cual: {}</li>\
         <li>Al crearlo, descarga el JSON y súbelo en esta página. Google solo enseña el secreto en ese momento.</li>\
         </ol>",
        out(
            &format!("{console}/projectcreate"),
            "Crea un proyecto en Google Cloud"
        ),
        out(
            &format!("{console}/apis/library/gmail.googleapis.com"),
            "Activa la API de Gmail"
        ),
        out(
            &format!("{console}/apis/library/calendar-json.googleapis.com"),
            "activa la de Google Calendar"
        ),
        out(
            &format!("{console}/auth/branding"),
            "Presenta la aplicación"
        ),
        out(
            &format!("{console}/auth/scopes"),
            "Abre el acceso a los datos"
        ),
        copy(
            "Permiso de lectura",
            "https://www.googleapis.com/auth/gmail.readonly"
        ),
        copy(
            "Permiso de envío",
            "https://www.googleapis.com/auth/gmail.send"
        ),
        copy(
            "Permiso del calendario",
            "https://www.googleapis.com/auth/calendar.app.created"
        ),
        out(&format!("{console}/auth/audience"), "abre «Público»"),
        out(&format!("{console}/auth/clients"), "Crea un cliente"),
        copy("Dirección de retorno", back),
    )
}
fn microsoft_steps(back: &str) -> String {
    format!(
        "<ol>\
         <li>Entra en el {} con una cuenta que pueda registrar aplicaciones. Hace falta una cuenta de Azure con suscripción, que puede ser gratuita.</li>\
         <li>Abre «Entra ID», «Registros de aplicaciones» y pulsa «Nuevo registro».</li>\
         <li>Ponle un nombre que se reconozca. En «Tipos de cuenta admitidos» elige «Cualquier inquilino de Entra ID + cuentas personales de Microsoft» y pulsa «Registrar».</li>\
         <li>Abre «Autenticación», añade un URI de redirección de tipo <b>Web</b> y pega esta dirección, tal cual: {}</li>\
         <li>Abre «Permisos de API», «Agregar un permiso», «Microsoft Graph», «Permisos delegados», y marca <code>IMAP.AccessAsUser.All</code>, <code>SMTP.Send</code> y <code>offline_access</code>.</li>\
         <li>Abre «Certificados y secretos», pulsa «Nuevo secreto de cliente» y copia su <b>valor</b>. Solo se enseña una vez y caduca como mucho a los 24 meses: apúntate la fecha.</li>\
         <li>Copia el «Id. de aplicación (cliente)» de la página «Información general».</li>\
         </ol>\
         <p class=mhint>{}En Microsoft 365, además, quien administra la empresa tiene que aprobar la aplicación («Conceder consentimiento del administrador») y activar IMAP y SMTP autenticado en cada buzón.</p>",
        out(
            "https://entra.microsoft.com",
            "centro de administración de Microsoft Entra"
        ),
        copy("Dirección de retorno", back),
        ui::icon("info"),
    )
}
/// Google y Microsoft solo devuelven a una dirección con https, o al propio ordenador.
fn unreachable(back: &str) -> bool {
    !(back.starts_with("https://") || back.starts_with("http://localhost"))
}
fn form(v: Vendor, app: &App) -> String {
    let secret = format!(
        "<label>Secreto<span class=wpass><input type=password name=secreto maxlength=300 autocomplete=off autocapitalize=none spellcheck=false placeholder='{}'><button type=button class=ghost data-reveal aria-label='Mostrar u ocultar el secreto' title='Mostrar u ocultar'>{}</button></span></label>",
        if app.ready {
            "Vacío para conservar el actual"
        } else {
            ""
        },
        ui::icon("eye")
    );
    let id = |label: &str, hint: &str| {
        format!(
            "<label>{label}<input name=id maxlength=200 autocomplete=off autocapitalize=none spellcheck=false value='{}' placeholder='{hint}'></label>",
            esc(&app.id)
        )
    };
    let fields = match v {
        Vendor::Google => format!(
            "<label>Archivo client_secret.json<input type=file name=archivo accept='.json,application/json'></label><p class=mhint>O, si lo prefieres, copia los dos datos:</p>{}{secret}<details><summary>Permiso para modificar el buzón</summary><label class=wide><input type=checkbox name=modificar value=1{}> He añadido también <code>gmail.modify</code> a los permisos de la aplicación</label><p class=mhint>Con él, lo que marques, archives o borres aquí cambia también en Gmail. Después hay que pedirlo cuenta a cuenta. Es un permiso restringido: Google pone más condiciones para concederlo.</p></details>",
            id("Id. de cliente", "….apps.googleusercontent.com"),
            if app.modify { " checked" } else { "" },
        ),
        Vendor::Microsoft => format!(
            "{}{secret}<details><summary>Solo para una organización</summary><label>Id. de directorio (inquilino)<input name=inquilino maxlength=100 autocomplete=off autocapitalize=none spellcheck=false value='{}' placeholder='common'></label><p class=mhint>Déjalo vacío salvo que hayas registrado la aplicación para una sola empresa.</p></details>",
            id(
                "Id. de aplicación (cliente)",
                "00000000-0000-0000-0000-000000000000"
            ),
            if app.tenant == "common" {
                String::new()
            } else {
                esc(&app.tenant)
            }
        ),
    };
    format!(
        "<form method=post action='{}' enctype='multipart/form-data' class=wform autocomplete=off><input type=hidden name=op value=guardar>{fields}<p class=mhint>{}Se guarda cifrado fuera de la base del CRM, y el secreto no se vuelve a enseñar a nadie.</p><div class=wacts><button class=primary data-busy='Guardando…'>Guardar</button></div></form>",
        v.url(),
        ui::icon("lock"),
    )
}
fn drop_form(v: Vendor, app: &App) -> String {
    if !app.ready {
        return String::new();
    }
    let accounts = match app.accounts {
        0 => "No hay ninguna cuenta conectada con ella.".to_owned(),
        1 => "Hay una cuenta que entra con ella: dejará de recibir y de enviar hasta que la conectes de otra forma. Su correo se conserva.".to_owned(),
        n => format!("Hay {n} cuentas que entran con ella: dejarán de recibir y de enviar hasta que las conectes de otra forma. Su correo se conserva."),
    };
    format!(
        "<details class='card wadv'><summary>Quitar la aplicación</summary><form method=post action='{}' enctype='multipart/form-data' class=wform><input type=hidden name=op value=quitar><p class=mhint>{accounts}{days}</p><label class=wide><input type=checkbox name=confirmar value=si required> Quiero quitar la aplicación de {}</label><div class=wacts><button class=danger>Quitar</button></div></form></details>",
        v.url(),
        v.name(),
        days = match v {
            Vendor::Google =>
                " Los calendarios conectados con ella dejan de actualizarse; en el CRM no se pierde nada.",
            Vendor::Microsoft => "",
        },
    )
}
fn screen(v: Vendor, app: &App, notice: &str, bad: bool) -> String {
    let (steps, help, simple) = match v {
        Vendor::Google => (
            google_steps(&app.redirect),
            GOOGLE_HELP,
            "<p class=mnote>Para uno o dos buzones de Gmail hay un camino más corto: <a class=und href='/crm/ajustes/correo/conectar?paso=2&p=gmail'>conectarlos con una contraseña de aplicación</a>, sin registrar nada.</p>",
        ),
        Vendor::Microsoft => (microsoft_steps(&app.redirect), MICROSOFT_HELP, ""),
    };
    let alert = if notice.is_empty() {
        String::new()
    } else {
        format!(
            "<p class='mnote {}' role={}>{}</p>",
            if bad { "warn" } else { "ok" },
            if bad { "alert" } else { "status" },
            esc(notice)
        )
    };
    let far = if unreachable(&app.redirect) {
        format!(
            "<p class='mnote warn'>{} solo devuelve a direcciones con https, y este CRM se abre en {}. Hasta que tenga una dirección con https no se podrá conectar así.</p>",
            v.name(),
            esc(app.redirect.split("/crm/").next().unwrap_or_default())
        )
    } else {
        String::new()
    };
    let next = if app.ready {
        format!(
            "<p class=mhint>Aplicación guardada: <b>{}</b></p><div class=wacts><a class='btn primary' href='/crm/ajustes/correo/conectar?paso=2&p={}'>Conectar una cuenta</a>{}</div>",
            esc(&app.id),
            match v {
                Vendor::Google => "gmail",
                Vendor::Microsoft => "outlook",
            },
            if v == Vendor::Google && ui::allowed(calendario::HERE) {
                format!(
                    "<a class=btn href='{}#google'>Conectar tu calendario</a>",
                    calendario::HERE
                )
            } else {
                String::new()
            }
        )
    } else {
        String::new()
    };
    web::settings_page(&format!(
        "<style>{}{}</style><div class=wiz>{}{alert}{simple}{far}<div class=wcols><article class='card whelp'><h2>{}Cómo registrarla</h2>{steps}<p>{}</p></article><article class=card><div class=wwho>{}<b>Tu aplicación de {}</b></div>{next}{}</article></div>{}</div><script>{SCRIPT}</script>",
        ui::MAIL.as_str(),
        CSS.as_str(),
        ui::header(
            "Ajustes · Integraciones",
            &format!("Entrar con {}", v.name()),
            &format!(
                "{0} pide que cada instalación se presente con una aplicación propia. Se registra una sola vez, a tu nombre, y sirve para todas las cuentas.",
                v.name()
            ),
            &ui::back(PAGE, "Integraciones")
        ),
        ui::icon("circle-help"),
        out(help, &format!("Ayuda oficial de {}", v.name())),
        brand::logo(v.key(), 28),
        v.name(),
        form(v, app),
        drop_form(v, app),
    ))
}
/// El operario no contesta: no hay nada que enseñar ni que guardar.
fn stopped(v: Vendor, why: &str) -> Response {
    Html(web::settings_page(&format!(
        "<style>{}{}</style><div class=wiz>{}<p class='mnote warn' role=alert>{}</p></div>",
        ui::MAIL.as_str(),
        CSS.as_str(),
        ui::header(
            "Ajustes · Integraciones",
            &format!("Entrar con {}", v.name()),
            "",
            &ui::back(PAGE, "Integraciones")
        ),
        esc(why)
    )))
    .into_response()
}
fn vendor(key: &str) -> Result<Vendor, StatusCode> {
    let v = Vendor::parse(key).ok_or(StatusCode::NOT_FOUND)?;
    if mail::connect::may() {
        Ok(v)
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}
pub async fn app(
    Path(key): Path<String>,
    Query(q): Query<std::collections::HashMap<String, String>>,
) -> Result<Response, StatusCode> {
    let v = vendor(&key)?;
    Ok(match current(v).await {
        Ok(app) => {
            let notice = q.get("aviso").map_or("", String::as_str);
            Html(screen(v, &app, notice, false)).into_response()
        }
        Err(f) => stopped(v, f.text()),
    })
}
/// Lo que trae el formulario, y si lo que se pide es quitar la aplicación.
async fn read(mut form: Multipart) -> Option<(Given, bool)> {
    let (mut g, mut drop, mut sure) = (Given::default(), false, false);
    while let Some(field) = form.next_field().await.ok()? {
        let name = field.name().unwrap_or_default().to_owned();
        let bytes = field.bytes().await.ok()?;
        if bytes.len() > FILE_MAX {
            return None;
        }
        let text = String::from_utf8_lossy(&bytes).into_owned();
        match name.as_str() {
            "op" => drop = text == "quitar",
            "confirmar" => sure = text == "si",
            "id" => g.id = text,
            "secreto" => g.secret = text,
            "inquilino" => g.tenant = text,
            "modificar" => g.modify = text == "1",
            "archivo" => g.file = text,
            _ => {}
        }
    }
    (!drop || sure).then_some((g, drop))
}
pub async fn save_app(
    axum::extract::State(db): axum::extract::State<Db>,
    Path(key): Path<String>,
    form: Multipart,
) -> Result<Response, StatusCode> {
    let v = vendor(&key)?;
    let (given, drop) = read(form).await.ok_or(StatusCode::BAD_REQUEST)?;
    let done = if drop {
        forget(&db, v)
            .await
            .map(|()| format!("Aplicación de {} retirada", v.name()))
    } else {
        save(&db, v, given).await
    };
    Ok(match done {
        Ok(text) => Redirect::to(&format!("{}?aviso={}", v.url(), enc(&text))).into_response(),
        // Se vuelve a enseñar lo guardado; el secreto que se acaba de escribir no se repite.
        Err(why) => match current(v).await {
            Ok(app) => Html(screen(v, &app, &why, true)).into_response(),
            Err(f) => stopped(v, f.text()),
        },
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    fn app() -> App {
        App {
            redirect: "https://crm.example/crm/ajustes/correo/google/retorno".into(),
            ..Default::default()
        }
    }
    #[test]
    fn la_direccion_de_retorno_esta_lista_para_copiar() {
        for v in [Vendor::Google, Vendor::Microsoft] {
            let h = screen(v, &app(), "", false);
            assert!(h.contains(&format!("value='{}'", app().redirect)), "{v:?}");
            assert!(!h.contains("solo devuelve a direcciones con https"));
        }
        let near = App {
            redirect: "http://localhost:8787/crm/x".into(),
            ..Default::default()
        };
        assert!(!screen(Vendor::Google, &near, "", false).contains("solo devuelve"));
        let lan = App {
            redirect: "http://192.0.2.7:8787/crm/x".into(),
            ..Default::default()
        };
        assert!(screen(Vendor::Google, &lan, "", false).contains("solo devuelve"));
    }
    #[test]
    fn quitarla_avisa_de_lo_que_deja_sin_correo() {
        let mut a = app();
        assert!(drop_form(Vendor::Google, &a).is_empty());
        (a.ready, a.accounts) = (true, 2);
        assert!(drop_form(Vendor::Google, &a).contains("Hay 2 cuentas"));
    }
}
