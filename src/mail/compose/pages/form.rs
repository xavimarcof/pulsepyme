//! Formulario del redactor.
use super::*;
use dashboard::facturas::archive::{self, Paper};

/// Lo que el redactor dice además de lo que hay escrito.
#[derive(Default)]
pub(super) struct Screen<'a> {
    pub(super) list: &'a [Fault],
    /// Avisos de arriba, ya preparados.
    pub(super) top: String,
    /// Dónde empieza el cursor y qué dirección se queda marcada.
    pub(super) focus: Option<(Field, String)>,
    /// Adjuntos del original que se habían elegido; sin nada, van todos.
    pub(super) picked: Option<&'a [usize]>,
    /// Hora elegida.
    pub(super) when: String,
    /// Aquello por lo que ya se ha preguntado.
    pub(super) heeded: String,
    /// Se había marcado guardar la dirección en esta ficha.
    pub(super) ficha: u64,
}
impl<'a> Screen<'a> {
    /// Con lo que hay que corregir: el cursor va a lo primero.
    pub(super) fn of(list: &'a [Fault], heeded: &str) -> Screen<'a> {
        Screen {
            list,
            focus: list.first().map(|f| (f.field, f.bad.clone())),
            heeded: self::heeded(heeded, list),
            ..Default::default()
        }
    }
    fn wrong(&self, f: Field) -> bool {
        self.list.iter().any(|x| x.field == f)
    }
    /// Atributos de un campo: si está mal, dónde se explica y si empieza en él el cursor.
    fn marks(&self, f: Field) -> String {
        let mut s = format!(" id=c-{} aria-describedby={}", f.key(), notes::slot(f));
        if self.list.iter().any(|x| x.field == f && !x.soft()) {
            s += " aria-invalid=true"
        }
        if let Some((_, bad)) = self.focus.as_ref().filter(|(x, _)| *x == f) {
            s += &format!(" autofocus data-mal='{}'", esc(bad))
        }
        s
    }
}
/// Aquello por lo que ya se había preguntado y lo de ahora.
pub(super) fn heeded(before: &str, list: &[Fault]) -> String {
    let mut all: Vec<&str> = before.split_whitespace().collect();
    for asked in list.iter().flat_map(|f| f.asks.split_whitespace()) {
        if !all.contains(&asked) {
            all.push(asked)
        }
    }
    all.join(" ")
}
/// El redactor entero. Sin JavaScript sigue siendo un formulario normal. El primer botón no se ve: es el
/// que pulsa el navegador con la tecla Intro, para que guarde y no envíe.
pub(super) fn form(db: &Database, me: &Me, o: &Out, x: &Screen) -> String {
    let kind = Kind::of(o);
    let s = settings();
    let limit = me.sender(o.account).map_or(String::new(), |a| {
        if a.caps.send_attachments {
            format!("Hasta {} MB en total.", s.max_send_mb)
        } else {
            "Este proveedor no admite adjuntos en los envíos desde el CRM.".into()
        }
    });
    let note = |f: Field| {
        format!(
            "<div class=cnotes id={} data-notas={}>{}</div>",
            notes::slot(f),
            f.key(),
            notes::under(db, me, o, x.list, f)
        )
    };
    let text = clean::typed_text(&o.html);
    let more = !written(o, 1).is_empty()
        || !written(o, 2).is_empty()
        || x.wrong(Field::Cc)
        || x.wrong(Field::Bcc);
    format!(
        "<form class=compose method=post enctype='multipart/form-data' action='/crm/buzon/enviar' id=redactor data-autosave='/crm/buzon/borrador' data-undo={undo}><div data-fallo>{top}</div>{state_note}{origin}{intro}<button name=op value={save} formaction='/crm/buzon/borrador' formnovalidate class=cintro tabindex=-1 aria-hidden=true></button><input type=hidden name=quien value='{who}'><input type=hidden name=b value={id}>{nonce}<input type=hidden name=origen value={origin_id}><input type=hidden name=tipo value='{kind_key}'><input type=hidden name=ct value={ct}>{carries}<input type=hidden name=corrige value={again}><input type=hidden name=visto value='{heeded}'>{as_text}\
         <label class=crow><span>De</span><select name=c{m_from}>{senders}</select></label>{n_from}\
         <label class=crow><span>Para</span><input name=para value='{to}' autocomplete=off data-people inputmode=email maxlength=4000 placeholder='nombre@empresa.es'{m_to}></label>{n_to}{offer}\
         <details class=cmore{cc_open}><summary>CC y CCO</summary><label class=crow><span>CC</span><input name=cc value='{cc}' autocomplete=off data-people inputmode=email maxlength=4000{m_cc}></label>{n_cc}<label class=crow><span>CCO</span><input name=cco value='{bcc}' autocomplete=off data-people inputmode=email maxlength=4000{m_bcc}></label>{n_bcc}</details>\
         <label class=crow><span>Asunto</span><input name=asunto value='{subject}' maxlength=998{m_subject}></label>{n_subject}\
         {toolbar}\
         <div class='ced{wrong}' contenteditable=true role=textbox aria-multiline=true aria-label='Mensaje' aria-describedby={n_id} aria-invalid={bad} data-editor hidden>{rich}</div>\
         <textarea name=html class=cplain rows=14 aria-label='Mensaje'{m_text}>\n{html}</textarea>{n_text}\
         {forward_atts}{atts}{docs}\
         <div class=cattach><label class='btn sm'>{clip}<span>Adjuntar archivos</span><input type=file name=archivo multiple data-upload data-max={max}{m_files}></label><small>{limit} <span class=nojs>Se suben al guardar o al enviar.</span></small></div>{n_files}\
         <p class=csaved aria-live=polite data-saved>{saved}</p>\
         <footer class=cfoot>{send}<span class=cwide>{rest}</span><details class=cmas><summary class=btn title='Más acciones' aria-label='Más acciones'>{dots}</summary><div class=cplanpop>{rest}</div></details></footer></form>{discarded}",
        undo = s.undo,
        top = x.top,
        state_note = state_note(o),
        origin = origin(me, o, kind),
        intro = proposal::intro(db, o),
        carries = o.quote.as_ref().map_or(String::new(), |k| {
            format!("<input type=hidden name=presupuesto value={}>", k.index)
        }) + &match o.proposal {
            0 => String::new(),
            n => format!("<input type=hidden name=propuesta value={n}>"),
        },
        nonce = nonce(o),
        senders = senders(me, o),
        who = esc(&me.login),
        id = o.id,
        origin_id = o.origin,
        kind_key = esc(o.kind.text()),
        ct = o.contact.unwrap_or(0),
        again = o.again,
        heeded = esc(&x.heeded),
        m_from = x.marks(Field::From),
        n_from = note(Field::From),
        to = esc(&written(o, 0)),
        m_to = x.marks(Field::To),
        n_to = note(Field::To),
        offer = offered(db, me, o, x.ficha),
        cc = esc(&written(o, 1)),
        m_cc = x.marks(Field::Cc),
        n_cc = note(Field::Cc),
        bcc = esc(&written(o, 2)),
        m_bcc = x.marks(Field::Bcc),
        n_bcc = note(Field::Bcc),
        cc_open = if more { " open" } else { "" },
        subject = esc(&o.subject),
        m_subject = x.marks(Field::Subject),
        n_subject = note(Field::Subject),
        toolbar = toolbar(),
        // Lo que no se guarda por largo no se ha saneado: solo se devuelve como texto.
        rich = if o.html.len() > draft::LONGEST {
            ""
        } else {
            &o.html
        },
        as_text = if text.is_some() {
            "<input type=hidden name=texto value=1>"
        } else {
            ""
        },
        html = esc(text.as_ref().unwrap_or(&o.html)),
        m_text = x.marks(Field::Text),
        wrong = if x.wrong(Field::Text) { " wrong" } else { "" },
        bad = x.wrong(Field::Text),
        n_id = notes::slot(Field::Text),
        n_text = note(Field::Text),
        forward_atts = original_files(me, o, kind, x.picked),
        atts = att_list(o),
        clip = ui::icon("paperclip"),
        max = draft::limit(),
        m_files = x.marks(Field::Files),
        n_files = note(Field::Files),
        docs = if o.id == 0 {
            String::new()
        } else {
            crm_docs(db, o)
        },
        saved = if o.updated > 0 {
            format!("Borrador guardado {}", when(o.updated))
        } else {
            "Sin guardar todavía".into()
        },
        send = send_buttons(o, kind, x, &note(Field::When)),
        save = ComposeOp::Save,
        rest = rest(o),
        dots = ui::icon("ellipsis"),
        discarded = discarded(o),
    )
}
/// Guardar en la ficha la dirección corregida. Se ofrece; no se marca sola.
fn offered(db: &Database, me: &Me, o: &Out, chosen: u64) -> String {
    let Some(x) = offer(db, me, o) else {
        return String::new();
    };
    format!(
        "<label class=cficha><input type=checkbox name=ficha value={}{}> <span>Guardar también la dirección nueva en la ficha de {}</span></label>",
        x.card,
        if chosen == x.card { " checked" } else { "" },
        esc(&x.name)
    )
}
/// Cuentas desde las que puede escribir, cada una con sus alias autorizados.
fn senders(me: &Me, o: &Out) -> String {
    me.senders
        .iter()
        .flat_map(|a| {
            // La dirección de la cuenta y, detrás, sus alias autorizados.
            std::iter::once("")
                .chain(a.aliases.iter().map(String::as_str))
                .map(|alias| {
                    let shown = if alias.is_empty() { &a.address } else { alias };
                    format!(
                        "<option value={}{}>{}{}</option>",
                        if alias.is_empty() {
                            a.id.to_string()
                        } else {
                            format!("'{}:{}'", a.id, esc(alias))
                        },
                        if a.id == o.account && alias == o.alias {
                            " selected"
                        } else {
                            ""
                        },
                        esc(&if a.name.is_empty() {
                            shown.to_owned()
                        } else {
                            format!("{} <{shown}>", a.name)
                        }),
                        match (a.personal, a.state) {
                            (_, AccountState::Reconnect) => " · sin conexión",
                            (true, _) => " · personal",
                            _ => "",
                        }
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect()
}
/// Ficha de un solo uso mientras el correo no tiene número. Si vuelve el mismo formulario, es la misma.
fn nonce(o: &Out) -> String {
    let n = match o.token.len() {
        16.. => o.token.clone(),
        _ => fresh(),
    };
    if o.id == 0 {
        format!("<input type=hidden name=n value={n}>")
    } else {
        String::new()
    }
}
pub(super) fn fresh() -> String {
    let mut b = [0u8; 16];
    let _ = getrandom::getrandom(&mut b);
    b.iter().map(|x| format!("{x:02x}")).collect()
}
/// A qué mensaje se responde o cuál se reenvía.
fn origin(me: &Me, o: &Out, kind: Kind) -> String {
    (o.origin != 0)
        .then(|| me.msg(o.origin))
        .flatten()
        .map(|m| {
            format!(
                "<p class=corigin>{}<span>{} <b>{}</b>: {}</span></p>",
                ui::icon(if kind == Kind::Forward {
                    "forward"
                } else {
                    "reply"
                }),
                if kind == Kind::Forward {
                    "Reenvío de un mensaje de"
                } else {
                    "Respuesta a"
                },
                esc(m.from.label()),
                esc(&m.subject)
            )
        })
        .unwrap_or_default()
}
/// Adjuntos del mensaje que se reenvía o se corrige, para elegir cuáles van. Los que están en
/// cuarentena no se ofrecen, ni ninguno a quien no puede descargarlos.
fn original_files(me: &Me, o: &Out, kind: Kind, picked: Option<&[usize]>) -> String {
    if o.id != 0 || (kind != Kind::Forward && o.again == 0) {
        return String::new();
    }
    let again = again::past(me, o.again);
    let list = match &again {
        Some(p) => p.files(),
        None => again::enclosed(store().body(o.origin).unwrap_or_default().atts),
    };
    let row = |(i, a): &(usize, Att)| {
        format!(
            "<label class=wide><input type=checkbox name=fw value={i}{}> {} <small>{}</small></label>",
            if picked.is_none_or(|p| p.contains(i)) {
                " checked"
            } else {
                ""
            },
            esc(&files::safe_name(&a.name)),
            size(a.size as u64)
        )
    };
    let rows: String = list.iter().map(row).collect();
    if rows.is_empty() {
        return String::new();
    }
    let free = match &again {
        Some(p) => p.own() || me.may(Do::Download, &p.m),
        None => me.msg(o.origin).is_some_and(|m| me.may(Do::Download, &m)),
    };
    if !free {
        return "<p class=mhint>Los adjuntos del mensaje original no se reenvían: tu perfil no permite descargarlos.</p>".into();
    }
    format!("<fieldset class=cfw><legend>Adjuntos del mensaje original</legend>{rows}</fieldset>")
}
/// Por qué el correo vuelve a estar en el redactor.
fn state_note(o: &Out) -> String {
    match o.state {
        OutState::Failed => format!(
            "<p class='mnote warn'>{}<b>No enviado.</b> {}</p>",
            ui::icon("triangle-alert"),
            esc(&o.error)
        ),
        // El motivo se anotó al retenerlo: se restauró una copia o se desconectó la cuenta.
        OutState::Held => format!(
            "<p class='mnote warn'>{}Este envío quedó retenido y no ha salido. {} Revísalo antes de enviarlo.</p>",
            ui::icon("triangle-alert"),
            esc(&o.error)
        ),
        OutState::Draft
        | OutState::Scheduled
        | OutState::Sending
        | OutState::Sent
        | OutState::Unsure
        | OutState::Cancelled
        | OutState::Other(_) => String::new(),
    }
}
/// Botones de formato del editor.
fn toolbar() -> String {
    let tools: String = [
        ("bold", "bold", "Negrita"),
        ("italic", "italic", "Cursiva"),
        ("underline", "underline", "Subrayado"),
        ("insertUnorderedList", "list", "Lista"),
        ("insertOrderedList", "list-ordered", "Lista numerada"),
        ("createLink", "link", "Enlace"),
        ("formatBlock", "text-quote", "Cita"),
        ("removeFormat", "remove-formatting", "Quitar formato"),
    ]
    .iter()
    .map(|(cmd, icon, label)| {
        format!(
            "<button type=button class='ghost sm' data-cmd={cmd} title='{label}' aria-label='{label}'>{}</button>",
            ui::icon(icon)
        )
    })
    .collect();
    format!("<div class=ctools role=toolbar aria-label='Formato'>{tools}</div>")
}
/// Lo que no es enviar. Va dos veces: a la vista en una pantalla ancha y, en el móvil, tras los tres puntos, donde
/// una barra de tres filas taparía lo que se escribe. Solo se ve una.
fn rest(o: &Out) -> String {
    format!(
        "{}<button name=op value={} formaction='/crm/buzon/borrador' formnovalidate>Vista previa</button>{}",
        save_button(""),
        ComposeOp::Preview,
        discard(o)
    )
}
fn save_button(class: &str) -> String {
    format!(
        "<button{class} name=op value={} formaction='/crm/buzon/borrador' formnovalidate>Guardar borrador</button>",
        ComposeOp::Save
    )
}
/// «Enviar» y «Programar», según lo que permita el perfil.
fn send_buttons(o: &Out, kind: Kind, x: &Screen, note: &str) -> String {
    if !may_send(kind) {
        return format!(
            "<span class=mhint>Tu perfil permite preparar borradores, pero no enviarlos.</span>{}",
            save_button(" class='primary cnarrow'")
        );
    }
    let mut out = format!(
        "<button class=primary name=op value={} data-send>{}{}</button>",
        ComposeOp::Send,
        ui::icon("send"),
        notes::send_verb(ComposeOp::Send, Some(o))
    );
    // Un presupuesto queda marcado al enviarlo: no puede salir otro día.
    if o.quote.is_none() && team::can(M::CorreoProgramado, A::Crear) {
        out += &format!(
            "<details class=cplan{}><summary class=btn>{}Programar</summary><div class=cplanpop><label>Día y hora<input type=datetime-local name=cuando value='{}'{}></label>{note}<button name=op value={}>Programar envío</button></div></details>",
            if x.wrong(Field::When) { " open" } else { "" },
            ui::icon("calendar-clock"),
            if !x.when.is_empty() {
                esc(&x.when)
            } else if o.planned && o.due > 0 {
                when_input(o.due)
            } else {
                String::new()
            },
            x.marks(Field::When),
            ComposeOp::Schedule
        );
    }
    out
}
/// «Descartar» no es del formulario del correo: lo escrito, que puede pesar, no hace falta para tirarlo.
fn discarded(o: &Out) -> String {
    if o.id == 0 {
        return String::new();
    }
    format!(
        "<form method=post action='/crm/buzon/salida/{}' id=cdescarta></form>",
        o.id
    )
}
fn discard(o: &Out) -> String {
    if o.id != 0 {
        format!(
            "<button class=ghost name=op value={} form=cdescarta>Descartar</button>",
            OutOp::Discard
        )
    } else {
        // Hay quien escribe desde una ficha y no tiene bandeja.
        let to = match (o.contact, &o.quote) {
            (Some(card), Some(k)) => format!("/crm/p/{card}/{}", k.index),
            (Some(card), None) if Kind::of(o) == Kind::New && o.again == 0 => {
                format!("/crm/f/{card}")
            }
            _ if ui::allowed("/crm/buzon") => "/crm/buzon".into(),
            _ => "/crm".into(),
        };
        format!("<a class='btn ghost' href='{to}' data-salir>Cancelar</a>")
    }
}
/// Los adjuntos que ha puesto la persona, cada uno con el número por el que se pide. El PDF del presupuesto va
/// aparte: se rehace al enviar.
fn added(o: &Out) -> impl Iterator<Item = (usize, &Att)> {
    let all = o.atts.iter().enumerate();
    all.filter(|(_, a)| !carried::is_paper(o, a))
}
/// Los nombres de todo lo que irá adjunto.
pub(super) fn enclosed(o: &Out) -> Vec<String> {
    let paper = o.quote.iter();
    paper
        .map(|k| carried::file_name(&k.number))
        .chain(added(o).map(|(_, a)| a.name.clone()))
        .collect()
}
pub(super) fn att_list(o: &Out) -> String {
    if enclosed(o).is_empty() {
        return String::new();
    }
    let rows: String = added(o)
        .map(|(i, a)| {
            format!(
                "<li><a href='/crm/buzon/salida/{}/a/{i}'>{}<span>{}</span></a><small>{}</small><button class='ghost sm' name=quitar_adjunto value={i} formaction='/crm/buzon/borrador' formnovalidate title='Quitar el adjunto' aria-label='Quitar {}'>{}</button></li>",
                o.id,
                ui::icon("paperclip"),
                esc(&a.name),
                size(a.size as u64),
                esc(&a.name),
                ui::icon("x")
            )
        })
        .collect();
    format!(
        "<ul class=catts id=adjuntos>{}{rows}</ul>",
        proposal::attached(o)
    )
}
/// Documentos del CRM que se pueden adjuntar: presupuestos, contratos y archivos de los
/// proyectos del cliente. Solo lo que la persona puede descargar.
fn crm_docs(db: &Database, o: &Out) -> String {
    let Some(c) = o.contact.and_then(|id| web::find(db, id).ok()) else {
        return String::new();
    };
    let mut opts = String::new();
    if team::on(M::Presupuestos, A::Descargar, &c) {
        // El que ya lleva no se ofrece otra vez.
        let own = o.quote.as_ref().map(|k| k.index);
        let others = c.quotes.iter().enumerate();
        for (i, q) in others.filter(|(i, _)| Some(*i) != own) {
            opts += &format!(
                "<option value='p:{}:{i}'>Presupuesto {} (PDF)</option>",
                c.id,
                esc(&q.number)
            );
        }
    }
    if team::on(M::Contratos, A::Descargar, &c) {
        for (i, q) in c
            .quotes
            .iter()
            .enumerate()
            .filter(|(_, q)| q.contract.is_some())
        {
            opts += &format!(
                "<option value='c:{}:{i}'>Contrato {} (PDF)</option>",
                c.id,
                esc(&q.number)
            );
        }
    }
    if team::can(M::Facturacion, A::Descargar) {
        for q in &c.quotes {
            if archive::original(db, &q.number, Paper::Invoice).is_some() {
                opts += &format!(
                    "<option value='f:{}'>Factura del presupuesto {} (PDF)</option>",
                    esc(&q.number),
                    esc(&q.number)
                );
            }
        }
    }
    for (key, id, name, bytes) in kanban::client_files(db, c.id) {
        opts += &format!(
            "<option value='a:{}:{}'>{} · {}</option>",
            esc(&key),
            esc(&id),
            esc(&name),
            size(bytes as u64)
        );
    }
    if opts.is_empty() {
        return String::new();
    }
    format!(
        "<div class=cdocs><label>Documentos de {}<select name=documento><option value=''>Elegir documento…</option>{opts}</select></label><button class=sm name=op value={} formaction='/crm/buzon/borrador' formnovalidate>Adjuntar documento</button></div>",
        esc(&c.name),
        ComposeOp::Document
    )
}
