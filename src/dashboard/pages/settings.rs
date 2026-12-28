//! La portada de Ajustes y las secciones que dependen del centro de mando.
use super::*;
use perms::{A, M};

/// Dirección, icono, título y explicación de un ajuste.
type Tile = (&'static str, &'static str, &'static str, &'static str);
/// Lo mismo, dicho por lo que se quiere hacer. Es la portada del nivel sencillo.
const TASKS: [Tile; 13] = [
    (
        "ajustes/empresa",
        "building-2",
        "Poner los datos de mi empresa",
        "Nombre, NIF y dirección. Salen en tus presupuestos.",
    ),
    (
        "ajustes/correo/conectar",
        "mail",
        "Conectar mi correo",
        "Para leer y contestar sin salir de aquí.",
    ),
    (
        "datos/importar?tipo=clientes",
        "file-spreadsheet",
        "Traer mis clientes de un Excel",
        "Te guiamos paso a paso y puedes deshacerlo.",
    ),
    (
        "ajustes/equipo/usuarios/nuevo",
        "user-plus",
        "Añadir a alguien",
        "Con su propia cuenta, y viendo solo lo que tú decidas.",
    ),
    (
        "ajustes/ia",
        "sparkles",
        "Conectar el asistente",
        "Para preguntarle lo que quieras de tu negocio.",
    ),
    (
        "catalogo",
        "tag",
        "Guardar mis precios",
        "Lo que vendes, con su precio, para no escribirlo cada vez.",
    ),
    (
        "ajustes/iphone",
        "smartphone",
        "Usarlo en el móvil",
        "Tenerlo como una aplicación y recibir avisos.",
    ),
    (
        "ajustes/formulario",
        "message-square",
        "Recibir los mensajes de mi web",
        "Un formulario de contacto: quien lo rellena entra aquí solo.",
    ),
    (
        "agenda/calendario",
        "calendar",
        "Ver mis citas en mi calendario",
        "En el del iPhone, en Google Calendar o en Outlook.",
    ),
    (
        "datos/exportar",
        "download",
        "Llevarme mis datos",
        "Una copia en Excel de lo que tengas aquí.",
    ),
    (
        "ajustes/copias",
        "archive",
        "Ver mis copias de seguridad",
        "Se hacen solas cada noche. Aquí está la clave que las abre.",
    ),
    (
        "cuenta",
        "circle-user",
        "Cambiar mi contraseña",
        "Y ver desde dónde has entrado.",
    ),
    (
        "nivel",
        "handshake",
        "Ver más cosas, o menos",
        "Cuánto te explica el programa y qué sale en el menú.",
    ),
];
const SECTIONS: [(&str, &[Tile]); 3] = [
    (
        "Espacio de trabajo",
        &[
            (
                "ajustes/empresa",
                "building-2",
                "Empresa",
                "Identidad, datos fiscales y remitente",
            ),
            (
                "ajustes/equipo",
                "users-round",
                "Equipo y permisos",
                "Usuarios, roles, equipos, sesiones y actividad",
            ),
            (
                "ajustes/objetivo",
                "target",
                "Objetivo mensual",
                "Meta de facturación en euros",
            ),
            (
                "catalogo",
                "tag",
                "Catálogo",
                "Productos, servicios y tarifas",
            ),
            (
                "ajustes/iphone",
                "smartphone",
                "App y avisos",
                "El CRM en tu móvil y de qué se te avisa",
            ),
            (
                "datos",
                "database",
                "Importar y exportar",
                "Excel y CSV: migración, plantillas y copias",
            ),
            (
                "nivel",
                "gauge",
                "Nivel de ayuda",
                "Qué sale en el menú y cuánto se explica",
            ),
            (
                "estreno",
                "list-checks",
                "Primeros pasos",
                "Lo que falta por dejar preparado",
            ),
        ],
    ),
    (
        "Integraciones",
        &[
            (
                "ajustes/integraciones",
                "plug",
                "Integraciones",
                "Correo, IA, calendarios y otras aplicaciones",
            ),
            (
                "ajustes/ia",
                "key-round",
                "Proveedores de IA",
                "Claves de API y proveedor de cada función",
            ),
            ("agentes", "bot", "Agentes", "Modelos, permisos y horarios"),
            (
                "ajustes/correo",
                "mail",
                "Correo",
                "Buzones conectados, acceso y sincronización",
            ),
            (
                "ajustes/mcp",
                "scroll-text",
                "Integraciones MCP",
                "Para que Claude u otra aplicación trabaje con el CRM",
            ),
        ],
    ),
    (
        "Control",
        &[
            (
                "ajustes/control",
                "shield-check",
                "Alertas y límites",
                "Fallos de automatización y consumo de IA",
            ),
            (
                "ajustes/automatizaciones",
                "workflow",
                "Automatizaciones",
                "Qué hace el programa solo, y cómo va",
            ),
            (
                "ajustes/copias",
                "archive",
                "Copias de seguridad",
                "Las que hay, su clave y cómo guardarlas fuera",
            ),
        ],
    ),
];
pub async fn settings() -> Result<Html<String>, StatusCode> {
    if team::grant().is_none() {
        return Err(StatusCode::FORBIDDEN);
    }
    // Solo aparecen los ajustes a los que el perfil puede entrar.
    let tiles = |items: &[Tile]| -> String {
        // Las copias llevan todo dentro: son solo de quien tiene la propiedad.
        let mine = |url: &str| url != "ajustes/copias" || team::owner() && !team::preview();
        let open = |url: &str| mine(url) && ui::allowed(&format!("/crm/{url}"));
        items
            .iter()
            .filter(|i| open(i.0))
            .map(|(url, glyph, title, hint)| {
                format!(
                    "<a href='/crm/{url}'>{}<b>{}</b><small>{}</small></a>",
                    ui::icon(glyph),
                    nivel::say(title),
                    nivel::say(hint)
                )
            })
            .collect()
    };
    let simple = nivel::simple();
    let mut s = ui::header(
        "Configuración",
        "Ajustes",
        if simple {
            "¿Qué quieres hacer?"
        } else {
            "Empresa, equipo, integraciones y servicios de tu espacio de trabajo."
        },
        "",
    );
    let mut every = String::new();
    for (group, items) in SECTIONS {
        let tiles = tiles(items);
        if !tiles.is_empty() {
            every += &format!("<h2>{group}</h2><div class=tiles>{tiles}</div>");
        }
    }
    s += &if simple {
        format!(
            "<div class=tiles>{}</div><details class=all><summary>Ver todos los ajustes</summary>{every}</details>",
            tiles(&TASKS)
        )
    } else {
        every
    };
    s += &format!(
        "<h2>Preferencias</h2><div class=cols><article><h2>Apariencia</h2><p>Elige el tema de la interfaz. «Auto» sigue el del dispositivo. La preferencia se guarda en este navegador.</p>{}</article><article><h2>Entorno</h2><dl class=kv><dt>Tu cuenta<dd>{} · <a href='/crm/cuenta'>Mi cuenta</a><dt>Para entrar<dd>{}<dt>Zona horaria<dd>{}<dt>PulsePyme<dd>v{}</dl></article></div>",
        ui::appearance(&ui::current()),
        esc(&team::actor()),
        if org::local() && auth::handle().is_some_and(|a| a.alone(&team::actor())) {
            "Correo y contraseña"
        } else {
            "Correo, contraseña y código de tu aplicación"
        },
        esc(&dates::place(&dates::zone())),
        env!("CARGO_PKG_VERSION")
    );
    Ok(Html(web::settings_page(&s)))
}
pub async fn section(
    State(db): State<Db>,
    axum::extract::Path(area): axum::extract::Path<String>,
) -> Result<Html<String>, StatusCode> {
    let body = match area.as_str() {
        "automatizaciones" => {
            team::need(M::Automatizaciones, A::Ver)?;
            services()
        }
        "objetivo" => {
            team::need(M::Mando, A::Configurar)?;
            goal(&db)?
        }
        _ => return Err(StatusCode::NOT_FOUND),
    };
    Ok(Html(web::settings_page(&body)))
}
fn goal(db: &Database) -> Result<String, StatusCode> {
    let head = ui::header(
        "Ajustes",
        "Objetivo mensual",
        "Meta de facturación que mide el Centro de mando.",
        "",
    );
    if !team::can(M::Mando, A::Importes) {
        return Ok(format!(
            "{head}<article id=objetivo><p>El objetivo solo lo cambia quien puede ver los importes del centro de mando.</p></article>"
        ));
    }
    let month = chrono::Local::now().format("%Y-%m").to_string();
    let goal = read(db)
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .goals
        .get(&month)
        .copied()
        .unwrap_or_default();
    Ok(format!(
        "{head}<article id=objetivo><h2>Mes de facturación · {}</h2>{FORM}<input type=hidden name=key value='{month}'><label>Objetivo en euros<input inputmode=decimal name=value placeholder='Ej. 5000' value='{}'></label><button class=primary name=op value={}>Guardar objetivo</button></form><small>Deja el importe vacío para quitar el objetivo.</small></article>",
        dates::month(&month),
        if goal > 0 {
            facturas::decimal(goal)
        } else {
            String::new()
        },
        PanelOp::Goal
    ))
}

