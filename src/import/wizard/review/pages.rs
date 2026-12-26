//! Páginas del paso 5: el progreso de la comprobación y la revisión. La lista de filas con sus
//! opciones y la página de cada fila van en los módulos.
use super::*;
use crate::import::wizard::pages::{after_change, check, frame, gone, option};
use web::esc;

mod list;
mod row;
use list::Listing;
pub use row::row_page;

pub async fn progress(Path(id): Path<String>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    with(&id, |d| {
        if !settle(d) {
            let next = if std::mem::take(&mut d.resume_confirm) && d.analysis.is_some() { "confirmar" } else { "revisar" };
            return Redirect::to(&format!("{BASE}/i/{}/{next}", d.id)).into_response();
        }
        let done = d.job.as_ref().map_or(0, |j| j.progress.load(Ordering::Relaxed));
        let total = d.meta.rows.max(1);
        let body = format!(
            "<article class=working aria-live=polite><h2>{}Comprobando los datos…</h2><progress max={total} value={done}></progress><p>{} de {} filas comprobadas. Puedes seguir trabajando en otra pestaña: esta página se actualiza sola.</p><a class=btn href='{BASE}/i/{}/progreso'>{}Actualizar ahora</a></article>",
            ui::icon("hourglass"),
            thousands(done.min(total)),
            thousands(total),
            d.id,
            ui::icon("refresh-cw"),
        );
        let html = frame(d, 5, "Revisa y corrige", "Estamos validando cada fila y buscando duplicados.", &body);
        ([("refresh", "1")], html).into_response()
    })
    .unwrap_or_else(gone)
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct View {
    f: Group,
    p: usize,
    volver: String,
}
fn safe_back(d: &Draft, wanted: &str) -> String {
    let base = format!("{BASE}/i/{}/revisar", d.id);
    if wanted.starts_with(&base) && !wanted.contains(['\r', '\n', '\'', '"', '<']) {
        wanted.to_owned()
    } else {
        base
    }
}
pub async fn review_page(Path(id): Path<String>, Query(v): Query<View>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    with(&id, |d| {
        let base = format!("{BASE}/i/{}", d.id);
        if settle(d) {
            return Redirect::to(&format!("{base}/progreso")).into_response();
        }
        if !d.mapped {
            return Redirect::to(&format!("{base}/columnas")).into_response();
        }
        let Some(a) = d.analysis.clone() else {
            return unchecked(d, &base);
        };
        let c = &a.counts;
        let page = Listing {
            d,
            c,
            base,
            filter: match v.f {
                Group::Unknown => Group::All,
                group => group,
            },
            page: v.p.max(1),
        };
        let body = page.body();
        let (one, many) = d.kind.noun();
        let sub = format!(
            "{} · se crearán {} y se actualizarán {}.",
            esc(&d.file),
            plural(c.records_new + c.clients_new, one, many),
            thousands(c.update)
        );
        frame(d, 5, "Revisa y corrige", &sub, &body).into_response()
    })
    .unwrap_or_else(gone)
}
/// El análisis no ha llegado a terminar.
fn unchecked(d: &mut Draft, base: &str) -> Response {
    let text = d
        .failure
        .clone()
        .unwrap_or_else(|| "No se han podido comprobar los datos.".into());
    let (next, back) = if kind_may(d.kind) {
        (
            " Vuelve al paso anterior e inténtalo de nuevo.",
            format!("<a class='btn primary' href='{base}/columnas'>Volver a las columnas</a>"),
        )
    } else {
        (" Puedes cancelar esta importación.", String::new())
    };
    let body = format!(
        "{}<div class=acts>{back}</div>",
        note("bad", &format!("<p>{}{next}</p>", esc(&text)))
    );
    frame(d, 5, "Revisa y corrige", "", &body).into_response()
}
pub async fn review_save(
    State(db): State<Db>,
    Path(id): Path<String>,
    Form(f): Form<Fields>,
) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    let Some(back) = with(&id, |d| {
        let back = safe_back(d, val(&f, "volver"));
        // Con una comprobación en marcha no se aplica el cambio: solo se vuelve a comprobar.
        if !settle(d) {
            choose(d, &f)
        }
        back
    }) else {
        return gone();
    };
    after_change(&db, &id, &back).await
}
