//! Los asuntos que requieren acción y los próximos vencimientos, en el centro de mando.
use super::*;
use dashboard::panel::{Mails, See, shown};

/// Los asuntos que se enseñan. Contarlos, se cuentan todos.
const MOST: usize = 60;
/// Una línea de la lista de asuntos.
pub(super) struct Alert {
    rank: u8,
    tone: &'static str,
    glyph: &'static str,
    title: String,
    context: String,
    url: String,
}
impl Alert {
    fn row(&self) -> String {
        format!(
            "<a class='row {}' href='{}'>{}<div><span>{}</span><small>{}</small></div>{}</a>",
            self.tone,
            esc(&self.url),
            ui::icon(self.glyph),
            self.title,
            self.context,
            ui::icon("chevron-right")
        )
    }
}
pub(super) struct Agenda {
    pub(super) urgent: Vec<Alert>,
    upcoming: Vec<Alert>,
    /// Seguimientos urgentes que no caben y solo se cuentan.
    hidden: usize,
}
impl Agenda {
    pub(super) fn of(
        settings: &Settings,
        panel: &directory::Panel,
        see: &See,
        mails: &Mails,
        lost: &[mail::bounce::News],
    ) -> Self {
        let (cs, today) = (&panel.cards[..], panel.today.as_str());
        let mut a = Agenda {
            urgent: vec![],
            upcoming: vec![],
            hidden: (panel.overdue + panel.due).saturating_sub(30),
        };
        // Un correo que no ha llegado va delante: quien lo escribió cree que sí.
        for n in lost {
            a.urgent.push(Alert {
                rank: 0,
                tone: "hot",
                glyph: "mail-warning",
                title: esc(&n.text),
                context: esc(&n.context()),
                url: n.url.clone(),
            })
        }
        for (rank, client, task, url) in work::pending(settings, cs) {
            let glyph = if task.starts_with("Entrega") {
                "folder-kanban"
            } else if task.contains("contrato") || task.contains("firma") {
                "file-pen-line"
            } else {
                "wallet"
            };
            let alert = Alert {
                rank,
                tone: match rank {
                    0 | 1 => "hot",
                    2 | 3 => "soon",
                    _ => "",
                },
                glyph,
                title: esc(&task),
                context: client,
                url,
            };
            if rank <= 3 {
                a.urgent.push(alert)
            } else {
                a.upcoming.push(alert)
            }
        }
        let pending: usize = if see.review {
            cs.iter().map(approvals::count).sum()
        } else {
            0
        };
        if pending > 0 {
            a.urgent.push(Alert {
                rank: 2,
                tone: "ai",
                glyph: "clipboard-check",
                title: "Revisar propuestas de correo".into(),
                context: format!("{pending} por confirmar"),
                url: "/crm/revisar".into(),
            })
        }
        if mails.waiting > 0 {
            a.urgent.push(Alert {
                rank: 3,
                tone: "",
                glyph: "mail",
                title: "Correos que la IA no ha podido revisar".into(),
                context: format!("{} en la bandeja", mails.waiting),
                url: "/crm/buzon".into(),
            })
        }
        if see.tasks {
            for (c, _, t) in shown(cs, today) {
                a.follow_up(c, t, today)
            }
        }
        a.urgent.sort_by_key(|a| a.rank);
        a
    }
    fn follow_up(&mut self, c: &Contact, t: &Task, today: &str) {
        let (rank, tone, glyph, list) = match t.date.as_str().cmp(today) {
            std::cmp::Ordering::Less => (1, "hot", "circle-alert", &mut self.urgent),
            std::cmp::Ordering::Equal => (2, "soon", "clock", &mut self.urgent),
            std::cmp::Ordering::Greater => (5, "", "calendar", &mut self.upcoming),
        };
        list.push(Alert {
            rank,
            tone,
            glyph,
            title: esc(&t.text),
            context: format!(
                "{} · {} · {}",
                esc(&c.name),
                ui::relative(&t.date, today),
                esc(&t.when())
            ),
            url: format!("/crm/f/{}", c.id),
        })
    }
    pub(super) fn count(&self) -> usize {
        self.urgent.len() + self.hidden
    }
    /// «Requiere atención»: siete a la vista y el resto, plegado y hasta un tope.
    pub(super) fn attention(&self) -> String {
        let urgent = &self.urgent;
        let mut s = format!(
            "<article class=attn><header><h2>Requiere atención {}</h2><a href='/crm/agenda'>Agenda</a></header>",
            if urgent.is_empty() {
                String::new()
            } else {
                ui::badge("danger", &self.count().to_string())
            }
        );
        if urgent.is_empty() {
            s += &ui::empty(
                "circle-check",
                "Todo al día",
                "No hay cobros, contratos, entregas ni seguimientos que requieran acción.",
                "",
            )
        }
        for (i, a) in urgent.iter().take(MOST).enumerate() {
            if i == 7 {
                s += &format!(
                    "<details><summary>Ver {} más</summary>",
                    urgent.len().min(MOST) - 7
                )
            }
            s += &a.row();
        }
        if urgent.len() > 7 {
            if urgent.len() > MOST {
                s += &format!(
                    "<p>Aquí salen los {MOST} más urgentes. Quedan {} detrás, que irán saliendo.</p>",
                    urgent.len() - MOST
                )
            }
            s += "</details>"
        }
        if self.hidden > 0 {
            s += &format!(
                "<a class=btn href='/crm/agenda'>Ver {} en Agenda</a>",
                import::wizard::plural(self.hidden, "seguimiento más", "seguimientos más")
            );
        }
        s + "</article>"
    }
    pub(super) fn next(&self) -> String {
        if self.upcoming.is_empty() {
            return String::new();
        }
        let rows: String = self.upcoming.iter().take(6).map(Alert::row).collect();
        format!(
            "<article class=attn><header><h2>Próximos vencimientos</h2><a href='/crm/documentos'>Presupuestos</a></header>{rows}</article>"
        )
    }
}
