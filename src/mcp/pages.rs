//! Pantalla de las claves de los conectores. Lo que contesta el conector está en `rpc`.
use super::*;
use web::esc;

mod rpc;
pub(super) use rpc::endpoint;

const PAGE: &str = "/crm/ajustes/mcp";
impl From<Refusal> for StatusCode {
    fn from(why: Refusal) -> Self {
        match why {
            Refusal::Missing => StatusCode::NOT_FOUND,
            Refusal::Forbidden => StatusCode::FORBIDDEN,
            Refusal::Changed => StatusCode::CONFLICT,
            Refusal::Invalid => StatusCode::BAD_REQUEST,
            Refusal::Failed => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}
fn origin() -> String {
    env::var("CRM_MCP_ORIGIN").unwrap_or_default()
}
fn display_url() -> String {
    let o = origin();
    let url = if o.is_empty() {
        "Sin configurar".into()
    } else {
        format!("{}/mcp", esc(&o))
    };
    url
}
fn controls(key: Option<&Key>) -> String {
    let mut s = format!(
        "<form method=post action='{PAGE}' autocomplete=off><input type=hidden name=id value='{}'>",
        key.map_or("", |k| k.id.as_str())
    );
    if key.is_none() {
        s += "<label class=wide>Nombre de la conexión<input name=label required maxlength=50 value='Claude'></label>"
    }
    s += "<fieldset class=wide><legend>Lectura</legend>";
    for (scope, label, _) in SCOPES {
        if ADMIN.contains(scope) && !team::can(M::Usuarios, A::Ver) {
            continue;
        }
        if *scope == "team_read" {
            s += "</fieldset><fieldset class=wide><legend>Administración del equipo · desactivado por defecto</legend><small>Actívalo solo si necesitas consultar el equipo desde el conector. Ningún cambio se aplica desde fuera: queda como solicitud pendiente en Equipo y permisos y hay que aprobarla dentro del CRM. Activarlo pide tu código del autenticador.</small>"
        }
        if *scope == "create" {
            s += "</fieldset><fieldset class=wide><legend>Escritura opcional</legend><small>Mover proyectos, cancelar seguimientos y ejecutar agentes requieren autorización de un solo uso aquí. Las demás operaciones habilitadas son directas. Las claves nuevas o regeneradas vencen a los 90 días.</small>"
        }
        let checked = if key.map_or(*scope == "metrics", |k| k.scopes.iter().any(|s| s == scope)) {
            "checked"
        } else {
            ""
        };
        s += &format!("<label><input type=checkbox name={scope} {checked}> {label}</label>");
    }
    s += "</fieldset>";
    if team::can(M::Usuarios, A::Ver) {
        let hint = "Solo para permisos de administración.";
        s += &auth::proof("Código del autenticador", hint)
    }
    let (op, label) = if key.is_none() {
        (KeyOp::Create, "Generar clave")
    } else {
        (KeyOp::Save, "Guardar permisos")
    };
    s + &format!("<button name=op value={op}>{label}</button></form>")
}
pub async fn page(
    axum::Extension(access): axum::Extension<Arc<auth::Access>>,
) -> Result<Html<String>, StatusCode> {
    if !team::can(perms::M::Mcp, perms::A::Ver) {
        return Err(StatusCode::FORBIDDEN);
    }
    let reg = Registry::load(&access)?;
    let url = display_url();
    let logo = brand::logo("mcp", 24);
    let mut s = format!(
        "<div class=bots><div class=ph><div><small class=eyebrow>Ajustes</small><h1>Integraciones MCP</h1><p>MCP es la forma en que otra aplicación, como Claude, consulta el CRM y trabaja con él. Cada una entra con su propia clave y solo puede hacer lo que marques.</p></div></div><article><h2>{logo}Conectar una aplicación</h2><label>Dirección que te pedirá la aplicación<input readonly value='{url}'></label><p>En Claude, al añadir el conector, elige «API key» y «Authorization: Bearer»: así es como la aplicación enseña la clave en cada petición. Pega solo la clave, sin escribir «Bearer» delante. Crea una distinta para cada aplicación.</p><small>Cada clave actúa en nombre de quien la crea y nunca puede más que esa persona: se aplican a la vez sus permisos, el alcance de sus registros y lo que marques aquí. Si esa persona pierde un permiso o se suspende su cuenta, el conector lo pierde en el acto.</small></article>"
    );
    let me = team::login();
    let manage = team::can(M::Mcp, A::Configurar) && !team::preview();
    if manage {
        s += &format!(
            "<article><details {}><summary>Nueva conexión</summary>{}</details></article>",
            if reg.keys.is_empty() { "open" } else { "" },
            controls(None),
        );
    }
    s += &format!("<h2>Conexiones activas · {}</h2>", reg.keys.len());
    for k in &reg.keys {
        let mine = k.owner == me;
        let live = holder(k);
        if mine && manage {
            s += &format!(
                "<p><b>{}</b> · Vencimiento de la clave: {}</p>",
                esc(&k.label),
                esc(&people::when(k.expires))
            );
            if live.is_some() {
                for p in k
                    .pending
                    .iter()
                    .filter(|p| p.until > Utc::now().timestamp())
                {
                    let title = match p.name.as_str() {
                        "mover_proyecto" => "Mover proyecto",
                        "cancelar_seguimiento" => "Cancelar seguimiento",
                        "ejecutar_agente" => "Ejecutar agente (puede consumir cuota)",
                        _ => continue,
                    };
                    s += &format!(
                        "<article><h3>{title}</h3><p>Petición de {} · vence {}</p><p style='overflow-wrap:anywhere'>{}</p><form method=post action='{PAGE}'><input type=hidden name=id value='{}'>",
                        esc(&k.label),
                        people::when(p.until),
                        esc(&p.args.to_string()),
                        esc(&p.id)
                    );
                    if p.approved {
                        s += "<p>Autorizada una vez. Repite la misma solicitud desde el conector.</p>";
                    } else {
                        s += &format!(
                            "<p>Si la autorizas, el conector deberá repetir la misma solicitud antes de que venza.</p><button name=op value={}>Autorizar una vez</button>",
                            KeyOp::Allow
                        );
                    }
                    s += &format!(
                        "<button name=op value={}>Descartar</button></form></article>",
                        KeyOp::Deny
                    );
                }
            }
        }
        let usable = live.as_ref().map_or(0, |g| {
            SCOPES
                .iter()
                .filter(|(scope, _, tools)| {
                    k.scopes.iter().any(|x| x == scope) && tools.iter().any(|t| permitted(g, t))
                })
                .count()
        });
        let state = match &live {
            None => format!(
                " · {}",
                ui::badge("warn", "En pausa: su titular ya no puede usar conectores")
            ),
            Some(_) if usable < k.scopes.len() => format!(
                " · {} de {} permisos en uso: los demás superan lo que puede su titular",
                usable,
                k.scopes.len()
            ),
            Some(_) => String::new(),
        };
        s += &format!(
            "<article><h2>{}</h2><small>{} · Actúa en nombre de {} · {}{state}</small>",
            esc(&k.label),
            ui::moment(&k.created),
            esc(&org::name_of(&k.owner)),
            import::wizard::plural(k.scopes.len(), "permiso", "permisos"),
        );
        if manage && mine {
            s += &format!(
                "<details><summary>Ver y editar permisos</summary>{}</details>",
                controls(Some(k))
            );
        } else {
            let list: String = SCOPES
                .iter()
                .filter(|(scope, _, _)| k.scopes.iter().any(|x| x == scope))
                .map(|(_, label, _)| format!("<li>{label}</li>"))
                .collect();
            s += &format!(
                "<details><summary>Ver permisos</summary><ul>{list}</ul><small>Solo su titular puede cambiarlos o regenerar la clave.</small></details>"
            );
        }
        if manage {
            s += &format!(
                "<details><summary>{}</summary><form method=post action='{PAGE}'><input type=hidden name=id value='{}'><label class=wide><input type=checkbox name=confirm required> Confirmo que la clave actual deja de valer ahora mismo</label>{}<button class=danger name=op value={}>Revocar</button></form></details>",
                if mine {
                    "Regenerar o revocar"
                } else {
                    "Revocar"
                },
                k.id,
                if mine {
                    format!("<button name=op value={}>Regenerar</button>", KeyOp::Rotate)
                } else {
                    String::new()
                },
                KeyOp::Revoke,
            );
        }
        s += "</article>";
    }
    s += "<article><h2>Actividad reciente</h2><small>Últimos 100 eventos. Sin claves, argumentos ni resultados.</small>";
    for line in &reg.log {
        s += &format!("<div class=row><small>{}</small></div>", ui::told(line).0)
    }
    Ok(Html(web::settings_page(&(s + "</article></div>"))))
}
pub async fn edit(
    State(db): State<Db>,
    axum::Extension(access): axum::Extension<Arc<auth::Access>>,
    headers: HeaderMap,
    Form(f): Form<Edit>,
) -> Result<Response, StatusCode> {
    if !team::can(M::Mcp, A::Configurar) || team::preview() || team::agent() {
        return Err(StatusCode::FORBIDDEN);
    }
    let me = team::login();
    let reg = Registry::load(&access)?;
    if matches!(f.op, KeyOp::Allow | KeyOp::Deny) {
        decide(&db, &access, reg, &me, &f)?;
        return Ok(Redirect::to(PAGE).into_response());
    }
    // El segundo factor depende de la sesión del navegador: se comprueba aquí, y solo si hace falta.
    let proven = needs_proof(&reg, &f) && access.elevated(&me, &headers, &f.codigo).await;
    // Comprobar una contraseña tarda: entre medias ha podido cambiar otra clave.
    let reg = Registry::load(&access)?;
    match apply(&db, &access, reg, &me, &f, proven) {
        Ok(done) => Ok(match done.secret {
            Some(secret) => shown_once(&done.label, &secret),
            None => Redirect::to(PAGE).into_response(),
        }),
        Err(Halt::Refused(why)) => Err(why.into()),
        Err(Halt::Again(msg)) => Ok(web::wrong("", msg).into_response()),
    }
}
fn shown_once(label: &str, secret: &str) -> Response {
    let url = display_url();
    Html(web::settings_page(&format!("<article><h1>Clave de {}</h1><p>Cópiala ahora. No podrás volver a verla. No la envíes por chat.</p><label>Clave API<input readonly autocomplete=off spellcheck=false value='{secret}'></label><p>En Claude, elige «Authorization: Bearer», pega la clave y usa esta dirección:</p><code>{url}</code><p><a class=btn href='{PAGE}'>He guardado la clave</a></p></article>",esc(label)))).into_response()
}
