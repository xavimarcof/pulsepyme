//! Pantallas del redactor: abrirlo, guardar, adjuntar y enviar. El formulario, lo que dice de cada
//! campo y la bandeja de salida tienen su propio archivo.
//!
//! Si algo falla, lo escrito vuelve: guardado como borrador, si se ha podido, o tal como estaba en el
//! formulario.
use super::*;
use crate::mail::store::Mend;
use axum::extract::Request;
use web::esc;

mod form;
mod handed;
mod notes;
mod outbox;
mod payload;
mod proposal;
mod rescue;
use form::{Screen, att_list, form, fresh};
pub use handed::handed;
use outbox::sent_reply;
pub use outbox::{forget, outbox, outbox_act, under_way};
use payload::Load;
pub use proposal::{missing, quote_note, quote_rows};
pub use rescue::{holds, rescue};

/// En «Ver como» la pantalla se abre igual que para esa persona, pero vacía: los borradores
/// y los envíos son de quien los escribe y no se enseñan a quien mira con sus ojos.
fn veiled(title: &str) -> Option<Html<String>> {
    let writes = [Kind::New, Kind::Reply, Kind::Forward]
        .into_iter()
        .any(|k| team::can(k.module(), A::Ver));
    (team::preview() && !team::agent() && writes).then(|| {
        wrap(
            title,
            "<p class=mnote>Vista previa: esta persona puede redactar correos y consultar su bandeja de salida. Sus borradores y sus envíos son suyos y no se muestran aquí.</p>",
        )
    })
}
fn wrap(title: &str, body: &str) -> Html<String> {
    dressed(title, &ui::back("/crm/buzon", "Bandeja"), body)
}
/// La página del correo, con su título y la vuelta adonde toque.
fn dressed(title: &str, back: &str, body: &str) -> Html<String> {
    Html(web::page(&format!(
        "<style>{}</style><div class=cpage>{}{body}</div><script>{}</script>",
        ui::MAIL.as_str(),
        ui::header("Correo", title, "", back),
        SCRIPT
    )))
}
pub async fn page(State(db): State<Db>, Query(q): Query<Open>) -> Result<Html<String>, StatusCode> {
    let me = me(&db);
    if let Some(page) = veiled("Redactar") {
        return Ok(page);
    }
    if me.login.is_empty() || !may_write() {
        return Err(StatusCode::FORBIDDEN);
    }
    if let Some(page) = proposal::shut(&db, &me, &q) {
        return Ok(page);
    }
    if me.senders.is_empty() {
        return Ok(wrap("Redactar", &crate::mail::pages::no_mailbox()));
    }
    if let Some(m) = me.msg(q.corregir) {
        // Uno enviado desde otro programa puede no tener aquí su texto.
        if let Some(a) = me.account(m.account).filter(|_| me.may(Do::Read, &m)) {
            let _ = open::complete(&db, a, &m).await;
        }
    }
    let again = again::past(&me, q.corregir);
    if let Some(p) = &again
        && let Some(o) = again::going(p.m.id)
    {
        let text = format!("<p class=mnote>{}</p>", under_way(&me, &o));
        return Ok(wrap(verb(p), &text));
    }
    let o = if q.b != 0 {
        let o = mine(&me, q.b).ok_or(StatusCode::NOT_FOUND)?;
        bounce::seen(&me, &format!("s{}", o.id));
        if !o.state.editable() {
            return Ok(wrap(
                "Redactar",
                "<p class=mnote>Este correo ya no es un borrador. <a href='/crm/buzon/salida'>Ver la bandeja de salida</a>.</p>",
            ));
        }
        o
    } else {
        let Start {
            mut o,
            signature,
            origin,
            letter,
            said,
        } = start(&db, &me, &q)?;
        if !letter.is_empty() {
            o.html = clean::compose_html(&proposal::written(&letter, &signature, &me.login));
        } else if o.again == 0 {
            o.html = clean::compose_html(&opening(&said, &signature, &o, origin.as_ref()));
        }
        o
    };
    let op = ComposeOp::parse(&q.revisar);
    let sending = matches!(op, ComposeOp::Send | ComposeOp::Schedule);
    let list = if sending {
        let plan = (op == ComposeOp::Schedule).then_some(q.cuando.as_str());
        let heeded = &q.visto;
        faults(&db, &me, &o, &Review { plan, heeded })
    } else {
        check::addresses(&o, &q.visto)
    };
    let mut top = match q.aviso.as_str() {
        "" => String::new(),
        // Lo que no se puede volver a comprobar, como un archivo que no cabía.
        text if sending && list.is_empty() => {
            notes::plain(&format!("No se ha enviado todavía. {text}"))
        }
        text => notes::plain(text),
    };
    if q.b == 0 && q.propuesta != 0 && o.proposal == 0 {
        top += &notes::plain("La propuesta ya se ha contestado o descartado.")
    }
    if again.is_some_and(|p| !p.m.returns.iter().any(|r| r.open())) {
        top += &notes::plain(&format!("{}.", again::FIXED))
    }
    let mut seen = q.visto.clone();
    if sending {
        top += &notes::trouble(&me, op, &list, Some(&o))
    } else if o.quote.is_some() {
        // El presupuesto se está viendo como está ahora; lo que puede haberse quedado atrás es el texto.
        if let Some(text) = carried::stale(&db, &o) {
            top += &notes::plain(&text)
        }
        seen += &format!(" {}", carried::current(&db, &o))
    }
    let mut screen = Screen {
        top,
        when: q.cuando.clone(),
        ficha: q.ficha,
        ..Screen::of(&list, &seen)
    };
    if !sending {
        screen.focus = failed(&me, &o)
    }
    let body = form(&db, &me, &o, &screen);
    Ok(proposal::framed(&o, &title(&me, &o), &body))
}
/// Lo que se hace con uno que no llegó: corregirlo o, si no hay nada que corregir, enviarlo otra vez.
fn verb(p: &again::Past) -> &'static str {
    bounce::verb(p.m.returns.iter().filter(|r| r.open()))
}
fn title(me: &Me, o: &Out) -> String {
    if let Some(k) = &o.quote {
        return format!("Enviar {}", esc(&k.number));
    }
    if let Some(p) = again::past(me, o.again) {
        return verb(&p).to_owned();
    }
    match Kind::of(o) {
        Kind::Reply => "Responder",
        Kind::Forward => "Reenviar",
        Kind::New => "Redactar",
    }
    .to_owned()
}
/// Lo que hay que cambiar para que llegue: ahí empieza quien viene a corregirlo. Primero, una dirección mala.
fn failed(me: &Me, o: &Out) -> Option<(Field, String)> {
    let first = again::past(me, o.again).map_or(vec![], |p| p.m.returns);
    let back = || o.returns.iter().chain(&first).filter(|r| r.open());
    let to = [(Field::To, &o.to), (Field::Cc, &o.cc), (Field::Bcc, &o.bcc)];
    let wrong = |a: &&Addr| back().any(|r| r.a == a.a && r.why.mend() == Mend::Address);
    let address = to
        .into_iter()
        .find_map(|(f, list)| Some((f, list.iter().find(wrong)?.a.clone())));
    let needs = |m: Mend| back().any(|r| r.why.mend() == m);
    let elsewhere = || {
        let files = needs(Mend::Files) && !o.atts.is_empty();
        let field = if files { Field::Files } else { Field::Text };
        (needs(Mend::Text) || needs(Mend::Files)).then(|| (field, String::new()))
    };
    address.or_else(elsewhere)
}
/// Lo que trae escrito un correo al empezar: la respuesta que propone la IA, si la hay (`said`), la firma y, si
/// responde o reenvía, el original citado.
fn opening(said: &str, signature: &str, o: &Out, origin: Option<&Msg>) -> String {
    let head = if said.is_empty() {
        String::new()
    } else {
        clean::typed_html(said)
    };
    head + &match origin {
        None => format!("<p><br></p>{}", signature),
        Some(m) if Kind::of(o) == Kind::Forward => forwarded(signature, m),
        Some(m) => answered(signature, m),
    }
}
/// Remitente del mensaje original, tal como se cita.
fn cited_sender(m: &Msg) -> String {
    format!("{} &lt;{}&gt;", esc(m.from.label()), esc(&m.from.a))
}
fn forwarded(signature: &str, m: &Msg) -> String {
    format!(
        "<p><br></p>{}<p>---------- Mensaje reenviado ----------<br>De: {}<br>Fecha: {}<br>Asunto: {}<br>Para: {}</p><blockquote>{}</blockquote>",
        signature,
        cited_sender(m),
        when_full(m.date),
        esc(&m.subject),
        esc(&show_addrs(&m.to)),
        quoted(m)
    )
}
fn answered(signature: &str, m: &Msg) -> String {
    format!(
        "<p><br></p>{}<p>El {}, {} escribió:</p><blockquote>{}</blockquote>",
        signature,
        when_full(m.date),
        cited_sender(m),
        quoted(m)
    )
}
fn show_addrs(list: &[Addr]) -> String {
    list.iter()
        .map(|a| {
            if a.n.is_empty() {
                a.a.clone()
            } else {
                format!("{} <{}>", a.n, a.a)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}
/// Texto de un aviso, escrito para una dirección.
fn quote(text: &str) -> String {
    text.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
fn wants_json(headers: &HeaderMap) -> bool {
    headers
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("application/json"))
}
/// Un formulario que no se ha podido atender del todo.
struct Halted<'a> {
    f: &'a Fields,
    /// Borrador en el que ha quedado guardado; 0 si no se ha podido.
    saved: u64,
    list: Vec<Fault>,
}
/// Vuelve al redactor con todo lo escrito y dice qué hay que corregir y dónde.
fn fail(db: &Database, me: &Me, json: bool, x: Halted) -> Response {
    let Halted { f, saved, list } = x;
    let code = list
        .first()
        .map_or(StatusCode::UNPROCESSABLE_ENTITY, |f| f.why.into());
    let kept = mine(me, saved);
    if json {
        let gone = f.b != 0 && list.iter().any(|x| x.why == Refusal::Missing);
        let o = kept.unwrap_or_else(|| draft::sketch(db, me, f));
        let first = list.first();
        let body = serde_json::json!({
            "ok": false,
            "error": check::sentence(&list),
            "id": if gone { 0 } else { saved.max(f.b) },
            // Un borrador que ya no está sigue como uno nuevo.
            "n": if gone { fresh() } else { String::new() },
            "fallo": notes::trouble(me, f.op, &list, Some(&o).filter(|_| saved != 0)),
            "notas": notes::all(db, me, &o, &list),
            "adjuntos": att_list(&o),
            "visto": form::heeded(&f.visto, &list),
            "foco": first.map_or("", |x| x.field.key()),
            "mal": first.map_or("", |x| x.bad.as_str()),
        });
        return (code, axum::Json(body)).into_response();
    }
    if kept.is_some() {
        // Lo que se ve en el borrador se vuelve a comprobar al abrirlo; lo demás viaja en la dirección.
        let sending = matches!(f.op, ComposeOp::Send | ComposeOp::Schedule);
        let gone = |x: &Fault| matches!(x.why, Refusal::Broken | Refusal::Busy);
        let loose = |x: &&Fault| !sending || gone(x) || x.field == Field::Files;
        let loose: Vec<Fault> = list.iter().filter(loose).cloned().collect();
        let mut to = format!("/crm/buzon/redactar?b={saved}");
        // Cabe en una dirección aunque fallen veinte adjuntos.
        let said: String = check::sentence(&loose).chars().take(1200).collect();
        for (k, v) in [
            ("aviso", said),
            (
                "revisar",
                if sending {
                    f.op.text().into()
                } else {
                    String::new()
                },
            ),
            ("cuando", f.cuando.clone()),
            ("visto", f.visto.clone()),
            (
                "ficha",
                if f.ficha == 0 {
                    String::new()
                } else {
                    f.ficha.to_string()
                },
            ),
        ] {
            if !v.is_empty() {
                to += &format!("&{k}={}", quote(&v))
            }
        }
        return Redirect::to(&to).into_response();
    }
    let o = draft::sketch(db, me, f);
    let screen = Screen {
        top: notes::trouble(me, f.op, &list, None),
        when: f.cuando.clone(),
        ficha: f.ficha,
        picked: Some(&f.fw),
        ..Screen::of(&list, &f.visto)
    };
    let body = form(db, me, &o, &screen);
    (code, proposal::framed(&o, &title(me, &o), &body)).into_response()
}
/// Destinatarios del borrador que se sabe que no existen, con el motivo. No impide enviarlo.
fn known(db: &Database, me: &Me, o: &Out) -> Vec<serde_json::Value> {
    let all = o.to.iter().chain(&o.cc).chain(&o.bcc);
    all.filter_map(|p| Some((&p.a, bounce::known(db, me, &p.a)?)))
        .map(|(a, s)| serde_json::json!({"a": a, "texto": notes::said(a, &s)}))
        .collect()
}
/// Quién lo pide y lo que ha mandado, o lo que se le contesta si no se puede leer o no es suyo.
async fn received(db: &Database, req: Request) -> Result<(Me, bool, Load), Response> {
    let me = me(db);
    if me.login.is_empty() || team::preview() {
        return Err(StatusCode::FORBIDDEN.into_response());
    }
    let json = wants_json(req.headers());
    let path = req.uri().path().to_owned();
    match payload::read(req, draft::limit()).await {
        // En el mismo navegador ha entrado otra persona: lo de una no se guarda en la cuenta de otra.
        Ok(load) if load.written_by_other(&me) => Err(rescue::stranger(&path, json, &load)),
        Ok(load) => Ok((me, json, load)),
        Err(code) if json && code == StatusCode::PAYLOAD_TOO_LARGE => {
            let text = "El mensaje es demasiado largo. Quita texto o envíalo como adjunto.";
            let body = serde_json::json!({"ok": false, "error": text, "foco": "html"});
            Err((code, axum::Json(body)).into_response())
        }
        Err(code) => Err(code.into_response()),
    }
}
/// Guardar borrador (también el guardado automático), vista previa y adjuntar documentos.
pub async fn save(State(db): State<Db>, req: Request) -> Response {
    let (me, json, x) = match received(&db, req).await {
        Ok(x) => x,
        Err(no) => return no,
    };
    keep(&db, &me, json, Fields::of(x.pairs), x.files).await
}
async fn keep(db: &Database, me: &Me, json: bool, mut f: Fields, files: Vec<Upload>) -> Response {
    let refused = |f: &Fields, no: Fault| {
        let list = vec![no];
        fail(db, me, json, Halted { f, saved: 0, list })
    };
    let _turn = match claim(me, &mut f).await {
        Ok(t) => t,
        Err(no) => return refused(&f, no),
    };
    let (o, left) = match store_draft(db, me, &f, files).await {
        Ok(x) => x,
        Err(no) => return refused(&f, no),
    };
    if !left.is_empty() && (!json || f.op == ComposeOp::Document) {
        let (f, saved, list) = (&f, o.id, left);
        return fail(db, me, json, Halted { f, saved, list });
    }
    if json {
        return axum::Json(serde_json::json!({"ok": true, "id": o.id, "guardado": format!("Borrador guardado {}", when(o.updated)), "adjuntos": att_list(&o), "aviso": check::sentence(&left), "avisos": known(db, me, &o), "notas": notes::all(db, me, &o, &check::addresses(&o, &f.visto))})).into_response();
    }
    if f.op == ComposeOp::Preview {
        return preview(me, &o).into_response();
    }
    let mut to = format!("/crm/buzon/redactar?b={}", o.id);
    for (k, v) in [("visto", &f.visto), ("cuando", &f.cuando)] {
        if !v.is_empty() {
            to += &format!("&{k}={}", quote(v))
        }
    }
    Redirect::to(&to).into_response()
}
fn preview(me: &Me, o: &Out) -> Html<String> {
    let copy = |label: &str, text: String| {
        if text.is_empty() {
            String::new()
        } else {
            format!("<dt>{label}<dd>{}", esc(&text))
        }
    };
    wrap(
        "Vista previa",
        &format!(
            "<article class='card cpreview'><dl class=mhdr><dt>De<dd>{}<dt>Para<dd>{}{}{}<dt>Asunto<dd>{}</dl><div class=mtext>{}</div>{}<p><a class='btn primary' href='/crm/buzon/redactar?b={}'>Seguir editando</a></p></article>",
            me.sender(o.account)
                .map_or(String::new(), |a| esc(&a.address)),
            esc(&written(o, 0)),
            copy("CC", written(o, 1)),
            copy("CCO", written(o, 2)),
            esc(&o.subject),
            o.html,
            match form::enclosed(o).as_slice() {
                [] => String::new(),
                names => format!(
                    "<p class=mhint>{}: {}</p>",
                    count(names.len(), "adjunto"),
                    esc(&names.join(", "))
                ),
            },
            o.id
        ),
    )
}
/// Para, CC o CCO tal como se enseñan: lo escrito, si algo no se entendía, o las direcciones.
fn written(o: &Out, i: usize) -> String {
    match o.typed.get(i).filter(|t| !t.is_empty()) {
        Some(t) => t.clone(),
        None => show_addrs([&o.to, &o.cc, &o.bcc][i]),
    }
}
/// Sube un adjunto al borrador.
pub async fn attach(State(db): State<Db>, Query(q): Query<Open>, req: Request) -> Response {
    let me = me(&db);
    let json = wants_json(req.headers());
    if me.login.is_empty() || team::preview() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(mut o) = mine(&me, q.b).filter(|o| o.state.editable()) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let no = |x: Fault| {
        if json {
            let text = check::sentence(std::slice::from_ref(&x));
            let body = serde_json::json!({"ok": false, "error": text});
            return (StatusCode::from(x.why), axum::Json(body)).into_response();
        }
        let to = format!("/crm/buzon/redactar?b={}&aviso={}", q.b, quote(&x.text));
        Redirect::to(&to).into_response()
    };
    if let Err(x) = takes_files(&me, &o) {
        return no(x);
    }
    let Ok(sent) = payload::read(req, draft::limit()).await else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    for x in sent.files {
        // El archivo ya está aquí: `add_file` lee otra vez el borrador y lo guarda sin esperas.
        o = match add_file(&me, o.id, &x) {
            Ok(o) => o,
            Err(x) => return no(x),
        };
    }
    if json {
        return axum::Json(serde_json::json!({"ok": true, "id": o.id, "adjuntos": att_list(&o)}))
            .into_response();
    }
    Redirect::to(&format!("/crm/buzon/redactar?b={}", o.id)).into_response()
}
/// «Enviar» y «Programar». Cualquier otro botón del formulario solo guarda.
pub async fn send(State(db): State<Db>, req: Request) -> Response {
    let (me, json, x) = match received(&db, req).await {
        Ok(x) => x,
        Err(no) => return no,
    };
    let mut f = Fields::of(x.pairs);
    if !matches!(f.op, ComposeOp::Send | ComposeOp::Schedule) {
        return keep(&db, &me, json, f, x.files).await;
    }
    match queue(&db, &me, &mut f, x.files).await {
        Ok((o, said)) => sent_reply(json, &o, &said),
        Err(Unsent::Refused(saved, list)) => {
            let f = &f;
            fail(&db, &me, json, Halted { f, saved, list })
        }
        Err(Unsent::Gone) => StatusCode::NOT_FOUND.into_response(),
    }
}
/// Descarga de un adjunto de un borrador propio.
pub async fn attachment(State(db): State<Db>, Path((id, i)): Path<(u64, usize)>) -> Response {
    let me = me(&db);
    let Some(o) = mine(&me, id) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(a) = o.atts.get(i) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(data) = files::load(&a.sha) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    (
        [
            ("content-type", "application/octet-stream".to_owned()),
            (
                "content-disposition",
                format!(
                    "attachment; filename=\"{}\"",
                    files::safe_name(&a.name).replace('"', "")
                ),
            ),
            ("x-content-type-options", "nosniff".to_owned()),
        ],
        data,
    )
        .into_response()
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Who {
    q: String,
}
/// Autocompletado de destinatarios.
pub async fn people(State(db): State<Db>, Query(q): Query<Who>) -> axum::Json<serde_json::Value> {
    let me = me(&db);
    let out: Vec<serde_json::Value> = suggest(&me, &q.q)
        .into_iter()
        .map(|(n, a, e)| serde_json::json!({"n": n, "a": a, "e": e}))
        .collect();
    axum::Json(serde_json::Value::Array(out))
}
