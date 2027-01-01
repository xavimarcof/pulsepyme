//! Las facturas: preparación fiscal, registro de las emitidas fuera del CRM, abonos totales y su
//! exportación.
use super::*;
use crate::states::choices;
use sha2::{Digest, Sha256};

pub mod archive;
pub use pages::fiscal::{export, page, update};

#[derive(Serialize, Deserialize, Default)]
pub(crate) struct Draft {
    pub(crate) issuer: String,
    pub(crate) name: String,
    pub(crate) tax: String,
    pub(crate) address: String,
    pub(crate) operation: String,
    pub(crate) withheld: i64,
    pub(super) lines: Vec<sales::Line>,
}
#[derive(Serialize, Deserialize)]
pub(super) struct Credit {
    pub(super) reference: String,
    pub(super) date: String,
    pub(super) reason: String,
}
impl Credit {
    pub(super) fn reference(&self) -> String {
        self.reference.clone()
    }
}
/// Factura registrada, tal como se exporta a una hoja de cálculo.
pub(crate) struct Billed {
    pub quote: String,
    pub reference: String,
    pub date: String,
    pub due: String,
    pub name: String,
    pub tax: String,
    pub base: Option<i64>,
    pub vat: Option<i64>,
    pub total: i64,
    pub withheld: i64,
    pub state: Payment,
    pub paid: i64,
    pub balance: i64,
    pub credit: String,
    pub credit_date: String,
    pub reason: String,
}
impl Settings {
    pub(crate) fn billed(&self) -> Vec<Billed> {
        self.invoices
            .iter()
            .map(|(k, i)| {
                let (name, tax) = (i.fiscal.as_ref())
                    .map(|d| (d.name.clone(), d.tax.clone()))
                    .unwrap_or_default();
                let (base, vat) = i.split().unzip();
                let credit = i.credit.as_ref();
                Billed {
                    quote: k.clone(),
                    reference: i.reference.clone(),
                    date: i.date.clone(),
                    due: i.due.clone(),
                    name,
                    tax,
                    base,
                    vat,
                    total: i.total,
                    withheld: i.withheld(),
                    state: i.state(),
                    paid: i.paid(),
                    balance: i.balance(),
                    credit: credit.map(|c| c.reference.clone()).unwrap_or_default(),
                    credit_date: credit.map(|c| c.date.clone()).unwrap_or_default(),
                    reason: credit.map(|c| c.reason.clone()).unwrap_or_default(),
                }
            })
            .collect()
    }
}
/// Lo que no llevan dentro las facturas que se anotaron sin preparar sus datos: a nombre de quién van y cómo
/// se reparte el importe. Está en la ficha y en su presupuesto.
pub(crate) struct Loose {
    pub name: String,
    pub tax: String,
    pub base: i64,
    pub vat: i64,
}
pub(crate) fn loose(db: &Database, s: &Settings) -> Res<BTreeMap<String, Loose>> {
    if s.invoices.values().all(|i| i.fiscal.is_some()) {
        return Ok(BTreeMap::new());
    }
    let shown = team::shows(perms::Field::Fiscal);
    let mut out = BTreeMap::new();
    for c in stored_contacts(db)? {
        for q in &c.quotes {
            let bare = s.invoices.get(&q.number).filter(|i| i.fiscal.is_none());
            // Si el presupuesto no suma lo que la factura, no se adivina el reparto.
            if bare.is_some_and(|i| i.total == q.total) {
                let tax = if shown { &*c.profile.tax } else { "" };
                let name = q.recipient(&c).0;
                let entry = Loose {
                    name: name.into(),
                    tax: tax.into(),
                    base: q.total - q.tax,
                    vat: q.tax,
                };
                out.insert(q.number.clone(), entry);
            }
        }
    }
    Ok(out)
}
impl Invoice {
    pub(super) fn uses(&self, r: &str) -> bool {
        self.reference.eq_ignore_ascii_case(r)
            || self
                .credit
                .as_ref()
                .is_some_and(|c| c.reference.eq_ignore_ascii_case(r))
    }
    /// Base e IVA, si se prepararon sus datos. La base es la de los conceptos y el IVA, lo que falta hasta el
    /// total de la factura, que puede haberse redondeado de otra manera.
    fn split(&self) -> Option<(i64, i64)> {
        let d = self.fiscal.as_ref()?;
        let base = d.lines.iter().map(|l| l.unit * l.qty).sum::<i64>();
        Some((base, self.total - base))
    }
    fn withheld(&self) -> i64 {
        self.fiscal.as_ref().map_or(0, |f| f.withheld)
    }
    pub(super) fn net(&self) -> i64 {
        if self.credit.is_some() {
            0
        } else {
            self.total - self.withheld()
        }
    }
    pub(super) fn month(&self, m: &str) -> i64 {
        self.total
            * (i64::from(self.date.starts_with(m))
                - i64::from(self.credit.as_ref().is_some_and(|c| c.date.starts_with(m))))
    }
}
choices! {
    /// Lo que se puede hacer en la ficha fiscal de un presupuesto aceptado.
    pub enum FiscalOp {
        /// Preparar los datos fiscales.
        Draft = "draft",
        /// Registrar la factura ya emitida fuera del CRM.
        Register = "register",
        /// Registrar la rectificativa de abono total.
        Credit = "credit",
    }
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Edit {
    pub(super) op: FiscalOp,
    rev: String,
    name: String,
    tax: String,
    address: String,
    operation: String,
    withheld: String,
    reference: String,
    date: String,
    due: String,
    amount: String,
    confirm: String,
    reason: String,
}
pub(super) fn revision(s: &Settings, q: &Quote) -> Res<String> {
    let data = serde_json::to_vec(&(
        &s.company,
        q,
        s.drafts.get(&q.number),
        s.invoices.get(&q.number),
    ))
    .map_err(err)?;
    Ok(format!("{:x}", Sha256::digest(data)))
}
fn valid(v: &str, max: usize) -> bool {
    !v.trim().is_empty() && v.chars().count() <= max && !v.chars().any(char::is_control)
}
fn date(v: &str) -> Res<String> {
    let d = NaiveDate::parse_from_str(v, "%F").map_err(|_| "Revisa la fecha")?;
    if v != d.to_string() || v.len() != 10 {
        return Err("Fecha incorrecta".into());
    }
    Ok(v.into())
}
pub(super) fn complete(c: &control::Company) -> bool {
    [&c.legal, &c.tax, &c.address].iter().all(|v| valid(v, 160))
}
/// Acción de facturación cuyo alcance decide si se llega a un registro.
pub(super) fn action_scope(a: perms::A) -> perms::A {
    if perms::M::Facturacion.has(a) {
        a
    } else {
        perms::A::Ver
    }
}
pub(super) fn apply(db: &Database, key: &str, a: Edit) -> Res<()> {
    let mut s = read(db)?;
    let cs = work::bill(db, key, perms::M::Facturacion, perms::A::Ver)?;
    let (_, _, q) = work::accepted(&cs)
        .find(|(_, _, q)| q.number == key)
        .ok_or("Falta el presupuesto aceptado")?;
    if a.rev != revision(&s, q)? {
        return Err("La ficha ha cambiado. Vuelve a comprobar los datos.".into());
    }
    let today = chrono::Local::now().format("%F").to_string();
    let r = a.reference.trim();
    let event = match a.op {
        FiscalOp::Draft if !s.invoices.contains_key(key) => {
            let operation = date(&a.operation)?;
            let held = cents(&a.withheld)?;
            let tax = a.tax.trim().to_ascii_uppercase();
            if !complete(&s.company)
                || !valid(&a.name, 160)
                || !valid(&a.address, 200)
                || tax.len() != 9
                || !tax.bytes().all(|b| b.is_ascii_alphanumeric())
                || operation > today
                || held >= q.total
                || held > q.lines().iter().map(|l| l.unit * l.qty).sum::<i64>()
            {
                return Err("Revisa el emisor, el destinatario, el NIF español, la fecha de operación y la retención.".into());
            }
            s.drafts.insert(
                key.into(),
                Draft {
                    issuer: s.company.issuer(),
                    name: a.name.trim().into(),
                    tax,
                    address: a.address.trim().into(),
                    operation,
                    withheld: held,
                    lines: q.lines(),
                },
            );
            format!("Preparación fiscal · {key}")
        }
        FiscalOp::Register | FiscalOp::Credit => {
            let issued = date(&a.date)?;
            if a.confirm != "yes"
                || !valid(r, 80)
                || s.invoices.values().any(|i| i.uses(r))
                || issued > today
                || issued < q.date
            {
                return Err("Confirma el documento emitido y revisa la fecha y la referencia única con serie.".into());
            }
            let amount = cents(&a.amount)?;
            if a.op == FiscalOp::Register {
                let d = s.drafts.remove(key).ok_or("Prepara la ficha primero")?;
                let due = date(&a.due)?;
                let held = d.withheld;
                if s.invoices.contains_key(key)
                    || due < issued
                    || issued < d.operation
                    || d.issuer != s.company.issuer()
                    || serde_json::to_vec(&d.lines).map_err(err)?
                        != serde_json::to_vec(&q.lines()).map_err(err)?
                    || (amount - (q.total - d.withheld)).abs() > d.lines.len() as i64
                    || amount <= 0
                {
                    return Err("Revisa el vencimiento y el importe a cobrar. Si cambió el emisor o el presupuesto, vuelve a guardar la ficha.".into());
                }
                s.invoices.insert(
                    key.into(),
                    Invoice {
                        fiscal: Some(d),
                        credit: None,
                        reference: r.into(),
                        date: issued,
                        due,
                        // El programa que la emite puede redondear el IVA de otra manera, un céntimo por
                        // concepto como mucho. Vale lo que dice la factura.
                        total: amount + held,
                        payment: Payment::Pending,
                        receipts: vec![],
                        paid_on: String::new(),
                    },
                );
                format!("Factura externa · {r} · {key}")
            } else {
                let i = s.invoices.get_mut(key).ok_or("Falta la factura original")?;
                if !valid(&a.reason, 200)
                    || issued < i.date
                    || i.credit.is_some()
                    || i.paid() != 0
                    || amount != i.net()
                {
                    return Err(
                        "Revisa el motivo, la fecha, los cobros y el importe total del abono."
                            .into(),
                    );
                }
                i.credit = Some(Credit {
                    reference: r.into(),
                    date: issued,
                    reason: a.reason.trim().into(),
                });
                format!("Rectificativa total · {r} · {}", i.reference)
            }
        }
        _ => return Err("Acción no disponible".into()),
    };
    s.record(event);
    save(db, &s)
}
/// Cada operación fiscal exige su permiso; las reglas de `apply` no cambian. `drafted`: si el presupuesto
/// ya tiene preparados sus datos.
pub(super) fn required(op: FiscalOp, drafted: bool) -> (perms::M, perms::A) {
    use perms::{A, M};
    match op {
        FiscalOp::Draft if drafted => (M::Facturacion, A::Editar),
        FiscalOp::Draft => (M::Facturacion, A::Crear),
        FiscalOp::Register => (M::Facturacion, A::Aprobar),
        FiscalOp::Credit => (M::Rectificativas, A::Crear),
        FiscalOp::Unknown => (M::Facturacion, A::Editar),
    }
}
/// ¿Puede la persona hacer esto en la ficha fiscal de un presupuesto de `c`?
pub(super) fn may(op: FiscalOp, drafted: bool, c: &Contact) -> bool {
    let (m, a) = required(op, drafted);
    team::can(m, a)
        && team::reach(
            perms::M::Facturacion,
            action_scope(a),
            &c.assigned,
            &c.shared,
        )
}
/// Un importe para un campo de formulario o una celda: «1452,00».
pub(crate) fn decimal(n: i64) -> String {
    format!(
        "{}{},{}{}",
        if n < 0 { "-" } else { "" },
        n.abs() / 100,
        n.abs() / 10 % 10,
        n.abs() % 10
    )
}
fn csv(v: &str) -> String {
    let prefix = if v.trim_start().starts_with(['=', '+', '-', '@']) {
        "'"
    } else {
        ""
    };
    format!("\"{prefix}{}\"", v.replace('"', "\"\""))
}
/// Las facturas que la persona puede consultar y exportar, en CSV.
pub(super) fn spreadsheet(db: &Database) -> Res<String> {
    let s = read(db)?;
    let mut out = String::from(
        "\u{feff}Presupuesto;Referencia;Emisión;Original;Cliente;NIF;Base;IVA;Total;Retención;Neto;Estado;Saldo actual;Vencimiento;Motivo\r\n",
    );
    // Cada fila exige tanto consulta como exportación. Un único recorrido por el directorio.
    use perms::{A, M};
    let allowed = if team::scope(M::Facturacion, A::Ver) == perms::ALL
        && team::scope(M::Facturacion, A::Exportar) == perms::ALL
    {
        None
    } else {
        let cs = work::billable(db, M::Facturacion, A::Ver)?;
        Some(
            cs.into_iter()
                .filter(|c| team::reach(M::Facturacion, A::Exportar, &c.assigned, &c.shared))
                .flat_map(|c| c.quotes.into_iter().map(|q| q.number))
                .collect::<std::collections::HashSet<_>>(),
        )
    };
    let loose = loose(db, &s)?;
    for (k, i) in &s.invoices {
        if allowed.as_ref().is_some_and(|keys| !keys.contains(k)) {
            continue;
        }
        let (name, tax) = match (&i.fiscal, loose.get(k)) {
            (Some(d), _) => (csv(&d.name), csv(&d.tax)),
            (None, Some(l)) => (csv(&l.name), csv(&l.tax)),
            (None, None) => Default::default(),
        };
        let split = i.split().or(loose.get(k).map(|l| (l.base, l.vat)));
        let (base, vat) = split.unzip();
        let mut row = |r: &str,
                       date: &str,
                       original: &str,
                       reason: &str,
                       sign: i64,
                       state: &str,
                       balance: i64,
                       due: &str| {
            let num = |n: i64| decimal(n * sign);
            out += &format!(
                "{};{};{};{};{name};{tax};{};{};{};{};{};{};{};{};{}\r\n",
                csv(k),
                csv(r),
                csv(date),
                csv(original),
                base.map(num).unwrap_or_default(),
                vat.map(num).unwrap_or_default(),
                num(i.total),
                num(i.withheld()),
                num(i.total - i.withheld()),
                csv(state),
                decimal(balance),
                csv(due),
                csv(reason)
            );
        };
        row(
            &i.reference,
            &i.date,
            "",
            "",
            1,
            i.state().text(),
            i.balance(),
            &i.due,
        );
        if let Some(c) = &i.credit {
            row(
                &c.reference,
                &c.date,
                &i.reference,
                &c.reason,
                -1,
                "Abono",
                0,
                "",
            );
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn una_factura_y_su_abono_en_meses_distintos() {
        let mut i: Invoice = serde_json::from_str(
            r#"{"date":"2026-12-30","reference":"F1","total":12100,"payment":"Pendiente"}"#,
        )
        .unwrap();
        assert_eq!(i.balance(), 12100);
        i.credit = Some(Credit {
            reference: "R1".into(),
            date: "2027-01-03".into(),
            reason: "Devolución".into(),
        });
        assert_eq!(i.balance(), 0);
        assert_eq!(i.month("2026-12"), 12100);
        assert_eq!(i.month("2027-01"), -12100);
        assert_eq!(i.month("2027-02"), 0);
        assert!(i.uses("r1"));
        assert_eq!(money(i.month("2027-01")), "−121,00 €");
    }
    #[test]
    fn spreadsheet_text_is_quoted() {
        assert_eq!(csv(" =1+1"), r#""' =1+1""#);
        assert_eq!(csv("A;\"B"), r#""A;""B""#);
        assert_eq!(decimal(-5), "-0,05");
    }
}
