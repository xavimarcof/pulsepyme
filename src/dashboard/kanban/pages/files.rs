//! Envío y descarga de los archivos adjuntos de un proyecto.
use super::{ops::valid, *};
use kanban::files::stored;

pub async fn upload(
    State(db): State<Db>,
    Path((key, rev)): Path<(String, usize)>,
    mut form: axum::extract::Multipart,
) -> Answer<Redirect> {
    let field = form.next_field().await.map_err(|_| BAD)?.ok_or(BAD)?;
    let name = field.file_name().ok_or(BAD)?.to_string();
    if !valid(&name, 120) || name.contains(['/', '\\']) {
        return Err(BAD);
    }
    let bytes = field.bytes().await.map_err(|_| BAD)?;
    add_file(&db, &key, Some(rev), name, &bytes, "Archivo añadido")?;
    Ok(Redirect::to(&format!("{BASE}?open={key}")))
}
pub async fn download(
    State(db): State<Db>,
    Path((key, id)): Path<(String, String)>,
) -> Answer<Response> {
    let (name, bytes) = stored(&db, &key, &id)?;
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || ".-_ ".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    Ok((
        [
            (
                "content-disposition",
                format!("attachment; filename=\"{name}\""),
            ),
            ("content-type", "application/octet-stream".to_owned()),
        ],
        bytes,
    )
        .into_response())
}