// ── Servicios en segundo plano ──

/// Las piezas y los trabajos que vigila el arranque, tal como están ahora mismo.
fn services() -> String {
    let mut body = ui::header(
        "Ajustes",
        "Automatizaciones",
        "Lo que el programa hace solo, y cómo va.",
        &format!(
            "<a class=btn href='/crm/agentes'>{}Gestionar agentes</a>",
            ui::icon("bot")
        ),
    ) + "<article id=automatizaciones><h2>Servicios en segundo plano</h2>";
    match launch::board() {
        Some(rows) => {
            for (key, glyph) in PARTS {
                if let Some(row) = rows.get(*key) {
                    body += &part(glyph, row)
                }
            }
            if let Some(row) = rows.get(launch::OPEN) {
                body += &format!("<p class=warn>{}</p>", esc(&row.note))
            }
        }
        None => {
            body += "<p class=warn>No hay noticias del programa que vigila los servicios. Reinícialo con «pulsepyme reiniciar».</p>"
        }
    }
    body += "<small>La recepción del correo y su revisión con IA se eligen en cada cuenta.</small><a class=link href='/crm/ajustes/correo'>Ajustes del correo →</a></article>";
    body + &version()
}
/// Las que se enseñan, en este orden y con su icono.
const PARTS: &[(&str, &str)] = &[
    ("copia", "archive"),
    ("buzones", "mail"),
    ("google", "calendar"),
    ("puerta", "plug"),
    ("https", "lock"),
];
fn part(glyph: &str, row: &launch::Row) -> String {
    let at = |n: i64| {
        ui::moment(
            &chrono::DateTime::from_timestamp(n, 0)
                .unwrap_or_default()
                .to_rfc3339(),
        )
    };
    let mut info: Vec<String> = vec![];
    if !row.note.is_empty() {
        info.push(esc(&row.note))
    }
    if row.last > 0 {
        info.push(format!("Última vez · {}", at(row.last)))
    }
    if row.next > 0 {
        info.push(format!("Próxima · {}", at(row.next)))
    }
    let (label, color) = match (row.fine, row.next > 0) {
        (false, _) if row.lacks && !mail::connected() => ("Sin usar", ""),
        (false, _) => ("Revisar", "warn"),
        (true, true) => ("Programado", "on"),
        (true, false) => ("En marcha", "on"),
    };
    format!(
        "<div class='row svc'><span class='logo neutral' style='--s:22px'>{}</span><div><b>{}</b><small>{}</small></div><span class='pill {color}'>{label}</span></div>",
        ui::icon(glyph),
        esc(&row.name),
        info.join("<br>")
    )
}
/// La versión instalada y, si ha salido otra, cómo se pasa a ella.
fn version() -> String {
    let now = env!("CARGO_PKG_VERSION");
    let more = match launch::latest() {
        None => String::new(),
        Some(r) => format!(
            "<p>Ha salido la versión <b>{}</b>. <a href='{}' target=_blank rel='noopener noreferrer'>Qué cambia</a></p><p>Para instalarla, escribe en el servidor <code>pulsepyme actualizar</code>. Antes hace una copia de seguridad.</p>",
            esc(&r.version),
            esc(&r.url)
        ),
    };
    format!(
        "<article><h2>Versión del programa</h2><p>Tienes instalada la <b>{now}</b>.</p>{more}</article>"
    )
}
