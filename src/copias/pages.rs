//! Ajustes → Copias de seguridad.
use super::*;
use crate::{
    auth, estreno, people,
    store::Db,
    team, ui,
    web::{self, esc},
};
use axum::{
    Extension, Form,
    body::Body,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Redirect, Response},
};
use chrono::{Local, TimeZone};

const HERE: &str = "/crm/ajustes/copias";
/// Lo que se espera a que acabe antes de contestar que sigue en ello.
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(20);

fn when(at: i64) -> String {
    match Local.timestamp_opt(at, 0).single() {
        Some(t) if at > 0 => ui::moment(&t.to_rfc3339()),
        _ => "nunca".into(),
    }
}
fn weight(bytes: u64) -> String {
    match bytes {
        0..=999_999 => format!("{} kB", bytes.div_ceil(1000)),
        _ => format!("{:.1} MB", bytes as f64 / 1e6).replace('.', ","),
    }
}
/// Solo quien tiene la propiedad: en una copia está todo, también lo que otros no ven.
fn owner() -> Result<String, StatusCode> {
    if team::owner() && !team::preview() {
        Ok(team::login())
    } else {
        Err(StatusCode::FORBIDDEN)
    }
}
/// Cómo van: lo primero que se quiere saber.
fn summary(row: Option<Row>) -> String {
    let Some(row) = row else {
        return "<div class='note warn'><div><p><b>No se sabe cómo van las copias</b></p><p>El programa no contesta. Vuelve a entrar en un minuto; si sigue igual, mira qué dice <code>pulsepyme estado</code> en el servidor.</p></div></div>".into();
    };
    let next = format!("La próxima, {}.", when(row.next));
    match (row.fine, row.last) {
        (true, 0) => format!(
            "<div class=note><div><p><b>Todavía no se ha hecho ninguna</b></p><p>{next}</p></div></div>"
        ),
        (true, last) => format!(
            "<div class='note ok'><div><p><b>La última se hizo {}</b></p><p>Se ha restaurado aparte para comprobar que sirve. {next}</p></div></div>",
            when(last)
        ),
        (false, last) => format!(
            "<div class='note bad'><div><p><b>La última no ha salido bien</b></p><p>{}</p><p>La última buena, {}. {next}</p></div></div>",
            esc(&row.note),
            when(last)
        ),
    }
}
fn table(shelf: &Shelf) -> String {
    let mut s = String::from(
        "<div class=tblwrap tabindex=0 role=region aria-label='Copias'><table><thead><tr><th>Copia</th><th class=n>Tamaño</th><th></th></tr></thead><tbody>",
    );
    for c in &shelf.copies {
        s += &format!(
            "<tr><td>{}<small>{}</small></td><td class=n data-l='Tamaño'>{}</td><td><a class=link href='{HERE}/{}' download>Descargar</a></td></tr>",
            when(c.made),
            esc(&c.name),
            weight(c.size),
            esc(&c.name)
        )
    }
    s + "</tbody></table></div>"
}
/// Lo que se enseña en el apartado de la clave.
enum Side<'a> {
    /// El botón para verla y el cuadro para comprobar la que se apuntó. `asked`: hace falta un código;
    /// `wrong`: el que se ha escrito no vale.
    Shut {
        asked: bool,
        wrong: bool,
    },
    Shown(&'a str),
    /// Se ha comparado la que tiene apuntada con la buena.
    Checked {
        same: bool,
        asked: bool,
    },
}
/// Escribirla otra vez desde el papel: hoy una letra mal copiada se arregla, el día que se rompa el equipo no.
fn check(open: bool, said: &str) -> String {
    format!(
        "<details{}><summary>Comprobar la que he apuntado</summary>{said}<form method=post action='{HERE}#clave'><label class=wide>Escríbela tal como la tienes apuntada<input name=escrita required maxlength=80 autocomplete=off autocapitalize=characters spellcheck=false></label><button name=op value=comprobar>Comprobar</button></form></details>",
        if open { " open" } else { "" }
    )
}
fn lock(side: &Side) -> String {
    let view = |asked: bool, wrong: bool| {
        format!(
            "{}<form method=post action='{HERE}'>{}<button name=op value=clave>Ver la clave</button></form>",
            if wrong {
                "<p class=fine role=alert>No es correcto, o ese código ya se ha usado. Prueba con el siguiente.</p>"
            } else {
                ""
            },
            if asked {
                auth::proof("Código que enseña ahora tu aplicación", "")
            } else {
                String::new()
            }
        )
    };
    match *side {
        Side::Shown(key) => format!(
            "<p class=secret><code>{}</code></p><small>Al escribirla dan igual las mayúsculas y los guiones.</small><p><a class=btn href='{HERE}#clave'>Ya la he apuntado: comprobarla</a></p>",
            esc(key)
        ),
        Side::Shut { asked, wrong } => view(asked, wrong) + &check(false, ""),
        Side::Checked { same: true, .. } => {
            "<div class='note ok' role=status><div><p><b>Es correcta</b></p><p>La que tienes apuntada abre tus copias. Guárdala bien.</p></div></div>".into()
        }
        Side::Checked { asked, .. } => {
            view(asked, false)
                + &check(
                    true,
                    "<div class='note bad' role=alert><div><p><b>No es la misma</b></p><p>Repásala: son seis grupos de cinco letras y números. Si no das con el fallo, vuelve a verla y apúntala otra vez.</p></div></div>",
                )
        }
    }
}
fn paint(shelf: Res<Shelf>, side: Side) -> String {
    let mut s = ui::header(
        "Ajustes",
        "Copias de seguridad",
        "Cada noche se guardan tus clientes, facturas, correo, archivos y cuentas. Va cifrado.",
        &format!(
            "<form method=post action='{HERE}'><button class=primary name=op value=hacer>{}Hacer una ahora</button></form>",
            ui::icon("database")
        ),
    );
    s += &summary(state());
    s += "<div class=cols><article id=clave><h2>La clave que las abre</h2><p>Apúntala en un papel o en tu gestor de contraseñas, <b>fuera de este equipo</b>. Si un día se rompe, con ella y una copia lo recuperas todo en otro. Sin ella no hay manera, ni nosotros podemos ayudarte.</p>";
    s += &lock(&side);
    s += "</article><article><h2>Llévate una fuera</h2><p>Las copias están en el mismo equipo que tus datos: si se rompe, se van con él. Descarga una de vez en cuando y guárdala en otro sitio. Va cifrada, así que sirve cualquiera: un disco, tu nube, otro ordenador.</p><p>Si tu proveedor ya copia el servidor entero, esto lo tienes hecho.</p></article></div>";
    match shelf {
        Ok(shelf) if shelf.copies.is_empty() => {
            s += &ui::empty(
                "database",
                "Todavía no hay copias",
                "La primera se hace esta noche. También puedes hacer una ahora.",
                "",
            )
        }
        Ok(shelf) => {
            s += &format!(
                "<h2>Las que hay</h2>{}<p class=fine>Se guardan {} días, y las tres últimas siempre. Están en <code>{}</code>.</p>",
                table(&shelf),
                shelf.days,
                esc(&shelf.folder)
            );
            s += "<details><summary>Cómo se recupera una</summary><p>En el servidor, con el archivo de la copia:</p><pre>pulsepyme restaurar pulsepyme-AAAAMMDD-HHMMSS.tar.gz.age</pre><p>Lo que hubiera antes se aparta, no se borra. En este equipo no te pide la clave, porque la tiene guardada. En uno nuevo, instala PulsePyme, usa la misma orden y escríbela cuando te la pida.</p></details>"
        }
        Err(why) => {
            s += &format!(
                "<p class=fine role=alert>No se puede ver la lista: {}</p>",
                esc(&why)
            )
        }
    }
    web::settings_page(&s)
}
pub(crate) async fn page(
    Extension(access): Extension<std::sync::Arc<auth::Access>>,
    headers: HeaderMap,
) -> Result<Html<String>, StatusCode> {
    let who = owner()?;
    Ok(Html(paint(
        shelf().await,
        Side::Shut {
            asked: !access.recent(&who, &headers),
            wrong: false,
        },
    )))
}
#[derive(Deserialize)]
pub(crate) struct Ask {
    op: String,
    #[serde(default)]
    codigo: String,
    #[serde(default)]
    escrita: String,
}
pub(crate) async fn act(
    State(db): State<Db>,
    Extension(access): Extension<std::sync::Arc<auth::Access>>,
    headers: HeaderMap,
    Form(f): Form<Ask>,
) -> Result<Response, StatusCode> {
    let who = owner()?;
    match f.op.as_str() {
        "clave" => {
            if !access.elevated(&who, &headers, &f.codigo).await {
                let side = Side::Shut {
                    asked: true,
                    wrong: !f.codigo.is_empty(),
                };
                return Ok(Html(paint(shelf().await, side)).into_response());
            }
            let key = key().await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            estreno::keyed(&db);
            let mut r = Html(paint(shelf().await, Side::Shown(&key))).into_response();
            r.headers_mut().insert(
                "cache-control",
                axum::http::HeaderValue::from_static("no-store"),
            );
            Ok(r)
        }
        "comprobar" => {
            let key = key().await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
            let side = Side::Checked {
                same: same(&f.escrita, &key),
                asked: !access.recent(&who, &headers),
            };
            Ok(Html(paint(shelf().await, side)).into_response())
        }
        "hacer" => {
            let work = tokio::spawn(make());
            let (said, bad) = match tokio::time::timeout(PATIENCE, work).await {
                Ok(Ok(Ok(()))) => ("Copia hecha y comprobada.".to_owned(), false),
                Ok(Ok(Err(why))) => (format!("No se ha podido hacer: {why}"), true),
                Ok(Err(_)) => ("No se ha podido hacer.".to_owned(), true),
                Err(_) => ("Se está haciendo. Con mucho correo guardado puede tardar unos minutos: aparecerá aquí cuando esté comprobada.".to_owned(), false),
            };
            people::flash(&who, &said, vec![], bad);
            Ok(Redirect::to(HERE).into_response())
        }
        _ => Err(StatusCode::BAD_REQUEST),
    }
}
/// La copia, tal como está guardada: cifrada.
pub(crate) async fn download(Path(name): Path<String>) -> Result<Response, StatusCode> {
    owner()?;
    let shelf = shelf().await.map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let found = shelf.copies.iter().find(|c| named(&name) && c.name == name);
    let size = found.ok_or(StatusCode::NOT_FOUND)?.size;
    let wanted = name.clone();
    let stream = tokio::task::spawn_blocking(move || admin::copy(&wanted))
        .await
        .ok()
        .and_then(Result::ok)
        .and_then(|s| {
            s.set_nonblocking(true).ok()?;
            tokio::net::UnixStream::from_std(s).ok()
        })
        .ok_or(StatusCode::SERVICE_UNAVAILABLE)?;
    let head = [
        ("content-type", "application/octet-stream".to_owned()),
        ("content-length", size.to_string()),
        (
            "content-disposition",
            format!("attachment; filename=\"{name}\""),
        ),
        ("cache-control", "no-store".to_owned()),
    ];
    Ok((head, Body::new(Flow(stream, vec![0; 64 << 10]))).into_response())
}
/// Lo que va llegando del arranque, sin cargarlo entero en memoria.
struct Flow(tokio::net::UnixStream, Vec<u8>);
impl hyper::body::Body for Flow {
    type Data = hyper::body::Bytes;
    type Error = std::io::Error;
    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<hyper::body::Frame<Self::Data>, Self::Error>>> {
        use std::task::{Poll, ready};
        let me = self.get_mut();
        let mut buf = tokio::io::ReadBuf::new(&mut me.1);
        let read = tokio::io::AsyncRead::poll_read(std::pin::Pin::new(&mut me.0), cx, &mut buf);
        match ready!(read) {
            Ok(()) if buf.filled().is_empty() => Poll::Ready(None),
            Ok(()) => {
                let part = hyper::body::Bytes::copy_from_slice(buf.filled());
                Poll::Ready(Some(Ok(hyper::body::Frame::data(part))))
            }
            Err(e) => Poll::Ready(Some(Err(e))),
        }
    }
}
