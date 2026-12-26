//! Panel contextual del mensaje abierto: la ficha de la otra parte y lo que se puede hacer
//! con ella desde el correo. Cada bloque pide su propio permiso, y ninguno repite el texto
//! de los correos.
use super::*;

/// El mensaje abierto y lo que puede hacer con él quien lo mira.
struct Panel<'a> {
    db: &'a Database,
    me: &'a Me,
    ask: &'a Ask,
    m: &'a Msg,
    who: store::Addr,
    edit: bool,
    create: bool,
    /// Se mira el CRM con los ojos de otro: se enseñan los datos, no las acciones.
    preview: bool,
}
pub fn panel(db: &Database, me: &Me, ask: &Ask, m: &Msg) -> String {
    let p = Panel {
        db,
        me,
        ask,
        m,
        who: other(m),
        edit: me.may(Do::Mark, m),
        create: me.may(Do::Create, m),
        preview: team::preview(),
    };
    let linked = m.contact.and_then(|id| web::find(db, id).ok());
    let mut out = String::from("<aside class=mcrm aria-label='Información del CRM'>");
    out += &match &linked {
        Some(c) => p.card(c),
        None => p.stranger(),
    };
    out += &p.note();
    out += &p.keep_file();
    out += &rules::ai_panel(me, ask, m);
    out + "</aside>"
}
impl Panel<'_> {
    fn form(&self, op: LinkOp, body: &str, button: &str) -> String {
        format!(
            "<form method=post action='/crm/buzon/crm' class=mcrmform><input type=hidden name=m value={}><input type=hidden name=volver value='{}'>{body}<button class=sm name=op value={op}>{button}</button></form>",
            self.m.id,
            esc(&self.ask.url(&format!("m={}", self.m.id))),
        )
    }
    /// Ficha vinculada: sus datos, lo que hay abierto con ella y lo que se puede añadir.
    fn card(&self, c: &Contact) -> String {
        let mut out = identity(c);
        out += &deals(c);
        out += &quotes(c);
        out += &unpaid(self.db, c);
        out += &projects(self.db, c);
        out += &follow_ups(c);
        out += &last_contacts(c);
        out += &format!(
            "<p class=mcrmlinks><a class='btn sm' href='/crm/f/{0}'>Abrir la ficha</a><a class='btn sm' href='/crm/buzon?v=todos&ct={0}'>Todo su correo</a></p>",
            c.id
        );
        if !self.preview {
            out += &self.card_actions(c)
        }
        out
    }
    fn card_actions(&self, c: &Contact) -> String {
        let subject = esc(&self.m.subject.chars().take(120).collect::<String>());
        let mut out = String::new();
        if team::on(M::Seguimientos, A::Crear, c) {
            let body = format!(
                "<label>Qué hay que hacer<input name=texto required maxlength=200 value='Responder: {subject}'></label><label>Fecha<input type=date name=fecha required value='{}'></label>",
                chrono::Local::now().format("%Y-%m-%d")
            );
            out += &fold(
                "Crear seguimiento",
                &self.form(LinkOp::Task, &body, "Crear seguimiento"),
            );
        }
        if team::on(M::Oportunidades, A::Crear, c) {
            let body = format!(
                "<label>Nombre<input name=texto required maxlength=140 value='{subject}'></label><label>Importe estimado sin IVA (opcional)<input name=importe inputmode=decimal maxlength=12 placeholder='1200,50'></label>"
            );
            out += &fold(
                "Crear oportunidad",
                &self.form(LinkOp::Deal, &body, "Crear oportunidad"),
            );
        }
        if team::on(M::Presupuestos, A::Crear, c) {
            out += &format!(
                "<a class=mcrmgo href='/crm/f/{}#presupuestos'>Preparar un presupuesto en la ficha</a>",
                c.id
            );
        }
        if team::can(M::Proyectos, A::Crear) {
            out += "<a class=mcrmgo href='/crm/proyectos'>Crear un proyecto</a>";
        }
        if self.edit && self.m.link != 0 {
            out += &fold(
                "Desvincular de esta ficha",
                &self.form(
                    LinkOp::Unlink,
                    "<p class=mhint>La conversación deja de aparecer en la ficha. El historial de la ficha y el registro de actividad se conservan.</p>",
                    "Desvincular",
                ),
            );
        }
        out
    }
    /// Remitente sin ficha: a quién se parece y cómo vincularlo o darlo de alta.
    fn stranger(&self) -> String {
        let who = &self.who;
        let mut out = format!(
            "<header><h3>{}{}</h3><i class=mtag>Sin ficha</i></header><p class=maddr data-copy='{}'>{}</p>",
            ui::icon("link-2-off"),
            esc(who.label()),
            esc(&who.a),
            esc(&who.a)
        );
        if self.m.link == 3 {
            out += "<p class=mhint>Alguien desvinculó esta conversación a mano: no se volverá a vincular sola.</p>";
        }
        if self.preview || !(self.edit || self.create) {
            return out;
        }
        let hints = hints(self.me, &who.a);
        if self.edit {
            out += &self.suggested(&hints);
            out += &fold(
                "Vincular a una ficha existente",
                &self.form(
                    LinkOp::Link,
                    "<label>Nombre, empresa o correo de la ficha<input name=busca required maxlength=120></label>",
                    "Buscar y vincular",
                ),
            );
        }
        if self.create && team::can(M::Leads, A::Crear) && !who.a.is_empty() {
            out += &self.new_lead(hints.is_empty())
        }
        out
    }
    fn suggested(&self, hints: &[(u64, &Card, &str)]) -> String {
        let items = hints.iter().take(5).map(|(id, c, why)| {
            format!(
                "<li><span>{} <small>{} · {why}</small></span>{}</li>",
                esc(&c.name),
                esc(&c.company),
                self.form(
                    LinkOp::Link,
                    &format!("<input type=hidden name=ficha value={id}>"),
                    "Vincular"
                )
            )
        });
        list("Posibles fichas", "ul class=mhints", items)
    }
    /// Alta con los datos del remitente. Sale desplegada si no se parece a ninguna ficha.
    fn new_lead(&self, open: bool) -> String {
        let who = &self.who;
        let body = format!(
            "<label>Nombre<input name=nombre required maxlength=160 value='{}'></label><label>Empresa<input name=empresa maxlength=160></label><label>Teléfono<input name=telefono maxlength=60 inputmode=tel></label><label class=wide><input type=checkbox name=oportunidad value=1> Crear también una oportunidad con el asunto del correo</label><p class=mhint>Correo: {}. Si ya existe una ficha con esta dirección no se crea otra.</p>",
            esc(if who.n.is_empty() {
                who.a.split('@').next().unwrap_or_default()
            } else {
                &who.n
            }),
            esc(&who.a)
        );
        details(
            if open { " open" } else { "" },
            &nivel::say("Crear un lead con este remitente"),
            &self.form(LinkOp::Lead, &body, &nivel::say("Crear lead")),
        )
    }
    /// Nota interna de la conversación.
    fn note(&self) -> String {
        if !self.edit || self.preview {
            return String::new();
        }
        fold(
            "Añadir una nota interna",
            &self.form(
                LinkOp::Note,
                "<label>Nota (solo la ve el equipo; no se envía)<textarea name=texto required maxlength=1000 rows=3></textarea></label>",
                "Guardar nota",
            ),
        )
    }
    /// Guardar un adjunto en un proyecto, si hay alguno que sirva y dónde ponerlo.
    fn keep_file(&self) -> String {
        let may = |what| self.me.may(what, self.m);
        if !may(Do::Save) || !may(Do::Download) || self.preview {
            return String::new();
        }
        let body = store().body(self.m.id).unwrap_or_default();
        let files: String = body
            .atts
            .iter()
            .enumerate()
            .filter(|(_, a)| {
                !a.inline
                    && a.risk.is_empty()
                    && matches!(files::ext(&a.name).as_str(), "pdf" | "png" | "jpg" | "jpeg")
            })
            .map(|(i, a)| {
                format!(
                    "<option value={i}>{}</option>",
                    esc(&files::safe_name(&a.name))
                )
            })
            .collect();
        let mut projects = kanban::editable(self.db);
        if files.is_empty() || projects.is_empty() {
            return String::new();
        }
        // Primero los proyectos del cliente vinculado.
        projects.sort_by_key(|p| Some(p.2) != self.m.contact);
        let dest: String = projects
            .iter()
            .take(200)
            .map(|(k, t, _)| format!("<option value='{}'>{}</option>", esc(k), esc(t)))
            .collect();
        let body = format!(
            "<label>Adjunto<select name=adjunto>{files}</select></label><label>Proyecto<select name=proyecto>{dest}</select></label><p class=mhint>PDF, JPG o PNG de hasta 5 MB. Se comprueba el contenido real del archivo.</p>"
        );
        details(
            " id=guardar",
            "Guardar un adjunto en un proyecto",
            &self.form(LinkOp::Keep, &body, "Guardar en el proyecto"),
        )
    }
}

