//! La pantalla «Correo» de los ajustes: una tarjeta por cuenta y los ajustes de la empresa.
use super::*;

/// Barra y texto de la descarga. El porcentaje solo aparece con un total fiable.
fn progress_bar(a: &Account) -> String {
    let (_, text) = sync::status(a);
    let pct = sync::percent(a);
    format!(
        "<div class=wprog data-progress={} data-key='{}' data-state='{}'><span data-text>{}</span><span class=wbar role=progressbar aria-label='Primera descarga de {}' aria-valuemin=0 aria-valuemax=100 aria-valuenow={now}{}><i style='width:{now}%'></i></span></div>",
        a.id,
        phase(a),
        esc(a.state.text()),
        esc(&text),
        esc(&a.address),
        if pct.is_some() { "" } else { " hidden" },
        now = pct.unwrap_or(0)
    )
}
fn button(id: u64, op: SetupOp, label: &str, class: &str) -> String {
    format!(
        "<form method=post action='/crm/ajustes/correo' class=inline><input type=hidden name=id value={id}><button class='sm {class}' name=op value={op}>{label}</button></form>"
    )
}
/// Estado de la cuenta en una o dos palabras.
fn label(a: &Account) -> &'static str {
    if a.state == AccountState::Wiping {
        "Eliminando"
    } else if !a.active() {
        "Desconectada"
    } else if a.state == AccountState::Reconnect {
        "Reconectar"
    } else if !a.sync.error.is_empty() {
        "Con avisos"
    } else if !a.assigned() {
        "Falta configurar"
    } else if !a.sync.ready && sync::automatic(a) {
        "Descargando"
    } else {
        "Activa"
    }
}
/// Botones de la tarjeta: los que tienen sentido en el estado actual y la persona puede usar.
fn actions(a: &Account, ready: bool) -> String {
    let s = &a.sync;
    let mut acts = String::new();
    if let Some(url) = reconnect(a).filter(|_| manage()) {
        acts += &format!("<a class='btn sm primary' href='{url}'>Volver a conectar</a>");
    } else if manage() && a.active() && ready {
        acts += &format!(
            "<form method=post action='/crm/buzon/sincronizar' class=inline><input type=hidden name=c value={}><input type=hidden name=volver value='/crm/ajustes/correo'><button class=sm data-busy='Sincronizando…'>Sincronizar ahora</button></form>",
            a.id
        );
        if !s.ready && s.paused {
            acts += &button(a.id, SetupOp::Resume, "Reanudar la descarga", "");
        } else if s.paused {
            acts += &button(a.id, SetupOp::Resume, "Reanudar", "");
        } else if !s.ready && (s.resume || !s.cursor.is_empty()) {
            if !sync::automatic(a) {
                acts += &button(a.id, SetupOp::Resume, "Continuar en segundo plano", "");
            }
            acts += &button(a.id, SetupOp::Pause, "Pausar", "");
            acts += &button(a.id, SetupOp::Finish, "Terminar aquí", "ghost");
        } else if s.auto && s.every > 0 {
            acts += &button(a.id, SetupOp::Pause, "Pausar", "");
        }
    }
    if (manage() || sign()) && a.state != AccountState::Wiping {
        acts += &format!(
            "<a class='btn sm' href='/crm/ajustes/correo/cuenta/{}'>Configurar</a>",
            a.id
        );
    }
    acts
}
/// Con todo en orden basta la línea de estado; el detalle aparece cuando hace falta.
fn facts(a: &Account) -> String {
    let s = &a.sync;
    if a.active() && s.ready && s.error.is_empty() {
        format!("<dt>Mensajes<dd>{}", sync::counted(a))
    } else if a.active() {
        format!(
            "<dt>Mensajes<dd>{}<dt>Última correcta<dd>{}{}",
            sync::counted(a),
            if s.last_ok == 0 {
                "Todavía ninguna".into()
            } else {
                when(s.last_ok)
            },
            if sync::automatic(a) && s.next > 0 {
                format!("<dt>Próximo intento<dd>{}", when(s.next.max(s.quota_until)))
            } else {
                String::new()
            }
        )
    } else {
        format!(
            "<dt>Mensajes<dd>{}",
            sync::thousands(store().census(a.id).messages)
        )
    }
}
fn account_card(a: &Account) -> String {
    let (tone, _) = sync::status(a);
    let ready = provider::available(a.provider);
    format!(
        "<article class=macct id='cuenta-{}'><header>{}<h3>{}</h3>{}</header><dl class=kv><dt>Proveedor<dd>{}{}{}<dt>Acceso<dd>{}{}</dl>{}{}<div class=iacts>{}</div></article>",
        a.id,
        brand::logo(a.mark(), 28),
        esc(&a.address),
        ui::badge(if tone == "bad" { "danger" } else { tone }, label(a)),
        provider::label(a.mark()),
        match (a.provider, a.proto) {
            (Operator::Imap, Proto::Pop3) => " · POP3",
            (Operator::Imap, _) => " · IMAP",
            _ => "",
        },
        if ready || !a.active() {
            ""
        } else {
            " · su servicio no está instalado"
        },
        access(a),
        facts(a),
        progress_bar(a),
        if a.sync.cut && a.active() {
            "<p class=mhint>La primera descarga se dio por terminada antes de completarla. Para traer lo que falta, reinicia la sincronización en «Configurar».</p>"
        } else {
            ""
        },
        actions(a, ready),
    )
}
/// Lo que vale para toda la empresa: envíos, límites, firma e inteligencia artificial.
fn company(s: &Settings) -> String {
    let current = rules::ai_current();
    // Con lista de proveedores o con uno distinto para cada función, pueden ser varios.
    let several = ia::mail_providers().contains('+');
    let accounts: String = store()
        .accounts()
        .iter()
        .filter(|a| a.active() && !a.personal)
        .map(|a| {
            format!(
                "<option value={}{}>{}</option>",
                a.id,
                if s.default_account == a.id {
                    " selected"
                } else {
                    ""
                },
                esc(&a.address)
            )
        })
        .collect();
    format!(
        "<article class=card><h2>Empresa</h2><form method=post action='/crm/ajustes/correo' class=wform><input type=hidden name=op value={}><div class=wgrid>\
         <label>Segundos para deshacer un envío<input type=number name=undo min=0 max=30 value={}></label>\
         <label>Tamaño máximo de los adjuntos de un envío (MB)<input type=number name=max_send min=1 max=25 value={}></label>\
         <label>Tamaño máximo de un adjunto recibido que se descarga (MB)<input type=number name=max_att min=1 max=25 value={}></label>\
         <label>Espacio para adjuntos en el servidor (MB)<input type=number name=cache min=50 max=20000 value={}></label>\
         </div><label>Cuenta predeterminada para escribir<select name=predeterminada><option value=0>La primera disponible de cada persona</option>{}</select></label>\
         <label>Firma de la empresa (se usa si la cuenta y la persona no tienen la suya)<textarea name=firma rows=4 maxlength=2000>{}</textarea></label>\
         <fieldset><legend>Inteligencia artificial sobre el correo</legend><input type=hidden name=ai_para value='{}'>\
         <label class=wide><input type=checkbox name=ai value=1{}> Permitir la IA sobre el correo: resúmenes y respuestas cuando alguien los pide, y la revisión de lo que llega en las cuentas que la tengan activada</label>\
         <p class=mhint>{} <b>{}</b>{} {} Puedes cambiarlo en <a href='/crm/ajustes/ia'>Inteligencia artificial</a>.</p>\
         <label class=wide><input type=checkbox name=ai_gmail value=1{}> Autorizo expresamente que el contenido de las cuentas de Gmail se envíe a {} de IA</label>\
         <p class=mhint>La IA necesita tres llaves: esta de la empresa, la de cada cuenta y el permiso «Utilizar IA» de la persona que la usa. Para Gmail hace falta además la autorización expresa de arriba: antes de marcarla, revisa la política de datos de usuario de los servicios de API de Google (uso limitado) y el contrato con tu proveedor de IA. La IA no envía ni cambia ningún correo: propone textos y, en las cuentas con la revisión activada, crea la ficha de quien pide algo.</p></fieldset>\
         <button class=primary>Guardar</button></form></article>",
        SetupOp::Company,
        s.undo,
        s.max_send_mb,
        s.max_att_mb,
        s.cache_mb,
        accounts,
        esc(&clean::html_text(&s.signature)),
        esc(&ia::mail_providers()),
        checked(s.ai && current),
        if ia::mail_providers().is_empty() {
            "Todavía no hay ninguna IA conectada"
        } else if several {
            "Podrían recibirlo todos estos proveedores:"
        } else {
            "El contenido se enviaría a"
        },
        esc(&ia::mail_names()),
        if several {
            ". Cada petición la contesta el primero que puede, y al autorizarla los autorizas a todos."
        } else {
            "."
        },
        if !s.ai || current {
            ""
        } else if several {
            "Han cambiado desde la última autorización: la IA sobre el correo está parada hasta que vuelvas a marcarla y guardar aquí."
        } else {
            "El proveedor ha cambiado desde la última autorización: la IA sobre el correo está parada hasta que vuelvas a guardar aquí."
        },
        checked(s.ai_gmail && current),
        if several {
            "esos proveedores"
        } else {
            "ese proveedor"
        },
    )
}
pub async fn page(
    State(_db): State<Db>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Html<String>, StatusCode> {
    if !looks() {
        return Err(StatusCode::FORBIDDEN);
    }
    if manage() {
        discover().await;
    }
    let s = settings();
    let mut list = store().accounts();
    list.sort_by(|a, b| (a.personal, &a.address).cmp(&(b.personal, &b.address)));
    let mut cards: String = list.iter().map(account_card).collect();
    if cards.is_empty() {
        cards = ui::empty(
            "mail",
            "Sin cuentas de correo",
            "Conecta el buzón de tu empresa para leer y escribir correo desde el CRM.",
            &if connect::may() {
                "<a class='btn primary' href='/crm/ajustes/correo/conectar'>Conectar un buzón</a>"
            } else {
                ""
            },
        );
    }
    let company = if manage() { company(&s) } else { String::new() };
    let (used, files) = files::usage();
    let files = count(files as usize, "archivo");
    Ok(Html(web::settings_page(&format!(
        "<style>{}{}</style>{}{}<p class=mnote>{}Cada cuenta se sincroniza sola solo si lo eliges en su configuración. Las demás, al pulsar «Sincronizar ahora».</p><div class=maccts>{cards}</div><p class=mhint>Adjuntos guardados en el servidor: {} en {files} (máximo {} MB).</p>{company}<p class=mcrmlinks><a class=btn href='/crm/ajustes/correo/reglas'>Reglas de clasificación</a><a class=btn href='/crm/buzon/preferencias'>Mis preferencias de correo</a></p><script>{}</script>",
        ui::MAIL.as_str(),
        integraciones::CSS.as_str(),
        ui::header(
            "Ajustes",
            "Correo",
            "Cuentas, quién accede a cada buzón, sincronización, firmas e inteligencia artificial.",
            &format!(
                "<a class=btn href='/crm/buzon'>{}Bandeja</a>{}",
                ui::icon("inbox"),
                if connect::may() {
                    format!(
                        "<a class='btn primary' href='/crm/ajustes/correo/conectar'>{}Conectar un buzón</a>",
                        ui::icon("plus")
                    )
                } else {
                    String::new()
                }
            ),
        ),
        notice(&q),
        ui::icon("info"),
        size(used),
        s.cache_mb,
        integraciones::SCRIPT,
    ))))
}
