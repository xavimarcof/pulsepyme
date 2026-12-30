//! Bandeja de salida: lo que está por salir, lo que salió y lo que hay que comprobar.
use super::*;
use crate::mail::store::Fate;
use bounce::Trouble;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Box {
    e: String,
    hecho: u64,
    aviso: String,
    /// El aviso es una buena noticia.
    bien: u8,
    /// La página se ha vuelto a cargar sola al salir el correo.
    sola: u8,
}
fn state_label(o: &Out) -> (&'static str, String) {
    match o.state {
        OutState::Draft => ("mute", "Borrador".into()),
        OutState::Scheduled if o.stalled != 0 => {
            ("warn", "Sin conexión: se vuelve a intentar solo".into())
        }
        OutState::Scheduled if o.planned => {
            ("info", format!("Programado para {}", when_full(o.due)))
        }
        OutState::Scheduled if o.due > now() => ("info", "Saliendo en unos segundos".into()),
        OutState::Scheduled => ("info", "Enviando…".into()),
        OutState::Sending => ("info", "Enviando…".into()),
        OutState::Sent => ("ok", "Enviado".into()),
        OutState::Unsure => ("warn", "Pendiente de comprobación".into()),
        OutState::Failed => ("danger", "No enviado".into()),
        OutState::Held => ("warn", "Retenido: no ha salido".into()),
        OutState::Cancelled => ("mute", "Cancelado".into()),
        OutState::Other(_) => ("mute", "—".into()),
    }
}
/// Segundos que faltan para que salga uno que está a punto de hacerlo; 0 si ya está en ello.
fn leaving(o: &Out) -> Option<i64> {
    match o.state {
        OutState::Scheduled if !o.planned => Some((o.due - now()).max(0)),
        OutState::Sending => Some(0),
        _ => None,
    }
}
/// La bandeja de salida con algo que decir arriba.
fn told(to: &str, x: &Told) -> String {
    if x.text.is_empty() {
        return to.to_owned();
    }
    format!(
        "{to}{}aviso={}{}",
        if to.contains('?') { "&" } else { "?" },
        quote(&x.text),
        if x.good { "&bien=1" } else { "" }
    )
}
/// `said`: lo que haya que decir además, como que la ficha ya tiene la dirección corregida.
pub(super) fn sent_reply(json: bool, o: &Out, said: &Told) -> Response {
    let (_, label) = state_label(o);
    let wait = (o.due - now()).max(0);
    let undo = o.state == OutState::Scheduled && !o.planned;
    let to = told(&format!("/crm/buzon/salida?hecho={}", o.id), said);
    if json {
        return axum::Json(serde_json::json!({"ok": true, "id": o.id, "estado": o.state, "texto": label, "deshacer": undo, "espera": wait, "ir": to})).into_response();
    }
    Redirect::to(&to).into_response()
}
pub async fn outbox(
    State(db): State<Db>,
    Query(q): Query<Box>,
) -> Result<Html<String>, StatusCode> {
    let me = me(&db);
    if let Some(page) = veiled("Bandeja de salida") {
        return Ok(page);
    }
    if me.login.is_empty() || !may_write() {
        return Err(StatusCode::FORBIDDEN);
    }
    // Quien llega aquí porque acaba de enviar o descartar otro no ha venido a mirarlos.
    let came = q.hecho == 0 && q.sola == 0 && q.aviso.is_empty();
    if q.e == LOST || (q.e.is_empty() && came) {
        bounce::seen_all(&me)
    }
    if q.e == LOST {
        return Ok(wrap("Bandeja de salida", &lost(&me)));
    }
    let asked = |o: &Out| match q.e.as_str() {
        "" => true,
        BOUNCED => bounced(o),
        e => o.state.text() == e,
    };
    let mut list: Vec<Out> = store()
        .outs()
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .into_iter()
        .filter(|o| sees_out(&me, o) && asked(o))
        .collect();
    list.sort_by_key(|o| std::cmp::Reverse(o.updated.max(o.created)));
    // De cada buzón que no se mira solo se avisa una vez, en el último que ha salido de él.
    let mut warned = HashSet::new();
    let rows: String = list
        .iter()
        .take(200)
        .map(|o| row(&me, o, q.hecho == o.id, &mut warned))
        .collect();
    let fresh = list
        .iter()
        .find(|o| o.id == q.hecho && o.author == me.login);
    let body = format!(
        "{}<div class=mchips>{}</div>{}{}",
        if q.aviso.is_empty() {
            String::new()
        } else {
            format!(
                "<p class='mnote {}' role=status>{}</p>",
                if q.bien == 1 { "ok" } else { "warn" },
                esc(&q.aviso)
            )
        },
        tabs(&q.e),
        fresh.map_or(String::new(), progress),
        if rows.is_empty() {
            ui::empty(
                "send",
                "Nada en la bandeja de salida",
                "Aquí verás tus borradores, los envíos programados y cualquier correo que haya que comprobar.",
                "<a class='btn primary' href='/crm/buzon/redactar'>Redactar</a>",
            )
        } else {
            format!("<ul class=orows>{rows}</ul>")
        }
    );
    Ok(wrap("Bandeja de salida", &body))
}
/// Qué ha sido del correo que se acaba de enviar. Con JavaScript se pone al día solo.
fn progress(o: &Out) -> String {
    let (tone, text) = match (leaving(o), o.state) {
        (Some(0), _) => (
            "",
            format!(
                "El correo está saliendo… <a class=nojs href='/crm/buzon/salida?hecho={}&amp;sola=1'>Ver si ya ha salido</a>",
                o.id
            ),
        ),
        (Some(wait), _) => (
            "",
            // La cuenta atrás se ve; a quien escucha la página no se le lee cada segundo.
            format!(
                "El correo saldrá en <span data-seg aria-hidden=true>{wait} s</span><span class=sr>unos segundos</span>. Puedes deshacerlo desde aquí."
            ),
        ),
        (None, OutState::Sent) => ("ok", "El correo ha salido.".into()),
        (None, OutState::Failed) => (
            "warn",
            "El correo no ha salido. Aquí tienes por qué.".into(),
        ),
        _ => return String::new(),
    };
    format!("<p class='mnote {tone}' role=status data-marcha>{text}</p>")
}
/// ¿Ha rebotado, se haya arreglado ya o no?
fn bounced(o: &Out) -> bool {
    let copy = store().msg(o.sent).ok().flatten().filter(|_| o.sent != 0);
    copy.is_some_and(|m| m.returns.iter().any(|r| r.fate == Fate::Bounced))
}
/// Filtros que no son un estado del envío: los que tienen algo por arreglar, y los que han rebotado.
const LOST: &str = "problemas";
const BOUNCED: &str = "rebotados";
fn lost(me: &Me) -> String {
    let rows: String = bounce::news(me)
        .iter()
        .map(|n| {
            format!(
                "<li class=orow><div><p class=ohead><b>{}</b>{}</p><small>{}{}</small></div><div class=oacts><a class='btn sm primary' href='{}'>{}</a><form method=post action='/crm/buzon/devueltos' class=inline><input type=hidden name=clave value='{}'><input type=hidden name=volver value='/crm/buzon/salida?e={LOST}'><button class='ghost sm'>Ya lo sé</button></form></div></li>",
                esc(&n.text),
                match n.kind {
                    Trouble::Bounced => ui::badge("danger", "Rebotado"),
                    Trouble::Unsent => ui::badge("danger", "No enviado"),
                    Trouble::Unsure => ui::badge("warn", "Pendiente de comprobación"),
                },
                if n.about.trim().is_empty() {
                    String::new()
                } else {
                    format!("«{}» · ", esc(&n.about))
                },
                when(n.at),
                esc(&n.url),
                if n.kind == Trouble::Unsure { "Abrir y comprobar" } else { "Abrir y corregir" },
                esc(&n.key)
            )
        })
        .collect();
    let body = if rows.is_empty() {
        ui::empty(
            "mail-check",
            "Nada por arreglar",
            "Si un correo tuyo rebota o no llega a salir, lo verás aquí y en Inicio.",
            "",
        )
    } else {
        format!("<ul class=orows>{rows}</ul>")
    };
    format!("<div class=mchips>{}</div>{body}", tabs(LOST))
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Known {
    clave: String,
    volver: String,
}
/// «Ya lo sé»: deja de recordarse en Inicio. En el correo se sigue viendo lo que pasó.
pub async fn forget(State(db): State<Db>, Form(f): Form<Known>) -> Response {
    let me = me(&db);
    if me.login.is_empty() || team::preview() {
        return StatusCode::FORBIDDEN.into_response();
    }
    bounce::dismiss(&me, &f.clave);
    Redirect::to(&crate::mail::pages::safe_back(&f.volver)).into_response()
}
/// Filtros por estado.
fn tabs(state: &str) -> String {
    [
        ("", "Todo"),
        (OutState::Draft.text(), "Borradores"),
        (OutState::Scheduled.text(), "Programados"),
        (OutState::Unsure.text(), "Por comprobar"),
        (LOST, "Con problemas"),
        (OutState::Failed.text(), "No enviados"),
        (BOUNCED, "Rebotados"),
        (OutState::Sent.text(), "Enviados"),
    ]
    .iter()
    .map(|(k, l)| {
        format!(
            "<a class='chip{}' href='/crm/buzon/salida{}'{}>{l}</a>",
            if state == *k { " on" } else { "" },
            if k.is_empty() {
                String::new()
            } else {
                format!("?e={k}")
            },
            if state == *k {
                " aria-current=page"
            } else {
                ""
            }
        )
    })
    .collect()
}
/// Un envío de la lista. El destinatario y los avisos solo los ve su autor.
fn row(me: &Me, o: &Out, done: bool, warned: &mut HashSet<u64>) -> String {
    let own = o.author == me.login;
    // Lo que le ha pasado después de salir está en su copia de Enviados.
    let copy = store().msg(o.sent).ok().flatten().filter(|_| own);
    let back = match &copy {
        Some(m) => bounce::block(me, m),
        None if own => refused(o),
        None => String::new(),
    };
    let state = copy.as_ref().and_then(|m| bounce::badge(&m.returns));
    let state = state.unwrap_or_else(|| {
        let (tone, label) = state_label(o);
        ui::badge(tone, &label)
    });
    // Que haya salido no quiere decir que haya llegado: si nadie mira el buzón, el rebote no se sabe.
    let alone = (own && o.state == OutState::Sent && back.is_empty())
        .then(|| store().account(o.account))
        .flatten()
        .map_or(String::new(), |a| {
            sync::unwatched(me, &a, o.updated, &format!("/crm/buzon/salida#s{}", o.id))
        });
    let alone = if alone.is_empty() || !warned.insert(o.account) {
        String::new()
    } else {
        alone
    };
    format!(
        "<li class='orow{}' id=s{}{}><div><p class=ohead><b>{}</b>{}</p><span class=msnip>{}</span><small>{} · {}{}{}</small>{}{alone}</div><form method=post action='/crm/buzon/salida/{}' class=oacts>{}</form></li>",
        if done { " on" } else { "" },
        o.id,
        leaving(o).map_or(String::new(), |s| format!(" data-sale={s}")),
        if o.subject.is_empty() {
            "(sin asunto)".into()
        } else {
            esc(&o.subject)
        },
        state,
        if own {
            format!("Para: {}", esc(&written(o, 0)))
        } else {
            format!(
                "De {} · {}",
                esc(&org::name_of(&o.author)),
                count(o.to.len() + o.cc.len() + o.bcc.len(), "destinatario")
            )
        },
        me.sender(o.account)
            .map_or(String::new(), |a| esc(if o.alias.is_empty() {
                &a.address
            } else {
                &o.alias
            })),
        when(o.updated.max(o.created)),
        if o.atts.is_empty() {
            String::new()
        } else {
            format!(" · {}", count(o.atts.len(), "adjunto"))
        },
        // Tras enviarlo, por aquí se vuelve al presupuesto o a la ficha.
        match (o.contact.filter(|_| own), &o.quote) {
            (Some(card), Some(k)) => format!(
                " · <a href='/crm/p/{card}/{}'>{}</a>",
                k.index,
                esc(&k.number)
            ),
            (Some(card), None) => me.people.get(&card).map_or(String::new(), |c| {
                format!(" · <a href='/crm/f/{card}'>{}</a>", esc(&c.name))
            }),
            _ => String::new(),
        },
        if o.error.is_empty() || !own || !back.is_empty() {
            back
        } else {
            let tone = if o.state == OutState::Sent {
                ""
            } else {
                "warn"
            };
            format!("<p class='mnote {tone}'>{}</p>", esc(&o.error))
        },
        o.id,
        actions(o, own),
    )
}
/// En lugar del botón de reenviar, mientras hay otro reenvío que no ha terminado.
pub fn under_way(me: &Me, o: &Out) -> String {
    let see = if sees_out(me, o) && !team::preview() {
        format!(" <a href='/crm/buzon/salida#s{}'>Verlo</a>", o.id)
    } else {
        String::new()
    };
    format!("Ya hay un reenvío en marcha.{see}")
}
/// Uno que el servidor no ha admitido al enviarlo: no ha salido para nadie y se corrige aquí mismo.
fn refused(o: &Out) -> String {
    if o.returns.is_empty() {
        return String::new();
    }
    let fix = format!(
        "<a class='btn primary' href='/crm/buzon/redactar?b={}'>{}{}</a>",
        o.id,
        ui::icon("send"),
        bounce::verb(o.returns.iter())
    );
    bounce::refusal(&o.error, &o.returns, &fix)
}
/// Lo que se puede hacer con un envío según su estado.
fn actions(o: &Out, own: bool) -> String {
    let post = |op: OutOp, text: &str, class: &str| {
        format!("<button class='{class} sm' name=op value={op}>{text}</button>")
    };
    let mut acts = String::new();
    match o.state {
        OutState::Draft | OutState::Failed | OutState::Held | OutState::Cancelled if own => {
            // El que rebotó al salir ya tiene su botón encima.
            if o.returns.is_empty() {
                acts += &format!(
                    "<a class='btn sm' href='/crm/buzon/redactar?b={}'>Editar</a>",
                    o.id
                );
            }
            acts += &post(OutOp::Discard, "Descartar", "ghost");
        }
        OutState::Scheduled if o.planned => acts += &post(OutOp::Cancel, "Cancelar envío", ""),
        OutState::Scheduled if o.due > now() => acts += &post(OutOp::Undo, "Deshacer", "primary"),
        OutState::Unsure if own => {
            acts += &post(OutOp::Check, "Comprobar ahora", "primary");
            acts += &post(OutOp::Sent, "Sí salió: marcar como enviado", "");
            acts += &post(OutOp::Retry, "No salió: volver a intentarlo", "ghost");
        }
        OutState::Sent if own => acts += &post(OutOp::Discard, "Quitar de la lista", "ghost"),
        OutState::Draft
        | OutState::Failed
        | OutState::Held
        | OutState::Cancelled
        | OutState::Scheduled
        | OutState::Unsure
        | OutState::Sent
        | OutState::Sending
        | OutState::Other(_) => {}
    }
    acts
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct OutAct {
    op: OutOp,
}
pub async fn outbox_act(
    State(db): State<Db>,
    headers: HeaderMap,
    Path(id): Path<u64>,
    Form(f): Form<OutAct>,
) -> Response {
    let me = me(&db);
    let json = wants_json(&headers);
    if me.login.is_empty() || team::preview() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Some(o) = store().out(id).ok().flatten().filter(|o| sees_out(&me, o)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let (said, next) = match carry_out(&db, &me, &o, f.op).await {
        Ok(x) => x,
        Err(why) => return StatusCode::from(why).into_response(),
    };
    let next = match next {
        Next::Row => format!("/crm/buzon/salida#s{id}"),
        Next::List => "/crm/buzon/salida".into(),
        // Lo que ha pasado con el presupuesto hay que decirlo; que el correo es un borrador, se ve.
        Next::Draft if o.quote.is_some() => {
            format!("/crm/buzon/redactar?b={id}&aviso={}", quote(&said.text))
        }
        Next::Draft => format!("/crm/buzon/redactar?b={id}"),
    };
    if json {
        return axum::Json(serde_json::json!({"ok": true, "texto": said.text, "ir": next}))
            .into_response();
    }
    if next.starts_with("/crm/buzon/redactar") {
        return Redirect::to(&next).into_response();
    }
    Redirect::to(&told("/crm/buzon/salida", &said)).into_response()
}
