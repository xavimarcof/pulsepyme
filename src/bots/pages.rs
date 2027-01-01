//! Los agentes: su ficha, sus informes y el webhook por el que se les llama.
use super::ops::{BotOp, FormData, carry_out};
use super::*;
use web::esc;

pub async fn reports(
    State(db): State<Db>,
    Extension(hub): Extension<Arc<Hub>>,
) -> Result<Html<String>, StatusCode> {
    if !team::can(perms::M::Agentes, perms::A::Informes)
        || !team::grant().is_some_and(|g| g.company_reports())
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let items = hub
        .items
        .lock()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let mut s = format!(
        "<div class=bots>{}<article class=review><h2>{}Recepcionista</h2><p>Lee lo que llega a los buzones en los que lo actives y prepara propuestas. Nada se envía sin tu confirmación.</p><div class=links><a class=link href='/crm/revisar'>Revisar propuestas de correo →</a><a class=link href='/crm/ajustes/correo'>Elegir los buzones →</a></div></article>",
        crate::ui::header(
            "Inteligencia artificial",
            "Informes de IA",
            "Últimos resultados de cada agente y propuestas que esperan tu decisión.",
            &format!(
                "<a class=btn href='/crm/agentes'>{}Configurar agentes</a>",
                crate::ui::icon("settings")
            ),
        ),
        crate::ui::icon("sparkles")
    );
    if items.is_empty() {
        s += &format!(
            "<article>{}</article>",
            crate::ui::empty(
                "bot",
                "Aún no hay agentes",
                "Crea un agente para recibir informes y propuestas periódicas.",
                "<a class='btn primary' href='/crm/agentes'>Crear agente</a>"
            )
        )
    }
    s += "<div class=cols>";
    for b in items.iter() {
        s += &format!(
            "<article><div class=cardhead><h2>{}{}</h2>{}</div>",
            crate::ui::icon("bot"),
            esc(&b.name),
            state(b)
        );
        if b.next > 0 {
            s += &format!("<small>Próxima ejecución · {}</small>", dates::at(b.next))
        }
        if b.runs.is_empty() {
            s += "<p>Aún no hay resultados.</p>"
        } else {
            s += &render_runs(&db, b, 1)
        }
        s += &format!(
            "<a class=link href='/crm/agentes#bot-{}'>Configuración e historial →</a></article>",
            b.id
        );
    }
    Ok(Html(web::page(&(s + "</div></div>"))))
}
/// Estado visible de un agente.
fn state(b: &Bot) -> String {
    let activity = b.activity();
    let tone = match activity {
        Activity::Running => "ai dot live",
        Activity::Active => "ok dot",
        Activity::Paused => "",
    };
    crate::ui::badge(tone, activity.label())
}
fn render_runs(db: &Database, b: &Bot, limit: usize) -> String {
    let mut out = String::new();
    for (n, r) in b.runs.iter().take(limit).enumerate() {
        let open = if n == 0 { " open" } else { "" };
        out += &format!(
            "<details{open}><summary>{} · {} · {}</summary><p>{}</p>",
            dates::at(r.time),
            esc(r.source.text()),
            esc(r.status.text()),
            esc(&r.answer)
        );
        if let Some(who) = b.relief(r) {
            // Quien sigue la lista no tiene proveedor propio al que relevar.
            let instead = if b.api.url == ia::COMPANY {
                String::new()
            } else {
                format!(" en lugar de {}", esc(&own_name(b)))
            };
            out += &format!("<p class=muted>Contestó {}{instead}.</p>", esc(who))
        }
        if n == 0
            && let Some(v) = &r.suggestion
            && let Some(id) = v["id"].as_u64()
            && let Ok(c) = web::find(db, id)
            && b.includes(&c)
            && (b.job != Job::Quote || team::on(perms::M::Presupuestos, perms::A::Crear, &c))
            && (b.scope == Scope::All
                || dashboard::read(db).is_ok_and(|s| !s.optouts.has(&c.email)))
        {
            if b.job == Job::Quote {
                let product = &v["producto"];
                let pid = product["id"].as_u64().unwrap_or_default();
                if let Ok(products) = sales::catalog(db)
                    && let Some(p) = products
                        .iter()
                        .find(|p| p.active && p.id == pid && json!(p) == *product)
                {
                    let units = v["unidades"].as_i64().unwrap_or_default();
                    // Ya se ha creado: con el mismo botón saldría otro igual.
                    if c.quotes.iter().any(|q| {
                        q.status == QuoteStatus::Draft && q.item == p.name && q.qty == units
                    }) {
                        out += &format!(
                            "<p class=muted>{} ya tiene ese borrador.</p></details>",
                            esc(&c.name)
                        );
                        continue;
                    }
                    out += &format!(
                        "<h2>{}</h2><p>{} · {} + {} % IVA</p>{}<input type=hidden name=product value={pid}><label>Unidades<input required type=number min=1 max=10000 name=qty value='{}'></label><button>Crear borrador</button></form>",
                        esc(&c.name),
                        esc(&p.name),
                        web::money(p.unit),
                        p.rate,
                        web::start(id, Op::Quote),
                        v["unidades"]
                    );
                } else {
                    out += "<p>Tarifa modificada. Solicita otra propuesta.</p>"
                }
            } else {
                out += &chat::bot_proposal(c, b.job, v);
            }
        }
        out += "</details>";
    }
    out
}
/// El proveedor elegido en el agente, dicho para una persona.
fn own_name(b: &Bot) -> String {
    match b.api.kind {
        Kind::Central => ia::name_of(&b.api.url).to_owned(),
        _ => "la clave propia del agente".to_owned(),
    }
}
/// Qué pasa cuando el proveedor elegido no puede contestar.
fn relay_note() -> String {
    let list = ia::order_names();
    let text = if list.is_empty() {
        "Todavía no hay ningún proveedor conectado en Ajustes: conecta uno o ponle al agente su propia clave.".into()
    } else {
        format!(
            "Si no puede contestar, lo hace la lista de la empresa, que recibe los mismos datos: {}. Con clave propia del agente no hay relevo: solo contesta la suya.",
            esc(&list)
        )
    };
    let link = if crate::ui::allowed("/crm/ajustes/ia") {
        " <a class=und href='/crm/ajustes/ia#orden'>Orden de los proveedores</a>"
    } else {
        ""
    };
    format!("<small class=wide>{text}{link}</small>")
}
const FORM: &str = "<form method=post action='/crm/agentes' autocomplete=off>";
fn select<T: PartialEq + std::fmt::Display>(
    name: &str,
    title: &str,
    current: T,
    options: &[(T, &str)],
) -> String {
    let mut s = format!("<label class=wide>{title}<select name={name}>");
    for (k, v) in options {
        s += &format!(
            "<option value='{k}' {}>{v}</option>",
            if current == *k { "selected" } else { "" }
        )
    }
    s + "</select></label>"
}
fn editor(b: &Bot) -> String {
    let mut s = format!(
        "{FORM}<input type=hidden name=id value={}><input type=hidden name=revision value={}><label class=wide>Nombre del agente<input required name=name maxlength=100 value='{}' placeholder='Ej. Seguimiento comercial'></label>",
        b.id,
        b.revision,
        esc(&b.name)
    );
    // Primero los proveedores conectados en Ajustes: no hay que volver a escribir la clave.
    let central: Vec<(String, String)> = ia::connected()
        .into_iter()
        .map(|(k, n)| (format!("central:{k}"), format!("{n} · clave de la empresa")))
        .collect();
    let company = format!("central:{}", ia::COMPANY);
    let current = if b.api.kind == Kind::Central {
        format!("central:{}", b.api.url)
    } else if b.id == 0 {
        ia::own(ia::Use::Agents).map_or(company.clone(), |k| format!("central:{k}"))
    } else {
        b.api.kind.text().to_owned()
    };
    let mut kinds: Vec<(&str, &str)> = vec![(&company, "La lista de la empresa, por su orden")];
    kinds.extend(central.iter().map(|(k, n)| (k.as_str(), n.as_str())));
    kinds.extend([
        (Kind::OpenAi.text(), "OpenAI · clave propia del agente"),
        (
            Kind::Responses.text(),
            "OpenAI Responses · clave propia del agente",
        ),
        (
            Kind::Anthropic.text(),
            "Anthropic Claude · clave propia del agente",
        ),
        (
            Kind::Gemini.text(),
            "Google Gemini · clave propia del agente",
        ),
        (
            Kind::Compatible.text(),
            "Compatible con OpenAI · clave propia",
        ),
        (Kind::Custom.text(), "API JSON personalizada"),
    ]);
    s += &select("kind", "Proveedor", current.as_str(), &kinds);
    s += &relay_note();
    s += &format!(
        "<label class=external>Modelo<input name=model maxlength=160 value='{}' placeholder='Identificador del proveedor'></label><label class=ownkey>Clave API<input type=password name=secret autocomplete=off maxlength=4096 placeholder='{}'></label>",
        esc(&b.api.model),
        if b.id == 0 {
            "Se guardará cifrada"
        } else {
            "Vacío para mantener la clave"
        },
    );
    let open = if matches!(b.api.kind, Kind::Compatible | Kind::Custom) {
        " open"
    } else {
        ""
    };
    s += &format!(
        r#"<details class='ownkey wide'{open}><summary>Destino compatible o API personalizada</summary><label>URL HTTPS completa<input type=url name=url value='{}' placeholder='https://api.ejemplo.com/v1/chat/completions'></label><p>Solo para API personalizada</p><label>Autenticación<input name=header value='{}' placeholder='bearer, api-key o X-Api-Key'></label><label>Plantilla de solicitud JSON<textarea rows=4 name=template maxlength=6000 placeholder='{{"model":"$model","input":"$prompt"}}'>{}</textarea></label><label>Ruta JSON Pointer del texto<input name=pointer value='{}' placeholder='/result/text'></label><small>Usa "$prompt" y "$model" como valores JSON. Solo POST HTTPS público, puerto 443. Nunca incluyas claves en la URL o en la plantilla.</small></details>"#,
        esc(&b.api.url),
        esc(&b.api.header),
        esc(&b.api.template),
        esc(&b.api.pointer)
    );
    s += &select(
        "job",
        "Función",
        b.job,
        &[
            (Job::Report, "Analizar y generar un informe"),
            (Job::Note, "Proponer una nota · Contactos"),
            (Job::Task, "Proponer seguimiento · Contactos y agenda"),
            (Job::Mail, "Redactar un correo · Contactos"),
            (
                Job::Quote,
                "Proponer presupuesto · Contactos, catálogo y presupuestos",
            ),
        ],
    );
    s += &select(
        "scope",
        "Filtrar fichas",
        b.scope,
        &[
            (Scope::All, "Todas las activas"),
            (Scope::Leads, "Leads y oportunidades"),
            (Scope::Clients, "Clientes con ventas aceptadas"),
            (Scope::Follow, "Seguimientos y ofertas"),
        ],
    );
    s += &format!(
        "<label class=wide>Instrucciones y estilo<textarea name=instructions rows=5 required maxlength=6000 placeholder='Indica qué tiene que hacer, cómo y qué debe evitar.'>{}</textarea></label><fieldset class=wide><legend>Acceso de lectura</legend><small>Solo los módulos marcados se envían al proveedor. Los filtros específicos excluyen bajas y negativas y requieren Tablero. Para ventas aceptadas activa Presupuestos. Para seguimientos activa Agenda y Presupuestos. Catálogo y facturación se consultan por separado. Los textos libres pueden contener datos personales.</small>",
        esc(&b.instructions)
    );
    for (k, label) in MODULES {
        s += &format!(
            "<label><input type=checkbox name={k} {}> {label}</label>",
            if b.has(k) { "checked" } else { "" }
        );
    }
    s += "</fieldset>";
    s += &select(
        "mode",
        "Activación",
        b.mode,
        &[
            (Mode::Manual, "Solo manual"),
            (Mode::Interval, "Cada cierto número de minutos"),
            (Mode::Daily, "Cada día"),
            (Mode::Weekdays, "Lunes a viernes"),
            (Mode::Webhook, "Cuando avise otra aplicación (webhook)"),
        ],
    );
    s += &format!(
        "<label class='interval wide'>Intervalo en minutos<input inputmode=numeric name=interval value='{}'></label><label class='daily wide'>Hora<input type=time name=hour value='{}'><small>La de tu empresa.</small></label><small class='hookinfo wide'>Otra aplicación de tu red privada pondrá en marcha el agente llamando a su dirección. Después de guardar, genera su clave y actívalo.</small><small class=wide>Al guardar se pausa el agente y se borra su historial anterior. El proveedor puede cobrar por cada ejecución.</small><button name=op value={save}>Guardar en pausa</button></form>",
        if b.interval > 0 { b.interval } else { 60 },
        if b.hour.is_empty() {
            "08:00".to_owned()
        } else {
            esc(&b.hour)
        },
        save = BotOp::Save
    );
    s
}
/// Logotipo del proveedor que usa el agente.
fn mark(b: &Bot) -> String {
    let key = match b.api.kind {
        Kind::Central => ia::logo_of(&b.api.url),
        Kind::Compatible | Kind::Custom => "",
        k => k.text(),
    };
    if key.is_empty() {
        crate::ui::icon("bot")
    } else {
        brand::logo(key, 22)
    }
}
fn button(b: &Bot, op: BotOp, label: &str) -> String {
    format!(
        "{FORM}<input type=hidden name=id value={}><input type=hidden name=revision value={}><button name=op value={op}>{}{label}</button></form>",
        b.id,
        b.revision,
        match op {
            BotOp::Run | BotOp::Enable => crate::ui::icon("play"),
            BotOp::Pause => crate::ui::icon("pause"),
            BotOp::Rotate => crate::ui::icon("key-round"),
            BotOp::Save | BotOp::Delete | BotOp::Unknown => String::new(),
        }
    )
}
pub async fn page(
    State(db): State<Db>,
    Extension(hub): Extension<Arc<Hub>>,
) -> Result<Html<String>, StatusCode> {
    if !team::can(perms::M::Agentes, perms::A::Ver)
        || !team::grant().is_some_and(|g| g.company_reports())
    {
        return Err(StatusCode::FORBIDDEN);
    }
    let items = hub
        .items
        .lock()
        .map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let mut s = format!(
        "<div class=bots>{}<article><details><summary>Crear agente</summary>",
        crate::ui::header(
            "Inteligencia artificial",
            "Agentes",
            "Cada agente usa una clave guardada en Ajustes o una propia. Cada ejecución genera un informe o una propuesta. Los cambios y envíos requieren tu confirmación.",
            &format!(
                "<a class=btn href='/crm/ajustes/ia'>{}Proveedores de IA</a><a class=btn href='/crm/equipo-ia'>{}Informes y propuestas</a>",
                crate::ui::icon("key-round"),
                crate::ui::icon("sparkles")
            ),
        )
    );
    s += &editor(&Bot::default());
    s += "</details></article><div class=cols>";
    for b in items.iter().rev() {
        let schedule = match b.mode {
            Mode::Interval => format!("Cada {} min", b.interval),
            Mode::Weekdays => format!("Lunes a viernes · {}", esc(&b.hour)),
            Mode::Daily => format!("Cada día · {}", esc(&b.hour)),
            Mode::Webhook => "Cuando avise otra aplicación".into(),
            Mode::Manual | Mode::Other(_) => "Manual".into(),
        };
        s += &format!(
            "<article id='bot-{}'><div class=cardhead><h2>{}{}</h2>{}</div><p>{schedule} · {} · {} · {}</p>",
            b.id,
            mark(b),
            esc(&b.name),
            state(b),
            if b.api.model.is_empty() {
                "modelo predeterminado".into()
            } else {
                esc(&b.api.model)
            },
            esc(b.job.text()),
            import::wizard::plural(
                MODULES.iter().filter(|(k, _)| b.has(k)).count(),
                "módulo",
                "módulos"
            )
        );
        if b.next > 0 {
            s += &format!("<small>Próxima ejecución · {}</small>", dates::at(b.next))
        }
        if b.busy {
            s += &format!(
                "<a class=btn href='/crm/agentes'>{}Actualizar estado</a>",
                crate::ui::icon("refresh-cw")
            )
        } else {
            s += "<div class=botbuttons>";
            s += &button(b, BotOp::Run, "Ejecutar ahora");
            if b.mode != Mode::Manual {
                s += &if b.active {
                    button(b, BotOp::Pause, "Pausar")
                } else {
                    button(b, BotOp::Enable, "Activar")
                }
            }
            s += "</div>";
            if b.mode == Mode::Webhook {
                let origin = env::var("CRM_ORIGIN").unwrap_or_default();
                s += &format!(
                    "<details><summary>Dirección y clave para otra aplicación (webhook)</summary><code>POST {}/crm/hooks/{}</code><p>Cada vez que la otra aplicación llame a esta dirección, el agente se pondrá en marcha con el texto que le mande, de hasta 8 KB. {} esperar al menos 30 segundos entre una llamada y otra.</p><p>Para quien la programe: cabecera Authorization con la palabra Bearer y la clave, cabecera Idempotency-Key con un identificador distinto en cada llamada, cuerpo en UTF-8 y sin cookies.</p>{}</details>",
                    esc(&origin),
                    b.id,
                    if org::private() {
                        "Tiene que estar en tu red de Tailscale y"
                    } else {
                        "Tiene que"
                    },
                    button(
                        b,
                        BotOp::Rotate,
                        if b.hook_hash.is_empty() {
                            "Generar clave"
                        } else {
                            "Cambiar la clave"
                        }
                    )
                );
            }
            s += &format!(
                "<details><summary>Editar permisos y configuración</summary>{}</details>",
                editor(b)
            );
        }
        if !b.runs.is_empty() {
            s += "<h3>Últimas ejecuciones</h3>";
            s += &render_runs(&db, b, 8)
        }
        if !b.busy {
            s += &format!(
                "<details><summary>Eliminar agente</summary>{FORM}<input type=hidden name=id value={}><input type=hidden name=revision value={}><p class=wide>Se borran su configuración, su clave y su historial. No se puede deshacer.</p><label class=wide><input type=checkbox name=confirm value=yes required> Confirmo la eliminación</label><button class=danger name=op value={}>Eliminar</button></form></details>",
                b.id,
                b.revision,
                BotOp::Delete
            )
        }
        s += "</article>";
    }
    Ok(Html(web::page(&(s + "</div></div>"))))
}
pub async fn update(
    State(db): State<Db>,
    Extension(hub): Extension<Arc<Hub>>,
    Form(f): Form<FormData>,
) -> Response {
    use perms::M;
    // Un agente lee datos de toda la empresa: nunca se gestiona desde una vista previa
    // ni por iniciativa de otro agente.
    if !team::grant().is_some_and(|g| g.company_reports())
        || !team::can(M::Agentes, f.need())
        || team::preview()
        || team::agent()
    {
        return StatusCode::FORBIDDEN.into_response();
    }
    let id = match carry_out(hub, db, f) {
        Ok((id, None)) => id,
        Ok((id, Some(t))) => {
            let body = format!(
                "<h1>Clave para la otra aplicación</h1><article><p>Solo se muestra ahora. Guárdala en un sitio privado: la otra aplicación la manda, tal como está aquí, en la cabecera Authorization.</p><code>Bearer {t}</code><p><a class=btn href='/crm/agentes#bot-{id}'>Volver al agente</a></p></article>"
            );
            return Html(web::page(&body)).into_response();
        }
        Err(e) => return web::wrong("", e).into_response(),
    };
    Redirect::to(&format!("/crm/agentes#bot-{id}")).into_response()
}
pub async fn hook(
    State(db): State<Db>,
    Extension(hub): Extension<Arc<Hub>>,
    Path(id): Path<u64>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> StatusCode {
    if headers.contains_key("origin") || headers.contains_key("cookie") {
        return StatusCode::FORBIDDEN;
    }
    let Some(token) = headers
        .get("authorization")
        .and_then(|s| s.to_str().ok())
        .and_then(|s| s.strip_prefix("Bearer "))
        .filter(|s| s.len() == 43)
    else {
        return StatusCode::UNAUTHORIZED;
    };
    let hash = Sha256::digest(token.as_bytes()).to_vec();
    let valid = hub.items.lock().is_ok_and(|items| {
        items
            .iter()
            .any(|b| b.id == id && b.active && b.mode == Mode::Webhook && b.hook_hash == hash)
    });
    if !valid {
        return StatusCode::UNAUTHORIZED;
    }
    let Some(key) = headers
        .get("idempotency-key")
        .and_then(|v| v.to_str().ok())
        .filter(|v| !v.trim().is_empty() && v.len() <= 128)
    else {
        return StatusCode::BAD_REQUEST;
    };
    let Ok(data) = std::str::from_utf8(&body) else {
        return StatusCode::BAD_REQUEST;
    };
    let key = format!("{:x}", Sha256::digest(key.as_bytes()));
    match launch(hub, db, id, Source::Webhook, data.into(), Some((hash, key))) {
        Ok(()) => StatusCode::ACCEPTED,
        Err("Evento duplicado") => StatusCode::CONFLICT,
        Err(_) => StatusCode::TOO_MANY_REQUESTS,
    }
}
