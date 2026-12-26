//! Página de confirmación del paso 6 y adónde lleva cada resultado.
use super::*;
use crate::import::wizard::pages::{frame, gone};
use web::esc;

pub async fn confirm_page(State(db): State<Db>, Path(id): Path<String>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    with(&id, |d| {
        let base = format!("{BASE}/i/{}", d.id);
        if settle(d) {
            return Redirect::to(&format!("{base}/progreso")).into_response();
        }
        let Some(a) = d.analysis.clone().filter(|a| a.counts.importable()) else {
            return Redirect::to(&format!("{base}/revisar")).into_response();
        };
        let c = &a.counts;
        let again = repeated(&db, d.kind, &d.digest);
        let repeat = if again.is_some() {
            "<label class=wide><input type=checkbox name=repetir value=1 required>Sé que este archivo ya se importó y quiero importarlo de nuevo.</label>"
        } else {
            ""
        };
        let undo = if import::history::undoes(d.kind) {
            " Después podrás deshacerla desde el historial."
        } else {
            ""
        };
        let body = format!(
            "{}<div class=grid><article><h2>Resumen definitivo</h2>{}</article><article><h2>Antes de importar</h2><dl class=kv><dt>Archivo<dd>{}<dt>Tipo de datos<dd>{}<dt>Filas con datos<dd>{}<dt>Fechas<dd>{}<dt>Números<dd>{}</dl><p class=fine>La importación se guarda completa o no se guarda: no quedan datos a medias.{undo}</p></article></div><article><form method=post action='{base}/confirmar'><label class=wide><input type=checkbox name=confirmo value=1 required>Confirmo que quiero importar {} en el CRM.</label>{repeat}<div class=acts><button class=primary>{}Importar ahora</button><a class=btn href='{base}/revisar'>Volver a revisar</a></div></form></article>",
            cautions(d, c, again.as_ref(), &base),
            totals(c, d.kind),
            esc(&d.file),
            d.kind.label(),
            thousands(c.rows),
            match d.used.1 {
                Dates::MonthFirst => "mes/día/año",
                _ => "día/mes/año",
            },
            match d.used.0 {
                Numbers::English => "1,234.56",
                _ => "1.234,56",
            },
            plural(
                c.records_new + c.clients_new + c.update,
                &format!("{} o cambio", d.kind.noun().0),
                "registros y cambios"
            ),
            ui::icon("check"),
        );
        frame(
            d,
            6,
            "Confirma la importación",
            "Revisa el resumen. Hasta que no pulses «Importar ahora» no cambia nada en el CRM.",
            &body,
        )
        .into_response()
    })
    .unwrap_or_else(gone)
}
/// Qué va a pasar con las filas del archivo, en cifras.
fn totals(c: &Counts, kind: Kind) -> String {
    let mut rows = String::new();
    let mut line = |label: &str, value: usize, tone: &str| {
        rows += &format!(
            "<div class=row><span>{label}</span><b{tone}>{}</b></div>",
            thousands(value)
        )
    };
    let warn = |n: usize| if n > 0 { " class=warn" } else { "" };
    line(
        &format!("Se crearán · {}", kind.noun().1),
        c.records_new,
        "",
    );
    if c.clients_new > 0 {
        line(
            "Se crearán · fichas de cliente que faltaban",
            c.clients_new,
            "",
        )
    }
    line("Se actualizarán", c.update, "");
    line("Duplicados que se omiten", c.dup, "");
    line("Con errores · no se importan", c.errors, warn(c.errors));
    line("Por decidir · no se importan", c.review, warn(c.review));
    line("Excluidas · no se importan", c.excluded + c.ignored, "");
    if c.staged > 0 {
        line(
            "Contactos que cambian de fase por sus oportunidades",
            c.staged,
            "",
        )
    }
    rows
}
/// Lo que conviene saber antes de confirmar.
fn cautions(d: &Draft, c: &Counts, again: Option<&Batch>, base: &str) -> String {
    let mut notes = String::new();
    if c.errors + c.review > 0 {
        notes += &note(
            "warn",
            &format!(
                "<p>{} con su motivo en el informe de la importación. Si prefieres resolverlas antes, <a href='{base}/revisar'>vuelve a la revisión</a>.</p>",
                plural(
                    c.errors + c.review,
                    "fila con errores o por decidir no se importará. Quedará anotada",
                    "filas con errores o por decidir no se importarán. Quedarán anotadas"
                )
            ),
        )
    }
    if d.kind == Kind::Invoices {
        notes += &note(
            "info",
            "<p>Estas facturas se guardarán como <b>documentos externos importados</b>, solo de consulta. No se emite ninguna factura fiscal, no cambia tu numeración y no se envía nada a Hacienda ni a VERI*FACTU.</p>",
        )
    }
    if d.policy.clear && c.update > 0 {
        notes += &note(
            "warn",
            &format!(
                "<p>Has elegido <b>vaciar</b> en el CRM los campos seleccionados que lleguen vacíos en el archivo.{}</p>",
                if import::history::undoes(d.kind) {
                    " Podrás deshacerlo desde el historial."
                } else {
                    ""
                }
            ),
        )
    }
    if let Some(b) = again {
        let mut lot = format!("importación n.º {}", b.id);
        if import::history::opens(b) {
            lot = format!("<a href='{BASE}/lote/{}'>{lot}</a>", b.id)
        }
        notes += &note(
            "warn",
            &format!(
                "<p>Este mismo archivo ya se importó el {} ({lot}). Los registros que ya existen se detectan como duplicados, pero comprueba que no lo estás subiendo dos veces por error.</p>",
                ui::moment(&b.at)
            ),
        )
    }
    notes
}
pub async fn confirm(
    State(db): State<Db>,
    Path(id): Path<String>,
    Form(f): Form<Fields>,
) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    let here = format!("{BASE}/i/{id}/confirmar");
    let go = |to: &str| Redirect::to(to).into_response();
    let Some(step) = with(&id, |d| save(&db, d, &f)) else {
        // Reenvío del formulario tras una importación ya completada: se enseña el resultado.
        return go(&format!("{BASE}/historial"));
    };
    match step {
        Step::Busy => go(&format!("{BASE}/i/{id}/progreso")),
        Step::Review => go(&format!("{BASE}/i/{id}/revisar")),
        Step::Unconfirmed => go(&here),
        Step::Done(batch) => {
            discard(&id);
            go(&format!("{BASE}/lote/{batch}?nuevo=1"))
        }
        Step::Stale => {
            if recheck(&db, &id).await {
                go(&here)
            } else {
                go(&format!("{BASE}/i/{id}/progreso"))
            }
        }
        Step::Failed(e) => {
            note_failure(&id, &e);
            go(&here)
        }
    }
}
