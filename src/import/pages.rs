//! Lo que comparten las pantallas de importar y exportar: los accesos desde otros módulos, la
//! descarga de un archivo y la limpieza de memoria tras cada petición.
use super::*;

/// Accesos contextuales a la importación y la exportación desde la cabecera de un módulo.
/// Cada uno se ofrece a quien puede importar (`kind_may`) o exportar (`export::may`) esos datos.
pub fn links(import: &str, export: &str) -> String {
    let mut s = String::new();
    let allowed = |href: &str| ui::allowed(href.split('?').next().unwrap_or(href));
    if !import.is_empty()
        && allowed("/crm/datos/importar")
        && fields::Kind::parse(import).is_some_and(kind_may)
    {
        s += &format!(
            "<a class='btn io' href='/crm/datos/importar?tipo={import}'>{}Importar</a>",
            ui::icon("file-up")
        )
    }
    if !export.is_empty()
        && allowed("/crm/datos/exportar")
        && export::KINDS
            .iter()
            .any(|k| k.what.text() == export && export::may(k))
    {
        s += &format!(
            "<a class='btn io' href='/crm/datos/exportar?tipo={export}'>{}Exportar</a>",
            ui::icon("file-down")
        )
    }
    s
}
/// Respuesta de descarga con un nombre de archivo seguro.
pub fn download(name: &str, xlsx: bool, body: Vec<u8>) -> Response {
    let safe: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        .collect();
    (
        [
            (
                "content-type",
                if xlsx {
                    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet".to_owned()
                } else {
                    "text/csv; charset=utf-8".to_owned()
                },
            ),
            (
                "content-disposition",
                format!("attachment; filename=\"{safe}\""),
            ),
        ],
        body,
    )
        .into_response()
}
/// Tras cada petición de este módulo se devuelve al sistema la memoria que ya no se usa.
pub(super) async fn trim(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let res = next.run(req).await;
    relax();
    res
}
/// Lo mismo para el resto del CRM, pero solo tras las peticiones costosas: con muchos contactos
/// cada página los carga todos y el asignador retendría esa memoria sin necesidad.
pub async fn trim_slow(req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let started = std::time::Instant::now();
    let res = next.run(req).await;
    if started.elapsed() > std::time::Duration::from_millis(40) {
        relax()
    }
    res
}
