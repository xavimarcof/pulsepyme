//! La pantalla para retirar una cuenta: qué hay guardado de ella, qué se puede hacer y la
//! orden de hacerlo.
use super::*;
use web::esc;

pub async fn page(
    Path(id): Path<u64>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Html<String>, StatusCode> {
    let a = store().account(id).ok_or(StatusCode::NOT_FOUND)?;
    if !(manage() || may_wipe(&a)) || a.state == AccountState::Wiping {
        return Err(StatusCode::FORBIDDEN);
    }
    let f = facts(&a);
    let n = |v: u64| sync::thousands(v);
    let many = |v: u64, one: &str| count(v as usize, one);
    let place = match provider::label(a.mark()) {
        "Otro proveedor" => "tu proveedor de correo",
        name => name,
    };
    let row = |k: &str, v: String| format!("<dt>{k}<dd>{v}");
    let list = format!(
        "<dl class=kv>{}{}{}{}{}</dl>",
        row(
            "Mensajes descargados",
            if f.census.messages == 0 {
                "Ninguno".into()
            } else {
                format!(
                    "<b>{}</b> · del {} al {}",
                    n(f.census.messages),
                    when_at(f.census.first, now() + 400 * 86400),
                    when_at(f.census.last, now() + 400 * 86400)
                )
            }
        ),
        row(
            "Adjuntos",
            format!(
                "<b>{}</b> en {} · {} en el CRM",
                n(f.files),
                many(f.census.with_files, "mensaje"),
                size(f.bytes)
            )
        ),
        row("Vinculados a fichas", n(f.census.linked)),
        row("Borradores y sin enviar", f.drafts.to_string()),
        row("Envíos programados", f.planned.to_string()),
    );
    let busy = f.busy > 0;
    let access = match a.provider {
        Operator::Gmail => "Se retira también el permiso concedido en Google.",
        Operator::Imap | Operator::Other(_) => {
            "La contraseña o la autorización guardada se borra del servidor del CRM."
        }
    };
    let hidden = format!(
        "<form method=post action='/crm/ajustes/correo/retirar/{id}' class=wform><input type=hidden name=visto value='{}'>",
        f.census.messages
    );
    let wipe = if may_wipe(&a) {
        format!(
            "<article class='card wchoice danger'><h2>{}Desconectar y eliminar los mensajes del CRM</h2><p>Se borran de este CRM los mensajes, adjuntos, borradores y envíos de esta cuenta. <b>En {place} no se borra nada.</b> No se puede deshacer.</p>{hidden}<input type=hidden name=op value={}>\
             {}<label class=wide><input type=checkbox name=confirmar value=si required> Entiendo que del CRM se borrará todo lo suyo: {}{}{}</label><button class=danger data-busy='Eliminando…'{}>Desconectar y eliminar</button></form><p class=mhint>{}Se conservan siempre las fichas, tareas, presupuestos, facturas y documentos que ya guardaste en el CRM. Las copias de seguridad anteriores siguen conteniendo estos mensajes hasta que caduquen.</p></article>",
            ui::icon("trash-2"),
            RetireOp::Wipe,
            if f.census.linked > 0 {
                format!(
                    "<label class=wide><input type=checkbox name=conservar value=1{}> Conservar lo vinculado a fichas de clientes ({}), como historial comercial</label>",
                    if a.personal { "" } else { " checked" },
                    many(f.census.linked, "mensaje")
                )
            } else {
                String::new()
            },
            if f.census.linked > 0 { "hasta " } else { "" },
            many(f.census.messages, "mensaje"),
            if f.drafts + f.planned > 0 {
                format!(" y {} sin enviar", count(f.drafts + f.planned, "correo"))
            } else {
                String::new()
            },
            if busy { " disabled" } else { "" },
            ui::icon("info"),
        )
    } else {
        format!(
            "<article class='card wchoice'><h2>{}Eliminar los mensajes del CRM</h2><p>Es un buzón personal: solo {} puede eliminar su contenido, desde «Mis preferencias de correo».</p></article>",
            ui::icon("shield"),
            esc(&org::name_of(&a.owner))
        )
    };
    let keep = if manage() && a.active() {
        format!(
            "<article class='card wchoice'><h2>{}Desconectar y conservar los mensajes</h2><p>La cuenta deja de recibir y de enviar. Lo ya descargado se sigue consultando en la bandeja, marcado como «Retirada», con los mismos permisos de acceso.</p>{hidden}<input type=hidden name=op value={}><label class=wide><input type=checkbox name=confirmar value=si required> Confirmo que quiero desconectar esta cuenta</label><button data-busy='Desconectando…'{}>Desconectar y conservar</button></form>{}</article>",
            ui::icon("archive"),
            RetireOp::Keep,
            if busy { " disabled" } else { "" },
            if f.planned > 0 {
                format!(
                    "<p class=mhint>{}{}: no {}.</p>",
                    ui::icon("info"),
                    if f.planned == 1 {
                        "Hay un envío programado".to_owned()
                    } else {
                        format!("Hay {} envíos programados", f.planned)
                    },
                    if f.planned == 1 {
                        "saldrá"
                    } else {
                        "saldrán"
                    }
                )
            } else {
                String::new()
            }
        )
    } else {
        String::new()
    };
    let notice = q.get("aviso").map_or(String::new(), |t| {
        format!("<p class='mnote warn' role=alert>{}</p>", esc(t))
    });
    Ok(Html(web::settings_page(&format!(
        "<style>{}{}</style><div class=wiz>{}{notice}{}<article class=card><div class=wwho>{}<b>{}</b></div>{list}<p class=mhint>{}{access}</p></article>{keep}{wipe}<p><a class=btn href='/crm/ajustes/correo'>Cancelar: no hacer nada</a></p></div><script>{}</script>",
        ui::MAIL.as_str(),
        integraciones::CSS.as_str(),
        ui::header(
            "Ajustes · Correo",
            "Desconectar la cuenta",
            &format!(
                "Elige qué hacer con el correo de {} que ya está en el CRM.",
                esc(&a.address)
            ),
            ""
        ),
        {
            let mut s = String::new();
            if busy {
                s += "<p class='mnote warn' role=alert>Hay un correo enviándose desde esta cuenta. Espera a que termine.</p>";
            }
            if a.active() && control::current().sender == a.address {
                s += "<p class='mnote warn' role=alert>Es el correo de la empresa. Si la desconectas, lo suyo saldrá desde otra cuenta compartida: elige cuál en <a class=und href='/crm/ajustes/empresa'>Empresa</a>.</p>";
            }
            s
        },
        brand::logo(a.mark(), 28),
        esc(&a.address),
        ui::icon("info"),
        integraciones::SCRIPT,
    ))))
}
pub async fn start(
    State(db): State<Db>,
    Path(id): Path<u64>,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Result<Response, StatusCode> {
    let f = org::Fields(pairs);
    let a = store().account(id).ok_or(StatusCode::NOT_FOUND)?;
    let wipe = match RetireOp::parse(f.get("op")) {
        RetireOp::Wipe => true,
        RetireOp::Keep => false,
        RetireOp::Unknown => return Err(StatusCode::BAD_REQUEST),
    };
    if team::preview()
        || team::agent()
        || a.state == AccountState::Wiping
        || !(if wipe { may_wipe(&a) } else { manage() })
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let again = |text: &str| {
        Ok(Redirect::to(&format!(
            "/crm/ajustes/correo/retirar/{id}?aviso={}",
            enc(text)
        ))
        .into_response())
    };
    if f.get("confirmar") != "si" {
        return again("Marca la casilla de confirmación");
    }
    let plan = Plan {
        wipe,
        keep: f.get("conservar") == "1",
    };
    let warn = match disconnect(&db, &a, plan).await {
        Ok(warn) => warn,
        Err(Halt::Again(text)) => return again(text),
        Err(Halt::Storage) => return Err(StatusCode::INTERNAL_SERVER_ERROR),
    };
    let text = match (warn, wipe) {
        (Some(w), _) => w.to_owned(),
        (None, true) => "Cuenta desconectada. Sus mensajes se están eliminando del CRM".to_owned(),
        (None, false) => "Cuenta desconectada. Su correo sigue disponible para consulta".to_owned(),
    };
    let back = if manage() {
        "/crm/ajustes/correo"
    } else {
        "/crm/buzon/preferencias"
    };
    Ok(Redirect::to(&format!("{back}?aviso={}", enc(&text))).into_response())
}
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
