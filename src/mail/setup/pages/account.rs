//! Configuración de una cuenta: quién la usa, cómo se sincroniza, su firma y su conexión.
use super::*;

/// Qué puede hacerse con la cuenta y qué necesitaría permisos nuevos.
fn caps_table(a: &Account) -> String {
    let c = &a.caps;
    let row = |label: &str, on: bool, need: &str| {
        format!(
            "<tr><td>{label}<td>{}</tr>",
            if on {
                ui::badge("ok", "Sincronizado con el proveedor")
            } else {
                format!(
                    "{} <small>{need}</small>",
                    ui::badge("warn", "Solo en el CRM")
                )
            }
        )
    };
    let need = if a.provider == Operator::Gmail {
        "Requiere volver a autorizar con el permiso gmail.modify"
    } else if a.proto == Proto::Pop3 {
        "POP3 no lo permite: el cambio se queda en el CRM"
    } else {
        "El proveedor no lo ofrece"
    };
    format!(
        "<table class=mcaps><tbody>{}{}{}{}{}{}{}</tbody></table>{}{}",
        row("Marcar como leído y destacar", c.flags, need),
        row("Archivar y mover", c.moves && c.archive, need),
        row("Papelera", c.trash, need),
        row("Spam", c.spam, need),
        row(
            "Descargar adjuntos",
            c.attachments,
            "El proveedor no lo ofrece"
        ),
        row(
            "Descargar el mensaje original",
            c.raw,
            "El proveedor no lo ofrece"
        ),
        if c.sends() {
            row(
                "Enviar con adjuntos",
                c.send_attachments,
                "El proveedor no lo ofrece",
            )
        } else {
            format!(
                "<tr><td>Enviar correo<td>{} <small>Se conectó sin servidor de salida. Puedes añadirlo en «Cambiar servidor o contraseña».</small></tr>",
                ui::badge("", "Solo recibe")
            )
        },
        if c.receipt || !c.sends() {
            String::new()
        } else {
            "<p class=mhint>Este proveedor acepta los envíos sin devolver un identificador: la copia en Enviados aparece tras la siguiente sincronización.</p>".into()
        },
        if c.scopes.is_empty() {
            String::new()
        } else {
            format!(
                "<p class=mhint>Permisos concedidos: {}.</p>",
                esc(&c.scopes.join(", "))
            )
        },
    )
}
fn inactive(a: &Account) -> String {
    format!(
        "<p class='mnote warn' role=status>{}{}</p>",
        ui::icon("info"),
        if a.state == AccountState::Wiping {
            "Se están eliminando del CRM los mensajes de esta cuenta."
        } else {
            "Cuenta desconectada: no recibe ni envía. El correo que ya estaba en el CRM se puede consultar en la bandeja."
        }
    )
}
/// El tipo solo se elige al dar de alta la cuenta. Después, convertir un buzón
/// personal en compartido (o delegarlo) es decisión de su titular.
fn kind_field(a: &Account, users: &[&org::User]) -> String {
    let owners = owner_options(users, &a.owner);
    if fresh(a) {
        format!(
            "<fieldset><legend>Tipo de buzón</legend><label class=wide><input type=radio name=tipo value=personal required> Personal: privado de su titular. Nadie más lo ve, tampoco quien administra el CRM.</label><label>Titular<select name=titular><option value=''>Elegir…</option>{owners}</select></label><label class=wide><input type=radio name=tipo value=compartido> Compartido: lo ven las personas y equipos que indiques, si su rol incluye la bandeja.</label></fieldset>"
        )
    } else if a.personal {
        format!(
            "<p class=mnote>{}Buzón personal de {}. Solo su titular puede delegarlo o convertirlo en compartido, desde sus preferencias de correo.</p>{}",
            ui::icon("shield"),
            esc(&org::name_of(&a.owner)),
            if blind(&a.owner) {
                blind_note(&a.owner)
            } else {
                String::new()
            }
        )
    } else {
        // Un buzón compartido solo pasa a personal por decisión expresa y visible:
        // deja de verlo todo el mundo salvo su titular, y queda anotado en la auditoría.
        format!(
            "<details class=mconv><summary>Convertir en buzón personal</summary><p class=mhint>El buzón dejará de ser compartido: solo lo verá su titular, que después podrá delegarlo. Quien administra el CRM tampoco tendrá acceso.</p><label>Titular<select name=titular><option value=''>Elegir…</option>{owners}</select></label><label class=wide><input type=checkbox name=tipo value=personal> Convertir en personal</label><label class=wide><input type=checkbox name=personal_ok value=1> Entiendo que el resto de personas perderá el acceso</label></details>"
        )
    }
}
/// Quién accede a un buzón compartido.
fn share_field(a: &Account, live: &org::Live, users: &[&org::User]) -> String {
    if a.personal {
        return String::new();
    }
    format!(
        "<fieldset><legend>Quién accede (buzón compartido)</legend><label class=wide><input type=checkbox name=todos value=1{}> Todas las personas cuyo rol incluya la bandeja de correo</label><details{}><summary>Solo algunas personas o equipos</summary>{}{}</details><p class=mhint>El acceso al buzón no sustituye a los permisos del rol: hacen falta los dos.</p></fieldset>",
        checked(a.everyone),
        if a.everyone { "" } else { " open" },
        people_boxes(users, &a.users),
        group_boxes(live, &a.groups),
    )
}
/// Cómo se usa la cuenta dentro del CRM.
fn settings_form(a: &Account) -> String {
    let live = org::live();
    let users = active(&live);
    let choice = connect::Choice {
        every: sync::proposed(Some(a)),
        window: a.sync.window,
        cap: a.sync.cap,
        lot: a.sync.lot,
        gap: a.sync.gap,
        folders: a.folders.clone(),
        files: a.files,
        ..Default::default()
    };
    // Los alias los resuelve el operario de buzones; en Google, el proveedor.
    let aliases = if a.provider == Operator::Imap {
        format!(
            "<label>Alias desde los que también puede escribir (uno por línea)<textarea name=alias rows=2 maxlength=2000 autocapitalize=none>{}</textarea></label>",
            esc(&a.aliases.join("\n"))
        )
    } else {
        String::new()
    };
    format!(
        "<article class=card><h2>Cuenta</h2><form method=post action='/crm/ajustes/correo' class=wform><input type=hidden name=op value={}><input type=hidden name=id value={}>\
         <div class=wgrid><label>Nombre visible al enviar<input name=nombre maxlength=80 value='{}' placeholder='Ej.: Tu Empresa · Ventas'></label>{}</div>{}{}{}\
         {}<label class=wide><input type=checkbox name=pausa value=1{}> Sincronización en pausa</label><p class=mhint>{}</p>\
         <fieldset><legend>Inteligencia artificial</legend><label class=wide><input type=checkbox name=ai value=1{}> Permitir la IA sobre el correo de esta cuenta</label><p class=mhint>{}</p>{}</fieldset>\
         <button class=primary>Guardar</button></form></article>",
        SetupOp::Account,
        a.id,
        esc(&a.name),
        connect::color_field(&a.color),
        aliases,
        kind_field(a, &users),
        share_field(a, &live, &users),
        connect::sync_fields(&choice, &a.known, a.proto == Proto::Pop3, a.sync.ready),
        checked(a.sync.paused),
        if a.sync.ready {
            "La primera sincronización ya terminó. Desde entonces solo se traen los cambios."
        } else {
            "Se traen primero los metadatos; el contenido de cada mensaje se descarga al abrirlo. «Todo» puede tardar y consumir cuota del proveedor."
        },
        checked(a.ai),
        if a.provider == Operator::Gmail {
            "En cuentas de Gmail hace falta además la autorización expresa de la empresa."
        } else {
            "Hace falta además que la empresa la tenga activada y que la persona tenga el permiso."
        },
        review_field(a),
    )
}
/// La revisión de lo que llega. En un buzón personal no se ofrece: lo que se escribe en él no sale a una ficha.
fn review_field(a: &Account) -> String {
    if a.personal {
        return String::new();
    }
    let on = a.review != 0;
    let block = rules::ai_block(a);
    let stopped = if !on {
        String::new()
    } else if !block.is_empty() {
        format!("<p class='mnote warn'>La revisión está parada. {block}</p>")
    } else {
        let left = match review::queued(a.id) {
            0 => return review_box(true, String::new()),
            1 => "Espera 1 correo".to_owned(),
            n => format!("Esperan {n} correos"),
        };
        match review::trouble() {
            Some(why) => format!(
                "<p class='mnote warn'>{left}: la IA no contesta ({}). Se vuelve a intentar sola y no se pierde ninguno.</p>",
                esc(&why)
            ),
            None => format!("<p class=mhint>{left}.</p>"),
        }
    };
    review_box(on, stopped)
}
fn review_box(on: bool, state: String) -> String {
    format!(
        "<label class=wide><input type=checkbox name=revisar value=1{}> Revisar lo que llegue: la IA lee cada correo nuevo sin que nadie se lo pida</label><p class=mhint>Dice qué es cada uno y lo resume. Si es comercial, crea la ficha de quien escribe, si no la tiene, y deja una propuesta en <a href='/crm/revisar'>Por revisar</a>. No contesta ni envía nada. No lee los avisos automáticos, el correo masivo ni lo que llegó antes de activarla. Necesita la casilla de arriba.</p>{state}",
        checked(on)
    )
}
fn signature_form(a: &Account) -> String {
    format!(
        "<article class=card><h2>Firma de la cuenta</h2><form method=post action='/crm/ajustes/correo' class=stack><input type=hidden name=op value={}><input type=hidden name=id value={}><label>Firma (texto)<textarea name=firma rows=5 maxlength=2000>{}</textarea></label><button>Guardar firma</button></form></article>",
        SetupOp::Signature,
        a.id,
        esc(&clean::html_text(&a.signature))
    )
}
/// La conexión con el proveedor, en las cuentas que entran con servidores.
fn connection(a: &Account) -> String {
    if a.provider != Operator::Imap {
        return String::new();
    }
    format!(
        "<article class=card><h2>Conexión con el proveedor</h2>{}<div class=wacts><a class=btn href='/crm/ajustes/correo/conectar?cuenta={id}'>{}</a><form method=post action='/crm/ajustes/integraciones'><input type=hidden name=op value={test}><input type=hidden name=c value={id}><button data-busy='Comprobando…'>Probar conexión</button></form></div></article>",
        if a.state == AccountState::Reconnect {
            "<p class='mnote warn'>El proveedor ha rechazado el acceso. Vuelve a escribir la contraseña o autoriza de nuevo la cuenta.</p>"
        } else {
            ""
        },
        if a.active() {
            "Cambiar servidor o contraseña"
        } else {
            "Volver a conectar"
        },
        id = a.id,
        test = integraciones::TEST,
    )
}
/// Volver a empezar la sincronización y retirar la cuenta.
fn maintenance(a: &Account) -> String {
    format!(
        "<article class=card><h2>Mantenimiento</h2>{}{}</article>",
        if a.active() {
            format!(
                "<details><summary>Volver a sincronizar desde el principio</summary><form method=post action='/crm/ajustes/correo' class=stack><input type=hidden name=id value={}><p class=mhint>No borra ni duplica mensajes: vuelve a leer la ventana elegida y completa lo que falte.</p><button name=op value={}>Reiniciar la sincronización</button></form></details>",
                a.id,
                SetupOp::Restart
            )
        } else {
            String::new()
        },
        if a.state == AccountState::Wiping {
            "<p class=mhint>Se están eliminando del CRM los mensajes de esta cuenta.</p>".into()
        } else {
            format!(
                "<p><a class=btn href='/crm/ajustes/correo/retirar/{}'>{}</a></p>",
                a.id,
                if a.active() {
                    "Desconectar la cuenta…"
                } else {
                    "Eliminar del CRM los mensajes conservados…"
                }
            )
        }
    )
}
pub async fn account(
    State(_db): State<Db>,
    Path(id): Path<u64>,
    Query(q): Query<HashMap<String, String>>,
) -> Result<Html<String>, StatusCode> {
    if !(manage() || sign()) {
        return Err(StatusCode::FORBIDDEN);
    }
    let a = store().account(id).ok_or(StatusCode::NOT_FOUND)?;
    let mut body = String::new();
    if !a.active() {
        body += &inactive(&a);
    }
    if manage() {
        body += &settings_form(&a);
    }
    if sign() {
        body += &signature_form(&a);
    }
    body += &format!(
        "<article class=card><h2>Qué permite esta cuenta</h2>{}</article>",
        caps_table(&a)
    );
    body += &google::tools(&a);
    if manage() {
        body += &connection(&a);
        body += &maintenance(&a);
    }
    Ok(Html(web::settings_page(&format!(
        "<style>{}{}</style>{}{}{body}<script>{}</script>",
        ui::MAIL.as_str(),
        integraciones::CSS.as_str(),
        ui::header(
            "Ajustes · Correo",
            &esc(&a.address),
            &format!("{} · {}", provider::label(a.mark()), access(&a)),
            &ui::back("/crm/ajustes/correo", "Correo")
        ),
        notice(&q),
        integraciones::SCRIPT,
    ))))
}
