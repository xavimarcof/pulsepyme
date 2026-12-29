//! Exportación a Excel y CSV de los datos que cada usuario puede ver. Aquí, qué se puede exportar,
//! con qué filtros y qué lleva el archivo.
use super::sheets::{self, Col, Table, V};
use super::wizard::plural;
use crate::states::choices;
use crate::*;

mod gather;
mod pages;
use gather::{Data, gather};
pub use pages::{card, file, form};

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
/// Lo que se elige en «Responsable» para lo que no lleva nadie.
const NOBODY: &str = "nadie";
/// Lo que hay escrito en una columna de un registro. Nada, si no hay o la persona no la ve.
fn cell<'a>(data: &'a Data, rec: &'a gather::Rec, key: &str) -> &'a str {
    let at = data.cols.iter().position(|c| c.0 == key);
    match at.and_then(|i| rec.cells.get(i)) {
        Some(V::Text(text)) => text,
        _ => "",
    }
}
/// Los valores distintos de una columna y cuántos registros tiene cada uno. `None` si no está esa columna.
fn spread(data: &Data, key: &str) -> Option<std::collections::BTreeMap<String, usize>> {
    data.cols.iter().find(|c| c.0 == key)?;
    let mut out = std::collections::BTreeMap::new();
    for r in &data.recs {
        *out.entry(cell(data, r, key).to_owned()).or_default() += 1;
    }
    Some(out)
}
/// Aplica búsqueda, responsable, estado, fechas y selección.
fn narrow(data: &mut Data, q: &Params, selection: bool) {
    // Lo que se filtra por una columna que no está no se puede cumplir: no sale nada, y se ve.
    for (param, key) in [("quien", "responsable"), ("estado", "estado")] {
        let want = val(q, param);
        if want.is_empty() {
            continue;
        }
        let want = if param == "quien" && want == NOBODY {
            ""
        } else {
            want
        };
        let there = data.cols.iter().any(|c| c.0 == key);
        let keep: Vec<bool> = data
            .recs
            .iter()
            .map(|r| there && cell(data, r, key) == want)
            .collect();
        let mut keep = keep.into_iter();
        data.recs.retain(|_| keep.next().unwrap_or(false));
    }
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
        let mut lead = String::new();
        for (cell, col) in r.cells.iter().zip(&data.cols) {
            if let V::Text(text) = cell {
                match col.0 {
                    "telefono" | "telefono2" => phones.push(text.as_str()),
                    "nif" => tax.push(text),
                    // En el archivo va su identidad, pero se busca por su nombre.
                    "responsable" => lead = format!("{} {text}", org::name_of(text)),
                    _ => texts.push(text),
                }
            }
        }
        texts.push(&lead);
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
/// Lo que alguien ha pedido exportar con sus palabras. Lo ha interpretado un modelo de IA, así que aquí
/// se comprueba todo.
#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct Wish {
    pub datos: String,
    pub responsable: String,
    pub estado: String,
    pub desde: String,
    pub hasta: String,
    pub buscar: String,
}
/// La dirección con los filtros que corresponden a lo pedido, o por qué no se puede.
pub fn wanted(db: &Database, w: &Wish) -> Result<String, String> {
    let Some(kind) = set(What::parse(&w.datos)) else {
        return Err("Dime qué datos quieres exportar: clientes, productos, oportunidades, presupuestos, proyectos, tareas, facturas o recibos.".into());
    };
    if !may(kind) || team::preview() {
        return Err(format!(
            "Tu perfil no permite exportar «{}». Pídeselo a quien administra el CRM.",
            kind.label
        ));
    }
    let data = gather(db, kind.what)
        .map_err(|_| "No he podido preparar la exportación. Inténtalo dentro de un momento.")?;
    let mut q = vec![("tipo", kind.what.text().to_owned())];
    if !w.responsable.trim().is_empty() {
        q.push(("quien", person(&data, &w.responsable)?))
    }
    let state = w.estado.trim();
    if !state.is_empty() {
        let known = spread(&data, "estado").unwrap_or_default();
        let same = known
            .into_keys()
            .find(|k| search::fold(k) == search::fold(state));
        q.push(("estado", same.unwrap_or_else(|| cut(state))))
    }
    if !w.buscar.trim().is_empty() {
        q.push(("q", cut(w.buscar.trim())))
    }
    for (key, v) in [("desde", day(&w.desde)), ("hasta", day(&w.hasta))] {
        if !v.is_empty() && !kind.date.is_empty() {
            q.push((key, v))
        }
    }
    Ok(q.iter()
        .map(|(k, v)| format!("{k}={}", web::urlencode(v)))
        .collect::<Vec<_>>()
        .join("&"))
}
fn cut(v: &str) -> String {
    v.chars().take(80).collect()
}
/// De quién se habla, entre los responsables de lo que la persona puede exportar. Se compara aquí: al
/// modelo no se le da la lista del equipo.
fn person(data: &Data, name: &str) -> Result<String, String> {
    let name = name.trim();
    let said = search::fold(name);
    match said.as_str() {
        "yo" | "mi" | "mis" | "mio" | "mios" | "mia" | "mias" => return Ok(team::login()),
        "nadie" | "ninguno" | "sin asignar" | "sin responsable" => return Ok(NOBODY.into()),
        _ => {}
    }
    let known = spread(data, "responsable")
        .ok_or("Estos datos no llevan responsable, así que no se pueden separar por persona.")?;
    let people: Vec<(String, String)> = known
        .into_keys()
        .filter(|login| !login.is_empty())
        .map(|login| (search::fold(&org::name_of(&login)), login))
        .collect();
    let parts: Vec<&str> = said.split_whitespace().collect();
    let mut hits: Vec<&String> = people
        .iter()
        .filter(|(full, login)| *full == said || search::fold(login) == said)
        .map(|p| &p.1)
        .collect();
    if hits.is_empty() && !parts.is_empty() {
        hits = people
            .iter()
            .filter(|(full, _)| {
                let words: Vec<&str> = full.split_whitespace().collect();
                parts.iter().all(|p| words.contains(p))
            })
            .map(|p| &p.1)
            .collect()
    }
    match hits[..] {
        [one] => Ok(one.clone()),
        [] => Err(format!(
            "De lo que puedes exportar, no hay nada a nombre de «{}». Comprueba que esté escrito como sale en «Responsable», o dime su correo.",
            cut(name)
        )),
        _ => Err(format!(
            "Hay más de una persona que se llama «{}». Dime su nombre completo o su correo.",
            cut(name)
        )),
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use gather::Rec;

    fn list() -> Data {
        let rec = |id: &str, name: &str, state: &str, who: &str| Rec {
            id: id.into(),
            label: name.into(),
            date: "2030-01-01".into(),
            cells: vec![V::text(name), V::text(state), V::text(who)],
        };
        Data {
            cols: vec![
                ("nombre", "Nombre".into(), 9.0),
                ("estado", "Estado".into(), 9.0),
                ("responsable", "Responsable".into(), 9.0),
            ],
            recs: vec![
                rec("1", "Ana", "Cliente", "carlos@empresa.example"),
                rec("2", "Bea", "Lead", "carlos@empresa.example"),
                rec("3", "Cruz", "Cliente", ""),
            ],
        }
    }
    fn left(q: &[(&str, &str)]) -> Vec<String> {
        let mut data = list();
        let q: Params = q.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
        narrow(&mut data, &q, true);
        data.recs.into_iter().map(|r| r.id).collect()
    }
    #[test]
    fn se_separa_por_responsable_y_por_estado() {
        assert_eq!(left(&[]), ["1", "2", "3"]);
        assert_eq!(left(&[("quien", "carlos@empresa.example")]), ["1", "2"]);
        assert_eq!(
            left(&[("quien", "carlos@empresa.example"), ("estado", "Cliente")]),
            ["1"]
        );
        assert_eq!(left(&[("quien", NOBODY)]), ["3"]);
        assert!(left(&[("estado", "Archivado")]).is_empty());
        // Sin esa columna, pedir por ella no puede dejarlo salir todo.
        let mut data = list();
        data.cols.pop();
        for r in &mut data.recs {
            r.cells.pop();
        }
        narrow(&mut data, &vec![("quien".into(), "x".into())], true);
        assert!(data.recs.is_empty());
    }
    #[test]
    fn se_reconoce_a_quien_se_nombra() {
        let data = list();
        let who = |name: &str| person(&data, name);
        assert_eq!(
            who("Carlos@empresa.example").as_deref(),
            Ok("carlos@empresa.example")
        );
        assert_eq!(who("nadie").as_deref(), Ok(NOBODY));
        assert!(who("Lucía").is_err());
    }
}
