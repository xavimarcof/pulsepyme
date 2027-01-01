//! Contratos, cobros y avisos: lo que rodea a un presupuesto aceptado.
use super::*;
use crate::states::choices;

pub use pages::contracts::contracts;
pub use pages::documents::documents;
pub use pages::fiscal::draft;
pub use pages::payments::{billing_page, collect, summary};

pub(super) fn accepted(cs: &[Contact]) -> impl Iterator<Item = (&Contact, usize, &Quote)> {
    cs.iter().flat_map(|c| {
        c.quotes
            .iter()
            .enumerate()
            .filter(|(_, q)| q.status == QuoteStatus::Accepted)
            .map(move |(i, q)| (c, i, q))
    })
}
/// La tarjeta de un presupuesto aceptado en Facturación y cobros, esté en la página que esté.
pub(super) fn card_url(key: &str) -> String {
    let key = web::urlencode(key);
    format!("/crm/cobros?ver={key}#{key}")
}
/// En qué orden se atienden: lo que está por facturar, lo pendiente de cobro empezando por lo que vence
/// antes, y al final lo ya resuelto. Con muchas facturas, lo vencido no puede quedar en la última página.
pub(super) fn turn(inv: Option<&Invoice>) -> (u8, bool, &str) {
    match inv {
        None => (0, false, ""),
        Some(v) if v.credit.is_some() || v.state() == Payment::Paid => (2, false, ""),
        Some(v) => (1, v.due.is_empty(), &v.due),
    }
}
/// ¿Es este presupuesto, o su factura, lo que se busca? `inv` solo se pasa a quien puede verla. Se mira lo
/// que ya se le enseña de él y, si alcanza la ficha del cliente, lo que hay en ella.
pub(super) fn finds(find: &search::Query, c: &Contact, q: &Quote, inv: Option<&Invoice>) -> bool {
    use perms::{A, Field, M};
    if find.is_empty() {
        return true;
    }
    let mut texts = vec![c.name.as_str(), &q.number, &q.item];
    let (mut phones, mut tax) = (vec![], vec![]);
    let fiscal = team::shows(Field::Fiscal);
    if team::sees(c) {
        let (name, email) = q.recipient(c);
        texts.extend([c.company.as_str(), &c.email, name, email]);
        phones.extend([c.phone.as_str(), &c.profile.phone2]);
        if fiscal {
            tax.push(c.profile.tax.as_str())
        }
    }
    if let Some(v) = inv {
        texts.push(&v.reference);
        // A nombre de quién salió, para quien puede abrir su ficha fiscal.
        let opens = fiscal && team::reach(M::Facturacion, A::Ver, &c.assigned, &c.shared);
        if let Some(to) = v.fiscal.as_ref().filter(|_| opens) {
            texts.push(&to.name);
            tax.push(&to.tax)
        }
    }
    find.finds_with(&texts, &phones, &tax)
}
#[derive(Serialize, Deserialize)]
pub struct Receipt {
    pub(super) amount: i64,
    pub(super) at: String,
    pub(super) by: String,
    pub(super) note: String,
}
/// Cobro registrado, tal como se exporta a una hoja de cálculo.
pub(crate) struct Cashed {
    pub quote: String,
    pub reference: String,
    pub at: String,
    pub amount: i64,
    pub by: String,
    pub note: String,
}
impl Settings {
    pub(crate) fn cashed(&self) -> Vec<Cashed> {
        self.invoices
            .iter()
            .flat_map(|(k, i)| {
                i.receipts.iter().map(move |r| Cashed {
                    quote: k.clone(),
                    reference: i.reference.clone(),
                    at: r.at.clone(),
                    amount: r.amount,
                    by: r.by.clone(),
                    note: r.note.clone(),
                })
            })
            .collect()
    }
}
impl Invoice {
    /// ¿Dice alguien que está cobrada, aunque no haya apuntado los movimientos?
    pub(super) fn settled(&self) -> bool {
        self.payment == Payment::Paid
    }
    pub(super) fn paid(&self) -> i64 {
        if self.receipts.is_empty() && self.payment == Payment::Paid {
            self.total
        } else {
            self.receipts.iter().map(|r| r.amount).sum()
        }
    }
    pub(super) fn balance(&self) -> i64 {
        self.net() - self.paid()
    }
}
/// Resultados acumulados: lo que se ha de cobrar, lo cobrado y los presupuestos resueltos.
pub(super) struct Ledger {
    pub(super) total: i64,
    pub(super) paid: i64,
    pub(super) late: i64,
    pub(super) won: usize,
    pub(super) closed: usize,
    pub(super) signed: usize,
}
impl Ledger {
    pub(super) fn of(s: &Settings, cs: &[Contact]) -> Self {
        let today = chrono::Local::now().format("%F").to_string();
        let mut total = 0;
        let mut paid = 0;
        let mut late = 0;
        for v in s.invoices.values() {
            total += v.net();
            paid += v.paid();
            if !v.due.is_empty() && v.due < today {
                late += v.balance()
            }
        }
        // De un contacto borrado quedan sus facturas, pero sus presupuestos ya no se ven en ningún sitio.
        let kept = || cs.iter().filter(|c| !c.erased);
        let ours = || kept().flat_map(|c| accepted(std::slice::from_ref(c)));
        let won = ours().count();
        let closed = won
            + kept()
                .flat_map(|c| &c.quotes)
                .filter(|q| q.status == QuoteStatus::Rejected)
                .count();
        let signed = ours()
            .filter(|(_, _, q)| q.contract.as_ref().is_some_and(|d| d.signature.is_some()))
            .count();
        Ledger {
            total,
            paid,
            late,
            won,
            closed,
            signed,
        }
    }
}
choices! {
    /// Movimiento que se anota en una factura.
    pub enum MoveOp {
        /// Un ingreso.
        Pay = "pay",
        /// Una devolución o la corrección de un cobro anterior.
        Correct = "correct",
    }
}
#[derive(Deserialize)]
pub struct Record {
    pub(super) key: String,
    reference: String,
    rev: usize,
    amount: String,
    note: String,
    pub(super) op: MoveOp,
}
/// Fichas cuyas facturas alcanza el permiso de la persona. La facturación no
/// depende de ver la ficha comercial: quien factura puede no llevar clientes.
pub fn billable(db: &Database, m: perms::M, a: perms::A) -> Res<Vec<Contact>> {
    let mut list = stored_contacts(db)?;
    list.retain(|c| team::reach(m, a, &c.assigned, &c.shared));
    Ok(list)
}
/// La ficha del presupuesto con esta clave. Sin ninguna, una en blanco, que solo alcanza quien llega a toda
/// la empresa.
pub(super) fn holder(db: &Database, key: &str) -> Res<Contact> {
    Ok(directory::holding(db, key)?.pop().unwrap_or_default())
}
/// La ficha del presupuesto con esta clave, si el permiso llega a ella.
pub(super) fn bill(db: &Database, key: &str, m: perms::M, a: perms::A) -> Res<Vec<Contact>> {
    let mut list = directory::holding(db, key)?;
    list.retain(|c| team::reach(m, a, &c.assigned, &c.shared));
    Ok(list)
}
/// ¿Puede la persona cambiar el estado de cobro de las facturas de esta ficha?
pub(super) fn sets_payment(c: &Contact) -> bool {
    team::reach(perms::M::Cobros, perms::A::Editar, &c.assigned, &c.shared)
}
/// ¿Puede la persona cambiar los vencimientos de las facturas de esta ficha? El permiso no tiene alcance:
/// llega hasta donde llega a editar cobros.
pub(super) fn sets_due(c: &Contact) -> bool {
    use perms::M;
    team::can(M::Vencimientos, perms::A::Editar)
        && team::reach(M::Cobros, team::measure(M::Cobros), &c.assigned, &c.shared)
}
/// ¿Alcanza el permiso a la factura o presupuesto con esta clave?
pub fn reaches(db: &Database, key: &str, m: perms::M, a: perms::A) -> bool {
    if team::scope(m, a) == perms::ALL {
        return true;
    }
    bill(db, key, m, a).is_ok_and(|list| !list.is_empty())
}
/// Anota un cobro o su corrección en una factura y actualiza su estado.
pub(super) fn record_move(db: &Database, f: &Record) -> Result<(), Refusal> {
    let mut s = read(db).map_err(|_| Refusal::Failed)?;
    let inv = s
        .invoices
        .get_mut(&f.key)
        .filter(|i| i.credit.is_none() && i.reference == f.reference && i.receipts.len() == f.rev)
        .ok_or(Refusal::Conflict)?;
    if inv.receipts.is_empty() && inv.payment == Payment::Paid {
        return Err(Refusal::Conflict);
    }
    let amount = cents(&f.amount).map_err(|_| Refusal::Invalid)?;
    let delta = match f.op {
        MoveOp::Pay if amount <= inv.balance() => amount,
        MoveOp::Correct if amount <= inv.paid() => -amount,
        _ => return Err(Refusal::Invalid),
    };
    if amount <= 0
        || f.note.trim().is_empty()
        || f.note.len() > 200
        || f.note.chars().any(char::is_control)
    {
        return Err(Refusal::Invalid);
    }
    inv.receipts.push(Receipt {
        amount: delta,
        at: chrono::Local::now().to_rfc3339(),
        by: team::actor(),
        note: f.note.trim().into(),
    });
    inv.payment = if inv.balance() == 0 {
        Payment::Paid
    } else {
        Payment::Pending
    };
    s.record(format!(
        "{} · {} · {}",
        if delta > 0 { PAID } else { CORRECTED },
        f.reference,
        web::amount(amount)
    ));
    save(db, &s).map_err(|_| Refusal::Failed)
}
/// Cómo empieza en el registro el apunte de un cobro y el de su corrección.
pub(super) const PAID: &str = "Cobro";
pub(super) const CORRECTED: &str = "Corrección";
/// Y el del objetivo del mes, al que siguen el mes y su importe.
pub(super) const GOAL: &str = "Objetivo";
/// Un apunte del registro, como lo ve la persona. El importe de un cobro va escrito al final, y sin
/// permiso para ver los cobros de toda la empresa se sustituye por una raya. El del objetivo, sin
/// permiso para ver los importes del centro de mando.
pub(super) fn readable(event: &str) -> String {
    // Fecha, persona y suceso.
    let what = event.splitn(3, " · ").nth(2).unwrap_or_default();
    let is = |k: &str| what.strip_prefix(k).is_some_and(|x| x.starts_with(" · "));
    if is(GOAL) && !team::can(perms::M::Mando, perms::A::Importes) {
        let parts: Vec<&str> = event.splitn(5, " · ").take(4).collect();
        return format!("{} · —", parts.join(" · "));
    }
    match event.rsplit_once(" · ") {
        Some((rest, _)) if (is(PAID) || is(CORRECTED)) && !may_see_balances() => {
            format!("{rest} · —")
        }
        _ => event.to_owned(),
    }
}
/// Lo que espera a alguien: contratos, entregas y cobros. Contratos, entregas y facturas por hacer
/// salen solo si la persona puede ver ese registro en su módulo. Los avisos de una factura ya
/// registrada solo miran el de Cobros, para enseñar el saldo: que salgan o no depende de `s`, que
/// tiene que llegar recortado por `panel::See::settings`.
pub(super) fn pending(s: &Settings, cs: &[Contact]) -> Vec<(u8, String, String, String)> {
    let today = chrono::Local::now().date_naive();
    let mut rows = vec![];
    for (c, i, q) in accepted(cs) {
        let label = format!("{} · {}", esc(&c.name), esc(&q.number));
        for (rank, task, url) in quote_alerts(s, c, i, q, today) {
            rows.push((rank, label.clone(), task, url))
        }
    }
    for (key, p) in &s.projects {
        if key.starts_with("K-")
            && !p.archived
            && p.phase != 3
            && kanban::reaches(perms::A::Ver, p, cs.iter().find(|c| c.id == p.client))
            && let Ok(d) = NaiveDate::parse_from_str(&p.due, "%F")
            && (d - today).num_days() <= 7
        {
            rows.push((
                if d < today { 1 } else { 5 },
                esc(&p.title),
                format!("Entrega · {}", ui::date(&d.to_string())),
                format!("/crm/proyectos?open={key}"),
            ));
        }
    }
    rows.sort();
    rows
}
/// Avisos de un presupuesto aceptado: importancia, qué falta y dónde se resuelve.
fn quote_alerts(
    s: &Settings,
    c: &Contact,
    i: usize,
    q: &Quote,
    today: NaiveDate,
) -> Vec<(u8, String, String)> {
    use perms::{A, M};
    let key = &q.number;
    let mut rows = vec![];
    let mut add = |rank, task: String, url: String| rows.push((rank, task, url));
    let url = format!("/crm/p/{}/{i}", c.id);
    match &q.contract {
        _ if !team::on(M::Contratos, A::Ver, c) => {}
        None => add(4, "Preparar contrato".into(), url),
        Some(d) if !docs::valid(q, d) => add(0, "Revisar integridad del contrato".into(), url),
        Some(d) if d.signature.is_none() => add(3, "Recoger firma".into(), url),
        _ => {}
    }
    let p = s.projects.get(key).filter(|p| !p.archived);
    if let Some(d) = p
        .filter(|p| p.phase != 3 && kanban::reaches(A::Ver, p, Some(c)))
        .and_then(|p| NaiveDate::parse_from_str(&p.due, "%F").ok())
    {
        let days = (d - today).num_days();
        if days <= 7 {
            add(
                if days < 0 { 1 } else { 5 },
                format!("Entrega · {}", ui::date(&d.to_string())),
                format!("/crm/proyectos?open={key}"),
            )
        }
    }
    if let Some(v) = s.invoices.get(key) {
        if let Some((rank, msg)) = payment_alert(v, today) {
            let task = if may_see_balance(c) {
                format!("{msg} · {}", money(v.balance()))
            } else {
                msg
            };
            add(rank, task, card_url(key))
        }
    } else if team::on(M::Facturacion, A::Ver, c)
        && (p.is_some_and(|p| p.phase == 3)
            || q.contract.as_ref().is_some_and(|d| d.signature.is_some()))
    {
        add(
            2,
            team::with_money_of(M::Facturacion, c, || {
                format!("Revisar facturación · {}", money(q.total))
            }),
            card_url(key),
        )
    }
    rows
}
/// Lo cobrado y el saldo son de Cobros: hay que poder consultar ahí los de este cliente y sus
/// importes. No exige alcanzar la ficha, igual que la pantalla de cobros.
pub(crate) fn may_see_balance(c: &Contact) -> bool {
    use perms::{A, M};
    [A::Ver, A::Importes]
        .iter()
        .all(|a| team::reach(M::Cobros, *a, &c.assigned, &c.shared))
}
/// Lo mismo, para un total de toda la empresa.
pub(crate) fn may_see_balances() -> bool {
    use perms::{A, M};
    [A::Ver, A::Importes]
        .iter()
        .all(|a| team::scope(M::Cobros, *a) == perms::ALL)
}
/// Qué ocurre con el saldo de una factura, si pide atención.
fn payment_alert(v: &Invoice, today: NaiveDate) -> Option<(u8, String)> {
    if v.balance() <= 0 {
        return None;
    }
    Some(match NaiveDate::parse_from_str(&v.due, "%F") {
        Ok(d) if d < today => (
            0,
            match (today - d).num_days() {
                1 => "Cobro vencido ayer".into(),
                n => format!("Cobro vencido hace {n} días"),
            },
        ),
        Ok(d) if d == today => (1, "Cobro para hoy".into()),
        Ok(d) if (d - today).num_days() <= 7 => (2, format!("Vence el {}", dates::short(d))),
        _ if v.state() == Payment::Unverified => (3, "Verificar cobro".into()),
        Err(_) => (4, "Fijar vencimiento".into()),
        _ => return None,
    })
}
