//! Lo que se contesta mientras no se puede guardar.
use super::*;
use axum::{extract::Request, middleware::Next};

/// Delante de todo: si no se puede guardar, se dice, y a quien avisa desde fuera se le pide que insista.
pub(crate) async fn gate(req: Request, next: Next) -> Response {
    let path = req.uri().path();
    let asset = path.starts_with("/crm/app/") || path == "/crm/font";
    // Entrar y salir no ocupan sitio.
    let light = matches!(path, "/crm/acceso" | "/crm/salir");
    let writing = req.method() != "GET" && req.method() != "HEAD";
    let broken = broken();
    if asset || !(broken || writing && !light && tight()) {
        return next.run(req).await;
    }
    let text = if broken {
        "<h1>El CRM no puede leer ni guardar</h1><p>El disco del servidor está lleno o ha fallado. Lo que ya estaba guardado sigue ahí.</p><p>Quien lo administra tiene que hacer sitio. En cuanto lo haya, el CRM vuelve solo en unos segundos.</p><p><a class='btn primary' href='/crm'>Probar otra vez</a></p>"
    } else {
        "<h1>No se ha guardado</h1><p>No queda sitio en el disco del servidor. Todo lo anterior está a salvo y se puede consultar, pero no se puede guardar nada nuevo hasta que quien lo administra haga sitio.</p><p>Si estabas escribiendo algo, vuelve atrás: suele seguir ahí.</p><p><a class='btn primary' href='/crm'>Ir al inicio</a></p>"
    };
    let page = Html(ui::plain("Sin sitio en el disco", "Aviso", text));
    let mut r = (StatusCode::SERVICE_UNAVAILABLE, page).into_response();
    let h = r.headers_mut();
    h.insert("retry-after", HeaderValue::from_static("60"));
    h.insert("cache-control", HeaderValue::from_static("no-store"));
    r
}
