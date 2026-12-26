//! Las fotos de las personas: guardarlas y servirlas.
use super::*;

async fn store_photo(db: &Db, user: u64, mut form: axum::extract::Multipart) -> Response {
    let Some(g) = team::grant() else {
        return StatusCode::FORBIDDEN.into_response();
    };
    let mut bytes = None;
    while let Ok(Some(field)) = form.next_field().await {
        if field.name() == Some("foto") {
            match field.bytes().await {
                Ok(b) if !b.is_empty() => bytes = Some(b),
                _ => {}
            }
        }
    }
    let result = org::set_avatar(db, &g, user, bytes.as_deref());
    match &result {
        Ok(()) => flash(&g.login, "Foto actualizada.", vec![], false),
        Err(e) => flash(&g.login, &e.text(), vec![], true),
    }
    Redirect::to(&if user == g.id && !g.can(M::Usuarios, A::Ver) {
        "/crm/cuenta".to_owned()
    } else {
        format!("{BASE}/usuarios/{user}")
    })
    .into_response()
}
pub async fn photo(
    State(db): State<Db>,
    Path(id): Path<u64>,
    form: axum::extract::Multipart,
) -> Response {
    store_photo(&db, id, form).await
}
pub async fn my_photo(State(db): State<Db>, form: axum::extract::Multipart) -> Response {
    let id = team::grant().map_or(0, |g| g.id);
    store_photo(&db, id, form).await
}
pub async fn avatar(State(db): State<Db>, Path(id): Path<u64>) -> Response {
    match org::avatar(&db, id) {
        Some(bytes) => {
            let kind = if bytes.starts_with(&[0xff, 0xd8]) {
                "image/jpeg"
            } else if bytes.starts_with(b"\x89PNG") {
                "image/png"
            } else {
                "image/webp"
            };
            ([("content-type", kind)], bytes).into_response()
        }
        None => StatusCode::NOT_FOUND.into_response(),
    }
}
