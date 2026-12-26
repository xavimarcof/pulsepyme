//! El apartado del PDF en la ficha fiscal, su envío y su descarga.
use super::*;

const BAD: StatusCode = StatusCode::BAD_REQUEST;
pub(crate) fn card(s: &Settings, c: &Contact, key: &str, paper: Paper, rev: &str) -> String {
    let Some(r) = reference(s, key, paper) else {
        return String::new();
    };
    let id = paper.slot(key);
    let path = format!("/crm/facturas/{}/pdf/{paper}", esc(key));
    let title = format!("<article><h2>PDF de {paper} · {}</h2>", esc(r));
    if s.originals.contains_key(&id) {
        return format!(
            "{title}<p>Archivo privado aportado por el propietario.</p>{}</article>",
            if may_download(paper, c) {
                format!("<a class=link href='{path}'>Descargar PDF ↓</a>")
            } else {
                String::new()
            }
        );
    }
    if !may_attach(c) {
        return String::new();
    }
    format!(
        "{title}<p>Adjunta el PDF definitivo descargado tras la firma. Máximo 5 MB. Se conservará sin sobrescritura.</p><form method=post action='{path}' enctype='multipart/form-data'><input type=hidden name=rev value='{rev}'><label class=wide>Documento emitido<input type=file name=file accept='application/pdf' required></label><label class=wide><input type=checkbox name=verified value=yes required> He comprobado el QR, la referencia y el importe del PDF.</label><button>Archivar PDF</button></form></article>"
    )
}
pub async fn upload(
    State(db): State<Db>,
    Path((key, paper)): Path<(String, Paper)>,
    mut form: axum::extract::Multipart,
) -> Result<Redirect, StatusCode> {
    if !team::can(perms::M::Facturacion, perms::A::Editar) {
        return Err(StatusCode::FORBIDDEN);
    }
    if team::preview() || team::agent() {
        return Err(StatusCode::FORBIDDEN);
    }
    if !work::reaches(&db, &key, perms::M::Facturacion, perms::A::Editar)
        || !work::reaches(&db, &key, perms::M::Facturacion, perms::A::Ver)
    {
        return Err(StatusCode::NOT_FOUND);
    }
    let (mut rev, mut file, mut verified) = (None, None, false);
    while let Some(field) = form.next_field().await.map_err(|_| BAD)? {
        match field.name() {
            Some("rev") => rev = Some(field.text().await.map_err(|_| BAD)?),
            Some("verified") => verified = field.text().await.map_err(|_| BAD)? == "yes",
            Some("file") if file.is_none() => file = Some(field.bytes().await.map_err(|_| BAD)?),
            _ => return Err(BAD),
        }
    }
    let bytes = file.ok_or(BAD)?;
    if !verified || !admits(&bytes) {
        return Err(BAD);
    }
    attach(&db, &key, paper, rev, &bytes)?;
    Ok(Redirect::to(&format!("/crm/facturas/{key}")))
}
pub async fn download(
    State(db): State<Db>,
    Path((key, kind)): Path<(String, String)>,
) -> Result<Response, StatusCode> {
    use perms::{A, M};
    // El permiso se decide con el texto pedido: también lo exigen los otros nombres del abono.
    let m = if matches!(kind.as_str(), "abono" | "credit" | "rectificativa") {
        M::Rectificativas
    } else {
        M::Facturacion
    };
    if !team::can(m, A::Descargar) || team::preview() {
        return Err(StatusCode::FORBIDDEN);
    }
    if !work::reaches(&db, &key, M::Facturacion, A::Ver)
        || !work::reaches(&db, &key, M::Facturacion, A::Descargar)
    {
        return Err(StatusCode::NOT_FOUND);
    }
    let paper = Paper::parse(&kind);
    let bytes = stored(&db, &key, paper)?;
    org::record(
        &db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(org::Action::InvoiceFile, key.clone()).change("", paper.text()),
    );
    Ok((
        [
            ("content-type", "application/pdf".to_string()),
            (
                "content-disposition",
                format!("attachment; filename={paper}-{key}.pdf"),
            ),
        ],
        bytes,
    )
        .into_response())
}
