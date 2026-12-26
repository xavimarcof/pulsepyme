//! Descarga de la plantilla de un tipo de datos, en Excel o en CSV.
use super::*;
use crate::import::wizard;

pub async fn download(Path(file): Path<String>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return wizard::forbidden();
    }
    let Some((slug, ext)) = file.rsplit_once('.') else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let Some(kind) = Kind::parse(slug).filter(|k| import::kind_may(*k)) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let name = format!("plantilla-pulsepyme-{slug}.{ext}");
    match ext {
        "xlsx" => match xlsx(kind) {
            Ok(body) => crate::import::pages::download(&name, true, body),
            Err(_) => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        },
        "csv" => crate::import::pages::download(&name, false, csv(kind)),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}
