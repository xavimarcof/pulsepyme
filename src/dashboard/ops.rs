//! Cambios desde el centro de mando: cobros, objetivo del mes y facturas externas.
use super::*;
use crate::states::choices;
use perms::{A, M};

choices! {
    /// Lo que se puede cambiar desde el centro de mando y desde sus ajustes.
    pub enum PanelOp {
        /// Estado de cobro y vencimiento de una factura.
        Payment = "payment",
        Goal = "goal",
        /// Registrar una factura emitida fuera del CRM.
        Invoice = "invoice",
        /// Retirar una factura registrada por error.
        Undo = "undo",
    }
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Edit {
    due: String,
    payment: String,
    op: PanelOp,
    value: String,
    key: String,
    date: String,
    confirm: String,
}
/// ¿Llega la persona a hacer esto con la factura o el presupuesto aceptado de esta ficha?
pub(super) fn may(op: PanelOp, c: &Contact) -> bool {
    let reach = |a| team::reach(M::Facturacion, a, &c.assigned, &c.shared);
    match op {
        PanelOp::Payment => work::sets_payment(c) || work::sets_due(c),
        PanelOp::Invoice => reach(A::Aprobar),
        PanelOp::Undo => reach(A::Eliminar),
        PanelOp::Goal | PanelOp::Unknown => false,
    }
}
/// Cada operación exige su propio permiso. Las que tocan una factura miran después de quién es, con `may`.
fn allowed(a: &Edit) -> bool {
    match a.op {
        PanelOp::Payment => {
            team::can(M::Cobros, A::Editar) || team::can(M::Vencimientos, A::Editar)
        }
        // Solo lo cambia quien lo ve.
        PanelOp::Goal => team::can(M::Mando, A::Configurar) && team::can(M::Mando, A::Importes),
        PanelOp::Invoice => team::can(M::Facturacion, A::Aprobar),
        PanelOp::Undo => team::can(M::Facturacion, A::Eliminar),
        PanelOp::Unknown => false,
    }
}
/// Lo que se anota en el registro de auditoría.
fn event(a: &Edit) -> String {
    format!(
        "{} · {} · {} · {}",
        match a.op {
            PanelOp::Invoice => "Registro de factura",
            PanelOp::Undo => "Retirada de factura",
            PanelOp::Payment => "Estado de cobro",
            PanelOp::Goal => work::GOAL,
            PanelOp::Unknown => "Configuración",
        },
        a.key,
        a.value.trim(),
        a.payment
    )
}
pub(super) fn apply(db: &Database, a: Edit) -> Res<&'static str> {
    if !allowed(&a) || team::agent() || team::preview() {
        return Err(DENIED.into());
    }
    let mut settings = read(db)?;
    let anchor = match a.op {
        PanelOp::Payment => {
            payment(&mut settings, &a, &work::holder(db, &a.key)?)?;
            "facturas"
        }
        PanelOp::Goal => {
            goal(&mut settings, &a)?;
            "objetivo"
        }
        PanelOp::Invoice => {
            invoice(&mut settings, &a, &work::holder(db, &a.key)?)?;
            "facturas"
        }
        PanelOp::Undo if a.confirm == "yes" => {
            undo(&mut settings, &a, &work::holder(db, &a.key)?)?;
            "facturas"
        }
        _ => return Err("Revisa la operación y la confirmación".into()),
    };
    settings.record(event(&a));
    save(db, &settings)?;
    Ok(anchor)
}
/// Estado de cobro y vencimiento de una factura sin movimientos. La de un cliente al que no se llega
/// contesta como si no existiera, igual que en las demás.
fn payment(settings: &mut Settings, a: &Edit, c: &Contact) -> Res<()> {
    let value = a.value.trim();
    let invoice = settings
        .invoices
        .get_mut(&a.key)
        .filter(|i| {
            may(a.op, c)
                && i.reference == value
                && i.credit.is_none()
                && (i.fiscal.is_none() || i.payment.text() == a.payment)
        })
        .ok_or("Actualiza la factura")?;
    let Some(state @ (Payment::Pending | Payment::Paid | Payment::Unverified)) =
        Payment::parse(&a.payment)
    else {
        return Err("Revisa el estado de cobro".into());
    };
    if !a.due.is_empty()
        && (NaiveDate::parse_from_str(&a.due, "%Y-%m-%d")
            .map(|d| d.to_string())
            .ok()
            .as_deref()
            != Some(&a.due)
            || a.due < invoice.date)
    {
        return Err("El vencimiento debe ser igual o posterior a la emisión".into());
    }
    let changes = state != invoice.state();
    if changes && !invoice.receipts.is_empty() {
        return Err("Utiliza los movimientos de cobros".into());
    }
    if changes && !work::sets_payment(c) {
        return Err("No tienes permiso para cambiar el estado de cobro".into());
    }
    if a.due != invoice.due && !work::sets_due(c) {
        return Err("No tienes permiso para cambiar el vencimiento".into());
    }
    if !changes && a.due == invoice.due {
        return Err(if a.due.is_empty() {
            "No hay nada que guardar: pon la fecha de vencimiento"
        } else {
            "No hay nada que guardar: el vencimiento es el que ya había"
        }
        .into());
    }
    // Sin movimientos que lo digan, no quedaría en ningún sitio cuándo se cobró.
    if changes {
        invoice.paid_on = if state == Payment::Paid {
            chrono::Local::now().date_naive().to_string()
        } else {
            String::new()
        };
    }
    invoice.payment = state;
    invoice.due = a.due.clone();
    Ok(())
}
/// Objetivo del mes en curso. Vacío, lo quita.
fn goal(settings: &mut Settings, a: &Edit) -> Res<()> {
    let value = a.value.trim();
    let month = chrono::Local::now().format("%Y-%m").to_string();
    if a.key != month {
        return Err("Actualiza el panel para editar el mes actual".into());
    }
    if value.is_empty() {
        settings.goals.remove(&month);
    } else {
        let amount = cents(value)?;
        if amount <= 0 {
            return Err("El objetivo debe ser positivo".into());
        }
        settings.goals.insert(month, amount);
    }
    Ok(())
}
/// Registro de una factura emitida fuera del CRM para un presupuesto aceptado.
fn invoice(settings: &mut Settings, a: &Edit, c: &Contact) -> Res<()> {
    let value = a.value.trim();
    let date = NaiveDate::parse_from_str(&a.date, "%Y-%m-%d").map_err(|_| "Fecha no válida")?;
    if date > chrono::Local::now().date_naive()
        || value.is_empty()
        || value.len() > 80
        || value.chars().any(char::is_control)
    {
        return Err("Revisa la referencia y fecha de la factura".into());
    }
    let q = c
        .quotes
        .iter()
        .find(|q| may(a.op, c) && q.number == a.key && q.status == QuoteStatus::Accepted)
        .ok_or("Selecciona un presupuesto aceptado")?;
    if settings.drafts.contains_key(&a.key)
        || settings.invoices.contains_key(&a.key)
        || settings.invoices.values().any(|i| i.uses(value))
    {
        return Err("La factura o el presupuesto ya están registrados".into());
    }
    if date.to_string() < q.date {
        return Err("La fecha es anterior al presupuesto".into());
    }
    settings.invoices.insert(
        a.key.clone(),
        Invoice {
            credit: None,
            fiscal: None,
            receipts: vec![],
            paid_on: String::new(),
            payment: Payment::Unverified,
            due: String::new(),
            reference: value.into(),
            date: date.to_string(),
            total: q.total,
        },
    );
    Ok(())
}
/// Retirada de un registro erróneo, mientras no tenga nada detrás.
fn undo(settings: &mut Settings, a: &Edit, c: &Contact) -> Res<()> {
    let value = a.value.trim();
    if !may(a.op, c)
        || settings
            .originals
            .contains_key(&Paper::Invoice.slot(&a.key))
        || settings.invoices.get(&a.key).is_none_or(|i| {
            i.fiscal.is_some()
                || i.credit.is_some()
                || i.reference != value
                || !i.receipts.is_empty()
        })
    {
        return Err("Actualiza el registro de facturas".into());
    }
    if settings.invoices.get(&a.key).is_some_and(Invoice::settled) {
        return Err(
            "Esta factura consta como cobrada. Si es un error, cambia antes su estado de cobro"
                .into(),
        );
    }
    settings.invoices.remove(&a.key);
    Ok(())
}
