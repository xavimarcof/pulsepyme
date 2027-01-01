//! Los registros de cada tipo exportable, ya limitados a lo que la persona puede ver.
//!
//! Cada tipo es una función que da sus columnas y sus filas; las de facturación van en `billing`. Al
//! salir de aquí, `redact` quita las columnas que la persona no puede consultar.
use super::super::fields::{self, Kind};
use super::super::sheets::V;
use super::{What, may, set};
use crate::*;
use perms::{A, M};

mod billing;
use billing::{invoices, past, receipts};

pub(super) struct Rec {
    pub id: String,
    /// Cómo se nombra el registro en la lista para elegirlo.
    pub label: String,
    /// Fecha por la que se filtra.
    pub date: String,
    pub cells: Vec<V>,
}
pub(super) struct Data {
    /// Clave, encabezado y ancho.
    pub cols: Vec<(&'static str, String, f64)>,
    pub recs: Vec<Rec>,
}
fn title(kind: Kind, key: &str) -> String {
    fields::field(kind, key).map_or(key, |f| f.label).to_owned()
}
fn cols(kind: Kind, keys: &[(&'static str, f64)]) -> Vec<(&'static str, String, f64)> {
    keys.iter().map(|(k, w)| (*k, title(kind, k), *w)).collect()
}
fn plain(list: &[(&'static str, &str, f64)]) -> Vec<(&'static str, String, f64)> {
    list.iter()
        .map(|(k, t, w)| (*k, (*t).to_owned(), *w))
        .collect()
}
fn date(v: &str) -> V {
    if v.is_empty() {
        V::Empty
    } else {
        V::Date(v.get(..10).unwrap_or(v).to_owned())
    }
}
fn who(login: &str) -> V {
    V::text(login)
}
/// Lo que no consta, o es un importe que la persona no ve, se deja en blanco en vez de escribir un cero.
fn known(there: bool, v: V) -> V {
    if there { v } else { V::Empty }
}
/// Reúne los registros que el usuario actual puede ver.
pub(super) fn gather(db: &Database, what: What) -> Res<Data> {
    let mut data = collect(db, what)?;
    name_owners(&mut data);
    redact(what, &mut data);
    Ok(data)
}
/// Junto a la cuenta de quien lo lleva, que es lo que se vuelve a leer al importar, cómo se llama.
fn name_owners(data: &mut Data) {
    let Some(i) = data.cols.iter().position(|c| c.0 == "responsable") else {
        return;
    };
    let col = ("responsable_nombre", "Nombre del responsable".into(), 24.0);
    data.cols.insert(i + 1, col);
    for r in &mut data.recs {
        let name = match r.cells.get(i) {
            Some(V::Text(login)) => V::text(&org::name_of(login)),
            _ => V::Empty,
        };
        r.cells.insert(i + 1, name)
    }
}
fn collect(db: &Database, what: What) -> Res<Data> {
    if !set(what).is_some_and(may) {
        return Err("Sin permiso para exportar estos datos".into());
    }
    let owner = team::scope(M::Facturacion, A::Exportar) == perms::ALL;
    match what {
        What::Clients => clients(db),
        What::Products => products(db),
        What::Deals => deals(db),
        What::Quotes => quotes(db),
        What::Projects => projects(db),
        What::Tasks => tasks(db),
        What::Invoices if owner => invoices(db),
        What::Receipts if owner => receipts(db),
        What::Past if owner => past(db),
        What::Invoices | What::Receipts | What::Past | What::Unknown => Err("Sin permiso".into()),
    }
}
/// Quita las columnas que la persona no puede consultar: datos fiscales, notas
/// privadas e importes del módulo. Se aplica antes de elegir columnas, de modo
/// que tampoco se pueden pedir por su nombre en la dirección.
fn redact(what: What, data: &mut Data) {
    use perms::Field;
    let mut hide: Vec<&str> = vec![];
    if !team::shows(Field::Fiscal) {
        hide.extend([
            "nif",
            "cliente_nif",
            "direccion",
            "cp",
            "ciudad",
            "provincia",
            "pais",
        ])
    }
    if !team::shows(Field::Notas) {
        hide.extend(["observaciones", "motivo"])
    }
    let amounts = match what {
        What::Deals => team::can(M::Oportunidades, A::Importes),
        What::Quotes => team::can(M::Presupuestos, A::Importes),
        What::Projects => team::can(M::Proyectos, A::Importes),
        What::Invoices | What::Past => team::can(M::Facturacion, A::Importes),
        What::Receipts => {
            team::can(M::Facturacion, A::Importes) && dashboard::work::may_see_balances()
        }
        What::Clients | What::Products | What::Tasks | What::Unknown => true,
    };
    const MONEY: [&str; 12] = [
        "importe",
        "coste_hora",
        "presupuesto",
        "horas",
        "base",
        "iva",
        "irpf",
        "total",
        "retencion",
        "neto",
        "cobrado",
        "saldo",
    ];
    // «Presupuesto» es un coste en los proyectos y un número en las facturas y los recibos.
    let priced =
        |key: &str| MONEY.contains(&key) && (key != "presupuesto" || what == What::Projects);
    let keep: Vec<bool> = data
        .cols
        .iter()
        .enumerate()
        .map(|(i, c)| {
            !hide.contains(&c.0)
                && (amounts
                    || what == What::Products
                    || !(priced(c.0)
                        || data
                            .recs
                            .iter()
                            .any(|r| matches!(r.cells.get(i), Some(V::Money(_))))))
        })
        .collect();
    if keep.iter().all(|k| *k) {
        return;
    }
    let mut i = 0;
    data.cols.retain(|_| {
        i += 1;
        keep[i - 1]
    });
    for r in &mut data.recs {
        let mut i = 0;
        r.cells.retain(|_| {
            i += 1;
            keep.get(i - 1).copied().unwrap_or(false)
        });
    }
}

fn clients(db: &Database) -> Res<Data> {
    let mut cols = cols(
        Kind::Clients,
        &[
            ("id_crm", 12.0),
            ("nombre", 28.0),
            ("empresa", 28.0),
            ("nif", 14.0),
            ("email", 30.0),
            ("telefono", 16.0),
            ("telefono2", 16.0),
            ("direccion", 30.0),
            ("cp", 10.0),
            ("ciudad", 18.0),
            ("provincia", 16.0),
            ("pais", 12.0),
            ("web", 26.0),
            ("persona", 24.0),
            ("estado", 14.0),
            ("origen", 16.0),
            ("etiquetas", 22.0),
            ("observaciones", 40.0),
            ("alta", 12.0),
            ("responsable", 24.0),
            ("id_externo", 14.0),
        ],
    );
    cols.push(("pendientes", "Seguimientos pendientes".into(), 12.0));
    let mut list = all(db)?;
    list.retain(|c| team::card(A::Exportar, c));
    list.sort_by_key(|c| c.id);
    let recs = list.iter().map(client).collect();
    Ok(Data { cols, recs })
}
fn client(c: &Contact) -> Rec {
    let p = &c.profile;
    Rec {
        id: c.id.to_string(),
        label: if c.company.is_empty() || c.company == c.name {
            c.name.clone()
        } else {
            format!("{} · {}", c.name, c.company)
        },
        date: p.since.clone(),
        cells: vec![
            V::Text(c.id.to_string()),
            V::text(&c.name),
            V::text(&c.company),
            V::text(&p.tax),
            V::text(&c.email),
            V::text(&c.phone),
            V::text(&p.phone2),
            V::text(&p.address),
            V::text(&p.zip),
            V::text(&p.city),
            V::text(&p.region),
            V::text(&p.country),
            V::text(&p.site),
            V::text(&p.person),
            V::text(c.stage.text()),
            V::text(&p.source),
            V::text(&p.tags.join(", ")),
            V::text(&p.notes),
            date(&p.since),
            who(&c.assigned),
            V::text(&p.ext),
            V::Int(c.tasks.iter().filter(|t| t.pending()).count() as i64),
        ],
    }
}
fn products(db: &Database) -> Res<Data> {
    let cols = cols(
        Kind::Products,
        &[
            ("id_crm", 12.0),
            ("referencia", 16.0),
            ("nombre", 34.0),
            ("descripcion", 44.0),
            ("categoria", 20.0),
            ("precio", 14.0),
            ("iva", 8.0),
            ("activo", 8.0),
            ("id_externo", 14.0),
        ],
    );
    let recs = sales::catalog(db)?
        .into_iter()
        .filter(|p| team::can(M::Catalogo, A::Ver) || p.active)
        .map(|p| Rec {
            id: p.id.to_string(),
            label: p.name.clone(),
            date: String::new(),
            cells: vec![
                V::Text(p.id.to_string()),
                V::text(&p.reference),
                V::text(&p.name),
                V::text(&p.detail),
                V::text(&p.category),
                V::Money(p.unit),
                V::Pct(p.rate),
                V::Bool(p.active),
                V::text(&p.ext),
            ],
        })
        .collect();
    Ok(Data { cols, recs })
}
fn deals(db: &Database) -> Res<Data> {
    let cols = cols(
        Kind::Deals,
        &[
            ("id_crm", 12.0),
            ("cliente", 30.0),
            ("cliente_nif", 14.0),
            ("cliente_email", 30.0),
            ("nombre", 34.0),
            ("importe", 16.0),
            ("estado", 12.0),
            ("probabilidad", 10.0),
            ("cierre", 14.0),
            ("responsable", 24.0),
            ("observaciones", 40.0),
            ("id_externo", 14.0),
        ],
    );
    let mut recs = vec![];
    for ct in all(db)?
        .into_iter()
        .filter(|c| team::on(M::Oportunidades, A::Exportar, c))
    {
        let priced = team::priced(M::Oportunidades, &ct);
        for d in &ct.deals {
            recs.push(Rec {
                id: format!("{}-{}", ct.id, d.id),
                label: format!("{} · {}", d.name, ct.name),
                date: d.close.clone(),
                cells: vec![
                    V::Text(format!("{}-{}", ct.id, d.id)),
                    V::text(&ct.name),
                    V::text(&ct.profile.tax),
                    V::text(&ct.email),
                    V::text(&d.name),
                    known(priced, V::Money(d.amount)),
                    V::text(d.status.text()),
                    V::Pct(d.prob),
                    date(&d.close),
                    who(if d.owner.is_empty() {
                        &ct.assigned
                    } else {
                        &d.owner
                    }),
                    V::text(&d.notes),
                    V::text(&d.ext),
                ],
            })
        }
    }
    Ok(Data { cols, recs })
}
fn quotes(db: &Database) -> Res<Data> {
    let cols = plain(&[
        ("numero", "Número", 14.0),
        ("fecha", "Fecha", 12.0),
        ("cliente", "Cliente", 30.0),
        ("empresa", "Empresa", 28.0),
        ("nif", "NIF/CIF", 14.0),
        ("concepto", "Concepto", 40.0),
        ("lineas", "Líneas", 8.0),
        ("base", "Base imponible", 16.0),
        ("iva", "IVA", 14.0),
        ("total", "Total", 16.0),
        ("estado", "Estado", 12.0),
        ("contrato", "Contrato", 12.0),
        ("responsable", "Responsable", 24.0),
    ]);
    let mut recs = vec![];
    for ct in all(db)?
        .into_iter()
        .filter(|c| team::on(M::Presupuestos, A::Exportar, c))
    {
        for (i, q) in ct.quotes.iter().enumerate() {
            recs.push(Rec {
                id: format!("{}-{i}", ct.id),
                label: format!("{} · {}", q.number, ct.name),
                date: q.date.clone(),
                cells: vec![
                    V::text(&q.number),
                    date(&q.date),
                    V::text(&ct.name),
                    V::text(&ct.company),
                    V::text(&ct.profile.tax),
                    V::text(&q.item),
                    V::Int(1 + q.extra.len() as i64),
                    V::Money(q.total - q.tax),
                    V::Money(q.tax),
                    V::Money(q.total),
                    V::text(q.status.text()),
                    V::text(if q.contract.is_some() { "Sí" } else { "No" }),
                    who(&ct.assigned),
                ],
            })
        }
    }
    recs.sort_by(|a, b| b.date.cmp(&a.date));
    Ok(Data { cols, recs })
}
fn projects(db: &Database) -> Res<Data> {
    let mut cols = cols(
        Kind::Projects,
        &[
            ("proyecto", 34.0),
            ("cliente", 30.0),
            ("descripcion", 44.0),
            ("estado", 16.0),
            ("prioridad", 12.0),
            ("inicio", 14.0),
            ("vencimiento", 14.0),
            ("responsable", 24.0),
            ("etiqueta", 16.0),
            ("tareas", 44.0),
            ("horas", 10.0),
            ("coste_hora", 14.0),
            ("presupuesto", 16.0),
            ("id_externo", 14.0),
            ("archivado", 10.0),
        ],
    );
    cols.push(("hechas", "Tareas completadas".into(), 12.0));
    cols.push(("origen", "Presupuesto de origen".into(), 16.0));
    let s = dashboard::read(db)?;
    let cs = kanban::pool(db)?;
    let names = kanban::column_names(&s);
    let recs = kanban::exportable(&s, &cs)
        .into_iter()
        .map(|(p, customer, quote)| project(&p, &customer, quote, &names))
        .collect();
    Ok(Data { cols, recs })
}
fn project(p: &kanban::Sheet, customer: &str, quote: Option<String>, names: &[String]) -> Rec {
    Rec {
        id: p.key.clone(),
        label: if customer.is_empty() {
            p.title.clone()
        } else {
            format!("{} · {customer}", p.title)
        },
        date: p.due.clone(),
        cells: vec![
            V::text(&p.title),
            V::text(customer),
            V::text(&p.brief),
            V::text(names.get(p.phase).map_or("", String::as_str)),
            V::text(
                kanban::PRIORITIES
                    .get(p.priority)
                    .copied()
                    .unwrap_or_default(),
            ),
            date(&p.start),
            date(&p.due),
            who(&p.assigned),
            V::text(&p.tag),
            // Una en cada renglón y con su casilla: así vuelven a entrar como estaban.
            V::text(
                &p.tasks
                    .iter()
                    .map(|(what, done)| format!("[{}] {what}", if *done { 'x' } else { ' ' }))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            known(p.minutes != 0, V::Hours(p.minutes)),
            known(p.rate != 0, V::Money(p.rate)),
            known(p.budget != 0, V::Money(p.budget)),
            V::text(&p.ext),
            V::Bool(p.archived),
            V::Int(p.tasks.iter().filter(|t| t.1).count() as i64),
            V::text(quote.as_deref().unwrap_or_default()),
        ],
    }
}
fn tasks(db: &Database) -> Res<Data> {
    let cols = plain(&[
        ("tipo", "Tipo", 18.0),
        ("tarea", "Tarea", 44.0),
        ("fecha", "Fecha", 12.0),
        ("hecha", "Completada", 12.0),
        ("de", "Contacto o proyecto", 34.0),
        ("empresa", "Empresa o cliente", 28.0),
        ("responsable", "Responsable", 24.0),
    ]);
    let mut recs = follow_ups(&all(db)?);
    let s = dashboard::read(db)?;
    recs.extend(project_tasks(&s, &kanban::pool(db)?));
    recs.sort_by(|a, b| a.date.cmp(&b.date));
    Ok(Data { cols, recs })
}
/// Seguimientos anotados en las fichas.
fn follow_ups(cs: &[Contact]) -> Vec<Rec> {
    let mut recs = vec![];
    for ct in cs
        .iter()
        .filter(|c| team::on(M::Seguimientos, A::Exportar, c))
    {
        for (i, t) in ct.tasks.iter().enumerate() {
            recs.push(Rec {
                id: format!("c{}-{i}", ct.id),
                label: format!("{} · {}", t.text, ct.name),
                date: t.date.clone(),
                cells: vec![
                    V::text(if t.cancelled {
                        "Cancelada"
                    } else {
                        "Seguimiento"
                    }),
                    V::text(&t.text),
                    date(&t.date),
                    V::Bool(t.done),
                    V::text(&ct.name),
                    V::text(&ct.company),
                    who(&ct.assigned),
                ],
            })
        }
    }
    recs
}
/// Tareas de los proyectos, con la fecha en que vence el proyecto.
fn project_tasks(s: &dashboard::Settings, pool: &[Contact]) -> Vec<Rec> {
    let mut recs = vec![];
    for (p, customer, _) in kanban::exportable(s, pool) {
        for (i, (text, done)) in p.tasks.iter().enumerate() {
            recs.push(Rec {
                id: format!("{}-{i}", p.key),
                label: format!("{text} · {}", p.title),
                date: p.due.clone(),
                cells: vec![
                    V::text("Tarea de proyecto"),
                    V::text(text),
                    date(&p.due),
                    V::Bool(*done),
                    V::text(&p.title),
                    V::text(&customer),
                    who(&p.assigned),
                ],
            })
        }
    }
    recs
}
