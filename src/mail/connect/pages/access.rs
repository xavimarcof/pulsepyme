//! Pasos 1 a 3 del asistente: proveedor, dirección y acceso al buzón.
use super::*;

pub(super) fn providers() -> Html<String> {
    let mut cards = String::new();
    for p in catalog::MAIL.iter().filter(|p| p.tarjeta) {
        cards += &format!(
            "<a class=pcard href='{URL}?paso=2&p={}'>{}<b>{}</b><small>{}</small></a>",
            p.clave,
            brand::logo(&p.logo, 40),
            esc(&p.nombre),
            way(p)
        );
    }
    cards += &format!(
        "<a class=pcard href='{URL}?paso=2&p=otro'>{}<b>Otro proveedor</b><small>Con los datos de tu servidor de correo</small></a>",
        brand::logo("imap", 40)
    );
    let missing = if ready() {
        String::new()
    } else {
        format!(
            "<p class='mnote warn'>{}El servicio que atiende los buzones no está en marcha: ahora mismo no se puede conectar ninguno. Pide a quien lleva el servidor que reinicie el CRM.</p>",
            ui::icon("circle-alert")
        )
    };
    wizard(
        1,
        "Elige tu proveedor de correo",
        "El que gestiona tu buzón. Si no lo sabes, elige «Otro proveedor»: lo buscamos a partir de tu dirección.",
        "",
        &format!("{missing}<div class=pgrid>{cards}</div>"),
    )
}
fn way(p: &Provider) -> &'static str {
    if p.uses("oauth") {
        "Con tu cuenta de Microsoft"
    } else if p.uses("app") {
        "Con una contraseña de aplicación"
    } else {
        "Con la contraseña del buzón"
    }
}
pub(super) fn address(p: &str, email: &str, notice: &str) -> Html<String> {
    let known = catalog::mail(p);
    let name = known.map_or("tu proveedor", |p| p.nombre.as_str());
    wizard(
        2,
        "¿Qué dirección quieres conectar?",
        "Escríbela completa. Con ella preparamos la configuración.",
        notice,
        &format!(
            "<article class=card>{FORM}<input type=hidden name=op value={}><input type=hidden name=p value='{}'><div class=wwho>{}<b>{}</b></div><label>Dirección de correo<input type=email name=email required maxlength=254 autocomplete=email inputmode=email autocapitalize=none spellcheck=false value='{}' placeholder='nombre@tuempresa.es'></label><div class=wacts><a class=btn href='{URL}'>Atrás</a><button class=primary>Continuar</button></div></form></article>",
            WizardOp::Address,
            esc(p),
            brand::logo(known.map_or("imap", |p| p.logo.as_str()), 28),
            esc(if p == "otro" { "Otro proveedor" } else { name }),
            esc(email)
        ),
    )
}
/// Lo que hay que hacer en el proveedor. `app`: para entrar con una contraseña de aplicación.
fn help(p: &Provider, app: bool) -> String {
    let guide = if app && !p.ayuda_app.pasos.is_empty() {
        &p.ayuda_app
    } else {
        &p.ayuda
    };
    let steps: String = guide
        .pasos
        .iter()
        .map(|s| format!("<li>{}</li>", esc(s)))
        .collect();
    let notes: String = p
        .avisos
        .iter()
        .map(|s| format!("<p class=mhint>{}{}</p>", ui::icon("info"), esc(s)))
        .collect();
    if steps.is_empty() && notes.is_empty() {
        return String::new();
    }
    format!(
        "<article class='card whelp'><h2>{}{}</h2>{}{notes}{}</article>",
        ui::icon("circle-help"),
        esc(if guide.titulo.is_empty() {
            "Antes de continuar"
        } else {
            &guide.titulo
        }),
        if steps.is_empty() {
            String::new()
        } else {
            format!("<ol>{steps}</ol>")
        },
        if guide.url.starts_with("https://") {
            format!(
                "<p><a class=und href='{}' target=_blank rel='noopener noreferrer'>{} {}</a></p>",
                esc(&guide.url),
                if std::ptr::eq(guide, &p.ayuda_app) {
                    "Abrir las contraseñas de aplicaciones de"
                } else {
                    "Ayuda oficial de"
                },
                esc(&p.nombre)
            )
        } else {
            String::new()
        }
    )
}
/// Paso 3 para proveedores con contraseña (del buzón o de aplicación).
pub(super) fn password_form(x: &Access, notice: &str) -> Html<String> {
    let p = catalog::mail(&x.p);
    let app = p.is_some_and(|p| p.uses("app") && !p.uses("clave"));
    let label = if app {
        "Contraseña de aplicación"
    } else {
        "Contraseña del buzón"
    };
    let editing = x.account != 0;
    // Con servidores conocidos, lo técnico queda plegado; sin ellos, a la vista.
    let open = p.is_none_or(|p| p.imap.is_none() && p.pop3.is_none())
        || editing
        || !notice.is_empty() && notice.contains("servidor");
    let by = match x.by.as_str() {
        "mx" => {
            "<p class=mnote>Hemos reconocido tu proveedor por la configuración pública de tu dominio. Puedes cambiar los datos en «Configuración avanzada».</p>"
        }
        "" => "",
        _ => {
            "<p class=mnote>Hemos rellenado la configuración de tu proveedor. Puedes cambiarla en «Configuración avanzada».</p>"
        }
    };
    let body = format!(
        "<div class=wcols><article class=card>{FORM}<input type=hidden name=op value={op}><input type=hidden name=p value='{p}'><input type=hidden name=email value='{email}'><input type=hidden name=cuenta value={account}><input type=hidden name=a value='{draft}'>\
         <div class=wwho>{logo}<b>{email}</b></div>{by}\
         <label>{label}<span class=wpass><input type=password name=clave {req} maxlength=1024 autocomplete=new-password autocapitalize=none spellcheck=false placeholder='{ph}'><button type=button class=ghost data-reveal aria-label='Mostrar u ocultar la contraseña' title='Mostrar u ocultar'>{eye}</button></span></label>\
         <p class=mhint>{lock}Se guarda cifrada fuera del CRM y no se vuelve a mostrar a nadie.</p>\
         {advanced}\
         <div class=wacts><a class=btn href='{back}'>Atrás</a><button class=primary data-busy='Guardando…'>Continuar</button></div></form>{other}</article>{help}</div>",
        op = WizardOp::Access,
        p = esc(&x.p),
        email = esc(&x.email),
        account = x.account,
        draft = esc(&x.draft),
        logo = brand::logo(p.map_or("imap", |p| p.logo.as_str()), 28),
        req = if x.has_password { "" } else { "required" },
        ph = if x.has_password {
            "Vacía para conservar la actual"
        } else {
            ""
        },
        eye = ui::icon("eye"),
        lock = ui::icon("lock"),
        advanced = advanced(x, p, open),
        back = if editing {
            format!("/crm/ajustes/correo/cuenta/{}", x.account)
        } else {
            format!("{URL}?paso=2&p={}", esc(&x.p))
        },
        help = p.map_or(String::new(), |p| help(p, app)),
        other = p
            .filter(|p| p.uses("google") && !editing)
            .map_or(String::new(), |p| google_button(p, &x.email)),
    );
    wizard(
        3,
        if editing {
            "Cambia los datos de conexión"
        } else {
            "Da acceso al buzón"
        },
        if editing {
            "La cuenta sigue funcionando con los datos actuales hasta que termines."
        } else {
            "Con estos datos se lee y se envía correo en tu nombre."
        },
        notice,
        &body,
    )
}
/// Configuración avanzada: protocolo, usuario, servidores y copia de los enviados. Los
/// servidores conocidos viajan en la página para rellenarlos al cambiar de protocolo.
fn advanced(x: &Access, p: Option<&Provider>, open: bool) -> String {
    let tls = [("tls", "TLS"), ("starttls", "STARTTLS")];
    let data = |s: &Option<catalog::Server>| {
        s.as_ref().map_or(String::new(), |s| {
            format!("{}|{}|{}", esc(&s.host), s.puerto, s.tls)
        })
    };
    let alts: String = p.map_or(String::new(), |p| {
        p.alternativas
            .iter()
            .map(|a| {
                format!(
                    "<button type=button class='chip' data-imap='{}' data-pop3='{}' data-smtp='{}'>{}</button>",
                    data(&a.imap),
                    data(&a.pop3),
                    data(&a.smtp),
                    esc(&a.nombre)
                )
            })
            .collect()
    });
    format!(
        "<details class=wadv{open}><summary>Configuración avanzada</summary>\
         <fieldset><legend>Cómo se recibe el correo</legend>\
         <label class=wide><input type=radio name=proto value=imap{imap_on}> <span><b>IMAP (recomendado)</b> Lo que lees, archivas o mueves se refleja también en tu proveedor.</span></label>\
         <label class=wide><input type=radio name=proto value=pop3{pop_on}> <span><b>POP3</b> Solo descarga la bandeja de entrada. Las marcas de leído, las carpetas y el resto de cambios se quedan en el CRM. Los mensajes no se borran del servidor.</span></label></fieldset>\
         {alts}\
         <div class=wgrid><label>Usuario<input name=usuario maxlength=254 autocapitalize=none spellcheck=false value='{user}'></label><label>Método de acceso{method}</label></div>\
         <h3>Servidor de entrada</h3><div class='wgrid three' data-side=in data-imap='{d_imap}' data-pop3='{d_pop}'><label>Servidor<input name=in_host maxlength=253 autocapitalize=none spellcheck=false value='{ih}' placeholder='imap.tuproveedor.com'></label><label>Puerto<input name=in_port inputmode=numeric maxlength=5 value='{ip}'></label><label>Cifrado{it}</label></div>\
         <h3>Servidor de salida</h3><label class=wide><input type=checkbox name=solo_recibir value=1{only}> Solo recibir: no enviar correo desde esta cuenta</label><div class='wgrid three' data-side=out><label>Servidor<input name=out_host maxlength=253 autocapitalize=none spellcheck=false value='{oh}' placeholder='smtp.tuproveedor.com'></label><label>Puerto<input name=out_port inputmode=numeric maxlength=5 value='{op}'></label><label>Cifrado{ot}</label></div>\
         <details><summary>El envío usa otro usuario o contraseña</summary><div class=wgrid><label>Usuario de salida<input name=out_usuario maxlength=254 autocapitalize=none value='{ou}'></label><label>Contraseña de salida<input type=password name=out_clave maxlength=1024 autocomplete=new-password></label></div></details>\
         <label>Copia de los enviados{sent}</label><p class=mhint>Las conexiones van siempre cifradas y con el certificado comprobado. No se puede desactivar.</p></details>",
        open = if open { " open" } else { "" },
        imap_on = checked(x.proto != "pop3"),
        pop_on = checked(x.proto == "pop3"),
        alts = if alts.is_empty() {
            String::new()
        } else {
            format!("<div class=walts><small>Servidores habituales:</small>{alts}</div>")
        },
        user = esc(&x.user),
        method = pick(
            "metodo",
            x.method(),
            &[
                ("auto", "Automático"),
                ("plain", "Contraseña normal"),
                ("login", "LOGIN (servidores antiguos)")
            ]
        ),
        d_imap = p.map_or(String::new(), |p| data(&p.imap)),
        d_pop = p.map_or(String::new(), |p| data(&p.pop3)),
        ih = esc(&x.inn.0),
        ip = esc(&x.inn.1),
        it = pick("in_tls", &x.inn.2, &tls),
        only = checked(x.receive_only),
        oh = esc(&x.out.0),
        op = esc(&x.out.1),
        ot = pick("out_tls", &x.out.2, &tls),
        ou = esc(if x.out_user == x.user {
            ""
        } else {
            &x.out_user
        }),
        sent = pick(
            "enviados",
            &x.sent,
            &[
                (
                    "auto",
                    "Comprobar si el proveedor la guarda y, si no, guardarla"
                ),
                ("server", "La guarda el proveedor"),
                ("append", "Guardarla siempre desde el CRM"),
            ]
        ),
    )
}
/// Proveedor reconocido que no se puede leer desde un servidor (Proton, por ejemplo).
fn unsupported(p: &Provider, email: &str) -> Html<String> {
    wizard(
        3,
        "Este buzón no se puede conectar",
        "",
        "",
        &format!(
            "<div class=wcols><article class=card><div class=wwho>{}<b>{}</b></div><p>{} no permite que un servicio como el CRM lea el correo directamente.</p><div class=wacts><a class=btn href='{URL}'>Elegir otro proveedor</a></div></article>{}</div>",
            brand::logo(&p.logo, 28),
            esc(email),
            esc(&p.nombre),
            help(p, false)
        ),
    )
}
/// Vuelve al mismo paso por la otra vía de Google, sin volver a escribir la dirección.
fn other_way(p: &Provider, email: &str, by: GoogleWay, label: &str) -> String {
    format!(
        "<form method=post action='{URL}'><input type=hidden name=op value={}><input type=hidden name=p value='{}'><input type=hidden name=email value='{}'><button class='ghost sm' name=via value={by}>{label}</button></form>",
        WizardOp::Address,
        esc(&p.clave),
        esc(email),
    )
}
/// La vía del botón de Google, contada junto al formulario de la contraseña.
fn google_button(p: &Provider, email: &str) -> String {
    format!(
        "<p class=mhint>{}También se puede entrar con el botón de Google, sin contraseña. Antes hay que <a class=und href='{}'>registrar una aplicación</a>, una sola vez.</p>{}",
        ui::icon("info"),
        Vendor::Google.url(),
        other_way(p, email, GoogleWay::Button, "Usar el botón de Google")
    )
}
/// Paso 3 con el botón de Google: lo resuelve su conector.
fn google(p: &Provider, email: &str) -> Html<String> {
    let body = format!(
        "<div class=wcols><article class=card><form method=post action='/crm/ajustes/correo/google' class=wform><input type=hidden name=op value={}><input type=hidden name=email value='{}'><div class=wwho>{}<b>{}</b></div><p>Google te pedirá que elijas la cuenta y confirmes los permisos de lectura y envío. El CRM nunca ve tu contraseña.</p><p class=mhint>{}La cuenta queda sin acceso para nadie hasta que indiques si es personal o compartida. Conectar no descarga ni envía correo.</p><div class=wacts><a class=btn href='{URL}?paso=2&p={}'>Atrás</a><button class=primary>Continuar en Google</button></div></form>{}</article>{}</div>",
        google::GoogleOp::Start,
        esc(email),
        brand::logo(&p.logo, 28),
        esc(email),
        ui::icon("info"),
        esc(&p.clave),
        other_way(
            p,
            email,
            GoogleWay::Password,
            "Usar una contraseña de aplicación"
        ),
        help(p, false)
    );
    wizard(3, "Autoriza el acceso en Google", "", "", &body)
}
/// Falta la aplicación con la que esta instalación se presenta ante el proveedor.
fn unregistered(v: Vendor, back: &str) -> String {
    format!(
        "<article class='card wform'><p>Para entrar con {0}, esta instalación tiene que presentarse con una aplicación registrada a tu nombre. Se hace una sola vez y sirve para todas las cuentas. En la pantalla siguiente están los pasos.</p><div class=wacts>{back}<a class='btn primary' href='{1}'>Registrar la aplicación</a></div></article>",
        v.name(),
        v.url()
    )
}
pub(super) async fn microsoft(p: &Provider, email: &str, notice: &str) -> Html<String> {
    let body = if apps::current(Vendor::Microsoft)
        .await
        .is_ok_and(|a| a.ready)
    {
        format!(
            "<div class=wcols><article class=card>{FORM}<input type=hidden name=op value={}><input type=hidden name=p value='{}'><input type=hidden name=email value='{}'><div class=wwho>{}<b>{}</b></div><p>Microsoft te pedirá que inicies sesión y aceptes los permisos para leer y enviar correo. El CRM nunca ve tu contraseña.</p><div class=wacts><a class=btn href='{URL}?paso=2&p={}'>Atrás</a><button class=primary>Continuar en Microsoft</button></div></form></article>{}</div>",
            WizardOp::OAuth,
            esc(&p.clave),
            esc(email),
            brand::logo(&p.logo, 28),
            esc(email),
            esc(&p.clave),
            help(p, false)
        )
    } else {
        format!(
            "<p class=mnote>{}Microsoft ya no admite la contraseña normal en otras aplicaciones: hay que dar permiso desde su página.</p>{}",
            ui::icon("info"),
            unregistered(
                Vendor::Microsoft,
                &format!("<a class=btn href='{URL}'>Elegir otro proveedor</a>")
            )
        )
    };
    wizard(3, "Autoriza el acceso en Microsoft", "", notice, &body)
}
/// ¿Toca el botón de Google? Si la persona no ha elegido, cuando se puede usar.
async fn by_button(via: GoogleWay) -> bool {
    match via {
        GoogleWay::Button => true,
        GoogleWay::Password => false,
        GoogleWay::Unknown => apps::current(Vendor::Google).await.is_ok_and(|a| a.ready),
    }
}
/// Paso 3 que corresponde a un proveedor.
pub(super) async fn access_step(
    p: Option<&'static Provider>,
    email: &str,
    by: &str,
    via: GoogleWay,
) -> Html<String> {
    match p {
        // Con la aplicación registrada, lo cómodo es el botón. Sin ella, la contraseña de aplicación.
        Some(p) if p.uses("google") && by_button(via).await => {
            if apps::current(Vendor::Google).await.is_ok_and(|a| a.ready) {
                google(p, email)
            } else {
                let back = other_way(
                    p,
                    email,
                    GoogleWay::Password,
                    "Usar una contraseña de aplicación",
                );
                wizard(
                    3,
                    "Autoriza el acceso en Google",
                    "",
                    "",
                    &unregistered(Vendor::Google, &back),
                )
            }
        }
        Some(p) if p.uses("oauth") => microsoft(p, email, "").await,
        Some(p) if !p.readable() => unsupported(p, email),
        p => password_form(
            &Access {
                by: by.to_owned(),
                ..Access::of(p, email)
            },
            "",
        ),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::mail::connect::tests::fields;
    #[test]
    fn la_contrasena_no_vuelve_a_la_pantalla() {
        let secret = "clave-CENTINELA-77";
        let f = fields(&[
            ("p", "hostinger"),
            ("email", "hola@empresa.example"),
            ("clave", secret),
            ("out_clave", secret),
        ]);
        let x = Access::read(&f);
        assert!(!format!("{:?}", x.json()).contains(secret));
        assert!(!password_form(&x, "error").0.contains(secret));
        // La de aplicación de Google explica cómo se crea y ofrece la otra vía.
        let g = Access::of(catalog::mail("gmail"), "ana@gmail.com");
        let h = password_form(&g, "").0;
        assert!(h.contains("Contraseña de aplicación") && h.contains("16 letras"));
        assert!(h.contains("Usar el botón de Google"));
        assert_eq!(
            raw(&fields(&[("clave", " con espacios ")]), "clave"),
            " con espacios "
        );
    }
}
