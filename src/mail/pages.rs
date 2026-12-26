//! Pantallas de la bandeja: carpetas, lista compacta y lectura. También los enlaces al correo que
//! se pintan en el resto del CRM y el código con el que contesta cada negativa (`Refusal`).
//!
//! Todo se pinta en el servidor y funciona sin JavaScript (enlaces y formularios); `app.js`
//! añade la apertura sin recargar, los gestos, la selección múltiple y el refresco.
use super::act::MailOp;
use super::store::{self, Account, AccountState, Cat, Msg, OutState, Query as Find, Role, View};
use super::*;
use web::esc;

mod actions;
mod ask;
mod folders;
mod listing;
mod prefs;
mod reading;
pub use ask::Ask;
use folders::folders;
pub use listing::no_mailbox;
use listing::{list_column, rows};
pub use prefs::{Prefs, prefs};
use reading::{item_body, reading};

impl From<Refusal> for StatusCode {
    fn from(why: Refusal) -> StatusCode {
        match why {
            Refusal::Forbidden => StatusCode::FORBIDDEN,
            Refusal::Missing => StatusCode::NOT_FOUND,
            Refusal::Invalid => StatusCode::BAD_REQUEST,
            Refusal::Rejected => StatusCode::UNPROCESSABLE_ENTITY,
            Refusal::Busy => StatusCode::CONFLICT,
            Refusal::Offline => StatusCode::SERVICE_UNAVAILABLE,
            Refusal::Broken => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
/// Color de un buzón: el elegido en sus ajustes o, si no, el que sale de su dirección.
pub fn tint(a: &Account) -> String {
    if a.color.is_empty() {
        format!("--h:{}", hue(&a.address))
    } else {
        format!("--h:{};--c:{}", hue(&a.address), a.color)
    }
}
fn hue(s: &str) -> u32 {
    s.bytes()
        .fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32))
        % 360
}
fn avatar(name: &str, address: &str) -> String {
    format!(
        "<span class=mav style='--h:{}' aria-hidden=true>{}</span>",
        hue(address),
        web::initial(if name.is_empty() { address } else { name })
    )
}
/// En lugar del avatar de quien escribe, en los avisos de los servidores. Que algo haya llegado no se pinta como
/// si hubiera rebotado.
fn notice_face(tone: &str) -> String {
    let icon = match tone {
        "bad" => "mail-warning",
        "warn" => "clock",
        _ => "mail-check",
    };
    format!(
        "<span class='mav back {tone}' aria-hidden=true>{}</span>",
        ui::icon(icon)
    )
}
fn stage_badge(stage: Stage) -> String {
    let tone = match stage {
        Stage::Lead => "info",
        Stage::Deal => "warn",
        Stage::Client => "ok",
        Stage::Archived | Stage::Other(_) => "mute",
    };
    format!(
        "<i class='mtag {tone}'>{}</i>",
        esc(&nivel::say(stage.text()))
    )
}
pub fn cat_tag(m: &Msg) -> String {
    if m.cat.unset() {
        return String::new();
    }
    format!(
        "<i class='mtag cat{}' title='{}'>{}</i>",
        if m.cat_ok { "" } else { " sug" },
        if m.cat_ok {
            "Categoría confirmada"
        } else {
            "Categoría sugerida: sin confirmar"
        },
        m.cat.label()
    )
}
fn local_iso(ts: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|d| d.to_rfc3339())
        .unwrap_or_default()
}
fn addr_list(list: &[store::Addr]) -> String {
    list.iter()
        .map(|a| {
            if a.n.is_empty() {
                format!("<span class=maddr data-copy='{0}'>{0}</span>", esc(&a.a))
            } else {
                format!(
                    "<span class=maddr data-copy='{}' title='{}'>{}</span>",
                    esc(&a.a),
                    esc(&a.a),
                    esc(&a.n)
                )
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}
/// Parámetro que abre el redactor desde el buzón que se está mirando.
fn from_account(ask: &Ask) -> String {
    if ask.c != 0 {
        format!("?c={}", ask.c)
    } else {
        String::new()
    }
}
fn shell(me: &Me, ask: &Ask, prefs: &Prefs, pane: &str) -> String {
    let open = ask.m != 0 && !pane.is_empty();
    let reading = if pane.is_empty() {
        format!(
            "<div class=mblank>{}<p>Elige un correo para leerlo aquí.</p><small>Atajos: J y K para moverte, E archiva, R responde, / busca.</small></div>",
            ui::icon("mail-open")
        )
    } else {
        pane.to_owned()
    };
    let notice = match ask.aviso.as_str() {
        "" => String::new(),
        other => act::toast(&me.login, other, &ask.url("")),
    };
    format!(
        "<style>{}</style><div class='mail{}{}{}{}{}' data-url='{}' data-view='{}'>{}{}<section class=mr aria-label='Lectura' id=lectura>{reading}</section>{}<div class=mtoasts id=avisos aria-live=polite>{notice}</div></div><script>{}</script>",
        ui::MAIL.as_str(),
        if prefs.roomy { " roomy" } else { "" },
        if prefs.pane { "" } else { " nopane" },
        if prefs.wide { " wide" } else { "" },
        if prefs.slim { " slim" } else { "" },
        if open { " open" } else { "" },
        esc(&ask.url("")),
        ask.view().key(),
        folders(me, ask, prefs),
        list_column(me, ask, prefs),
        if compose::may_write() {
            format!(
                "<a class='mfab' href='/crm/buzon/redactar{}' data-compose aria-label='Redactar un correo'>{}</a>",
                from_account(ask),
                ui::icon("square-pen")
            )
        } else {
            String::new()
        },
        SCRIPT
    )
}
pub async fn inbox(
    State(db): State<Db>,
    headers: HeaderMap,
    Query(ask): Query<Ask>,
) -> Result<Html<String>, StatusCode> {
    let me = me(&db);
    let prefs = Prefs::read(&headers);
    let pane = if ask.m != 0 {
        reading(&db, &me, &ask, &prefs, ask.m)
            .await
            .ok_or(StatusCode::NOT_FOUND)?
    } else {
        String::new()
    };
    Ok(Html(web::page(&shell(&me, &ask, &prefs, &pane))))
}
/// Solo las filas (para cargar más y refrescar sin recargar la página).
pub async fn list(
    State(db): State<Db>,
    headers: HeaderMap,
    Query(ask): Query<Ask>,
) -> Html<String> {
    let me = me(&db);
    let prefs = Prefs::read(&headers);
    let (rows, total) = rows(&me, &ask, &prefs);
    Html(format!("<ul data-total={total}>{rows}</ul>"))
}
/// Estado para el refresco: versión del almacén, contadores y sincronización.
pub async fn state(State(db): State<Db>, Query(ask): Query<Ask>) -> axum::Json<serde_json::Value> {
    let me = me(&db);
    let counts = me.counts(ask.c);
    axum::Json(serde_json::json!({
        "v": store().version(),
        "n": counts.unread,
        "t": counts.total,
        "sync": me.accounts.iter().map(|a| serde_json::json!({"id": a.id, "estado": sync::status(a).1, "ocupada": sync::busy(a.id)})).collect::<Vec<_>>(),
    }))
}
/// Un mensaje: panel completo (`parcial=1`), solo su cuerpo (`parcial=2`) o la página entera.
pub async fn message(
    State(db): State<Db>,
    headers: HeaderMap,
    Path(id): Path<u64>,
    Query(mut ask): Query<Ask>,
) -> Result<Html<String>, StatusCode> {
    let me = me(&db);
    let prefs = Prefs::read(&headers);
    ask.m = id;
    if ask.parcial == 2 {
        let m = me.msg(id).ok_or(StatusCode::NOT_FOUND)?;
        let a = me.account(m.account).cloned();
        let note = match (&a, me.may(Do::Read, &m)) {
            (Some(a), true) => open::complete(&db, a, &m).await,
            _ => None,
        };
        let m = me.msg(id).ok_or(StatusCode::NOT_FOUND)?;
        return Ok(Html(item_body(
            &me,
            &ask,
            &m,
            a.as_ref(),
            me.may(Do::Read, &m),
            note.as_deref(),
        )));
    }
    let pane = reading(&db, &me, &ask, &prefs, id)
        .await
        .ok_or(StatusCode::NOT_FOUND)?;
    if ask.parcial == 1 {
        return Ok(Html(pane));
    }
    Ok(Html(web::page(&shell(&me, &ask, &prefs, &pane))))
}
/// Política del marco que enseña el HTML de un correo: sin guiones, sin formularios, sin
/// conexiones; imágenes del propio CRM y, solo si la persona lo pide, externas por HTTPS.
pub fn frame_policy(images: bool) -> String {
    format!(
        "default-src 'none'; img-src 'self' data:{}; style-src 'unsafe-inline'; font-src 'none'; form-action 'none'; frame-ancestors 'self'; base-uri 'none'; sandbox allow-same-origin allow-popups allow-popups-to-escape-sandbox",
        if images { " https:" } else { "" }
    )
}
/// HTML saneado del mensaje, para el marco aislado.
pub async fn frame(State(db): State<Db>, Path(id): Path<u64>, Query(ask): Query<Ask>) -> Response {
    let me = me(&db);
    let Some(m) = me.msg(id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if !me.may(Do::Read, &m) {
        return StatusCode::FORBIDDEN.into_response();
    }
    let body = store().body(id).unwrap_or_default();
    let images = ask.img == 1;
    let safe = clean::safe_html(&body.html, id, &body.atts, images);
    (
        [
            ("content-security-policy", frame_policy(images)),
            ("x-pul-marco", "1".to_owned()),
        ],
        Html(safe.html),
    )
        .into_response()
}
/// Versión para imprimir: cabeceras y contenido, sin la interfaz.
pub async fn print(
    State(db): State<Db>,
    Path(id): Path<u64>,
    Query(ask): Query<Ask>,
) -> Result<Html<String>, StatusCode> {
    let me = me(&db);
    let m = me.msg(id).ok_or(StatusCode::NOT_FOUND)?;
    if !me.may(Do::Read, &m) {
        return Err(StatusCode::FORBIDDEN);
    }
    let body = store().body(id).unwrap_or_default();
    let content = if body.html.trim().is_empty() {
        format!("<div class=mtext>{}</div>", clean::plain_html(&body.text))
    } else {
        format!(
            "<iframe class=mframe title='Contenido del mensaje' sandbox='allow-same-origin' src='/crm/buzon/m/{id}/marco{}'></iframe>",
            if ask.img == 1 { "?img=1" } else { "" }
        )
    };
    let atts: String = body
        .atts
        .iter()
        .filter(|a| !a.inline)
        .map(|a| {
            format!(
                "<li>{} · {}</li>",
                esc(&files::safe_name(&a.name)),
                size(a.size as u64)
            )
        })
        .collect();
    Ok(Html(format!(
        "{}<style>{}</style><body class=mprint><main><h1>{}</h1><dl class=mhdr><dt>De<dd>{} &lt;{}&gt;<dt>Para<dd>{}{}<dt>Fecha<dd>{}</dl>{content}{}<p class=mprintbar><button type=button data-print>Imprimir</button></p></main><script>{}</script></body></html>",
        ui::open(&format!(
            "{} · Imprimir",
            if m.subject.is_empty() {
                "Mensaje"
            } else {
                &m.subject
            }
        )),
        ui::MAIL.as_str(),
        if m.subject.is_empty() {
            "(sin asunto)".to_owned()
        } else {
            esc(&m.subject)
        },
        esc(m.from.label()),
        esc(&m.from.a),
        addr_list(&m.to),
        if m.cc.is_empty() {
            String::new()
        } else {
            format!("<dt>CC<dd>{}", addr_list(&m.cc))
        },
        when_full(m.date),
        if atts.is_empty() {
            String::new()
        } else {
            format!("<h3>Adjuntos</h3><ul>{atts}</ul>")
        },
        SCRIPT
    )))
}
/// Exporta a CSV lo que muestra la consulta (hasta 5.000 mensajes), sin cuerpos.
pub async fn export(
    State(db): State<Db>,
    headers: HeaderMap,
    Query(ask): Query<Ask>,
) -> Result<Response, StatusCode> {
    team::need(M::Buzon, A::Exportar)?;
    if team::preview() {
        return Err(StatusCode::FORBIDDEN);
    }
    let me = me(&db);
    let mut prefs = Prefs::read(&headers);
    prefs.threads = false;
    let q = ask.find(&prefs);
    let out = export::table(&db, &me, &q, ask.base());
    Ok((
        [
            ("content-type", "text/csv; charset=utf-8"),
            (
                "content-disposition",
                "attachment; filename=\"correos.csv\"",
            ),
        ],
        out,
    )
        .into_response())
}
fn back(url: &str) -> String {
    if (url == "/crm/buzon" || url.starts_with("/crm/buzon?") || url.starts_with("/crm/buzon/"))
        && !url.contains("//")
        && url.len() < 600
        && url.bytes().all(|b| b.is_ascii_graphic() && b != b'\\')
    {
        url.to_owned()
    } else {
        "/crm/buzon".into()
    }
}
pub fn safe_back(url: &str) -> String {
    back(url)
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Saved {
    nombre: String,
    consulta: String,
    quitar: String,
}
pub async fn search_save(
    State(db): State<Db>,
    Form(f): Form<Saved>,
) -> Result<Redirect, StatusCode> {
    let me = me(&db);
    if me.login.is_empty() || team::preview() {
        return Err(StatusCode::FORBIDDEN);
    }
    searches::save(&me.login, &f.nombre, &f.consulta, &f.quitar)?;
    Ok(Redirect::to(&if f.quitar.is_empty() {
        format!("/crm/buzon?{}", f.consulta.trim())
    } else {
        "/crm/buzon".into()
    }))
}
/// Enlace «Escribir correo» a una ficha desde cualquier pantalla del CRM (ficha,
/// presupuesto, proyecto, contrato). Vacío si el correo no está disponible o
/// el perfil no permite redactar: el servidor vuelve a comprobarlo al abrir el redactor.
pub fn write_link(contact: u64, subject: &str, class: &str) -> String {
    if !ready() || !ui::allowed("/crm/buzon/redactar") || writers().is_empty() {
        return String::new();
    }
    let subject: String = subject
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!(
        "<a class='{class}' href='/crm/buzon/redactar?ct={contact}{}'>{}Escribir correo</a>",
        if subject.is_empty() {
            String::new()
        } else {
            format!("&asunto={subject}")
        },
        ui::icon("mail")
    )
}
/// En Inicio, las cuentas que han dejado de funcionar: mientras tanto no entra ni sale nada por ellas.
pub fn cut_off(db: &Database) -> String {
    if !ready() {
        return String::new();
    }
    let row = |x: &setup::CutOff| {
        let text = format!("{}<span>{}", ui::icon("cloud-off"), esc(&x.text));
        match &x.fix {
            Some(to) => format!(
                "<a class='reviewlink bad' href='{}'>{text} · Volver a conectar</span> →</a>",
                esc(to)
            ),
            None => format!(
                "<p class='reviewlink bad'>{text} · Avisa a quien administra el CRM</span></p>"
            ),
        }
    };
    setup::cut_off(&me(db)).iter().map(row).collect()
}
/// ¿Puede la persona empezar un correo a esta ficha? Si además puede enviarlo lo dice el redactor.
pub fn writes_to(c: &Contact) -> bool {
    ready()
        && compose::may(compose::Kind::New)
        && team::on(M::Correo, A::Ver, c)
        && !writers().is_empty()
}
/// Enlaces de la ficha al correo: el redactor y lo que hay suyo en la bandeja.
pub fn card_links(c: &Contact) -> String {
    let contact = c.id;
    let write = if writes_to(c) {
        write_link(contact, "", "btn sm")
    } else {
        String::new()
    };
    let see = if ready() && ui::allowed("/crm/buzon") {
        format!(
            "<a class='btn ghost sm' href='/crm/buzon?ct={contact}'>{}Ver su correo</a>",
            ui::icon("inbox")
        )
    } else {
        String::new()
    };
    if write.is_empty() && see.is_empty() {
        String::new()
    } else {
        format!("<p class=toolbar>{write}{see}</p>")
    }
}
