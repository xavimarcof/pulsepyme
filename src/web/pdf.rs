//! El PDF de un presupuesto: su descarga y, antes de mandarlo por correo, cómo lo va a recibir el cliente.
use super::*;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct View {
    /// «1»: verlo en el navegador como le llegará al cliente, sin bajarlo.
    ver: String,
}
pub async fn pdf(
    State(db): State<Db>,
    Path((id, idx)): Path<(u64, usize)>,
    Query(v): Query<View>,
) -> Result<Response, StatusCode> {
    let c = find_on(&db, id, perms::M::Presupuestos, perms::A::Descargar)?;
    let q = c.quotes.get(idx).ok_or(StatusCode::NOT_FOUND)?;
    let view = v.ver == "1";
    // Un borrador sin la palabra «Borrador» solo lo ve quien puede darlo por enviado.
    if view && !team::on(perms::M::Presupuestos, perms::A::Aprobar, &c) {
        return Err(StatusCode::NOT_FOUND);
    }
    let bytes = if view {
        crate::pdf::offer(&c, q)
    } else {
        crate::pdf::document(&c, q, false)
    };
    let bytes = bytes.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let how = if view { "inline" } else { "attachment" };
    Ok((
        [
            ("content-type", "application/pdf".to_string()),
            (
                "content-disposition",
                format!("{how}; filename={}.pdf", q.number),
            ),
        ],
        bytes,
    )
        .into_response())
}
