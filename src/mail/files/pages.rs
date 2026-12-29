//! Entrega de adjuntos, imágenes incrustadas y mensajes originales, y los avisos cuando no se
//! entregan.
use super::*;
use web::esc;

fn blocked(title: &str, text: &str) -> Response {
    (
        StatusCode::FORBIDDEN,
        Html(ui::notice(title, text, "/crm/buzon", "Volver a la bandeja")),
    )
        .into_response()
}
pub fn disposition(kind: &str, name: &str) -> String {
    let safe = safe_name(name);
    let ascii: String = safe
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || ".-_ ".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let utf: String = safe
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b".-_".contains(&b) {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    format!("{kind}; filename=\"{ascii}\"; filename*=UTF-8''{utf}")
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct View {
    ver: String,
}
/// Descarga o vista previa de un adjunto.
pub async fn attachment(
    State(db): State<Db>,
    Path((id, i)): Path<(u64, usize)>,
    Query(q): Query<View>,
) -> Response {
    let me = me(&db);
    let (att, data) = match deliver(&db, &me, id, i).await {
        Ok(x) => x,
        Err(Withheld::Refused(why)) => return StatusCode::from(why).into_response(),
        Err(Withheld::Unavailable(e)) => return blocked("Adjunto no disponible", &e),
        Err(Withheld::Quarantined { risk, .. }) => {
            return blocked(
                "Adjunto en cuarentena",
                &format!(
                    "{} El CRM no lo entrega ni lo abre. Si confías en el remitente, descárgalo desde tu programa de correo.",
                    risk
                ),
            );
        }
    };
    let kind = inspect(&att.name, &data);
    if q.ver == "1" && kind.view {
        if matches!(kind.mime, "text/plain" | "text/csv") {
            let (text, _, _) = match std::str::from_utf8(&data) {
                Ok(t) => (std::borrow::Cow::Borrowed(t), encoding_rs::UTF_8, false),
                Err(_) => encoding_rs::WINDOWS_1252.decode(&data),
            };
            let shown: String = text.chars().take(200_000).collect();
            return Html(web::page(&format!(
                "{}<article><pre class=mfile>{}</pre>{}</article>",
                ui::header(
                    "Adjunto",
                    &esc(&safe_name(&att.name)),
                    &format!("{} · vista previa como texto", size(data.len() as u64)),
                    &format!(
                        "<a class=btn href='/crm/buzon/m/{id}/a/{i}'>{}Descargar</a><a class=btn href='/crm/buzon?m={id}'>{}Volver al mensaje</a>",
                        ui::icon("download"),
                        ui::icon("arrow-left")
                    )
                ),
                esc(&shown),
                if text.chars().count() > 200_000 { "<p class=mhint>Vista previa recortada. Descarga el archivo para verlo completo.</p>" } else { "" }
            )))
            .into_response();
        }
        return (
            [
                ("content-type", kind.mime.to_owned()),
                ("content-disposition", disposition("inline", &att.name)),
            ],
            data,
        )
            .into_response();
    }
    (
        [
            ("content-type", "application/octet-stream".to_owned()),
            ("content-disposition", disposition("attachment", &att.name)),
        ],
        data,
    )
        .into_response()
}
/// Imagen incrustada en el cuerpo (cid).
pub async fn inline(State(db): State<Db>, Path((id, i)): Path<(u64, usize)>) -> Response {
    let me = me(&db);
    match picture(&me, id, i).await {
        Ok((mime, data)) => ([("content-type", mime)], data).into_response(),
        Err(why) => StatusCode::from(why).into_response(),
    }
}
/// Mensaje original (RFC 822), tal como lo guarda el proveedor.
pub async fn original(State(db): State<Db>, Path(id): Path<u64>) -> Response {
    let me = me(&db);
    match raw(&db, &me, id).await {
        Ok(data) => (
            [
                ("content-type", "message/rfc822".to_owned()),
                (
                    "content-disposition",
                    disposition("attachment", &format!("mensaje-{id}.eml")),
                ),
            ],
            data,
        )
            .into_response(),
        Err(Withheld::Refused(why)) => StatusCode::from(why).into_response(),
        Err(Withheld::Unavailable(e) | Withheld::Quarantined { risk: e, .. }) => {
            blocked("Original no disponible", &e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn el_nombre_no_parte_la_cabecera() {
        assert!(!disposition("attachment", "a\"; x=\r\n.pdf").contains('\r'));
    }
}
