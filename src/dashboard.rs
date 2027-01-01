//! El centro de mando: facturas, borradores, proyectos, objetivos y ajustes de la empresa.
//! Aquí, sus tipos y las reglas de cobro; los cambios y las pantallas van en los módulos.
use super::*;
use std::collections::BTreeMap;
use web::{esc, money};

pub mod control;
pub mod facturas;
pub mod kanban;
mod ops;
mod pages;
mod panel;
mod store;
pub mod work;
use facturas::archive::Paper;
pub use pages::{page, render, section, settings, update};
pub(crate) use store::put;
use store::save;
pub use store::{SETTINGS, read};

#[derive(Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    audit: Vec<String>,
    #[serde(default)]
    projects: BTreeMap<String, kanban::Project>,
    #[serde(default)]
    columns: Vec<String>,
    #[serde(default)]
    company: control::Company,
    /// Por dónde va la puesta en marcha.
    #[serde(default)]
    pub(crate) start: estreno::Start,
    #[serde(default)]
    usage: control::Usage,
    /// A quién no hay que escribir.
    #[serde(default, skip_serializing_if = "contacts::optout::OptOuts::is_empty")]
    pub optouts: contacts::optout::OptOuts,
    /// El formulario de contacto de su web.
    #[serde(default, skip_serializing_if = "formulario::Form::is_off")]
    pub(crate) web: formulario::Form,
    /// Los programas a los que se avisa de lo que pasa.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(crate) targets: Vec<avisar::Target>,
    goals: BTreeMap<String, i64>,
    #[serde(default)]
    pub(crate) originals: BTreeMap<String, String>,
    #[serde(default)]
    drafts: BTreeMap<String, facturas::Draft>,
    invoices: BTreeMap<String, Invoice>,
}
#[derive(Serialize, Deserialize)]
struct Invoice {
    #[serde(default)]
    credit: Option<facturas::Credit>,
    #[serde(default)]
    fiscal: Option<facturas::Draft>,
    #[serde(default)]
    receipts: Vec<work::Receipt>,
    #[serde(default)]
    due: String,
    payment: Payment,
    /// El día en que alguien la marcó como cobrada a mano. Con movimientos, las fechas son las suyas.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    paid_on: String,
    reference: String,
    date: String,
    total: i64,
}
/// Facturas registradas que aún no constan como cobradas.
pub fn unpaid(s: &Settings) -> usize {
    s.invoices
        .values()
        .filter(|i| i.credit.is_none() && i.payment != Payment::Paid)
        .count()
}
/// Guarda los ajustes junto con otros cambios, en la misma escritura.
pub(crate) fn keep(tx: &redb::WriteTransaction, s: &Settings) -> Res<()> {
    store::put(tx, s)
}
/// Una factura de ejemplo, con lo que se ha cobrado de ella: importe, día y nota.
pub(crate) struct Bill {
    pub quote: String,
    pub reference: String,
    pub date: String,
    pub due: String,
    pub total: i64,
    pub paid: Vec<(i64, String, &'static str)>,
}
/// Una factura registrada, para contársela a otro programa.
pub(crate) struct Billed<'a> {
    pub quote: &'a str,
    pub reference: &'a str,
    pub date: &'a str,
    pub due: &'a str,
    pub total: i64,
    pub paid: bool,
}
impl Settings {
    /// Las facturas que siguen en pie: sin las que tienen un abono total.
    pub(crate) fn bills(&self) -> impl Iterator<Item = Billed<'_>> {
        let standing = self.invoices.iter().filter(|(_, i)| i.credit.is_none());
        standing.map(|(quote, i)| Billed {
            quote,
            reference: &i.reference,
            date: &i.date,
            due: &i.due,
            total: i.total,
            paid: i.payment == Payment::Paid,
        })
    }
    pub(crate) fn bill(&mut self, b: Bill) {
        let whole = b.paid.iter().map(|p| p.0).sum::<i64>() == b.total;
        let receipts = b.paid.into_iter().map(|(amount, at, note)| work::Receipt {
            amount,
            at,
            by: team::actor(),
            note: note.into(),
        });
        let invoice = Invoice {
            credit: None,
            fiscal: None,
            receipts: receipts.collect(),
            paid_on: String::new(),
            due: b.due,
            payment: if whole {
                Payment::Paid
            } else {
                Payment::Pending
            },
            reference: b.reference,
            date: b.date,
            total: b.total,
        };
        self.invoices.insert(b.quote, invoice);
    }
    /// La huella de la factura de un presupuesto, si la tiene.
    pub(crate) fn printed(&self, number: &str) -> Res<Option<String>> {
        let text = self.invoices.get(number).map(serde_json::to_string);
        Ok(text
            .transpose()
            .map_err(err)?
            .map(|t| import::records::hash(&t)))
    }
    /// ¿Se han preparado sus datos fiscales o se ha guardado su PDF?
    pub(crate) fn papered(&self, number: &str) -> bool {
        let kept = |p: Paper| self.originals.contains_key(&p.slot(number));
        self.drafts.contains_key(number) || kept(Paper::Invoice) || kept(Paper::Credit)
    }
    /// ¿Tiene factura registrada? Si es así, a nombre de quién, cuando se prepararon sus datos fiscales.
    pub(crate) fn billed_to(&self, number: &str) -> Option<Option<&facturas::Draft>> {
        self.invoices.get(number).map(|i| i.fiscal.as_ref())
    }
    /// Quita la factura de un presupuesto y lo que la rodea. Da las huellas de los PDF que se habían guardado.
    pub(crate) fn unbill(&mut self, number: &str) -> Vec<String> {
        self.invoices.remove(number);
        self.drafts.remove(number);
        let slots = [Paper::Invoice, Paper::Credit].map(|p| p.slot(number));
        slots
            .iter()
            .filter_map(|s| self.originals.remove(s))
            .collect()
    }
    #[cfg(test)]
    pub(crate) fn money_adds_up(&self) -> bool {
        let fine = |i: &Invoice| (0..=i.total).contains(&i.balance()) && i.date <= i.due;
        self.invoices.values().all(fine)
    }
}
/// Cambia por dónde va la puesta en marcha.
pub(crate) fn begin(db: &Database, change: impl FnOnce(&mut estreno::Start)) -> Res<()> {
    let mut s = read(db)?;
    change(&mut s.start);
    save(db, &s)
}
const DENIED: &str = "No tienes permiso para realizar esta acción";
/// Por qué no se hace lo que se pide. Cada pantalla contesta con su código.
pub enum Refusal {
    /// El perfil no lo permite o no llega a ese registro.
    Denied,
    /// No existe la factura, su presupuesto aceptado o el archivo.
    Missing,
    /// Lo que llega no vale.
    Invalid,
    /// El registro ya no es el que se estaba viendo, o su estado no lo admite.
    Conflict,
    /// Falla la base, el generador de azar o un archivo guardado.
    Failed,
}
impl Invoice {
    /// Lo que se enseña: un abono total manda sobre el cobro.
    fn state(&self) -> Payment {
        match self.payment {
            _ if self.credit.is_some() => Payment::Credited,
            payment => payment,
        }
    }
}
impl Settings {
    pub(crate) fn projects(&self) -> &BTreeMap<String, kanban::Project> {
        &self.projects
    }
    pub(crate) fn projects_mut(&mut self) -> &mut BTreeMap<String, kanban::Project> {
        &mut self.projects
    }
    /// Los presupuestos con factura registrada.
    pub(crate) fn invoiced(&self) -> impl Iterator<Item = &String> {
        self.invoices.keys()
    }
    /// Referencias de las facturas registradas en el CRM, incluidas las rectificativas.
    pub(crate) fn references(&self) -> Vec<String> {
        self.invoices
            .values()
            .flat_map(|i| {
                std::iter::once(i.reference.clone())
                    .chain(i.credit.as_ref().map(facturas::Credit::reference))
            })
            .collect()
    }
    /// Anota un cambio administrativo de los que se enseñan en «Alertas y límites».
    pub(crate) fn record(&mut self, event: String) {
        self.audit.insert(
            0,
            format!(
                "{} · {} · {}",
                chrono::Local::now().format("%F %T"),
                team::actor(),
                event
            ),
        );
        self.audit.truncate(100);
    }
    pub fn receivables(&self) -> serde_json::Value {
        let mut rows: Vec<_> = self
            .invoices
            .values()
            .filter(|i| i.credit.is_none() && i.state() != Payment::Paid)
            .collect();
        rows.sort_by_key(|i| (i.state() != Payment::Pending, i.due.is_empty(), &i.due));
        serde_json::json!({"total_registros":rows.len(),"facturas":rows.into_iter().take(100).map(|i|serde_json::json!({"referencia":i.reference,"emitida":i.date,"importe_centimos":i.total,"saldo_centimos":i.balance(),"estado":i.state(),"vencimiento":i.due})).collect::<Vec<_>>()})
    }
}
pub fn bot_totals(db: &Database) -> Res<serde_json::Value> {
    let month = chrono::Local::now().format("%Y-%m").to_string();
    let s = read(db)?;
    Ok(
        serde_json::json!({"mes":month,"objetivo":s.goals.get(&month),"facturas_del_mes_marcadas_cobradas_centimos":s.invoices.values().filter(|i|i.date.starts_with(&month) && i.state()==Payment::Paid).map(|i|i.total as i128).sum::<i128>(),"facturado":s.invoices.values().map(|i|i.month(&month) as i128).sum::<i128>()}),
    )
}

