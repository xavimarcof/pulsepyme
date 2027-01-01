//! La lista de conversaciones, cada conversación y su apartado en la ficha.
use super::*;
use crate::web::esc;
use axum::extract::Multipart;

mod ajustes;
pub use ajustes::{HERE as SETUP, change, page as setup_page};

pub const HERE: &str = "/crm/whatsapp";
/// Cuántos mensajes se ven de una vez, y cuántos en la ficha.
const SHOWN: usize = 60;
const GLANCE: usize = 4;

impl IntoResponse for Halt {
    fn into_response(self) -> Response {
        match self {
            Halt::Missing => StatusCode::NOT_FOUND.into_response(),
            Halt::Denied => StatusCode::FORBIDDEN.into_response(),
            Halt::No(field, why) => web::wrong(field, &why).into_response(),
            Halt::Broken => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        }
    }
}
/// Una por formulario: pulsar dos veces no manda dos mensajes.
fn stamp() -> String {
    let mut bytes = [0u8; 12];
    let _ = getrandom::getrandom(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn talk_url(id: u64) -> String {
    format!("{HERE}/{id}#ultimo")
}

// ── La lista ──

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Asked {
    q: String,
    p: usize,
    ver: String,
}
pub async fn list(State(db): State<Db>, Query(a): Query<Asked>) -> Result<Html<String>, Halt> {
    let waiting = a.ver == "sin-leer";
    let mut all = entries(&db, |t| !waiting || t.unread > 0)?;
    let query = search::Query::new(&a.q);
    all.retain(|e| query.finds_with(&[&e.who, &e.company, &e.t.name], &[&e.t.number()], &[]));
    let (page, pages) = ui::paged(a.p, all.len());
    let rows: String = (all.iter())
        .skip((page - 1) * ui::PER_PAGE)
        .take(ui::PER_PAGE)
        .map(row)
        .collect();
    let keep = if waiting { "sin-leer" } else { "" };
    let filter = |on: bool, href: &str, label: &str| {
        let now = if on { " aria-current=page" } else { "" };
        format!("<a href='{href}'{now}>{label}</a>")
    };
    let mut body = ui::header(
        "Comunicación",
        "WhatsApp",
        &match on() {
            true => esc(&setup::state_line()),
            false => {
                "Ahora no está conectado: se puede leer lo hablado, y no llega ni sale nada.".into()
            }
        },
        &if ui::allowed(SETUP) {
            format!(
                "<a class=btn href='{SETUP}'>{}Ajustes</a>",
                ui::icon("settings")
            )
        } else {
            String::new()
        },
    );
    body += &trouble(&db);
    body += &ui::finder(
        HERE,
        ("ver", keep),
        "Buscar conversación",
        "Nombre o teléfono",
        &a.q,
    );
    body += &format!(
        "<nav class=tabs aria-label='Qué conversaciones'>{}{}</nav>",
        filter(!waiting, HERE, "Todas"),
        filter(waiting, &format!("{HERE}?ver=sin-leer"), "Sin leer")
    );
    body += &if rows.is_empty() {
        let (title, text) = match (a.q.trim().is_empty(), waiting) {
            (false, _) => (
                "Nada con esa búsqueda",
                "Prueba con otra parte del nombre o del teléfono.",
            ),
            (true, true) => ("Todo leído", "No hay ninguna conversación sin leer."),
            (true, false) => (
                "Todavía no hay conversaciones",
                "Cuando alguien escriba al número de la empresa, aparecerá aquí. Para escribir tú primero, abre la ficha de un contacto.",
            ),
        };
        format!(
            "<article>{}</article>",
            ui::empty("message-square", title, text, "")
        )
    } else {
        format!("<article class=chats>{rows}</article>")
    };
    let kept = if waiting { "&amp;ver=sin-leer" } else { "" }.to_owned() + &ui::asked(&a.q);
    let count = format!("{} conversaciones", all.len());
    body += &ui::pager(HERE, &kept, (page, pages), &count);
    Ok(Html(web::page(&body)))
}
fn row(e: &Entry) -> String {
    let t = &e.t;
    let about = match (t.card, e.company.is_empty()) {
        (0, _) => " · No está en el CRM".to_owned(),
        (_, true) => String::new(),
        (_, false) => format!(" · {}", esc(&e.company)),
    };
    let fresh = match t.unread {
        0 => String::new(),
        n => ui::badge("info", &format!("{n} sin leer")),
    };
    format!(
        "<a class='row{}' href='{}'><div><b>{}</b><small>{}{about}</small><span class=hint-line>{}{}</span></div>{fresh}</a>",
        if t.unread > 0 { " fresh" } else { "" },
        talk_url(t.id),
        esc(&e.who),
        dates::at(t.last),
        if t.ours { "Vosotros: " } else { "" },
        esc(&t.hint),
    )
}
/// Lo que impide que funcione. Se dice arriba, donde se trabaja, y a todos: si no, parecería que nadie contesta.
fn trouble(db: &Database) -> String {
    let Some(f) = setup::fault(db).filter(|_| on()) else {
        return String::new();
    };
    let fix = if ui::allowed(SETUP) {
        format!(" <a href='{SETUP}'>Ver los ajustes</a>")
    } else {
        " Avisa a quien administra el CRM.".into()
    };
    format!(
        "<p role=status><span>{}.{fix}</span></p>",
        esc(f.why.trim_end_matches('.'))
    )
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Start {
    id: u64,
    nuevo: u8,
}
/// Desde una ficha: abre su conversación, o la empieza.
pub async fn act_all(State(db): State<Db>, Form(f): Form<Start>) -> Result<Redirect, Halt> {
    Ok(Redirect::to(&talk_url(begin(&db, f.id, f.nuevo == 1)?)))
}

// ── Una conversación ──

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Look {
    /// Hasta qué mensaje se quiere ver.
    antes: u64,
    /// La plantilla que se está rellenando.
    plantilla: String,
    /// Lo que se busca para decir de quién es.
    ficha: String,
}
pub async fn page(
    State(db): State<Db>,
    Path(id): Path<u64>,
    Query(q): Query<Look>,
) -> Result<Html<String>, Halt> {
    let (t, c) = open(&db, id)?;
    let before = if q.antes == 0 { u64::MAX } else { q.antes };
    let list = store::talk(&db, id, before, SHOWN)?;
    let write = may(A::Enviar, c.as_ref());
    let now = org::now();
    let name = c.as_ref().map_or_else(|| t.title(), |c| c.name.clone());
    let sub = [
        t.number(),
        if c.is_some() {
            t.name.clone()
        } else {
            String::new()
        },
    ];
    let sub: Vec<String> = (sub.iter())
        .filter(|s| !s.is_empty() && **s != name)
        .map(|s| esc(s))
        .collect();
    let mut body = format!(
        "<div class='chat wa'>{}{}{}",
        ui::back(HERE, "WhatsApp"),
        ui::header(
            "",
            &esc(&name),
            &sub.join(" · "),
            &c.as_ref().map_or_else(String::new, |c| format!(
                "<a class=btn href='/crm/f/{}'>{}Ver su ficha</a>",
                c.id,
                ui::icon("user")
            )),
        ),
        trouble(&db),
    );
    if c.is_none() {
        body += &stranger(&db, &t, &q.ficha, write)?
    }
    if list.first().is_some_and(|(seq, _)| *seq > 1) {
        body += &format!(
            "<p><a class='btn sm' href='{HERE}/{id}?antes={}'>Ver los anteriores</a></p>",
            list[0].0
        );
    }
    if list.is_empty() {
        body += "<p>Todavía no habéis hablado por WhatsApp.</p>"
    }
    let quoted = |m: &Message| {
        let of = (list.iter()).find(|(_, o)| !o.id.is_empty() && o.id == m.quote)?;
        Some(of.1.summary())
    };
    for (i, (seq, m)) in list.iter().enumerate() {
        let last = if i + 1 == list.len() {
            " id=ultimo"
        } else {
            ""
        };
        body += &bubble(id, *seq, m, quoted(m), last, write, now)
    }
    if q.antes > 0 {
        body += &format!(
            "<p><a class='btn sm' href='{}'>Ir a lo último</a></p>",
            talk_url(id)
        );
    } else if write && on() {
        body += &composer(&db, &t, c.as_ref(), &q.plantilla, now)?
    } else if write {
        body += "<p>WhatsApp no está conectado: ahora no se puede contestar.</p>"
    }
    body += &tail(&t, c.as_ref(), write);
    if q.antes == 0 {
        seen(&db, &t)?
    }
    Ok(Html(web::page(&(body + "</div>"))))
}
fn form(id: u64, op: TalkOp, inside: &str) -> String {
    format!(
        "<form method=post action='{HERE}/{id}'><input type=hidden name=op value={op}>{inside}</form>"
    )
}
/// Quien escribe no está en el CRM, o hay varias fichas con su teléfono.
fn stranger(db: &Database, t: &Thread, q: &str, write: bool) -> Result<String, Halt> {
    let id = t.id;
    let mut s = String::from(
        "<article id=quien><h2>¿Quién es?</h2><p>Esta conversación no está en ninguna ficha. Hasta que lo esté, solo la ve quien lleva las de toda la empresa.</p>",
    );
    if !write {
        return Ok(s + "</article>");
    }
    if team::can(M::Leads, A::Crear) {
        s += &form(
            id,
            TalkOp::Enroll,
            &format!(
                "<label>Nombre<input name=name required maxlength=160 value='{}'></label><button class=primary>Crear su ficha</button>",
                esc(&t.name)
            ),
        )
    }
    s += &format!(
        "<h3>Ya está en el CRM</h3><form action='{HERE}/{id}#quien' role=search><label>Buscar su ficha<input type=search name=ficha required maxlength=120 value='{}'></label><button>Buscar</button></form>",
        esc(q)
    );
    let query = search::Query::new(q);
    if !query.is_empty() {
        let found: Vec<_> = (directory::visible(db)?.into_iter())
            .filter(|r| {
                r.found(&query) && team::reach(M::Whatsapp, A::Enviar, &r.assigned, &r.shared)
            })
            .take(8)
            .collect();
        if found.is_empty() {
            s += "<p>No hay ninguna ficha con eso.</p>"
        }
        for r in found {
            let about = [&r.company, &r.phone, &r.email];
            let about: Vec<String> = (about.iter())
                .filter(|v| !v.is_empty())
                .map(|v| esc(v))
                .collect();
            s += &format!(
                "<div class=row><div><b>{}</b><small>{}</small></div>{}</div>",
                esc(&r.name),
                about.join(" · "),
                form(
                    id,
                    TalkOp::Link,
                    &format!(
                        "<input type=hidden name=card value={}><button class=sm>Es esta persona</button>",
                        r.id
                    )
                )
            );
        }
    }
    Ok(s + "</article>")
}
fn size(n: u64) -> String {
    if n < 1 << 20 {
        format!("{} KB", n.div_ceil(1024))
    } else {
        format!("{:.1} MB", n as f64 / 1_048_576.0).replace('.', ",")
    }
}
fn paper(id: u64, seq: u64, m: &Message) -> String {
    let Some(f) = &m.file else {
        return String::new();
    };
    if !f.lost.is_empty() {
        return format!("<i>{}. {}.</i>", m.kind_name(), esc(&f.lost));
    }
    if m.waits() {
        return format!("<i>{}. Se está descargando.</i>", m.kind_name());
    }
    let url = format!("{HERE}/{id}/{seq}");
    if matches!(m.kind, Kind::Image | Kind::Sticker) {
        return format!(
            "<a href='{url}'><img src='{url}?ver=1' alt='{}' loading=lazy></a>",
            m.kind_name()
        );
    }
    format!(
        "<a class=paper href='{url}'>{}{} <small>{}</small></a>",
        ui::icon("paperclip"),
        esc(if f.name.is_empty() {
            m.kind_name()
        } else {
            &f.name
        }),
        size(f.size)
    )
}
impl Message {
    fn kind_name(&self) -> &'static str {
        match self.kind {
            Kind::Image => "Foto",
            Kind::Audio => "Audio",
            Kind::Video => "Vídeo",
            Kind::Sticker => "Pegatina",
            _ => "Documento",
        }
    }
}
fn bubble(
    id: u64,
    seq: u64,
    m: &Message,
    quoted: Option<String>,
    mark: &str,
    write: bool,
    now: i64,
) -> String {
    let state = m.now(now);
    let how = match state {
        Trip::Sending => "Enviando",
        Trip::Sent => "Enviado",
        Trip::Delivered => "Entregado",
        Trip::Read => "Leído",
        Trip::Failed => "No ha llegado",
        Trip::Unsure => "No se sabe si ha llegado",
        Trip::Received | Trip::Other(_) => "",
    };
    let who = if m.out {
        org::name_of(&m.by)
    } else {
        String::new()
    };
    let head = [esc(&who), dates::at(m.at), how.to_owned()];
    let head: Vec<String> = head.into_iter().filter(|h| !h.is_empty()).collect();
    if m.kind == Kind::Notice {
        return format!(
            "<p class=wa-note{mark}><small>{} · {}</small></p>",
            esc(&m.text),
            dates::at(m.at)
        );
    }
    let text = match m.kind {
        Kind::Hidden => "<i>Ha mandado algo que WhatsApp solo deja ver en el móvil.</i>".into(),
        _ => esc(&m.text),
    };
    let quote = quoted.map_or_else(String::new, |q| format!("<q>{}</q>", esc(&q)));
    let react = match m.reaction.as_str() {
        "" => String::new(),
        r => format!("<span class=react title='Reacción'>{}</span>", esc(r)),
    };
    let side = if m.out { "bubble" } else { "bubble reply" };
    let mut s = format!(
        "<div class='{side}'{mark}><small>{}</small>{quote}{}{text}{react}</div>",
        head.join(" · "),
        paper(id, seq, m),
    );
    match state {
        Trip::Failed => {
            let retry = if write && on() {
                form(
                    id,
                    TalkOp::Again,
                    &format!(
                        "<input type=hidden name=seq value={seq}><button class=sm>Volver a intentarlo</button>"
                    ),
                )
            } else {
                String::new()
            };
            s += &format!(
                "<div class=wa-fail role=status><span>{}.</span>{retry}</div>",
                esc(m.why.trim_end_matches('.'))
            )
        }
        Trip::Unsure => {
            s += "<div class=wa-fail role=status><span>WhatsApp no ha dicho si ha salido. Antes de repetirlo, pregúntale si le ha llegado.</span></div>"
        }
        _ => {}
    }
    s
}
/// Dónde se escribe. Pasadas las 24 horas, solo las plantillas.
fn composer(
    db: &Database,
    t: &Thread,
    c: Option<&Contact>,
    mark: &str,
    now: i64,
) -> Result<String, Halt> {
    let id = t.id;
    let shelf = templates::shelf(db);
    if let Some(p) = shelf.list.iter().find(|p| p.mark() == mark && !p.odd) {
        return Ok(filling(id, p, c));
    }
    let open = t.open(now);
    let mut s = String::new();
    if open {
        s += &format!(
            "<form class=ask method=post action='{HERE}/{id}'><input type=hidden name=op value={}><input type=hidden name=key value={}><label class=wide><span class=sr>Mensaje</span><textarea name=text rows=2 required maxlength={LONG} placeholder='Escribe tu mensaje…'></textarea></label><button aria-label='Enviar' title='Enviar'>{}</button></form>",
            TalkOp::Write,
            stamp(),
            ui::icon("send")
        );
        s += &format!(
            "<p class=fine>Puedes escribirle lo que quieras hasta el {}. Después hará falta una plantilla.</p>",
            dates::said(t.heard + WINDOW)
        );
        s += &format!(
            "<details><summary>Mandar un archivo</summary><form method=post action='{HERE}/{id}/archivo' enctype='multipart/form-data'><input type=hidden name=key value={}><label class=wide>Archivo<input type=file name=file required accept='.jpg,.jpeg,.png,.pdf,.txt,.doc,.docx,.xls,.xlsx,.ppt,.pptx,.mp3,.m4a,.aac,.amr,.ogg,.mp4,.3gp'></label><label class=wide>Texto (si quieres)<input name=text maxlength={CAPTION}></label><button>Enviar archivo</button><small>Fotos de hasta 5 MB; lo demás, hasta 16 MB.</small></form></details>",
            stamp()
        );
    } else {
        s += &format!(
            "<article><h2>Para escribirle, empieza con una plantilla</h2><p>{} WhatsApp solo deja mandar entonces un mensaje que Meta haya aprobado antes. Cuando conteste, podrás escribirle lo que quieras durante 24 horas.</p>",
            if t.heard > 0 {
                "Han pasado más de 24 horas desde su último mensaje."
            } else {
                "Todavía no te ha escrito."
            }
        );
    }
    let picks = picks(db, id, &shelf, c)?;
    s += &if open {
        format!("<details><summary>Usar una plantilla</summary>{picks}</details>")
    } else {
        picks + "</article>"
    };
    Ok(s)
}
fn picks(
    db: &Database,
    id: u64,
    shelf: &templates::Shelf,
    c: Option<&Contact>,
) -> Result<String, Halt> {
    let mut s = String::new();
    if !shelf.fault.is_empty() {
        s += &format!(
            "<p role=status>No se han podido traer las plantillas: {}</p>",
            esc(&shelf.fault)
        )
    }
    let quiet = templates::refuses(db, c)?;
    let mut hidden = false;
    let mut some = false;
    for p in shelf.list.iter().filter(|p| !p.odd) {
        if quiet && p.promo {
            hidden = true;
            continue;
        }
        some = true;
        s += &format!(
            "<a class=row href='{HERE}/{id}?plantilla={}#rellenar'><div><b>{}</b><small>{}</small></div>{}</a>",
            web::urlencode(&p.mark()),
            esc(&p.name.replace('_', " ")),
            esc(&p.whole().replace('\n', " ")),
            ui::badge("", &esc(&p.lang)),
        )
    }
    if hidden {
        s += "<p>Ha pedido no recibir publicidad: las plantillas de publicidad no se ofrecen.</p>"
    }
    if !some && !hidden {
        s += "<p>No hay ninguna plantilla que se pueda usar desde aquí. Se crean en el administrador de WhatsApp de Meta, que tarda un rato en aprobarlas.</p>";
        if ui::allowed(SETUP) {
            s += &format!("<p><a href='{SETUP}'>Ver las que hay en los ajustes</a></p>")
        }
    }
    Ok(s)
}
fn filling(id: u64, p: &templates::Template, c: Option<&Contact>) -> String {
    let first = c.map(|c| c.name.split_whitespace().next().unwrap_or_default());
    let holes = p.holes();
    let fields: String = (holes.iter().enumerate())
        .map(|(i, h)| {
            // Casi siempre el primero es el nombre de la persona.
            let value = if i == 0 {
                first.unwrap_or_default()
            } else {
                ""
            };
            format!(
                "<label class=wide>{}<input name=h{i} required maxlength=600 value='{}'></label>",
                esc(h),
                esc(value)
            )
        })
        .collect();
    format!(
        "<article id=rellenar><h2>{}</h2><p class=tltext>{}</p>{}<p><a href='{HERE}/{id}#ultimo'>Elegir otra</a></p></article>",
        esc(&p.name.replace('_', " ")),
        esc(&p.whole()),
        form(
            id,
            TalkOp::Template,
            &format!(
                "<input type=hidden name=key value={}><input type=hidden name=mark value='{}'><input type=hidden name=holes value={}>{fields}<button class=primary>Enviar</button><small>Meta cobra los mensajes que se empiezan con una plantilla.</small>",
                stamp(),
                esc(&p.mark()),
                holes.len()
            )
        )
    )
}
/// Lo que casi nunca hace falta.
fn tail(t: &Thread, c: Option<&Contact>, write: bool) -> String {
    let mut s = String::new();
    if write && t.heard > 0 {
        s += &form(
            t.id,
            TalkOp::Unread,
            "<button class='sm ghost'>Dejar sin leer</button>",
        )
    }
    if write && c.is_some() {
        s += &form(
            t.id,
            TalkOp::Unlink,
            "<button class='sm ghost'>No es de esta ficha</button>",
        )
    }
    if may(A::Eliminar, c) {
        s += &format!(
            "<details><summary>Borrar la conversación</summary><p>Se borran aquí todos sus mensajes y archivos, y no se puede deshacer. En el móvil de la otra persona no cambia nada.</p>{}</details>",
            form(
                t.id,
                TalkOp::Remove,
                "<button class=danger>Borrar la conversación</button>"
            )
        )
    }
    if s.is_empty() || team::preview() {
        return String::new();
    }
    format!("<details><summary>Más</summary><div class=links>{s}</div></details>")
}
choices! {
    enum TalkOp {
        Write = "escribir",
        Template = "plantilla",
        Again = "reintentar",
        Link = "ficha",
        Unlink = "soltar",
        Enroll = "crear",
        Unread = "sin_leer",
        Remove = "borrar",
    }
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Change {
    op: TalkOp,
    key: String,
    text: String,
    seq: u64,
    card: u64,
    name: String,
    mark: String,
    /// Cuántos huecos tenía la plantilla al abrirla.
    holes: usize,
    /// Lo escrito en cada uno: `h0`, `h1`…
    #[serde(flatten)]
    rest: BTreeMap<String, String>,
}
pub async fn act(
    State(db): State<Db>,
    Path(id): Path<u64>,
    Form(f): Form<Change>,
) -> Result<Redirect, Halt> {
    let to_list = matches!(f.op, TalkOp::Unread | TalkOp::Remove);
    match f.op {
        TalkOp::Write => send(&db, id, &f.key, Say::Text(f.text)).await?,
        TalkOp::Template => {
            let hole = |i: usize| f.rest.get(&format!("h{i}")).cloned().unwrap_or_default();
            let say = Say::Template {
                holes: (0..f.holes.min(40)).map(hole).collect(),
                mark: f.mark,
            };
            send(&db, id, &f.key, say).await?
        }
        TalkOp::Again => again(&db, id, f.seq).await?,
        TalkOp::Link if f.card > 0 => link(&db, id, f.card)?,
        TalkOp::Unlink => link(&db, id, 0)?,
        TalkOp::Enroll => enroll(&db, id, &f.name)?,
        TalkOp::Unread => unsee(&db, id)?,
        TalkOp::Remove => remove(&db, id)?,
        TalkOp::Link | TalkOp::Unknown => return no("", "Esa operación no existe"),
    }
    // Quien suelta una conversación puede dejar de verla.
    let gone = to_list || open(&db, id).is_err();
    Ok(Redirect::to(&if gone { HERE.into() } else { talk_url(id) }))
}
pub async fn attach(
    State(db): State<Db>,
    Path(id): Path<u64>,
    mut form: Multipart,
) -> Result<Redirect, Halt> {
    let bad = |_| {
        Halt::No(
            "",
            "El archivo no ha llegado entero, o pesa más de 16 MB".into(),
        )
    };
    let (mut key, mut caption, mut file) = (String::new(), String::new(), None);
    while let Some(field) = form.next_field().await.map_err(bad)? {
        match field.name().unwrap_or_default() {
            "key" => key = field.text().await.map_err(bad)?,
            "text" => caption = field.text().await.map_err(bad)?,
            "file" => {
                let name = field.file_name().unwrap_or_default().to_owned();
                file = Some((name, field.bytes().await.map_err(bad)?.to_vec()))
            }
            _ => {}
        }
    }
    let Some((name, bytes)) = file else {
        return no("", "Elige un archivo");
    };
    let say = Say::File {
        name,
        bytes,
        caption,
    };
    send(&db, id, &key, say).await?;
    Ok(Redirect::to(&talk_url(id)))
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct View {
    ver: String,
}
/// Un archivo de la conversación. Solo las fotos de verdad se ven en el navegador; lo demás se descarga.
pub async fn file(
    State(db): State<Db>,
    Path((id, seq)): Path<(u64, u64)>,
    Query(v): Query<View>,
) -> Result<Response, Halt> {
    open(&db, id)?;
    let m = store::message(&db, id, seq)?.ok_or(Halt::Missing)?;
    let f = m.file.ok_or(Halt::Missing)?;
    let bytes = store::file(&db, id, seq)?.ok_or(Halt::Missing)?;
    let kind = mail::files::inspect(&f.name, &bytes);
    if !kind.risk.is_empty() {
        return Ok((
            StatusCode::FORBIDDEN,
            Html(ui::notice(
                "Archivo peligroso",
                &format!("{} El CRM no lo entrega.", esc(kind.risk)),
                &talk_url(id),
                "Volver a la conversación",
            )),
        )
            .into_response());
    }
    let show = v.ver == "1" && kind.image;
    let (mime, how) = match show {
        true => (kind.mime, "inline"),
        false => ("application/octet-stream", "attachment"),
    };
    let head = [
        ("content-type", mime.to_owned()),
        (
            "content-disposition",
            mail::files::disposition(how, &f.name),
        ),
    ];
    Ok((head, bytes).into_response())
}

// ── En la ficha ──

pub fn card(db: &Database, c: &Contact) -> String {
    if !used(db) || !may(A::Ver, Some(c)) {
        return String::new();
    }
    let write = may(A::Enviar, Some(c)) && on();
    let threads = store::threads(db).unwrap_or_default();
    let own = threads.iter().filter(|t| t.card == c.id && t.seq > 0);
    let last = own.max_by_key(|t| t.last);
    let inside = match last {
        Some(t) => {
            let list = store::talk(db, t.id, u64::MAX, GLANCE).unwrap_or_default();
            let lines: String = (list.iter())
                .map(|(_, m)| {
                    format!(
                        "<li><span>{}</span><small>{} · {}</small></li>",
                        esc(&m.summary()),
                        if m.out {
                            esc(&org::name_of(&m.by))
                        } else {
                            esc(&c.name)
                        },
                        dates::at(m.at)
                    )
                })
                .collect();
            let fresh = match t.unread {
                0 => String::new(),
                n => format!(" ({n} sin leer)"),
            };
            format!(
                "<ol class=tl>{lines}</ol><p class=toolbar><a class='btn sm' href='{}'>{}Abrir la conversación{fresh}</a></p>{}",
                talk_url(t.id),
                ui::icon("message-square"),
                // El teléfono de la ficha ha cambiado: se dice, y se ofrece el de ahora.
                match numbers(c).first() {
                    Some(now) if write && !numbers(c).contains(&t.wa) => format!(
                        "<p><small>Esa conversación es con el {}, que no es el teléfono de la ficha.</small></p><form method=post action='{HERE}'><input type=hidden name=id value={}><input type=hidden name=nuevo value=1><button class=sm>Escribir al +{now}</button></form>",
                        esc(&t.number()),
                        c.id
                    ),
                    _ => String::new(),
                }
            )
        }
        None if write && !(c.phone.is_empty() && c.profile.phone2.is_empty()) => format!(
            "<form method=post action='{HERE}'><input type=hidden name=id value={}><button class=sm>{}Escribirle por WhatsApp</button></form>",
            c.id,
            ui::icon("message-square")
        ),
        None => return String::new(),
    };
    format!("<article id=whatsapp><h2>WhatsApp</h2>{inside}</article>")
}

// ── Lo que manda Meta ──

#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Greeting {
    #[serde(rename = "hub.mode")]
    mode: String,
    #[serde(rename = "hub.verify_token")]
    verify: String,
    #[serde(rename = "hub.challenge")]
    challenge: String,
}
/// Meta comprueba la dirección antes de usarla.
pub async fn knock(Query(g): Query<Greeting>) -> Response {
    if !on() {
        return StatusCode::NOT_FOUND.into_response();
    }
    match inbox::greet(&g.mode, &g.verify, &g.challenge) {
        Some(text) => ([("content-type", "text/plain; charset=utf-8")], text).into_response(),
        None => StatusCode::FORBIDDEN.into_response(),
    }
}
pub async fn hook(State(db): State<Db>, headers: HeaderMap, body: axum::body::Bytes) -> StatusCode {
    if !on() {
        return StatusCode::NOT_FOUND;
    }
    let sign = headers.get("x-hub-signature-256");
    let sign = sign.and_then(|v| v.to_str().ok()).unwrap_or_default();
    match inbox::receive(&db, sign, &body) {
        inbox::Mail::Taken => StatusCode::OK,
        inbox::Mail::Forged => StatusCode::UNAUTHORIZED,
        inbox::Mail::Broken => StatusCode::INTERNAL_SERVER_ERROR,
    }
}
/// Lo que cabe en un aviso de Meta y en un archivo que se manda.
pub const HOOK_LIMIT: usize = inbox::LARGEST;
pub const FILE_LIMIT: usize = wire::LARGEST + (1 << 20);
