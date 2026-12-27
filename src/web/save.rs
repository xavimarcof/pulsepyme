//! El formulario de cualquier cambio en una ficha o en el catálogo, y adónde se vuelve después.
use super::*;

pub async fn save(State(db): State<Db>, Form(a): Form<Action>) -> Response {
    let op = a.op;
    let idx = a.index;
    let board = op == Op::Stage && a.status == "board";
    match change(&db, a) {
        Ok(_) if board => Redirect::to("/crm/tablero").into_response(),
        Ok(_) if matches!(op, Op::Product | Op::Activate) => {
            Redirect::to("/crm/catalogo").into_response()
        }
        Ok(id)
            if matches!(
                op,
                Op::Line | Op::Unline | Op::Terms | Op::Contract | Op::Sign
            ) =>
        {
            Redirect::to(&format!("/crm/p/{id}/{idx}")).into_response()
        }
        Ok(id) if op == Op::Quote => {
            let path = find(&db, id)
                .ok()
                .and_then(|c| c.quotes.len().checked_sub(1))
                .map(|idx| format!("/crm/p/{id}/{idx}"))
                .unwrap_or_else(|| format!("/crm/f/{id}"));
            Redirect::to(&path).into_response()
        }
        // Marcado desde el propio presupuesto: se sigue en él, que es donde está su PDF.
        Ok(id)
            if op == Op::QuoteStatus
                && ui::current().from.split(['?', '#']).next()
                    == Some(&format!("/crm/p/{id}/{idx}")) =>
        {
            Redirect::to(&format!("/crm/p/{id}/{idx}")).into_response()
        }
        // Desde la agenda se sigue en ella, con lo que se estuviera buscando: queda el resto del día.
        Ok(_)
            if matches!(op, Op::Done | Op::Reschedule | Op::Cancel)
                && ui::current().from.split(['?', '#']).next() == Some("/crm/agenda") =>
        {
            Redirect::to(&ui::current().from).into_response()
        }
        // Apuntado desde la agenda: se ve en ella.
        Ok(_)
            if op == Op::Task
                && ui::current().from.split(['?', '#']).next() == Some("/crm/agenda/nueva") =>
        {
            Redirect::to("/crm/agenda").into_response()
        }
        Ok(id) => Redirect::to(&format!("/crm/f/{id}")).into_response(),
        Err(e) => wrong(field(&e), &e).into_response(),
    }
}
/// El campo del que habla una negativa que no se deduce del propio formulario.
fn field(why: &str) -> &'static str {
    [
        ("ese correo", "email"),
        ("Este correo", "email"),
        ("validez", "expires"),
        ("hora", "hora"),
        ("ubicación", "lugar"),
        ("El texto es demasiado largo", "text"),
    ]
    .iter()
    .find(|(said, _)| why.contains(said))
    .map_or("", |(_, field)| field)
}