impl Settings {
    pub(crate) fn payment_page(
        &self,
        page: &crate::mcp::consultas::Page,
        movements: bool,
        allow: &dyn Fn(&str) -> bool,
    ) -> serde_json::Value {
        use serde_json::json;
        if movements {
            let rows = self
                .invoices
                .iter()
                .flat_map(|(key, i)| {
                    i.receipts
                        .iter()
                        .enumerate()
                        .map(move |(n, r)| (key, i, n, r))
                })
                .filter(|(key, _, _, r)| {
                    allow(key) && page.includes(r.at.get(..10).unwrap_or_default())
                });
            return page.collect(rows,|(key,i,n,r)|json!({
                "id_cobro":format!("{key}:{}:{n}",i.reference),"id_factura":format!("{key}:{}",i.reference),
                "referencia":i.reference,"fecha":r.at,"importe_centimos":r.amount,
                "tipo":if r.amount<0{"correccion"}else{"cobro"}
            }));
        }
        page.collect(self.invoices.iter().filter(|(key,i)|allow(key)&&page.includes(&i.due)),|(key,i)|json!({
            "id_factura":format!("{key}:{}",i.reference),"referencia":i.reference,"emitida":i.date,
            "vencimiento":(!i.due.is_empty()).then_some(&i.due),"estado":i.state(),
            "total_centimos":i.total,"neto_centimos":i.net(),"cobrado_centimos":i.paid(),"saldo_centimos":i.balance()
        }))
    }
}
#[cfg(test)]
mod tests;
