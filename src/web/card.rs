//! La ficha de un contacto: presupuestos, seguimiento, datos, correo y actividad.
use super::*;
use crate::mail::Way;
use perms::{A, M};

fn review_email(c: &Contact) -> String {
    if c.pending_email.is_empty() || team::preview() {
        return String::new();
    }
    if team::owner() {
        format!(
            r#"<article><b>Correo propuesto</b><p style="overflow-wrap:anywhere">{}</p>{}<input type=hidden name=email value="{}"><input type=hidden name=text value="{}"><button class=primary name=status value=aprobar>Aprobar correo</button> <button name=status value=descartar>Descartar</button></form></article>"#,
            esc(&c.pending_email),
            start(c.id, Op::ReviewEmail),
            esc(&c.pending_email),
            esc(&c.email)
        )
    } else {
        "<p role=status>Correo pendiente de revisión. Hasta la aprobación se mantiene el correo anterior, si lo había.</p>".into()
    }
}
pub(super) fn contact(c: &Contact) -> String {
    format!(
        r#"{}<label>Nombre<input name=name required maxlength=160 value="{}"></label><label>Empresa<input name=company maxlength=160 value="{}"></label><label>Correo<input name=email type=email value="{}"></label>{}<label>Teléfono<input name=phone type=tel value="{}"></label>{}<button class=primary>Guardar</button></form>"#,
        if c.id == 0 {
            start(0, Op::Create)
        } else {
            edits(c, Op::Edit)
        },
        esc(&c.name),
        esc(&c.company),
        esc(&c.email),
        if private_email_review() {
            "<small>Un correo nuevo necesita la aprobación del propietario antes de usarse.</small>"
        } else {
            ""
        },
        esc(&c.phone),
        if c.id == 0 && cards::may_start_as_client() {
            format!(
                "<label>¿Ya es cliente?<select name=stage><option value={}>Todavía no</option><option value={}>Sí</option></select></label>",
                Stage::Lead,
                Stage::Client
            )
        } else {
            String::new()
        }
    )
}
/// La ficha tal como la ve quien la abre.
struct Card<'a> {
    c: &'a Contact,
    id: u64,
    /// En una vista previa solo se mira.
    frozen: bool,
    /// ¿Puede cambiar los datos de la ficha?
    edit: bool,
}
pub async fn detail(State(db): State<Db>, Path(id): Path<u64>) -> Result<Html<String>, StatusCode> {
    let c = find(&db, id)?;
    let frozen = team::preview();
    let card = Card {
        c: &c,
        id,
        frozen,
        edit: team::card(A::Editar, &c) && !frozen,
    };
    // Lo primero: quien le escribió cree que le ha llegado.
    let lost = mail::bounce::card(&db, &c, !frozen);
    let mut s = card.heading() + &lost + "<div class=grid><section>";
    if team::can(M::Revision, A::Ver) {
        s += &approvals::cards(&c);
    }
    s += &card.quotes(&db)?;
    s += &card.tasks();
    s += "</section><section>";
    s += &card.data();
    s += &crate::import::ficha(&c);
    s += &card.mail();
    s += &whatsapp::card(&db, &c);
    s += &card.activity();
    Ok(Html(page(&(s + "</section></div>"))))
}
impl Card<'_> {
    fn may(&self, m: M, a: A) -> bool {
        team::on(m, a, self.c) && !self.frozen
    }
    fn heading(&self) -> String {
        let (c, id) = (self.c, self.id);
        format!(
            "{}<div class='ph profile'><span class='avatar big' aria-hidden=true>{}</span><div><h1>{} {}</h1><p>{}</p></div><div class=acts>{}</div></div>",
            ui::back("/crm/contactos", "Contactos"),
            initial(&c.name),
            esc(&c.name),
            ui::stage(c.stage),
            esc(&[c.company.as_str(), c.email.as_str(), c.phone.as_str()]
                .iter()
                .filter(|v| !v.is_empty())
                .copied()
                .collect::<Vec<_>>()
                .join(" · ")),
            if team::can(M::Asistente, A::Ver) {
                format!(
                    "<a class=btn href='/crm/chat?id={id}'>{}Preguntar sobre esta ficha</a>",
                    ui::icon("sparkles")
                )
            } else {
                String::new()
            }
        )
    }

    // ── Presupuestos ──

    fn quotes(&self, db: &Database) -> Result<String, StatusCode> {
        let c = self.c;
        if !team::on(M::Presupuestos, A::Ver, c) {
            return Ok(String::new());
        }
        let mut s = format!(
            "<article><div class=cardhead><h2>Presupuestos</h2>{}</div>",
            ui::badge("", &c.quotes.len().to_string())
        );
        if c.quotes.is_empty() {
            s += "<p>Todavía no hay presupuestos para este contacto.</p>"
        }
        team::with_money_of(M::Presupuestos, c, || {
            // Lo que falta para mandarlos desde aquí se dice una vez, no en cada uno.
            let lacks = |(i, q): (usize, &Quote)| match mail::way(c, i) {
                Way::Missing(what) if q.status == QuoteStatus::Draft => Some(what),
                _ => None,
            };
            if let Some(what) = c.quotes.iter().enumerate().find_map(lacks) {
                s += &mail::missing(what, false)
            }
            let trips = mail::quote_rows(db, c);
            for (i, q) in c.quotes.iter().enumerate() {
                s += &self.quote(i, q, trips.get(i).map_or("", String::as_str))
            }
            if self.may(M::Presupuestos, A::Crear) {
                s += &format!(
                    "<details{}><summary>Nuevo presupuesto</summary>{}</details>",
                    if c.quotes.is_empty() { " open" } else { "" },
                    quotes::line_form(db, self.id, None)?
                );
            }
            Ok(s + "</article>")
        })
    }
    /// Un presupuesto, cómo le ha ido a su correo (`trip`) y, si procede, cómo mandarlo o cambiar su estado.
    fn quote(&self, i: usize, q: &Quote, trip: &str) -> String {
        let id = self.id;
        let mut s = format!(
            "<a class=row href='/crm/p/{id}/{i}'><div><b>{}</b><small>{} · {}</small></div>{}<b class=num>{}</b></a>{trip}",
            q.number,
            esc(&q.item),
            format!("{}{}", ui::date(&q.date), q.validity()),
            ui::quote(q.status),
            money(q.total),
        );
        if !self.may(M::Presupuestos, A::Aprobar) {
            return s;
        }
        let form = quotes::mark(q, id, i);
        if form.is_empty() {
            return s;
        }
        let send = quotes::send(q, &mail::way(self.c, i), " sm");
        if !send.is_empty() {
            s += &format!("<p class=toolbar>{send}</p>")
        }
        if q.status != QuoteStatus::Draft {
            return s + &form;
        }
        let what = format!(
            "Al marcarlo enviado se agenda una revisión en {} días o al caducar, si ocurre antes. No se envía correo.",
            q.review_days
        );
        if send.is_empty() {
            return s + &format!("{form}<small>{what}</small>");
        }
        // Marcarlo a mano es para quien lo manda con otro programa.
        s + &format!(
            "<details><summary>Marcarlo sin enviar correo</summary><p>{what}</p>{form}</details>"
        )
    }

    // ── Seguimiento ──

    fn tasks(&self) -> String {
        if !team::on(M::Seguimientos, A::Ver, self.c) {
            return String::new();
        }
        let today = chrono::Local::now().date_naive().to_string();
        let mut s = String::from("<article><h2>Seguimiento</h2>");
        let pending = self.c.tasks.iter().enumerate().filter(|(_, t)| t.pending());
        let mut none = true;
        for (i, t) in pending {
            none = false;
            s += &self.task(i, t, &today)
        }
        if none {
            s += "<p>No hay acciones programadas.</p>"
        }
        if self.may(M::Seguimientos, A::Crear) {
            s += &format!(
                "<h3>Programar una actividad nueva</h3>{}<label class=wide>Acción<input name=text required maxlength=1000></label>{}<button>Programar</button></form>",
                start(self.id, Op::Task),
                activities::fields(None)
            );
        }
        s + "</article>"
    }
    fn task(&self, i: usize, t: &Task, today: &str) -> String {
        let id = self.id;
        let edit = self.may(M::Seguimientos, A::Editar);
        let complete = if edit {
            format!(
                "{}<input type=hidden name=reference value='{}'><button class=sm name=index value={i}>{}Completar</button></form>",
                start(id, Op::Done),
                esc(&t.uid),
                ui::icon("check")
            )
        } else {
            String::new()
        };
        let actions = activities::actions(id, i, t, edit, self.may(M::Seguimientos, A::Eliminar));
        format!(
            "<div class=row><div><span>{}</span><small><time datetime='{}'>{}</time>{}</small></div>{complete}</div>{actions}",
            esc(&t.text),
            esc(&t.date),
            esc(&t.when()),
            Some(ui::relative(&t.date, today))
                .filter(|r| *r != ui::date(&t.date))
                .map(|r| format!(" · {r}"))
                .unwrap_or_default()
        )
    }

    // ── Datos de contacto ──

    fn data(&self) -> String {
        let c = self.c;
        let or_dash = |v: &str, shown: String| if v.is_empty() { "—".into() } else { shown };
        let mut s = format!(
            "<article><h2>Datos de contacto</h2><dl class=kv><dt>Empresa<dd>{}<dt>Correo<dd>{}<dt>Teléfono<dd>{}<dt>Responsable<dd>{}</dl>{}{}",
            or_dash(&c.company, esc(&c.company)),
            or_dash(
                &c.email,
                format!("<a href='mailto:{0}'>{0}</a>", esc(&c.email))
            ),
            or_dash(
                &c.phone,
                format!(
                    "<a href='tel:{}'>{}</a>",
                    esc(&c.phone.replace(' ', "")),
                    esc(&c.phone)
                )
            ),
            if c.assigned.is_empty() {
                "Sin asignar".into()
            } else {
                esc(&org::name_of(&c.assigned))
            },
            if self.edit {
                format!(
                    "{}<details><summary>Editar contacto</summary>{}</details>",
                    review_email(c),
                    contact(c)
                )
            } else {
                String::new()
            },
            if self.frozen {
                String::new()
            } else {
                self.phase()
            },
        );
        if !self.frozen {
            s += &team::assign(c);
            s += &team::share(c);
            s += &crate::contacts::erase::link(c);
        }
        s + "</article>"
    }
    /// Formulario para cambiar la fase comercial, con las que la persona puede elegir.
    fn phase(&self) -> String {
        let c = self.c;
        let stages = cards::stages(c.stage, &c.assigned, &c.shared);
        if stages.is_empty() {
            return String::new();
        }
        format!(
            "<h3>Fase comercial</h3>{}<select aria-label='Fase' name=stage>{}</select><button>Cambiar fase</button></form>",
            start(self.id, Op::Stage),
            ui::choices(&stages, c.stage)
        )
    }

    // ── Correo y actividad ──

    fn mail(&self) -> String {
        let id = self.id;
        let links = if self.frozen {
            String::new()
        } else {
            crate::mail::card_links(self.c)
        };
        let eml = if ui::may_post(&format!("/crm/importar/{id}")) && self.edit {
            format!(
                "<details><summary>Importar un correo recibido (.eml)</summary><form method=post action='/crm/importar/{id}' enctype='multipart/form-data'><label class=wide>Correo recibido (.eml)<input type=file name=email accept='.eml' required></label><button>Importar correo</button></form></details>"
            )
        } else {
            String::new()
        };
        if eml.is_empty() && links.is_empty() {
            return String::new();
        }
        format!("<article><h2>Correo</h2>{links}{eml}</article>")
    }
    /// El historial recoge notas y conversaciones: es información privada de la ficha.
    fn activity(&self) -> String {
        if !team::shows(perms::Field::Notas) {
            return String::new();
        }
        let mut s = String::from("<article id=actividad><h2>Actividad</h2>");
        if self.edit {
            s += &format!(
                "{}<input aria-label='Añadir nota' name=text maxlength=1000 required placeholder='Añadir nota'><button>Anotar</button></form>",
                start(self.id, Op::Note)
            );
        }
        s + &timeline(&self.c.history) + "</article>"
    }
}
/// Historial de la ficha como línea de tiempo, de lo más reciente a lo más antiguo.
pub(super) fn timeline(history: &[String]) -> String {
    if history.is_empty() {
        return "<p>Sin actividad registrada.</p>".into();
    }
    let mut s = String::from("<ol class=tl>");
    for h in history.iter().rev() {
        let (when, rest) = dates::split(h).map_or((None, h.as_str()), |(t, r)| (Some(t), r));
        let (who, event) = match when {
            Some(_) => rest.split_once(" · ").unwrap_or(("", rest)),
            None => ("", rest),
        };
        if let Some(m) = letter(when.map(|_| who), event) {
            s += &m.show(when, who);
            continue;
        }
        let (event, proof) = ui::told(event);
        s += &format!("<li><span>{event}</span>");
        if let Some(t) = when {
            s += &format!("<small>{} · {}</small>", dates::moment(t), esc(who))
        }
        s += &proof;
        s += "</li>";
    }
    s + "</ol>"
}
type Clock = chrono::DateTime<chrono::Local>;
/// Un correo importado a mano: lo que se lee de un vistazo y, plegado, su texto.
struct Letter<'a> {
    said: String,
    body: &'a str,
}
/// Solo los que ha apuntado alguien: una nota escrita a mano empieza de otra forma.
fn letter<'a>(by: Option<&str>, event: &'a str) -> Option<Letter<'a>> {
    by?;
    let (head, body) = event.strip_prefix(mail::IMPORTED)?.split_once('\n')?;
    Some(Letter {
        said: format!("{}{head}", mail::IMPORTED),
        body,
    })
}
impl Letter<'_> {
    fn show(&self, when: Option<Clock>, who: &str) -> String {
        let foot = [when.map(dates::moment).unwrap_or_default(), esc(who)];
        let foot: Vec<String> = foot.into_iter().filter(|t| !t.is_empty()).collect();
        let body = if self.body.trim().is_empty() {
            String::new()
        } else {
            format!(
                "<details><summary>Ver el texto</summary><p class=tltext>{}</p></details>",
                esc(self.body.trim())
            )
        };
        format!(
            "<li><span>{}</span><small>{}</small>{body}</li>",
            esc(&self.said),
            foot.join(" · ")
        )
    }
}
