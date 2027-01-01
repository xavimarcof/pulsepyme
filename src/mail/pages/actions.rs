//! Barra de acciones de la conversación abierta. Cada botón sale solo si la persona puede
//! hacer eso con este mensaje; el servidor lo vuelve a comprobar al recibir la orden.
use super::*;

pub(super) fn tools(me: &Me, ask: &Ask, m: &Msg) -> String {
    if team::preview() {
        return String::new();
    }
    let a = me.account(m.account);
    let forms = classify(me, m) + &relocate(me, m, a) + &assign(me, m);
    format!(
        "<form class=mtools method=post action='/crm/buzon/accion'><input type=hidden name=ids value={}><input type=hidden name=volver value='{}'><input type=hidden name=aqui value='{}'>{}{}<details class=mmoremenu><summary class='btn ghost sm' aria-label='Más acciones' title='Más acciones'>{}</summary><div class=mpop><div class=mpophead><strong>Más acciones</strong><button type=button class='ghost sm' data-close-actions>Cerrar</button></div>{}{}{}{}</div></details></form>",
        m.id,
        esc(&ask.url("")),
        esc(&ask.url(&format!("m={}", m.id))),
        answer(me, m, false),
        handle(me, m, false),
        ui::icon("ellipsis"),
        // En el móvil la barra es de una fila: lo que no cabe en ella está aquí.
        answer(me, m, true) + &handle(me, m, true),
        more(me, m, a),
        if forms.is_empty() {
            String::new()
        } else {
            format!("<div class=mforms>{forms}</div>")
        },
        a.map_or(String::new(), local_only),
    )
}
/// Botón de una operación. Con `keep`, la conversación sigue abierta después.
fn button(op: MailOp, icon: &str, label: &str, keep: bool) -> String {
    placed("", op, icon, label, keep)
}
/// Lo mismo, con la clase que dice si va a la vista solo en una pantalla ancha o tras los tres puntos en el móvil.
fn placed(place: &str, op: MailOp, icon: &str, label: &str, keep: bool) -> String {
    format!(
        "<button class='ghost sm{place}' name=op value={op} data-act={op} title='{label}' aria-label='{label}'{}>{}<span>{label}</span></button>",
        if keep { " data-stay" } else { "" },
        ui::icon(icon)
    )
}
/// Dónde va lo que en el móvil no cabe en la barra.
fn place(menu: bool) -> &'static str {
    if menu { " mless" } else { " mwide" }
}
/// Responder, responder a todos y reenviar. El redactor cita el mensaje: quien no puede
/// abrir su contenido tampoco puede contestarlo desde aquí. `menu`: solo lo que en el móvil va tras los tres puntos.
fn answer(me: &Me, m: &Msg, menu: bool) -> String {
    let mut out = String::new();
    if !me.may(Do::Read, m) {
        return out;
    }
    // A un aviso del servidor no hay a quién contestar.
    let notice = !m.outbound() && !m.returns.is_empty();
    let reply = compose::may(compose::Kind::Reply) && me.sender(m.account).is_some() && !notice;
    if reply && !menu {
        out += &format!(
            "<a class='btn sm' href='/crm/buzon/redactar?r={}' data-compose>{}<span>Responder</span></a>",
            m.id,
            ui::icon("reply")
        );
    }
    if reply && m.to.len() + m.cc.len() > 1 {
        out += &format!(
            "<a class='btn ghost sm{}' href='/crm/buzon/redactar?r={}&todos=1' data-compose title='Responder a todos' aria-label='Responder a todos'>{}<span>{}</span></a>",
            place(menu),
            m.id,
            ui::icon("reply-all"),
            if menu { "Responder a todos" } else { "A todos" }
        );
    }
    // Sin «Responder», es lo primero de la barra: se queda en ella.
    if compose::may(compose::Kind::Forward) && me.sender(m.account).is_some() && (reply || !menu) {
        out += &format!(
            "<a class='btn ghost sm{}' href='/crm/buzon/redactar?rv={}' data-compose title='Reenviar' aria-label='Reenviar'>{}<span>Reenviar</span></a>",
            if reply { place(menu) } else { "" },
            m.id,
            ui::icon("forward")
        );
    }
    out
}
/// Archivar, tirar, recuperar y marcar. `menu`: solo lo que en el móvil va tras los tres puntos.
fn handle(me: &Me, m: &Msg, menu: bool) -> String {
    let mut out = String::new();
    if menu {
        return marks(me, m, place(menu));
    }
    let filed = matches!(m.folder, store::ARCHIVE | store::TRASH | store::SPAM);
    if me.may(Do::Archive, m) && !filed {
        out += &button(MailOp::Archive, "archive", "Archivar", false);
    }
    if me.may(Do::Trash, m) && m.folder != store::TRASH {
        out += &button(MailOp::Trash, "trash-2", "Papelera", false);
    }
    if me.may(Do::Restore, m) && filed {
        out += &button(
            MailOp::Restore,
            "undo-2",
            "Mover a la bandeja de entrada",
            false,
        );
    }
    out + &marks(me, m, place(menu))
}
fn marks(me: &Me, m: &Msg, place: &str) -> String {
    if !me.may(Do::Mark, m) {
        return String::new();
    }
    let read = if m.is(store::UNREAD) {
        placed(place, MailOp::Read, "mail-open", "Marcar como leído", true)
    } else {
        placed(place, MailOp::Unread, "mail", "Marcar como no leído", false)
    };
    let star = if m.is(store::STAR) {
        placed(place, MailOp::Unstar, "star", "Quitar de destacados", true)
    } else {
        placed(place, MailOp::Star, "star", "Destacar", true)
    };
    read + &star
}
/// Menú «Más acciones»: spam, imprimir, original y copiar la dirección.
fn more(me: &Me, m: &Msg, a: Option<&Account>) -> String {
    let mut out = String::new();
    if me.may(Do::Trash, m) && m.folder != store::SPAM {
        out += &button(MailOp::Spam, "shield-alert", "Marcar como spam", false);
    }
    if me.may(Do::Read, m) {
        out += &format!(
            "<a class='btn ghost sm' href='/crm/buzon/m/{}/imprimir' target=_blank rel=noopener>{}<span>Imprimir</span></a>",
            m.id,
            ui::icon("printer")
        );
    }
    if me.may(Do::Export, m) && me.may(Do::Read, m) && a.is_some_and(|a| a.caps.raw) {
        out += &format!(
            "<a class='btn ghost sm' href='/crm/buzon/m/{}/original' download>{}<span>Descargar original</span></a>",
            m.id,
            ui::icon("file-down")
        );
    }
    out + &format!(
        "<button type=button class='ghost sm' data-copy='{}'>{}<span>Copiar dirección</span></button>",
        esc(&m.from.a),
        ui::icon("copy")
    )
}
/// Categoría y etiquetas.
fn classify(me: &Me, m: &Msg) -> String {
    if !me.may(Do::Mark, m) {
        return String::new();
    }
    let cats: String = Cat::ALL
        .iter()
        .map(|c| {
            format!(
                "<option value='{c}'{}>{}</option>",
                if m.cat == *c { " selected" } else { "" },
                c.label()
            )
        })
        .collect();
    let mut out = format!(
        "<label>Categoría<select name=cat>{cats}</select></label><button class=sm name=op value={} data-stay>{}</button><label>Etiqueta<input name=etiqueta maxlength=30 placeholder='Añadir etiqueta' list=metq></label><button class=sm name=op value={} data-stay>Etiquetar</button>",
        MailOp::Category,
        if m.cat_ok || m.cat.unset() {
            "Clasificar"
        } else {
            "Confirmar o corregir"
        },
        MailOp::Label,
    );
    if !m.labels.is_empty() {
        out += &format!(
            "<div class=mlabels>{}</div>",
            m.labels
                .iter()
                .map(|l| format!("<button class='chip' name=quitar value='{}' title='Quitar la etiqueta' data-stay>{} ×</button>", esc(l), esc(l)))
                .collect::<String>()
        );
    }
    out
}
/// Mover a otra carpeta real del buzón: solo si el proveedor las tiene, y a las que la persona puede.
fn relocate(me: &Me, m: &Msg, a: Option<&Account>) -> String {
    let Some(a) = a.filter(|a| a.caps.folders && a.active()) else {
        return String::new();
    };
    let dirs: String = a
        .known
        .iter()
        .filter(|f| f.path != m.path && !Role::parse(&f.role).outbound())
        .filter(|f| act::may_move(me, m, f.code()))
        .map(|f| format!("<option value='{}'>{}</option>", esc(&f.path), esc(&f.name)))
        .collect();
    if dirs.is_empty() {
        return dirs;
    }
    format!(
        "<label>Mover a la carpeta<select name=carpeta>{dirs}</select></label><button class=sm name=op value={}>Mover</button>",
        MailOp::Folder
    )
}
fn assign(me: &Me, m: &Msg) -> String {
    if !me.may(Do::Assign, m) {
        return String::new();
    }
    let mut people = me.account(m.account).map(readers).unwrap_or_default();
    if !m.assigned.is_empty() && !people.iter().any(|(l, _)| *l == m.assigned) {
        people.push((m.assigned.clone(), org::name_of(&m.assigned)))
    }
    let people: String = people
        .iter()
        .map(|(login, name)| {
            format!(
                "<option value='{}'{}>{}</option>",
                esc(login),
                if m.assigned == *login {
                    " selected"
                } else {
                    ""
                },
                esc(name)
            )
        })
        .collect();
    format!(
        "<label>Asignar la conversación a<select name=persona><option value=''>Nadie</option>{people}</select></label><button class=sm name=op value={} data-stay>Asignar</button>",
        MailOp::Assign
    )
}
/// Aviso si el proveedor no puede reflejar lo que se marque o se tire aquí.
fn local_only(a: &Account) -> String {
    if a.caps.flags && a.caps.trash {
        return String::new();
    }
    format!(
        "<p class=mhint>{}En {} estos cambios se guardan solo en el CRM{}.</p>",
        ui::icon("info"),
        esc(&a.address),
        if a.caps.note.is_empty() {
            String::new()
        } else {
            format!(": {}", esc(a.caps.note.trim_end_matches('.')))
        }
    )
}
