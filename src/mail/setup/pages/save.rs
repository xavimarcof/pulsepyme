//! Lo que se responde a un cambio en los ajustes del correo.
use super::*;

/// Lo que se responde, también cuando la operación no puede seguir.
type Answer = Result<Response, StatusCode>;

pub async fn save(State(db): State<Db>, Form(pairs): Form<Vec<(String, String)>>) -> Answer {
    match change(&db, &org::Fields(pairs)) {
        Ok(text) => back(text),
        Err(Halt::Again(text)) => back(&text),
        Err(Halt::Refused(why)) => Err(why.into()),
    }
}
/// Vuelve a la lista de cuentas con un aviso.
fn back(text: &str) -> Answer {
    let q: String = text
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    Ok(Redirect::to(&format!("/crm/ajustes/correo?aviso={q}")).into_response())
}
