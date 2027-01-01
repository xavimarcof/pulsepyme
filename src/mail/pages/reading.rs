//! Panel de lectura: la conversación, el contenido de cada mensaje y sus adjuntos.
use super::open::Opened;
use super::*;

/// Panel de lectura: conversación, acciones y contexto del CRM.
pub(super) async fn reading(db: &Db, me: &Me, ask: &Ask, prefs: &Prefs, id: u64) -> Option<String> {
    let Opened { m, thread, note } = open::open(db, me, id, prefs.threads).await?;
    // Con abrir la conversación ya sabe lo que ha rebotado en ella.
    for x in thread.iter().filter(|x| !x.returns.is_empty()) {
        let sent = if x.outbound() { x.id } else { x.about };
        bounce::seen(me, &format!("m{sent}"));
    }
    let show = |x: &Msg| {
        let open = x.id == m.id;
        item(me, ask, x, open, note.as_deref().filter(|_| open))
    };
    // Doce avisos del mismo envío dicen lo mismo: el abierto lo cuenta todo y los demás van juntos.
    let twin = |x: &Msg| x.about != 0 && x.id != m.id && !x.returns.is_empty();
    let mut items = String::new();
    let mut done = HashSet::new();
    for x in &thread {
        let same: Vec<&Msg> = thread
            .iter()
            .filter(|y| twin(x) && twin(y) && y.about == x.about)
            .collect();
        if same.len() < 2 {
            items += &show(x)
        } else if done.insert(x.about) {
            items += &notices(&same, m.about == x.about, show)
        }
    }
    items = notes(me, thread.iter().filter(|x| x.id != m.id)) + &items;
    let brief = bounce::brief(me, &m, true);
    // Junto a un aviso se ve la ficha de a quien se escribió, no la del servidor.
    let subject = me.msg(m.about).filter(|_| brief.is_some());
    let title = brief.as_ref().map_or(&m.subject, |b| &b.subject);
    let card = me
        .card(&m)
        .map(|(_, c)| stage_badge(c.stage))
        .unwrap_or_default();
    Some(format!(
        "<article class=mmsg data-id={} data-t={}><header class=mhead><a class='btn ghost sm mback' href='{}' data-back aria-label='Volver a la lista'>{}</a><h2 tabindex=-1 title='{}'>{}</h2><div class=mbadges>{card}{}{}</div>{}</header><div class=mmain>{}<div class=mthread>{items}</div></div>{}<datalist id=metq>{}</datalist></article>",
        m.id,
        m.thread,
        esc(&ask.url("")),
        ui::icon("arrow-left"),
        subject_of(title),
        subject_of(title),
        if brief.is_some() {
            String::new()
        } else {
            cat_tag(&m)
        },
        m.labels
            .iter()
            .map(|l| format!("<i class=mtag>{}</i>", esc(l)))
            .collect::<String>(),
        actions::tools(me, ask, &m),
        summary(&thread),
        link::panel(db, me, ask, subject.as_ref().unwrap_or(&m)),
        labels()
            .iter()
            .map(|l| format!("<option value='{}'>", esc(l)))
            .collect::<String>(),
    ))
}
/// Las notas internas de los demás mensajes de la conversación, que están plegados: se apuntan para toda ella.
fn notes<'a>(me: &Me, rest: impl Iterator<Item = &'a Msg>) -> String {
    rest.filter(|x| me.may(Do::Read, x))
        .flat_map(|x| store().body(x.id).unwrap_or_default().notes)
        .map(|n| note_line(&n))
        .collect()
}
fn note_line(n: &str) -> String {
    format!(
        "<p class=minote>{}<span>{}</span></p>",
        ui::icon("sticky-note"),
        crate::dates::split(n).map_or_else(
            || esc(n),
            |(at, rest)| format!("{} · {}", crate::dates::moment(at), esc(rest))
        )
    )
}
fn subject_of(title: &str) -> String {
    match title.trim() {
        "" => "(sin asunto)".into(),
        t => esc(t),
    }
}
/// Los avisos de un mismo envío, plegados en uno. `more`: ya hay otro abierto.
fn notices(list: &[&Msg], more: bool, show: impl Fn(&Msg) -> String) -> String {
    let what = if more {
        format!("Otros {} avisos de este envío", list.len())
    } else {
        format!("{} avisos del servidor de correo", list.len())
    };
    let items: String = list.iter().map(|x| show(x)).collect();
    format!(
        "<details class='mitem mgroup'><summary>{}<span class=mwho><b>{what}</b></span></summary><div class=mthread>{items}</div></details>",
        notice_face("")
    )
}
/// Resumen de una conversación de varios mensajes: cuántos, de cuántas personas y cómo está.
fn summary(thread: &[Msg]) -> String {
    // Los avisos del servidor no son de nadie ni esperan respuesta.
    let notice = |x: &&Msg| !x.outbound() && !x.returns.is_empty();
    let people: HashSet<&str> = thread
        .iter()
        .filter(|x| !notice(x))
        .map(|x| x.from.a.as_str())
        .collect();
    let files = thread
        .iter()
        .filter(|x| x.is(store::ATT) && !notice(x))
        .count();
    let Some(last) = thread.last().filter(|_| thread.len() > 1) else {
        return String::new();
    };
    format!(
        "<p class=mthinfo>{} mensajes · {} · {}última actividad {}{}</p>",
        thread.len(),
        crate::import::wizard::plural(people.len(), "participante", "participantes"),
        if files > 0 {
            format!("{files} con adjuntos · ")
        } else {
            String::new()
        },
        when(last.date),
        if !last.outbound()
            && last.folder == store::INBOX
            && !last.is(store::ANSWERED)
            && !notice(&last)
        {
            " · <b>pendiente de respuesta</b>"
        } else {
            ""
        }
    )
}
/// Un mensaje dentro de la conversación.
fn item(me: &Me, ask: &Ask, m: &Msg, open: bool, note: Option<&str>) -> String {
    let a = me.account(m.account);
    let read = me.may(Do::Read, m);
    let brief = bounce::brief(me, m, false);
    let who = if let Some(b) = &brief {
        format!(
            "{}<span class=mwho><b>{}</b> <small>Aviso del servidor de correo</small></span>",
            notice_face(b.tone),
            b.what
        )
    } else {
        format!(
            "{}<span class=mwho><b>{}</b> <small class=maddr data-copy='{}'>&lt;{}&gt;</small>{}</span>",
            avatar(&m.from.n, &m.from.a),
            esc(m.from.label()),
            esc(&m.from.a),
            esc(&m.from.a),
            bounce::tag(&m.returns)
        )
    };
    let head = format!(
        "{who}<time datetime='{}' title='{}'>{}</time>",
        local_iso(m.date),
        when_full(m.date),
        when(m.date)
    );
    if !open {
        return format!(
            "<details class=mitem id=m{} data-id={}><summary>{head}<span class=msnip>{}</span></summary><div class=mlazy data-lazy='/crm/buzon/m/{}?parcial=2'><a class=btn href='{}'>Abrir este mensaje</a></div></details>",
            m.id,
            m.id,
            esc(brief.as_ref().map_or(&m.snippet, |b| &b.text)),
            m.id,
            esc(&ask.url(&format!("m={}", m.id)))
        );
    }
    let mut out = format!(
        "<details class=mitem id=m{} data-id={} open><summary>{head}</summary>{}",
        m.id,
        m.id,
        item_body(me, ask, m, a, read, note)
    );
    out += "</details>";
    out
}
/// Destinatarios resumidos: «Ana», «Ana y 3 más».
fn brief(m: &Msg) -> String {
    let all: Vec<&store::Addr> = m.to.iter().chain(m.cc.iter()).collect();
    match all.as_slice() {
        [] => "sin destinatarios".to_string(),
        [one] => esc(one.label()),
        [one, rest @ ..] => format!("{} y {} más", esc(one.label()), rest.len()),
    }
}
/// Marcas y carpeta del mensaje, para los detalles de la cabecera.
fn states(m: &Msg) -> String {
    let mut s = String::new();
    for (on, label) in [
        (m.is(store::UNREAD), "No leído"),
        (m.is(store::STAR), "Destacado"),
        (m.is(store::ANSWERED), "Respondido"),
        (m.is(store::FORWARDED), "Reenviado"),
        (m.folder == store::SENT, "Enviado"),
        (m.folder == store::ARCHIVE, "Archivado"),
        (m.folder == store::SPAM, "Spam"),
        (m.folder == store::TRASH, "Papelera"),
    ] {
        if on {
            s += &format!(" <i class=mtag>{label}</i>");
        }
    }
    if s.is_empty() {
        s
    } else {
        format!("<dt>Estado<dd>{s}")
    }
}
/// Destinatarios, fecha, cuenta y estado, plegados bajo «Para…».
fn details(m: &Msg, a: Option<&Account>) -> String {
    format!(
        "<details class=mto><summary>Para {}</summary><dl class=mhdr><dt>Asunto<dd>{}<dt>Para<dd>{}{}{}<dt>Fecha<dd>{}<dt>Cuenta<dd>{}{}</dl></details>",
        brief(m),
        subject_of(&m.subject),
        if m.to.is_empty() {
            "—".into()
        } else {
            addr_list(&m.to)
        },
        if m.cc.is_empty() {
            String::new()
        } else {
            format!("<dt>CC<dd>{}", addr_list(&m.cc))
        },
        if m.bcc.is_empty() {
            String::new()
        } else {
            format!("<dt>CCO<dd>{}", addr_list(&m.bcc))
        },
        when_full(m.date),
        a.map_or(String::new(), |a| format!(
            "{} · {}{}",
            esc(&a.address),
            provider::label(a.mark()),
            if m.folder == store::OTHER {
                format!(" · carpeta «{}»", esc(a.dir_name(&m.path)))
            } else {
                String::new()
            }
        )),
        states(m)
    )
}
/// Enlace a este mismo mensaje conservando la consulta de la bandeja.
fn self_url(ask: &Ask, m: &Msg, extra: &str) -> String {
    esc(&ask.url(&format!("m={}{extra}", m.id)))
}
/// Contenido de un mensaje. Sin permiso de lectura solo salen los detalles de la cabecera.
pub(super) fn item_body(
    me: &Me,
    ask: &Ask,
    m: &Msg,
    a: Option<&Account>,
    read: bool,
    note: Option<&str>,
) -> String {
    let mut out = details(m, a);
    if !read {
        return out
            + "<p class=mnote>Tu perfil permite ver la bandeja, pero no abrir el contenido de los mensajes.</p>";
    }
    if m.outbound() {
        let back = bounce::block(me, m);
        if back.is_empty()
            && m.folder == store::SENT
            && let Some(a) = a
        {
            out += &sync::unwatched(me, a, m.date, &ask.url(&format!("m={}", m.id)))
        }
        out += &back;
    }
    if let Some(n) = note {
        out += &format!(
            "<p class='mnote warn'>{}{}</p>",
            ui::icon("cloud-off"),
            esc(n)
        );
    }
    let body = store().body(m.id).unwrap_or_default();
    let text = if body.html.trim().is_empty() || ask.txt == 1 {
        plain(ask, m, &body)
    } else {
        framed(ask, m, &body)
    };
    out += &match returned(me, m) {
        // El correo del servidor, en inglés y para técnicos, queda plegado.
        Some(told) => {
            let files = attachments(me, ask, m, &body);
            return format!(
                "{out}{told}<details class=mraw><summary>Ver el aviso original del servidor</summary>{text}{files}</details>"
            );
        }
        None => text,
    };
    if body.cut && note.is_none() && m.is(store::PARTIAL) {
        out += "<p class=mnote>Contenido recortado por su tamaño.</p>";
    }
    out += &attachments(me, ask, m, &body);
    if let Some(r) = &m.review {
        out += &format!(
            "<p class=minote>{}<span>IA · {} · {}</span></p>",
            ui::icon("sparkles"),
            esc(r.what.text()),
            esc(&r.summary)
        )
    }
    for n in &body.notes {
        out += &note_line(n);
    }
    out
}
/// Un aviso de devolución, contado: de qué correo habla y qué le ha pasado.
fn returned(me: &Me, m: &Msg) -> Option<String> {
    let subject = bounce::brief(me, m, false)?.subject;
    let Some(sent) = me.msg(m.about) else {
        return Some(bounce::notes(me, &m.returns, &[], ""));
    };
    let what = if m.returns.iter().any(|r| r.fate == store::Fate::Bounced) {
        "que no ha llegado"
    } else if m.returns.iter().any(|r| r.fate == store::Fate::Delayed) {
        "que tarda en llegar"
    } else {
        "que ya ha llegado"
    };
    Some(format!(
        "{}<p class=mnote>Este aviso habla de un correo {what}: <a href='/crm/buzon?v=enviados&amp;m={}'>«{}»</a></p>",
        bounce::block(me, &sent),
        sent.id,
        if subject.trim().is_empty() {
            "(sin asunto)".to_owned()
        } else {
            esc(&subject)
        }
    ))
}
/// El mensaje como texto sin formato, porque no trae otro o porque la persona lo pide.
fn plain(ask: &Ask, m: &Msg, body: &store::Body) -> String {
    let mut out = String::new();
    let text = if body.text.trim().is_empty() {
        clean::html_text(&body.html)
    } else {
        body.text.clone()
    };
    if text.trim().is_empty() {
        out += "<p class=mnote>Este mensaje no tiene texto.</p>";
    } else {
        out += &format!("<div class=mtext>{}</div>", clean::plain_html(&text));
    }
    if ask.txt == 1 && !body.html.trim().is_empty() {
        out += &format!(
            "<p class=mnote><a href='{}'>Ver con el formato original</a></p>",
            self_url(ask, m, "")
        );
    }
    out
}
/// El mensaje con su formato, saneado y dentro de un marco aislado, con los avisos que tocan.
fn framed(ask: &Ask, m: &Msg, body: &store::Body) -> String {
    let safe = clean::safe_html(&body.html, m.id, &body.atts, ask.img == 1);
    let mut out = String::new();
    if safe.suspicious > 0 {
        out += &format!(
            "<p class='mnote warn'>{}{} de este mensaje {} un destino distinto del que {}. Comprueba la dirección antes de abrirlos.</p>",
            ui::icon("triangle-alert"),
            if safe.suspicious == 1 {
                "Un enlace".into()
            } else {
                format!("{} enlaces", safe.suspicious)
            },
            if safe.suspicious == 1 {
                "abre"
            } else {
                "abren"
            },
            if safe.suspicious == 1 {
                "muestra"
            } else {
                "muestran"
            },
        );
    }
    if safe.remote > 0 && ask.img != 1 {
        out += &format!(
            "<p class=mnote data-img>{}{} para proteger tu privacidad. <a href='{}' data-showimg>Mostrar imágenes</a></p>",
            ui::icon("image-off"),
            if safe.remote == 1 {
                "Se ha bloqueado una imagen externa".into()
            } else {
                format!("Se han bloqueado {} imágenes externas", safe.remote)
            },
            self_url(ask, m, "&img=1")
        );
    }
    out += &format!(
        "<iframe class=mframe title='Contenido del mensaje' sandbox='allow-same-origin allow-popups allow-popups-to-escape-sandbox' referrerpolicy=no-referrer loading=lazy src='/crm/buzon/m/{}/marco{}'></iframe><p class=mtools2><a href='{}'>Ver como texto sin formato</a></p>",
        m.id,
        if ask.img == 1 { "?img=1" } else { "" },
        self_url(ask, m, "&txt=1")
    );
    out
}
/// Adjuntos que no van dentro del texto.
fn attachments(me: &Me, ask: &Ask, m: &Msg, body: &store::Body) -> String {
    let atts: Vec<(usize, &store::Att)> = body
        .atts
        .iter()
        .enumerate()
        .filter(|(_, a)| !a.inline)
        .collect();
    if atts.is_empty() {
        return String::new();
    }
    let mut out = format!(
        "<section class=matts aria-label='Adjuntos'><h3>{}{} adjunto{}</h3><ul>",
        ui::icon("paperclip"),
        atts.len(),
        if atts.len() == 1 { "" } else { "s" }
    );
    for (i, att) in atts {
        out += &attachment(me, ask, m, i, att);
    }
    out + "</ul></section>"
}
/// Un adjunto con su estado: en cuarentena no se ofrece nada que hacer con él.
fn attachment(me: &Me, ask: &Ask, m: &Msg, i: usize, att: &store::Att) -> String {
    let name = files::safe_name(&att.name);
    let risk = if att.risk.is_empty() {
        files::name_risk(&att.name)
    } else {
        att.risk.as_str()
    };
    let state = if !risk.is_empty() {
        format!(
            "<i class='mtag bad' title='{}'>En cuarentena</i>",
            esc(risk)
        )
    } else if att.scan == 1 {
        "<i class='mtag ok' title='Analizado por el antivirus de la instalación'>Analizado</i>"
            .into()
    } else {
        "<i class=mtag title='Ningún antivirus ha analizado este archivo'>Sin analizar</i>".into()
    };
    let acts = if risk.is_empty() && me.may(Do::Download, m) {
        file_links(me, ask, m, i, att)
    } else {
        String::new()
    };
    format!(
        "<li><span class=mfile>{}<b>{}</b><small>{}</small>{state}</span><span class=mfacts>{acts}</span></li>",
        ui::icon(file_icon(&att.name)),
        esc(&name),
        size(att.size as u64),
    )
}
/// Ver, descargar y guardar en un proyecto, según el tipo de archivo y el perfil.
fn file_links(me: &Me, ask: &Ask, m: &Msg, i: usize, att: &store::Att) -> String {
    let mut acts = String::new();
    let e = files::ext(&att.name);
    if matches!(
        e.as_str(),
        "pdf" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "txt" | "csv"
    ) {
        acts += &format!(
            "<a class='btn sm' href='/crm/buzon/m/{}/a/{i}?ver=1' target=_blank rel=noopener>Ver</a>",
            m.id
        );
    }
    acts += &format!(
        "<a class='btn sm' href='/crm/buzon/m/{}/a/{i}' download>{}Descargar</a>",
        m.id,
        ui::icon("download")
    );
    if me.may(Do::Save, m) && matches!(e.as_str(), "pdf" | "png" | "jpg" | "jpeg") {
        acts += &format!(
            "<a class='btn sm' href='{}#guardar-{i}' data-save='{i}'>Guardar en un proyecto</a>",
            self_url(ask, m, "")
        );
    }
    acts
}
fn file_icon(name: &str) -> &'static str {
    match files::ext(name).as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "webp" => "file-image",
        "zip" | "rar" | "7z" | "gz" => "file-archive",
        "xlsx" | "xls" | "csv" => "file-spreadsheet",
        "pdf" | "docx" | "doc" | "txt" => "file-text",
        _ => "file",
    }
}
/// Etiquetas en uso, para sugerirlas.
fn labels() -> Vec<String> {
    store()
        .meta("etiquetas")
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
