//! Lo que cuenta el centro de mando, sin pintarlo: qué módulos ve cada persona y con qué datos se
//! queda, las cifras del mes, el correo reciente, los seguimientos y los últimos movimientos.
use super::*;

/// Módulos que ve la persona que abre el panel.
pub(super) struct See {
    pub(super) bill: bool,
    pub(super) pay: bool,
    pub(super) quotes: bool,
    pub(super) projects: bool,
    pub(super) tasks: bool,
    pub(super) review: bool,
    pub(super) mail: bool,
    pub(super) bots: bool,
}
impl See {
    pub(super) fn current() -> Self {
        use perms::{A, M};
        let wide = |m: M| team::scope(m, A::Ver) == perms::ALL;
        let can = |m: M| team::can(m, A::Ver);
        See {
            bill: wide(M::Facturacion),
            pay: wide(M::Cobros),
            quotes: can(M::Presupuestos),
            projects: can(M::Proyectos),
            tasks: can(M::Agenda),
            review: can(M::Revision),
            mail: can(M::Buzon),
            bots: can(M::Agentes),
        }
    }
    /// Los datos del centro de mando, ya sin lo que esta persona no ve: quien no alcanza toda la
    /// facturación se queda sin facturas, borradores ni objetivos. Todo lo que se cuenta o se avisa
    /// en el panel parte de aquí, porque después no todo se vuelve a comprobar.
    pub(super) fn settings(&self, db: &Database) -> Res<Settings> {
        let mut settings = read(db)?;
        if !self.bill {
            settings.invoices.clear();
            settings.drafts.clear();
            settings.goals.clear();
        }
        Ok(settings)
    }
}
/// Importes del mes y de lo que está en marcha.
pub(super) struct Totals {
    pub(super) billed: i64,
    pub(super) goal: i64,
    pub(super) receivable: i64,
    pub(super) late: i64,
    /// Facturas con saldo.
    pub(super) open: usize,
    pub(super) unbilled: i64,
    /// Presupuestos aceptados sin factura.
    pub(super) waiting: usize,
    pub(super) pipeline: i64,
    /// Presupuestos enviados sin respuesta.
    pub(super) sent: usize,
}
impl Totals {
    /// Las cifras, a partir de los datos recortados por `See::settings` y de las fichas cuyos
    /// presupuestos ve la persona. Lo facturado y el objetivo se suman sin mirar permisos.
    pub(super) fn of(settings: &Settings, priced: &[&Contact], see: &See, today: &str) -> Self {
        let month = &today[..7];
        let quotes = |status: QuoteStatus| {
            priced
                .iter()
                .flat_map(|c| &c.quotes)
                .filter(move |q| q.status == status)
        };
        let waiting: Vec<_> = quotes(QuoteStatus::Accepted)
            .filter(|q| see.bill && !settings.invoices.contains_key(&q.number))
            .collect();
        let open: Vec<_> = settings
            .invoices
            .values()
            .filter(|i| {
                see.pay && i.credit.is_none() && i.state() != Payment::Paid && i.balance() > 0
            })
            .collect();
        Totals {
            billed: settings.invoices.values().map(|i| i.month(month)).sum(),
            goal: settings.goals.get(month).copied().unwrap_or_default(),
            receivable: open.iter().map(|i| i.balance()).sum(),
            late: open
                .iter()
                .filter(|i| !i.due.is_empty() && i.due.as_str() < today)
                .map(|i| i.balance())
                .sum(),
            open: open.len(),
            unbilled: waiting.iter().map(|q| q.total).sum(),
            waiting: waiting.len(),
            pipeline: quotes(QuoteStatus::Sent).map(|q| q.total).sum(),
            sent: quotes(QuoteStatus::Sent).count(),
        }
    }
}
/// Lo que ha llegado en los últimos treinta días a los buzones compartidos que ve la persona. Ni los avisos de
/// un programa ni el correo masivo son correo de nadie.
#[derive(Default)]
pub(super) struct Mails {
    /// Los tres más recientes.
    pub(super) list: Vec<mail::store::Msg>,
    pub(super) today: usize,
    /// Los que llevan un rato esperando a que los lea la IA.
    pub(super) waiting: usize,
}
impl Mails {
    pub(super) fn recent(db: &Database, see: &See) -> Res<Self> {
        use mail::store::{INBOX, OUTBOUND};
        if !see.mail || !mail::ready() {
            return Ok(Mails::default());
        }
        let now = Utc::now().timestamp();
        let me = mail::me(db);
        let shared = |id| me.accounts.iter().any(|a| a.id == id && !a.personal);
        let (mut ids, mut today) = (vec![], 0);
        mail::store().scan(|r| {
            if r.folder == INBOX
                && !r.is(OUTBOUND)
                && !r.cat().automatic()
                && me.vis.sees(r)
                && shared(r.account)
            {
                today += usize::from(r.date >= now - 86400);
                if ids.len() < 3 {
                    ids.push(r.id)
                }
            }
            r.date >= now - 86400 || (r.date >= now - 30 * 86400 && ids.len() < 3)
        });
        let mut list = mail::store().msgs(&ids)?;
        list.retain(|m| m.date >= now - 30 * 86400);
        Ok(Mails {
            list,
            today,
            waiting: mail::review::delayed(&me),
        })
    }
}
/// Seguimientos que se enseñan: hasta treinta de hoy o atrasados y seis de los siguientes.
pub(super) fn shown<'a>(cs: &'a [Contact], today: &str) -> Vec<(&'a Contact, usize, &'a Task)> {
    let (mut now, mut later) = (0, 0);
    let mut tasks = activities::open_tasks(cs);
    tasks.retain(|(_, _, t)| {
        if t.date.as_str() <= today {
            now += 1;
            now <= 30
        } else {
            later += 1;
            later <= 6
        }
    });
    tasks
}
/// Últimos movimientos anotados en las fichas, del más reciente al más antiguo.
pub(super) fn recent(
    cs: &[Contact],
    limit: usize,
) -> Vec<(chrono::DateTime<chrono::Local>, &Contact, &str, &str)> {
    let mut rows: Vec<_> = cs
        .iter()
        .flat_map(|c| {
            c.history.iter().rev().take(limit).filter_map(move |h| {
                let (at, rest) = dates::split(h).filter(|_| h.contains(" UTC · "))?;
                let (who, event) = rest.split_once(" · ")?;
                Some((at, c, who, event))
            })
        })
        .collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0));
    rows.truncate(limit);
    rows
}
