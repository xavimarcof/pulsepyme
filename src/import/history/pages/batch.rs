//! Ficha de una importación del historial y descarga de su informe.
use super::*;
use crate::import::records::{BatchState, Entry};
use crate::import::sheets;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Flag {
    nuevo: String,
    hecho: String,
}
/// Dónde se ve en el CRM un registro importado.
fn link(t: Entry, id: &str, batch: u64) -> String {
    match t {
        Entry::Contact | Entry::Deal => format!("/crm/f/{id}"),
        Entry::Product => "/crm/catalogo".into(),
        Entry::Project => format!("/crm/proyectos?open={id}"),
        Entry::Invoice | Entry::Other(_) => format!("/crm/historico?lote={batch}"),
    }
}
/// Paso 7 y ficha de una importación del historial.
pub async fn batch(State(db): State<Db>, Path(id): Path<u64>, Query(q): Query<Flag>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Ver) {
        return wizard::forbidden();
    }
    let Some((b, j)) = load(&db, id) else {
        return missing();
    };
    let fresh = !q.nuevo.is_empty();
    let undone = b.state != BatchState::Done;
    let mut s = heading(&b);
    if fresh {
        s += &wizard::steps(7, &[]);
        s += &note(
            "ok",
            &format!(
                "<p><b>Importación completada.</b> {} y {}.</p>",
                plural(b.created, "registro creado", "registros creados"),
                plural(b.updated, "registro actualizado", "registros actualizados")
            ),
        );
    }
    if !q.hecho.is_empty() {
        s += &note(
            "ok",
            "<p><b>Importación deshecha.</b> Abajo tienes el detalle de lo que se ha retirado y de lo que se ha conservado.</p>",
        );
    }
    s += &figures(&b);
    s += &actions(&b, &j);
    if undone {
        s += &undone_note(&b)
    }
    s += &block(
        if undone {
            "Registros que siguen en el CRM"
        } else {
            "Registros creados"
        },
        fresh || j.made.len() <= 12,
        &j.made,
        |m| {
            let what = format!("{} · fila {}", m.t.name(), m.row);
            record(&link(m.t, &m.id, id), &m.label, &what)
        },
    );
    s += &block(
        if undone {
            "Cambios que se conservan"
        } else {
            "Registros actualizados"
        },
        false,
        &j.changed,
        |c| {
            let what = format!("{} · fila {} · {}", c.t.name(), c.row, diff(c));
            record(&link(c.t, &c.id, id), &c.label, &what)
        },
    );
    s += &block("Filas importadas sin algún dato", fresh, &j.lost, |l| {
        format!(
            "<div class=row><div><b>Fila {} · {}</b><small>{}</small></div></div>",
            l.row,
            esc(&l.label),
            esc(&l.notes.join(" · "))
        )
    });
    s += &block("Conservado al deshacer", true, &j.kept, |l| {
        format!(
            "<div class=row><div><b>{}</b><small>{} · {}</small></div></div>",
            esc(&l.label),
            esc(&l.status),
            esc(&l.notes.join(" "))
        )
    });
    s += &block("Filas que no se importaron", false, &j.rows, |l| {
        format!(
            "<div class=row><div><b>Fila {} · {}</b><small>{}{}</small></div></div>",
            l.row,
            esc(&l.label),
            esc(&l.status),
            if l.notes.is_empty() {
                String::new()
            } else {
                format!(" · {}", esc(&l.notes.join(" ")))
            }
        )
    });
    Html(page(&s)).into_response()
}
fn heading(b: &Batch) -> String {
    let id = b.id;
    format!(
        "{}{}",
        ui::back(&format!("{BASE}/historial"), "Historial de importaciones"),
        ui::header(
            &format!("Importar · {}", kind_of(b).label()),
            &format!("Importación n.º {id} {}", b.state.badge()),
            &format!("{} · {} · {}", esc(&b.file), ui::moment(&b.at), esc(&b.by)),
            &format!(
                "<a class=btn href='{BASE}/lote/{id}/informe.xlsx'>{}Informe Excel</a><a class=btn href='{BASE}/lote/{id}/informe.csv'>{}Informe CSV</a>",
                ui::icon("download"),
                ui::icon("download")
            ),
        ),
    )
}
fn figures(b: &Batch) -> String {
    let seconds = if b.ms < 1000 {
        "Menos de 1 s".to_string()
    } else {
        format!("{:.1} s", b.ms as f64 / 1000.0).replace('.', ",")
    };
    format!(
        "<div class=stats><div>Filas procesadas<strong>{}</strong></div><div>Creados<strong>{}</strong></div><div>Actualizados<strong>{}</strong></div><div>Duplicados omitidos<strong>{}</strong></div><div{}>Con errores<strong>{}</strong></div><div>Por decidir o excluidas<strong>{}</strong></div><div>Tiempo<strong>{seconds}</strong></div></div>",
        thousands(b.rows),
        thousands(b.created),
        thousands(b.updated),
        thousands(b.duplicates),
        if b.errors > 0 { " class=alert" } else { "" },
        thousands(b.errors),
        thousands(b.ignored),
    )
}
/// Ver lo importado, deshacerlo si queda algo que deshacer, o importar otro archivo.
fn actions(b: &Batch, j: &Journal) -> String {
    let (id, kind) = (b.id, kind_of(b));
    let home = if kind == Kind::Invoices {
        format!("/crm/historico?lote={id}")
    } else {
        kind.home().to_owned()
    };
    let left = !j.made.is_empty() || !j.changed.is_empty();
    let undo = if undoes(kind) && b.state != BatchState::Undone && left {
        format!(
            "<a class='btn danger' href='{BASE}/lote/{id}/deshacer'>{}Deshacer esta importación</a>",
            ui::icon("undo-2")
        )
    } else {
        String::new()
    };
    format!(
        "<div class='acts wrap'><a class='btn primary' href='{home}'>Ver {} {}</a>{undo}<a class=btn href='{BASE}/importar'>Importar otro archivo</a></div>",
        kind.noun().1,
        ui::icon("arrow-right")
    )
}
fn undone_note(b: &Batch) -> String {
    note(
        "info",
        &format!(
            "<p>Deshecha el {} por {}.{}</p>",
            ui::moment(&b.undone_at),
            esc(&b.undone_by),
            if b.state == BatchState::PartlyUndone {
                " Algunos registros se conservaron. Más abajo tienes el motivo de cada uno."
            } else {
                ""
            }
        ),
    )
}
/// Registros que se enseñan de cada grupo. El informe los lleva todos.
const SHOW: usize = 100;
/// Grupo desplegable de registros o filas. No sale si está vacío.
fn block<T>(title: &str, open: bool, list: &[T], row: impl Fn(&T) -> String) -> String {
    if list.is_empty() {
        return String::new();
    }
    let rows: String = list.iter().take(SHOW).map(row).collect();
    let more = if list.len() > SHOW {
        format!(
            "<p class=fine>Se muestran los primeros {SHOW} de {}. El informe descargable los incluye todos.</p>",
            thousands(list.len())
        )
    } else {
        String::new()
    };
    format!(
        "<article><details{}><summary>{title} · {}</summary>{rows}{more}</details></article>",
        if open { " open" } else { "" },
        thousands(list.len())
    )
}
/// Línea con el enlace a un registro. `what` ya es HTML.
fn record(href: &str, label: &str, what: &str) -> String {
    format!(
        "<a class=row href='{href}'><div><b>{}</b><small>{what}</small></div>{}</a>",
        esc(label),
        ui::icon("chevron-right")
    )
}
/// Los cambios de un registro en una línea.
fn diff(c: &Changed) -> String {
    let shown = |v: &str| {
        if v.is_empty() {
            "vacío".to_owned()
        } else {
            esc(v)
        }
    };
    changes(c, |before, after| {
        format!("{} → {}", shown(before), shown(after))
    })
    .join(" · ")
}
pub async fn report_file(State(db): State<Db>, Path((id, file)): Path<(u64, String)>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Ver) {
        return wizard::forbidden();
    }
    let Some((b, j)) = load(&db, id) else {
        return missing();
    };
    let t = report(&b, &j);
    match file.as_str() {
        "informe.csv" => crate::import::pages::download(
            &format!("importacion-{id}-informe.csv"),
            false,
            sheets::csv(&t),
        ),
        "informe.xlsx" => match sheets::xlsx(&t) {
            Ok(body) => crate::import::pages::download(
                &format!("importacion-{id}-informe.xlsx"),
                true,
                body,
            ),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}