// ── Piezas ──
fn fold(title: &str, body: &str) -> String {
    details("", title, body)
}
fn details(attrs: &str, title: &str, body: &str) -> String {
    format!("<details{attrs}><summary>{title}</summary>{body}</details>")
}
/// Lista con título. Sin elementos no aparece.
fn list(title: &str, tag: &str, items: impl Iterator<Item = String>) -> String {
    let items: String = items.collect();
    if items.is_empty() {
        return items;
    }
    format!("<h4>{title}</h4><{tag}>{items}</ul>")
}

// ── Lo que se enseña de la ficha ──
fn identity(c: &Contact) -> String {
    let mut out = format!(
        "<header><h3>{}<a href='/crm/f/{}'>{}</a></h3>{}</header><dl>",
        ui::icon("user-round"),
        c.id,
        esc(&c.name),
        ui::stage(c.stage)
    );
    for (k, v) in [
        ("Empresa", esc(&c.company)),
        ("Correo", esc(&c.email)),
        ("Teléfono", esc(&c.phone)),
        (
            "Responsable",
            if c.assigned.is_empty() {
                "Sin asignar".into()
            } else {
                esc(&org::name_of(&c.assigned))
            },
        ),
    ] {
        if !v.trim().is_empty() {
            out += &format!("<dt>{k}<dd>{v}")
        }
    }
    out + "</dl>"
}
/// El importe de algo de la ficha, con el mismo permiso que en ella: el de su módulo.
fn price(m: M, c: &Contact, cents: i64) -> String {
    if team::on(m, A::Importes, c) {
        format!(" · {}", web::amount(cents))
    } else {
        String::new()
    }
}
fn deals(c: &Contact) -> String {
    if !team::on(M::Oportunidades, A::Ver, c) {
        return String::new();
    }
    let open = c
        .deals
        .iter()
        .filter(|d| d.status == DealStatus::Open)
        .take(4);
    list(
        "Oportunidades abiertas",
        "ul",
        open.map(|d| {
            format!(
                "<li>{}{}</li>",
                esc(&d.name),
                if d.amount > 0 {
                    price(M::Oportunidades, c, d.amount)
                } else {
                    String::new()
                }
            )
        }),
    )
}
fn quotes(c: &Contact) -> String {
    if !team::on(M::Presupuestos, A::Ver, c) {
        return String::new();
    }
    list(
        "Presupuestos",
        "ul",
        c.quotes.iter().rev().take(4).map(|q| {
            format!(
                "<li>{} · {}{}</li>",
                esc(&q.number),
                esc(q.status.text()),
                price(M::Presupuestos, c, q.total)
            )
        }),
    )
}
fn unpaid(db: &Database, c: &Contact) -> String {
    if !dashboard::work::may_see_balance(c) || !team::money_ok() {
        return String::new();
    }
    let numbers: HashSet<&str> = c.quotes.iter().map(|q| q.number.as_str()).collect();
    let billed = dashboard::read(db).map(|s| s.billed()).unwrap_or_default();
    let due = billed
        .iter()
        .filter(|b| b.balance > 0 && numbers.contains(b.quote.as_str()))
        .take(4);
    list(
        "Facturas pendientes de cobro",
        "ul",
        due.map(|b| {
            format!(
                "<li>{} · {}{}</li>",
                esc(&b.reference),
                web::money(b.balance),
                if b.due.is_empty() {
                    String::new()
                } else {
                    format!(" · vence {}", ui::date(&b.due))
                }
            )
        }),
    )
}
fn projects(db: &Database, c: &Contact) -> String {
    if !team::can(M::Proyectos, A::Ver) {
        return String::new();
    }
    let (Ok(s), Ok(cs)) = (dashboard::read(db), all(db)) else {
        return String::new();
    };
    let mine = kanban::visible(&s, &cs)
        .into_iter()
        .filter(|(p, ..)| p.client == c.id && !p.archived)
        .take(4);
    list(
        "Proyectos",
        "ul",
        mine.map(|(p, ..)| {
            format!(
                "<li><a href='/crm/proyectos?open={}'>{}</a></li>",
                esc(&p.key),
                esc(&p.title)
            )
        }),
    )
}
fn follow_ups(c: &Contact) -> String {
    if !team::on(M::Seguimientos, A::Ver, c) {
        return String::new();
    }
    let mut next: Vec<_> = c.tasks.iter().filter(|t| t.pending()).collect();
    next.sort_by(|a, b| a.date.cmp(&b.date));
    list(
        "Próximos seguimientos",
        "ul",
        next.iter()
            .take(3)
            .map(|t| format!("<li>{} · {}</li>", ui::date(&t.date), esc(&t.text))),
    )
}
/// Últimos apuntes de la ficha. El texto de los correos no se repite aquí.
fn last_contacts(c: &Contact) -> String {
    if !team::shows(perms::Field::Notas) {
        return String::new();
    }
    let last = c
        .history
        .iter()
        .rev()
        .filter(|h| !h.contains(IMPORTED))
        .take(3);
    list(
        "Últimos contactos",
        "ul class=mhist",
        last.map(|h| {
            let said = crate::dates::split(h).map_or_else(
                || crate::dates::spoken(h).0,
                |(at, rest)| {
                    format!(
                        "{} · {}",
                        crate::dates::moment(at),
                        crate::dates::spoken(rest).0
                    )
                },
            );
            format!(
                "<li>{}</li>",
                esc(&said.chars().take(160).collect::<String>())
            )
        }),
    )
}
