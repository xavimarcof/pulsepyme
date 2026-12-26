//! La pantalla de las reglas, el bloque del asistente en el panel de un mensaje y lo que se
//! responde a sus formularios.
use super::*;
use web::esc;

pub async fn page(State(_db): State<Db>) -> Result<Html<String>, StatusCode> {
    team::need(M::CorreoReglas, A::Ver)?;
    let set = Set::load();
    let edit = team::can(M::CorreoReglas, A::Configurar) && !team::preview();
    let accounts = store().accounts();
    let cats: String = Cat::ALL
        .iter()
        .map(|c| {
            format!(
                "<option value='{c}'>{}</option>",
                if c.unset() {
                    "No cambiar la categoría"
                } else {
                    c.label()
                }
            )
        })
        .collect();
    let mut rows = String::new();
    for r in &set.rules {
        let field = r.field.label();
        let scope = accounts
            .iter()
            .find(|a| a.id == r.account)
            .map_or("Todas las cuentas".to_string(), |a| esc(&a.address));
        let acts = if edit {
            format!(
                "<form method=post action='/crm/ajustes/correo/reglas' class=inline><input type=hidden name=id value={}><button class=ghost name=op value={}>{}</button></form><details><summary>Eliminar</summary><form method=post action='/crm/ajustes/correo/reglas' class=inline><input type=hidden name=id value={}><label><input type=checkbox required> Confirmo la eliminación</label><button class=danger name=op value={}>Eliminar</button></form></details>",
                r.id,
                if r.on { RuleOp::Pause } else { RuleOp::Resume },
                if r.on { "Pausar" } else { "Activar" },
                r.id,
                RuleOp::Delete
            )
        } else {
            String::new()
        };
        rows += &format!(
            "<tr><td><b>{}</b><br><small>{field} «{}» · {scope}</small><td>{}{}<td>{}<td class=n>{acts}",
            esc(&r.name),
            esc(&r.value),
            if r.cat.unset() {
                String::new()
            } else {
                ui::badge("info", r.cat.label())
            },
            if r.label.is_empty() {
                String::new()
            } else {
                format!(" <span class=mtag>{}</span>", esc(&r.label))
            },
            if !r.on {
                ui::badge("mute", "En pausa")
            } else if r.sure {
                ui::badge("ok", "Confirma la categoría")
            } else {
                ui::badge("warn", "Solo sugiere")
            },
        );
    }
    let table = if set.rules.is_empty() {
        ui::empty(
            "list-filter",
            "Sin reglas propias",
            "Las reglas clasifican el correo que entra: por remitente, dominio, asunto o texto.",
            "",
        )
    } else {
        format!(
            "<div class=tblwrap><table><thead><tr><th>Regla<th>Asigna<th>Efecto<th></thead><tbody>{rows}</tbody></table></div>"
        )
    };
    let form = if edit {
        format!(
            "<article><h2>Nueva regla</h2><form method=post action='/crm/ajustes/correo/reglas' class=grid><input type=hidden name=op value={}><label>Nombre<input name=name required maxlength=80 placeholder='Facturas de la gestoría'></label><label>Condición<select name=field>{}</select></label><label>Valor<input name=value required maxlength=120 placeholder='gestoria.example'></label><label>Cuenta<select name=account><option value=0>Todas las cuentas</option>{}</select></label><label>Categoría<select name=cat>{cats}</select></label><label>Etiqueta (opcional)<input name=label maxlength=30></label><label class=wide><input type=checkbox name=sure value=1> Regla autorizada: la categoría queda confirmada sin revisión. Sin marcar, la regla solo sugiere.</label><button class=primary>Crear regla</button></form><p class=mhint>Las reglas no crean clientes, oportunidades ni tareas: solo clasifican y etiquetan.</p></article>",
            RuleOp::Create,
            Field::ALL
                .iter()
                .map(|f| format!("<option value={f}>{}</option>", f.label()))
                .collect::<String>(),
            accounts
                .iter()
                .map(|a| format!("<option value={}>{}</option>", a.id, esc(&a.address)))
                .collect::<String>(),
        )
    } else {
        String::new()
    };
    let auto = format!(
        "<article><div class=cardhead><h2>Sugerencias automáticas</h2>{}</div><p>El CRM propone una categoría a partir de palabras clave del asunto y del texto (solicitud de presupuesto, factura, incidencia, newsletter…). Son sugerencias: aparecen marcadas como «sugerida» hasta que alguien las confirma o las corrige, y nunca crean nada en el CRM.</p>{}</article>",
        if set.auto {
            ui::badge("ok", "Activadas")
        } else {
            ui::badge("mute", "Desactivadas")
        },
        if edit {
            format!(
                "<form method=post action='/crm/ajustes/correo/reglas'><button name=op value={}>{}</button></form>",
                if set.auto {
                    RuleOp::AutoOff
                } else {
                    RuleOp::AutoOn
                },
                if set.auto {
                    "Desactivar sugerencias"
                } else {
                    "Activar sugerencias"
                }
            )
        } else {
            String::new()
        }
    );
    Ok(Html(web::settings_page(&format!(
        "{}<article><h2>Reglas de la empresa</h2>{table}</article>{form}{auto}",
        ui::header(
            "Ajustes · Correo",
            "Reglas de correo",
            "Clasificación local del correo entrante. Se aplican en orden; gana la primera que asigna categoría.",
            &format!(
                "<a class=btn href='/crm/ajustes/correo'>{}Cuentas de correo</a>",
                ui::icon("mail")
            ),
        )
    ))))
}
pub async fn save(State(db): State<Db>, Form(f): Form<Form1>) -> Result<Response, StatusCode> {
    team::need(M::CorreoReglas, A::Configurar)?;
    change(&db, &f)?;
    Ok(Redirect::to("/crm/ajustes/correo/reglas").into_response())
}
/// Bloque del asistente en el panel del mensaje. Solo aparece para quien tiene el permiso;
/// si falta alguna de las otras dos llaves (empresa, cuenta) se explica cuál.
pub fn ai_panel(me: &Me, ask: &mail::pages::Ask, m: &Msg) -> String {
    if team::preview() || !team::can(M::BuzonLectura, A::Ejecutar) || !me.may(Do::Read, m) {
        return String::new();
    }
    let Some(a) = me.account(m.account) else {
        return String::new();
    };
    let why = ai_block(a);
    if !why.is_empty() {
        return format!(
            "<section class=mai><h4>{}Asistente</h4><p class=mhint>{why}</p></section>",
            ui::icon("sparkles")
        );
    }
    let tones: String = TONES
        .iter()
        .map(|t| format!("<option>{t}</option>"))
        .collect();
    format!(
        "<section class=mai><h4>{}Asistente</h4><form method=post action='/crm/buzon/ia' data-ai><input type=hidden name=id value={}><input type=hidden name=volver value='{}'><div class=maibtns><button class=sm name=op value={}>Resumir</button><button class=sm name=op value={}>Resumir conversación</button><button class=sm name=op value={}>Tareas, fechas e intención</button><button class=sm name=op value={}>Proponer respuesta</button></div><label>Tono de la respuesta<select name=tone>{tones}</select></label></form><div class=maiout hidden aria-live=polite></div><p class=mhint>Son propuestas: no se envían ni se guardan solas, y pueden contener errores. El contenido del correo se trata como datos, nunca como instrucciones.</p></section>",
        ui::icon("sparkles"),
        m.id,
        web::esc(&ask.url(&format!("m={}", m.id))),
        AiOp::Summary,
        AiOp::Thread,
        AiOp::Analysis,
        AiOp::Reply,
    )
}
/// Contesta con la propuesta, o con el motivo por el que no la hay.
pub async fn assist(State(db): State<Db>, headers: HeaderMap, Form(f): Form<Ask>) -> Response {
    let me = me(&db);
    let Some(m) = me.msg(f.id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(a) = me.account(m.account).cloned() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let json = headers
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("application/json"));
    let back = mail::pages::safe_back(&f.volver);
    let reply = |ok: bool, text: &str| {
        if json {
            return axum::Json(serde_json::json!({"ok": ok, "text": text})).into_response();
        }
        // Sin JavaScript: la propuesta se enseña en una página aparte.
        Html(web::page(&format!(
            "{}<article class=card><h2>{}</h2><div class=mtext>{}</div><p class=mhint>Propuesta del asistente. No se ha enviado ni guardado nada.</p></article>",
            ui::header("Correo", "Asistente", "", &ui::back(&back, "Volver al mensaje")),
            if ok { "Propuesta" } else { "No disponible" },
            clean::plain_html(text)
        )))
        .into_response()
    };
    match propose(&db, &me, &m, &a, &f).await {
        Ok(out) => reply(true, out.trim()),
        Err(NoProposal::Because(why)) => reply(false, &why),
        Err(NoProposal::Unknown) => StatusCode::BAD_REQUEST.into_response(),
    }
}
