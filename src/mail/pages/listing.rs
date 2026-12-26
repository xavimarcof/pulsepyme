//! Lista de correos: búsqueda, filtros, acciones masivas y filas.
use super::*;

const PAGE: usize = 50;
const QUICK: [(&str, &str); 8] = [
    ("nl", "No leídos"),
    ("dest", "Destacados"),
    ("adj", "Con adjuntos"),
    ("resp", "Pendientes de respuesta"),
    ("cli", "Clientes"),
    ("opo", "Oportunidades"),
    ("7d", "Últimos 7 días"),
    ("30d", "Últimos 30 días"),
];
/// Fila compacta: nunca lleva el cuerpo, solo el extracto limpio.
fn row(me: &Me, ask: &Ask, hit: &store::Hit, m: &Msg, many: bool, at: i64) -> String {
    let out = m.outbound();
    let brief = bounce::brief(me, m, true);
    let who = if let Some(b) = &brief {
        b.what.to_owned()
    } else if out {
        let to =
            m.to.first()
                .map(|a| a.label())
                .unwrap_or("(sin destinatario)");
        format!("Para: {}", esc(to))
    } else {
        esc(m.from.label())
    };
    let seed = if out {
        m.to.first()
            .map(|a| (a.n.as_str(), a.a.as_str()))
            .unwrap_or(("", "?"))
    } else {
        (m.from.n.as_str(), m.from.a.as_str())
    };
    let face = match &brief {
        Some(b) => notice_face(b.tone),
        None => avatar(seed.0, seed.1),
    };
    let (subject, snippet) = match &brief {
        Some(b) => (&b.subject, &b.text),
        None => (&m.subject, &m.snippet),
    };
    let (state, meta) = badges(me, hit, m, many);
    // El hueco de la etiqueta de estado se reserva: es lo único de la fila que no puede faltar.
    let kept = match state.contains(',') {
        _ if state.is_empty() => "mmeta",
        true => "'mmeta st long'",
        false => "'mmeta st'",
    };
    let unread = if ask.find(&Prefs::default()).threads {
        hit.unread > 0
    } else {
        m.is(store::UNREAD)
    };
    format!(
        "<li class='mrow{}{}' data-id={} data-t={}><label class=mck><input type=checkbox name=ids value={} aria-label='Seleccionar el mensaje de {}'></label><a class=mlink href='{}' data-m={}>{}<span class=mfrom>{who}{}</span><span class={kept}>{state}{meta}</span><time class=mdate datetime='{}' title='{}'>{}</time><span class=mline><span class=msub>{}</span><span class=msnip>{}</span></span></a><button class=mstar name=estrella value='{}:{}' aria-pressed={} aria-label='{}' title='{}'>{}</button></li>",
        if unread { " un" } else { "" },
        if ask.m == m.id { " on" } else { "" },
        m.id,
        m.thread,
        m.id,
        esc(m.from.label()),
        // Sin JavaScript, la página se abre por el mensaje y no por el principio.
        esc(&ask.url(&format!("m={}#m{}", m.id, m.id))),
        m.id,
        face,
        if hit.count > 1 {
            format!(
                " <i class=mcount title='{} mensajes en la conversación'>{}</i>",
                hit.count, hit.count
            )
        } else {
            String::new()
        },
        local_iso(m.date),
        when_full(m.date),
        when_at(m.date, at),
        if subject.trim().is_empty() {
            "(sin asunto)".into()
        } else {
            esc(subject)
        },
        esc(snippet),
        m.id,
        if hit.star { 0 } else { 1 },
        hit.star,
        if hit.star {
            "Quitar de destacados"
        } else {
            "Destacar"
        },
        if hit.star {
            "Quitar de destacados"
        } else {
            "Destacar"
        },
        ui::icon("star"),
    )
}
/// Marcas a la derecha de la fila: si ha rebotado, que va delante y se ve siempre, y lo demás: adjuntos,
/// respuesta pendiente, fase, categoría, etiquetas, persona asignada y buzón.
fn badges(me: &Me, hit: &store::Hit, m: &Msg, many: bool) -> (String, String) {
    let notice = !m.outbound() && !m.returns.is_empty();
    let state = match me.msg(m.about).filter(|_| notice) {
        Some(sent) => bounce::tag(&sent.returns),
        None => bounce::tag(&m.returns),
    };
    let mut meta = String::new();
    // El informe de un servidor no es un archivo que alguien haya mandado.
    if hit.att && !notice {
        meta += &format!(
            "<i class=mi title='Con adjuntos'>{}</i>",
            ui::icon("paperclip")
        );
    }
    if hit.waiting {
        meta += &format!(
            "<i class='mi wait' title='Pendiente de respuesta: el último mensaje es suyo y sigue sin contestar'>{}</i>",
            ui::icon("reply")
        );
    }
    if let Some((_, c)) = me.card(m) {
        meta += &stage_badge(c.stage);
    }
    if !notice {
        meta += &cat_tag(m);
    }
    for l in m.labels.iter().take(2) {
        meta += &format!("<i class=mtag>{}</i>", esc(l));
    }
    if !m.assigned.is_empty() {
        meta += &format!(
            "<i class='mtag who' title='Asignado a {}'>{}</i>",
            esc(&org::name_of(&m.assigned)),
            esc(org::name_of(&m.assigned)
                .split(' ')
                .next()
                .unwrap_or_default())
        );
    }
    let account = me.account(m.account);
    // La carpeta la fijó el CRM y el proveedor no puede reflejar ese cambio concreto.
    if m.hold & store::HOLD_FOLDER != 0
        && account.is_some_and(|a| !act::reflects(a, store::Pending::Move, m.folder))
    {
        meta += "<i class='mtag local' title='Cambio guardado solo en el CRM: el proveedor no lo refleja'>Solo CRM</i>";
    }
    if many {
        if let Some(a) = account {
            meta += &format!(
                "<i class=macct style='{}' title='{}'>{}</i>",
                tint(a),
                esc(&a.address),
                esc(a.address.split('@').next().unwrap_or_default())
            );
        }
    }
    (state, meta)
}
/// Filas y paginación de la consulta.
pub(super) fn rows(me: &Me, ask: &Ask, prefs: &Prefs) -> (String, usize) {
    let q = ask.find(prefs);
    let page = store().list(&q, &me.vis, &me.cards, &me.login, ask.p, PAGE);
    let ids: Vec<u64> = page.hits.iter().map(|h| h.id).collect();
    let msgs = store().msgs(&ids).unwrap_or_default();
    let many = ask.c == 0 && me.accounts.len() > 1;
    let at = now();
    let mut out = String::new();
    for h in &page.hits {
        if let Some(m) = msgs.iter().find(|m| m.id == h.id) {
            out += &row(me, ask, h, m, many, at);
        }
    }
    if page.total > ask.p + page.hits.len() {
        out += &format!(
            "<li class=mmore><a class=btn href='{}' data-more>Cargar más · {} de {}</a></li>",
            esc(&ask.url(&format!("p={}", ask.p + PAGE))),
            ask.p + page.hits.len(),
            page.total
        );
    }
    (out, page.total)
}
/// Quien no tiene buzones: cómo conectar el suyo o, si no le toca a ella, a quién pedírselo.
pub fn no_mailbox() -> String {
    if connect::may() {
        return ui::empty(
            "inbox",
            "Todavía no hay ningún buzón",
            "Conecta tu correo para leerlo y escribir desde aquí.",
            "<a class='btn primary' href='/crm/ajustes/correo/conectar'>Conectar un buzón</a>",
        );
    }
    ui::empty(
        "inbox",
        "Aún no tienes ningún buzón",
        "Pide a quien administra el CRM que conecte tu correo o te dé acceso a un buzón compartido.",
        "",
    )
}
fn empty(ask: &Ask, me: &Me) -> String {
    if me.accounts.is_empty() {
        if me.veiled {
            return ui::empty(
                "inbox",
                "Aún no tiene ningún buzón",
                "Los buzones personales no se muestran en la vista previa de otro perfil.",
                "",
            );
        }
        return no_mailbox();
    }
    if ask.find(&Prefs::default()).filtered() {
        return ui::empty(
            "search",
            "Sin resultados",
            "Ningún correo coincide con la búsqueda y los filtros.",
            &format!(
                "<a class=btn href='{}'>Quitar filtros</a>",
                esc(&ask.to_view(ask.view()))
            ),
        );
    }
    // «Bandeja al día» sería mentira si nunca se ha mirado.
    let shown = me.accounts.iter().filter(|a| ask.c == 0 || a.id == ask.c);
    let mut shown = shown.filter(|a| a.active()).peekable();
    if shown.peek().is_some() && shown.clone().all(|a| a.sync.last_ok == 0) {
        let going = shown.any(|a| sync::busy(a.id) || sync::automatic(a));
        return ui::empty(
            "inbox",
            "Todavía no se ha descargado ningún correo",
            if going {
                "La primera descarga está en marcha: tus correos irán apareciendo aquí."
            } else {
                "Sincroniza para traer el correo de tu buzón al CRM."
            },
            &if going || team::preview() {
                String::new()
            } else {
                format!(
                    "<form method=post action='/crm/buzon/sincronizar' data-sync-now><input type=hidden name=c value={}><input type=hidden name=volver value='{}'><button class=primary data-busy='Sincronizando…'>{}Sincronizar ahora</button></form>",
                    ask.c,
                    esc(&ask.url("")),
                    ui::icon("refresh-cw")
                )
            },
        );
    }
    let (title, text) = match ask.view() {
        View::Inbox => ("Bandeja al día", "No hay correos en la bandeja de entrada."),
        View::Unread => ("Todo leído", "No queda ningún correo sin leer."),
        View::Waiting => (
            "Nada pendiente",
            "Ninguna conversación espera tu respuesta.",
        ),
        View::FollowUp => (
            "Sin seguimientos atrasados",
            "No hay envíos a clientes sin respuesta desde hace más de tres días.",
        ),
        View::Unlinked => (
            "Todo vinculado",
            "No hay correos de personas sin ficha en el CRM.",
        ),
        View::Trash => ("Papelera vacía", "Aquí verás lo que envíes a la papelera."),
        _ => ("Nada por aquí", "Esta vista no tiene correos."),
    };
    ui::empty(ask.view().icon(), title, text, "")
}
fn title(ask: &Ask, me: &Me, prefs: &Prefs) -> String {
    if ask.find(prefs).filtered() {
        return "Resultados".into();
    }
    let mut t = nivel::say(ask.view().label());
    if let Some(a) = me.account(ask.c) {
        t += &format!(" · {}", a.address);
    }
    t
}
/// Columna de la lista: búsqueda, filtros, acciones masivas y filas.
pub(super) fn list_column(me: &Me, ask: &Ask, prefs: &Prefs) -> String {
    let (rows, total) = rows(me, ask, prefs);
    let active = active(me, ask);
    // Sin correos no hay nada que marcar, y lo que se ofrece en su lugar tiene su propio formulario.
    let body = if rows.is_empty() {
        format!(
            "<div class=mbulk><div class=mempty>{}</div></div>",
            empty(ask, me)
        )
    } else {
        format!(
            "<form class=mbulk method=post action='/crm/buzon/accion' id=masivo><input type=hidden name=volver value='{}'><div class=mbar><label class=mall><input type=checkbox data-all aria-label='Seleccionar todos'><span data-count>Seleccionar</span></label><div class=mbacts>{}</div></div><ul class=mrows id=filas data-total={total}>{rows}</ul></form>",
            esc(&ask.url("")),
            bulk(me, ask)
        )
    };
    format!(
        "<section class=ml aria-label='Lista de correos'><header class=mlh><div class=mlt><button type=button class='ghost sm mmenu' data-folders aria-label='Carpetas'>{}</button><h1>{}</h1><small class=mtotal>{}</small>{}</div><div class=mfind><form class=msearch action='/crm/buzon' role=search>{}<input type=search name=q value='{}' placeholder='Buscar en el correo' aria-label='Buscar en el correo' maxlength=200><button class='ghost sm' aria-label='Buscar'>{}</button></form>{}</div><div class=mchips>{active}{}</div></header>{}{body}</section>",
        ui::icon("menu"),
        esc(&title(ask, me, prefs)),
        how_many(total, prefs),
        view_menu(ask, prefs),
        place(ask),
        esc(&ask.q),
        ui::icon("search"),
        advanced(ask, prefs, !active.is_empty()),
        chips(ask),
        cut_off(me, ask),
    )
}
/// Las cuentas que han dejado de funcionar, donde se notaría su silencio.
fn cut_off(me: &Me, ask: &Ask) -> String {
    let list = setup::cut_off(me);
    let shown = list.iter().filter(|x| ask.c == 0 || x.id == ask.c);
    let rows: String = shown
        .map(|x| {
            format!(
                "<p>{}<span>{}</span>{}</p>",
                ui::icon("cloud-off"),
                esc(&x.text),
                x.fix.as_ref().map_or(String::new(), |to| format!(
                    "<a class='btn sm' href='{}'>Volver a conectar</a>",
                    esc(to)
                ))
            )
        })
        .collect();
    if rows.is_empty() {
        return rows;
    }
    format!("<div class=mcut role=status>{rows}</div>")
}
fn how_many(total: usize, prefs: &Prefs) -> String {
    match total {
        0 => String::new(),
        1 => "1 conversación".into(),
        n => format!(
            "{n} {}",
            if prefs.threads {
                "conversaciones"
            } else {
                "mensajes"
            }
        ),
    }
}
/// Filtros rápidos.
fn chips(ask: &Ask) -> String {
    QUICK
        .iter()
        .map(|(k, l)| {
            format!(
                "<a class='chip{}' href='{}'{}>{l}</a>",
                if ask.has(k) { " on" } else { "" },
                esc(&ask.toggled(k)),
                if ask.has(k) { " aria-pressed=true" } else { "" }
            )
        })
        .collect()
}
/// Filtros de la búsqueda avanzada en uso, cada uno con su enlace para quitarlo.
fn active(me: &Me, ask: &Ask) -> String {
    let mut active = String::new();
    let mut chip = |label: &str, value: &str, clear: fn(&mut Ask)| {
        if value.is_empty() {
            return;
        }
        let mut without = Ask {
            p: 0,
            m: 0,
            ..ask.clone()
        };
        clear(&mut without);
        active += &format!(
            "<a class='chip on' href='{}' title='Quitar este filtro'>{label}: {} <b aria-hidden=true>×</b></a>",
            esc(&without.url("")),
            esc(value)
        );
    };
    chip("De", &ask.de, |a| a.de.clear());
    chip("Para", &ask.para, |a| a.para.clear());
    chip("Asunto", &ask.asunto, |a| a.asunto.clear());
    chip("Desde", &ask.desde, |a| a.desde.clear());
    chip("Hasta", &ask.hasta, |a| a.hasta.clear());
    let cat = if ask.cat.is_empty() {
        ""
    } else {
        ask.category().label()
    };
    chip("Categoría", cat, |a| a.cat.clear());
    chip("Etiqueta", &ask.et, |a| a.et.clear());
    let who = if knows(&ask.asg) {
        org::name_of(&ask.asg)
    } else {
        ask.asg.clone()
    };
    chip("Asignado", &who, |a| a.asg.clear());
    if ask.ct != 0 {
        let name = me
            .people
            .get(&ask.ct)
            .map(|c| c.name.clone())
            .unwrap_or_else(|| "ficha".into());
        chip("Contacto", &name, |a| a.ct = 0);
    }
    active
}
fn hidden(k: &str, v: &str) -> String {
    if v.is_empty() {
        String::new()
    } else {
        format!("<input type=hidden name={k} value='{}'>", esc(v))
    }
}
/// Vista, buzón y filtros rápidos, para que un formulario de búsqueda no los pierda.
fn place(ask: &Ask) -> String {
    let v = if ask.view() == View::Inbox {
        ""
    } else {
        ask.view().key()
    };
    let c = if ask.c == 0 {
        String::new()
    } else {
        ask.c.to_string()
    };
    hidden("v", v) + &hidden("c", &c) + &hidden("f", &ask.f)
}
/// ¿Puede la persona buscar por esta otra? Quien no reparte el correo ni ve a los usuarios, solo por ella
/// misma: la lista le daría las cuentas del equipo.
fn knows(login: &str) -> bool {
    login == team::login() || team::can(M::Buzon, A::Asignar) || team::can(M::Usuarios, A::Ver)
}
/// Búsqueda avanzada, desplegable. `on`: alguno de sus filtros está en uso.
fn advanced(ask: &Ask, prefs: &Prefs, on: bool) -> String {
    let cats: String = Cat::ALL
        .iter()
        .filter(|c| !c.unset())
        .map(|c| {
            format!(
                "<option value={c}{}>{}</option>",
                if ask.cat == c.text() { " selected" } else { "" },
                c.label()
            )
        })
        .collect();
    let people: String = org::assignable()
        .iter()
        .filter(|(login, _)| knows(login))
        .map(|(login, name)| {
            format!(
                "<option value='{}'{}>{}</option>",
                esc(login),
                if ask.asg == *login { " selected" } else { "" },
                esc(name)
            )
        })
        .collect();
    format!(
        "<details class=madv{}><summary title='Búsqueda avanzada' aria-label='Búsqueda avanzada'>{}</summary><form action='/crm/buzon' class=madvform>{}<label>Remitente<input name=de value='{}' maxlength=120></label><label>Destinatario<input name=para value='{}' maxlength=120></label><label>Asunto<input name=asunto value='{}' maxlength=120></label><label>Contiene<input name=q value='{}' maxlength=200></label><label>Desde<input type=date name=desde value='{}'></label><label>Hasta<input type=date name=hasta value='{}'></label><label>Categoría<select name=cat><option value=''>Cualquiera</option>{cats}</select></label><label>Etiqueta<input name=et value='{}' maxlength=30></label><label>Asignado a<select name=asg><option value=''>Cualquiera</option>{people}</select></label><div class=madvacts><button class=primary>Buscar</button><a class=btn href='{}'>Limpiar</a></div></form>{}</details>",
        if on { " data-on" } else { "" },
        ui::icon("sliders-horizontal"),
        place(ask),
        esc(&ask.de),
        esc(&ask.para),
        esc(&ask.asunto),
        esc(&ask.q),
        esc(&ask.desde),
        esc(&ask.hasta),
        esc(&ask.et),
        esc(&ask.to_view(ask.view())),
        save_search(ask, prefs),
    )
}
/// Guardar la búsqueda actual con un nombre.
fn save_search(ask: &Ask, prefs: &Prefs) -> String {
    if ask.find(prefs).filtered() && !team::preview() {
        format!(
            "<form method=post action='/crm/buzon/busqueda' class=msave><input type=hidden name=consulta value='{}'><label>Guardar esta búsqueda como<input name=nombre required maxlength=40 placeholder='Presupuestos de este mes'></label><button>Guardar búsqueda</button></form>",
            esc(&ask.base())
        )
    } else {
        String::new()
    }
}
/// Acciones sobre los mensajes seleccionados: las que el perfil permite en la carpeta abierta.
/// El servidor vuelve a comprobar cada mensaje.
fn bulk(me: &Me, ask: &Ask) -> String {
    let may = |m: perms::M, a: perms::A| team::can(m, a) || me.accounts.iter().any(|x| x.personal);
    let mut bulk = String::new();
    if team::preview() {
        return bulk;
    }
    let b = |op: MailOp, icon: &str, label: &str| {
        format!(
            "<button class='ghost sm' name=op value={op} title='{label}' aria-label='{label}'>{}<span>{label}</span></button>",
            ui::icon(icon)
        )
    };
    if may(M::Buzon, A::Editar) {
        bulk += &b(MailOp::Read, "mail-open", "Leído");
        bulk += &b(MailOp::Unread, "mail", "No leído");
    }
    if may(M::Buzon, A::Archivar) && !matches!(ask.view(), View::Archive | View::Trash | View::Spam)
    {
        bulk += &b(MailOp::Archive, "archive", "Archivar");
    }
    if may(M::Buzon, A::Eliminar) && ask.view() != View::Trash {
        bulk += &b(MailOp::Trash, "trash-2", "Papelera");
    }
    if may(M::Buzon, A::Restaurar) && matches!(ask.view(), View::Archive | View::Trash | View::Spam)
    {
        bulk += &b(MailOp::Restore, "undo-2", "Recuperar");
    }
    bulk
}
/// Opciones de vista (densidad, panel, conversaciones, pantalla completa).
fn view_menu(ask: &Ask, prefs: &Prefs) -> String {
    let seg = |name: &str, on: bool, icon: &str, label: &str| {
        format!(
            "<button name={name} value={} aria-pressed={on} title='{label}'>{}<span>{label}</span></button>",
            if on { 0 } else { 1 },
            ui::icon(icon)
        )
    };
    format!(
        "<details class=mview><summary class='btn ghost sm' title='Opciones de vista' aria-label='Opciones de vista'>{}</summary><form class=mviewpop method=post action='/crm/buzon/preferencias'><input type=hidden name=volver value='{}'>{}{}{}{}</form></details>",
        ui::icon("rows-3"),
        esc(&ask.url(&if ask.m != 0 {
            format!("m={}", ask.m)
        } else {
            String::new()
        })),
        seg("comoda", prefs.roomy, "rows-2", "Filas cómodas"),
        seg("panel", prefs.pane, "panel-right", "Panel de lectura"),
        seg(
            "hilos",
            prefs.threads,
            "messages-square",
            "Agrupar conversaciones"
        ),
        seg("ancho", prefs.wide, "maximize-2", "Pantalla completa"),
    )
}
