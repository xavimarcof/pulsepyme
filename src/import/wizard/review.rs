//! Paso 5: revisar el resultado, corregir filas y decidir qué hacer con los duplicados. Aquí, lo que
//! cambia en el borrador con cada decisión.
use super::*;

mod pages;
pub use pages::{progress, review_page, review_save, row_page};

choices! {
    /// Lo que se puede hacer desde la revisión con una fila o con todas.
    enum ReviewOp {
        /// Guardar los valores corregidos de una fila.
        Correct = "corregir",
        Exclude = "excluir",
        Include = "incluir",
        /// Elegir qué se hace con una fila que coincide con un registro.
        Decide = "decidir",
        ExcludeFailed = "excluir_errores",
        /// Qué se hace con todas las que solo se parecen a un registro, sin tocar las demás opciones.
        Similar = "parecidas",
        Dates = "fechas",
        Numbers = "numeros",
        /// Criterios de duplicados y de tolerancia.
        Options = "opciones",
    }
}
/// Campos que se pueden actualizar: los del registro que la persona ve y, el responsable, si puede asignar.
fn updatable(kind: Kind) -> Vec<(&'static str, &'static str)> {
    let all: &[_] = match kind {
        Kind::Clients => &records::CONTACT,
        Kind::Products => &records::PRODUCT,
        Kind::Deals => &records::DEAL,
        Kind::Invoices => &records::INVOICE,
        Kind::Projects => &[],
    };
    all.iter()
        .filter(|(key, _)| records::visible(kind, key))
        .filter(|(key, _)| !matches!(*key, "assigned" | "owner") || import::assigns(kind))
        .copied()
        .collect()
}
/// Aplica al borrador lo que se ha pulsado en la revisión.
fn choose(d: &mut Draft, f: &Fields) {
    let n: u32 = val(f, "n").parse().unwrap_or(0);
    match ReviewOp::parse(val(f, "op")) {
        ReviewOp::Correct if n > 0 => correct(d, f, n),
        ReviewOp::Exclude if n > 0 => {
            d.excluded.insert(n);
        }
        ReviewOp::Include if n > 0 => {
            d.excluded.remove(&n);
        }
        ReviewOp::Decide if n > 0 => {
            match Action::parse(val(f, "act")) {
                Some(a) => d.decisions.insert(n, a),
                None => d.decisions.remove(&n),
            };
        }
        ReviewOp::ExcludeFailed => exclude_errors(d),
        ReviewOp::Similar => d.policy.weak = weak(val(f, "act")),
        ReviewOp::Dates => {
            d.dates = match Dates::parse(val(f, "valor")) {
                Dates::MonthFirst => Dates::MonthFirst,
                Dates::DayFirst | Dates::Auto => Dates::DayFirst,
            }
        }
        ReviewOp::Numbers => {
            d.numbers = match Numbers::parse(val(f, "valor")) {
                Numbers::English => Numbers::English,
                Numbers::Spanish | Numbers::Auto => Numbers::Spanish,
            }
        }
        // Las decisiones tomadas fila a fila se conservan: son más concretas que el criterio general.
        ReviewOp::Options => d.policy = policy(d.kind, f),
        _ => {}
    }
}
/// Guarda los valores corregidos de una fila, que deja de estar excluida.
fn correct(d: &mut Draft, f: &Fields, n: u32) {
    for (k, v) in f {
        let Some(key) = k.strip_prefix("f_") else {
            continue;
        };
        if fields::field(d.kind, key).is_none()
            || *v == val(f, &format!("o_{key}"))
            || d.fixes.len() >= 20_000
        {
            continue;
        }
        let value: String = v.chars().take(MAX_CELL).collect();
        d.fixes.insert((n, key.to_owned()), value);
    }
    d.excluded.remove(&n);
}
fn exclude_errors(d: &mut Draft) {
    let path = d.dir.join(format!("revision-{}.jsonl", d.ready));
    let mut skip = 0;
    while let Ok((rows, _)) = analysis::page(&path, Group::Failed, skip, 2000) {
        if rows.is_empty() {
            break;
        }
        skip += rows.len();
        d.excluded.extend(rows.iter().map(|r| r.n));
    }
}
/// Lo que se hace con una fila que solo se parece a un registro. Con lo que no se reconoce, decidirlo una a una.
fn weak(asked: &str) -> Action {
    Action::parse(asked)
        .filter(|a| matches!(a, Action::Review | Action::Skip | Action::Create))
        .unwrap_or(Action::Review)
}
/// Criterios elegidos en las opciones. Lo que no se reconoce vuelve al valor prudente.
fn policy(kind: Kind, f: &Fields) -> Policy {
    let fields = updatable(kind);
    let allowed = |key: &str| fields.iter().any(|u| u.0 == key);
    Policy {
        dup: Action::parse(val(f, "dup"))
            .filter(|a| *a != Action::Create)
            .unwrap_or(Action::Skip),
        weak: weak(val(f, "weak")),
        own_ids: on(f, "own_ids"),
        update: f
            .iter()
            .filter(|p| p.0 == "u" && allowed(&p.1))
            .map(|p| p.1.clone())
            .collect(),
        clear: on(f, "clear"),
        lenient: on(f, "lenient"),
        create_clients: on(f, "create_clients"),
        move_stage: kind != Kind::Deals || on(f, "move_stage"),
        default_rate: val(f, "rate")
            .parse()
            .ok()
            .filter(|r| [0, 4, 10, 21].contains(r))
            .unwrap_or(21),
    }
}
