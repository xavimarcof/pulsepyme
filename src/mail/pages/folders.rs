//! Columna de carpetas: correo, buzones, vistas del CRM, búsquedas guardadas y sincronización.
use super::*;

/// Lo que comparten los enlaces de la columna.
struct Nav<'a> {
    me: &'a Me,
    ask: &'a Ask,
    prefs: &'a Prefs,
    counts: store::Counts,
    /// Buzones de la vista: el elegido o todos.
    shown: Vec<&'a Account>,
}
/// Número junto a un enlace; nada si es cero.
fn number(n: u32) -> String {
    if n > 0 {
        format!("<b class=mnum>{n}</b>")
    } else {
        String::new()
    }
}
/// Título y enlaces de un apartado; nada si no tiene enlaces.
fn section(title: &str, links: &str) -> String {
    if links.is_empty() {
        String::new()
    } else {
        format!("<h2>{title}</h2>{links}")
    }
}
/// Carpetas del proveedor, vistas del CRM y cuentas.
pub(super) fn folders(me: &Me, ask: &Ask, prefs: &Prefs) -> String {
    let nav = Nav {
        me,
        ask,
        prefs,
        counts: me.counts(ask.c),
        shown: me
            .accounts
            .iter()
            .filter(|a| ask.c == 0 || a.id == ask.c)
            .collect(),
    };
    let crm: String = View::CRM.into_iter().map(|v| nav.link(v, "")).collect();
    let mut accounts = nav.accounts();
    // Las carpetas propias del buzón van con los buzones.
    if !accounts.is_empty() {
        accounts += &section("Carpetas del buzón", &nav.own());
    }
    format!(
        "<section class=mf aria-label='Carpetas de correo'>{}<nav class=mnav aria-label='Carpetas'><h2>Correo</h2>{}{}{}<h2>Vistas del CRM</h2>{crm}{}</nav>{}</section>",
        compose_button(ask),
        nav.mail(),
        section("Buzones", &accounts),
        section("Búsquedas guardadas", &saved(&me.login)),
        if me.veiled {
            "<p class=mveil>Los buzones personales no se muestran en la vista previa.</p>"
        } else {
            ""
        },
        nav.sync(),
    )
}
impl Nav<'_> {
    /// Enlace a una carpeta o vista. Con `note`, su estado solo existe en el CRM.
    fn link(&self, v: View, note: &str) -> String {
        let (ask, counts) = (self.ask, &self.counts);
        let n = counts.unread.get(v.key()).copied().unwrap_or(0);
        let total = counts.total.get(v.key()).copied().unwrap_or(0);
        let badge = match v {
            View::Inbox | View::Unread | View::Spam | View::Mine | View::Unlinked => n,
            View::Waiting | View::FollowUp | View::Drafts => total,
            _ => 0,
        };
        format!(
            "<a href='{}'{} title='{}{}'>{}<span>{}</span>{}{}</a>",
            esc(&ask.to_view(v)),
            if v == ask.view() && ask.d == 0 && !ask.find(self.prefs).filtered() {
                " aria-current=page"
            } else {
                ""
            },
            nivel::say(v.label()),
            if note.is_empty() {
                String::new()
            } else {
                format!(" · {note}")
            },
            ui::icon(v.icon()),
            nivel::say(v.label()),
            if note.is_empty() {
                ""
            } else {
                "<i class=mlocal>CRM</i>"
            },
            number(badge)
        )
    }
    /// Una carpeta que ningún proveedor conectado tiene se enseña como estado interno del CRM.
    fn local(&self, has: fn(&store::Caps) -> bool) -> &'static str {
        if self.shown.iter().any(|a| has(&a.caps)) {
            ""
        } else {
            "estado guardado solo en el CRM: el proveedor no tiene esta carpeta o falta permiso"
        }
    }
    fn mail(&self) -> String {
        let mut nav = String::new();
        nav += &self.link(View::Inbox, "");
        nav += &self.link(View::Unread, "");
        nav += &self.link(View::Starred, self.local(|c| c.flags));
        nav += &self.link(View::Sent, "");
        nav += &self.link(View::Drafts, "");
        // Solo está mientras haya algo que arreglar.
        let failed = bounce::news(self.me).len();
        if failed > 0 {
            nav += &format!(
                "<a class=mbad href='/crm/buzon/salida?e=problemas' title='Correos tuyos que han rebotado o no han salido'>{}<span>Con problemas</span>{}</a>",
                ui::icon("mail-warning"),
                number(failed as u32)
            );
        }
        nav += &format!(
            "<a href='/crm/buzon/salida?e={}' title='Programados'>{}<span>Programados</span></a>",
            OutState::Scheduled,
            ui::icon("calendar-clock")
        );
        nav += &self.link(View::Archive, self.local(|c| c.archive));
        nav += &self.link(View::Spam, self.local(|c| c.spam));
        nav += &self.link(View::Trash, self.local(|c| c.trash));
        nav += &self.link(View::All, "");
        nav
    }
    /// Buzones que ve la persona, con «Todos» delante si hay más de uno.
    fn accounts(&self) -> String {
        let (me, ask) = (self.me, self.ask);
        let mut accounts = String::new();
        if me.accounts.len() > 1 {
            accounts += &format!(
                "<a href='{}'{}>{}<span>Todos los buzones</span></a>",
                esc(&Ask {
                    v: ask.v.clone(),
                    ..Default::default()
                }
                .url("")),
                if ask.c == 0 { " aria-current=true" } else { "" },
                ui::icon("mails")
            );
        }
        for a in &me.accounts {
            accounts += &self.account(a);
        }
        accounts
    }
    fn account(&self, a: &Account) -> String {
        let ask = self.ask;
        let n = self.counts.accounts.get(&a.id).copied().unwrap_or(0);
        let (tone, state) = sync::status(a);
        format!(
            "<a href='{}'{} title='{} · {} · {}'>{}<i class='mdot {tone}' style='{}'></i><span>{}</span>{}{}</a>",
            esc(&Ask {
                v: ask.v.clone(),
                c: a.id,
                ..Default::default()
            }
            .url("")),
            if ask.c == a.id {
                " aria-current=true"
            } else {
                ""
            },
            esc(&a.address),
            provider::label(a.mark()),
            esc(&state),
            brand::logo(a.mark(), 18),
            tint(a),
            esc(if a.name.is_empty() {
                &a.address
            } else {
                &a.name
            }),
            if !a.active() {
                "<i class=mlocal title='Cuenta retirada: se conserva lo ya descargado'>Retirada</i>"
            } else if a.personal {
                "<i class=mlocal title='Buzón personal'>Personal</i>"
            } else {
                ""
            },
            number(n)
        )
    }
    /// Carpetas propias del buzón elegido (IMAP): se ven tal como están en el proveedor.
    fn own(&self) -> String {
        let ask = self.ask;
        let Some(a) = self.shown.first().filter(|_| ask.c != 0) else {
            return String::new();
        };
        let mut own = String::new();
        for f in a.known.iter().filter(|f| f.role.is_empty()) {
            let tag = store::dir_tag(&f.path);
            let (total, unread) = self
                .counts
                .dirs
                .get(&(a.id, tag))
                .copied()
                .unwrap_or_default();
            if total == 0 && !a.folders.is_empty() && !a.folders.contains(&f.path) {
                continue;
            }
            own += &format!(
                "<a href='{}'{} title='{} · {} en el CRM'>{}<span>{}</span>{}</a>",
                esc(&Ask {
                    v: View::All.key().into(),
                    c: a.id,
                    d: tag,
                    ..Default::default()
                }
                .url("")),
                if ask.d == tag {
                    " aria-current=page"
                } else {
                    ""
                },
                esc(&f.name),
                count(total as usize, "mensaje"),
                ui::icon("folder"),
                esc(&f.name),
                number(unread)
            );
        }
        own
    }
    /// Pie: cuándo se sincronizó y el botón para hacerlo ahora.
    fn sync(&self) -> String {
        let ask = self.ask;
        if self.me.accounts.is_empty() || team::preview() {
            return String::new();
        }
        let line = match self.shown.as_slice() {
            [one] => sync::status(one).1,
            many => {
                let last = many.iter().map(|a| a.sync.last_ok).max().unwrap_or(0);
                let bad = many
                    .iter()
                    .filter(|a| !a.sync.error.is_empty() || a.state == AccountState::Reconnect)
                    .count();
                if bad > 0 {
                    format!("{} con avisos", count(bad, "cuenta"))
                } else if last == 0 {
                    "Aún sin sincronizar".into()
                } else {
                    format!("Última sincronización: {}", when(last))
                }
            }
        };
        format!(
            "<form class=msync method=post action='/crm/buzon/sincronizar'><input type=hidden name=c value={}><input type=hidden name=volver value='{}'><small data-sync>{}</small><button class='ghost sm' title='Sincronizar ahora' aria-label='Sincronizar ahora'>{}</button></form>",
            ask.c,
            esc(&ask.url("")),
            esc(&line),
            ui::icon("refresh-cw")
        )
    }
}
fn saved(login: &str) -> String {
    searches::list(login)
        .iter()
        .map(|(name, query)| {
            format!(
                "<a href='/crm/buzon?{}' title='Búsqueda guardada'>{}<span>{}</span></a>",
                esc(query),
                ui::icon("bookmark"),
                esc(name)
            )
        })
        .collect()
}
fn compose_button(ask: &Ask) -> String {
    if !compose::may_write() {
        return String::new();
    }
    format!(
        "<a class='btn primary mnew' href='/crm/buzon/redactar{}' data-compose>{}<span>Redactar</span></a>",
        from_account(ask),
        ui::icon("square-pen")
    )
}
