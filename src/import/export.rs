//! Exportación a Excel y CSV de los datos que cada usuario puede ver. Aquí, qué se puede exportar,
//! con qué filtros y qué lleva el archivo.
use super::sheets::{self, Col, Table, V};
use super::wizard::plural;
use crate::states::choices;
use crate::*;

mod gather;
mod pages;
use gather::{Data, gather};
pub use pages::{file, form};

choices! {
    /// Lo que se puede exportar, tal como se pide en la dirección.
    pub enum What {
        Clients = "clientes",
        Products = "productos",
        Deals = "oportunidades",
        Quotes = "presupuestos",
        Projects = "proyectos",
        Tasks = "tareas",
        Invoices = "facturas",
        Receipts = "recibos",
        /// Facturas externas importadas.
        Past = "historico",
    }
}
pub struct Set {
    pub what: What,
    pub label: &'static str,
    pub icon: &'static str,
    pub hint: &'static str,
    /// Nombre de la fecha por la que se puede filtrar; vacío si no tiene.
    pub date: &'static str,
    pub totals: bool,
}
pub const KINDS: [Set; 9] = [
    Set {
        what: What::Clients,
        label: "Clientes y contactos",
        icon: "users",
        hint: "Fichas con sus datos fiscales, de contacto y comerciales",
        date: "Fecha de alta",
        totals: false,
    },
    Set {
        what: What::Products,
        label: "Productos y servicios",
        icon: "tag",
        hint: "Catálogo con referencias, precios e IVA",
        date: "",
        totals: false,
    },
    Set {
        what: What::Deals,
        label: "Oportunidades",
        icon: "square-kanban",
        hint: "Ventas en curso con importe y fecha prevista",
        date: "Fecha prevista de cierre",
        totals: true,
    },
    Set {
        what: What::Quotes,
        label: "Presupuestos",
        icon: "file-text",
        hint: "Presupuestos con su estado e importes",
        date: "Fecha del presupuesto",
        totals: true,
    },
    Set {
        what: What::Projects,
        label: "Proyectos",
        icon: "folder-kanban",
        hint: "Proyectos con fechas, horas y costes",
        date: "Fecha de vencimiento",
        totals: false,
    },
    Set {
        what: What::Tasks,
        label: "Tareas",
        icon: "list-todo",
        hint: "Seguimientos de contactos y tareas de proyectos",
        date: "Fecha de la tarea",
        totals: false,
    },
    Set {
        what: What::Invoices,
        label: "Facturas",
        icon: "receipt-euro",
        hint: "Facturas registradas en el CRM y sus rectificativas",
        date: "Fecha de emisión",
        totals: true,
    },
    Set {
        what: What::Receipts,
        label: "Recibos y cobros",
        icon: "banknote",
        hint: "Cobros anotados en cada factura",
        date: "Fecha del cobro",
        totals: true,
    },
    Set {
        what: What::Past,
        label: "Facturación histórica",
        icon: "archive",
        hint: "Facturas externas importadas",
        date: "Fecha de emisión",
        totals: true,
    },
];
fn set(what: What) -> Option<&'static Set> {
    KINDS.iter().find(|k| k.what == what)
}
/// ¿Puede la persona exportar este tipo de datos? Además del permiso general de
/// exportación hace falta el de «Exportar» en el módulo del que salen los datos.
pub fn may(kind: &Set) -> bool {
    use perms::{A, M};
    let can = |m| team::can(m, A::Exportar);
    match kind.what {
        What::Clients => can(M::Contactos) || can(M::Leads),
        What::Products => can(M::Catalogo) || can(M::Tarifas),
        What::Deals => can(M::Oportunidades),
        What::Quotes => can(M::Presupuestos),
        What::Projects => can(M::Proyectos),
        What::Tasks => can(M::Seguimientos) || can(M::Proyectos),
        // La facturación es de toda la empresa: no hay facturas «propias».
        What::Invoices | What::Past => team::scope(M::Facturacion, A::Exportar) == perms::ALL,
        // Los movimientos son de Cobros, que no tiene «Exportar» propio.
        What::Receipts => {
            team::scope(M::Facturacion, A::Exportar) == perms::ALL
                && team::scope(M::Cobros, A::Ver) == perms::ALL
        }
        What::Unknown => false,
    }
}
type Params = Vec<(String, String)>;
fn val<'a>(q: &'a Params, key: &str) -> &'a str {
    q.iter().find(|p| p.0 == key).map_or("", |p| p.1.as_str())
}
/// Todos los valores de un campo que se puede repetir: identificadores o columnas.
fn vals<'a>(q: &'a Params, key: &str) -> Vec<&'a str> {
    q.iter()
        .filter(|p| p.0 == key)
        .map(|p| p.1.as_str())
        .collect()
}
fn day(v: &str) -> String {
    NaiveDate::parse_from_str(v, "%Y-%m-%d")
        .map(|d| d.to_string())
        .unwrap_or_default()
}
/// Aplica búsqueda, fechas y selección.
fn narrow(data: &mut Data, q: &Params, selection: bool) {
    let find = search::Query::new(val(q, "q"));
    let (from, to) = (day(val(q, "desde")), day(val(q, "hasta")));
    let chosen: std::collections::HashSet<&str> = vals(q, "id").into_iter().collect();
    data.recs.retain(|r| {
        if selection && !chosen.is_empty() && !chosen.contains(r.id.as_str()) {
            return false;
        }
        if !from.is_empty() && (r.date.is_empty() || r.date.as_str() < from.as_str()) {
            return false;
        }
        if !to.is_empty()
            && (r.date.is_empty() || r.date.get(..10).unwrap_or(&r.date) > to.as_str())
        {
            return false;
        }
        if find.is_empty() {
            return true;
        }
        // Solo están las columnas que la persona puede ver.
        let (mut texts, mut phones, mut tax) = (vec![r.label.as_str()], vec![], Vec::<&str>::new());
        for (cell, col) in r.cells.iter().zip(&data.cols) {
            if let V::Text(text) = cell {
                match col.0 {
                    "telefono" | "telefono2" => phones.push(text.as_str()),
                    "nif" => tax.push(text),
                    _ => texts.push(text),
                }
            }
        }
        find.finds_with(&texts, &phones, &tax)
    });
}
/// La hoja que se descarga, con las columnas pedidas. Si no queda ninguna, van todas.
fn table(kind: &Set, data: Data, wanted: &[&str]) -> Table {
    let keep: Vec<usize> = data
        .cols
        .iter()
        .enumerate()
        .filter(|(_, c)| wanted.is_empty() || wanted.contains(&c.0))
        .map(|(i, _)| i)
        .collect();
    let keep: Vec<usize> = if keep.is_empty() {
        (0..data.cols.len()).collect()
    } else {
        keep
    };
    Table {
        name: kind.label.chars().take(31).collect(),
        cols: keep
            .iter()
            .map(|i| Col {
                title: data.cols[*i].1.clone(),
                width: data.cols[*i].2,
            })
            .collect(),
        rows: data
            .recs
            .into_iter()
            .map(|r| keep.iter().map(|i| r.cells[*i].clone()).collect())
            .collect(),
        totals: kind.totals,
    }
}
/// Archivo de exportación listo para descargar.
struct Ready {
    name: String,
    xlsx: bool,
    body: Vec<u8>,
}
/// Por qué no se puede preparar el archivo.
enum Failure {
    /// No se han podido reunir los registros.
    Unread,
    /// No se ha podido generar el libro de Excel.
    Unwritten,
}
/// Prepara el archivo con las opciones elegidas y anota quién lo exporta.
fn prepare(db: &Database, kind: &Set, q: &Params) -> Result<Ready, Failure> {
    let Ok(mut data) = gather(db, kind.what) else {
        return Err(Failure::Unread);
    };
    narrow(&mut data, q, true);
    let count = data.recs.len();
    let table = table(kind, data, &vals(q, "col"));
    let xlsx = val(q, "formato") != "csv";
    let name = format!(
        "pulsepyme-{}-{}.{}",
        kind.what,
        chrono::Local::now().format("%Y%m%d"),
        if xlsx { "xlsx" } else { "csv" }
    );
    let body = if xlsx {
        match sheets::xlsx(&table) {
            Ok(b) => b,
            Err(_) => return Err(Failure::Unwritten),
        }
    } else {
        sheets::csv(&table)
    };
    // Auditoría: quién exporta qué y cuántos registros, sin datos personales.
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(org::Action::Export, kind.label).change(
            "",
            format!(
                "{} · {}",
                plural(count, "registro", "registros"),
                if xlsx { "XLSX" } else { "CSV" }
            ),
        ),
    );
    Ok(Ready { name, xlsx, body })
}
