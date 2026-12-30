//! El contrato en la página del presupuesto, sus descargas, el correo ya hecho para otro programa y la entrada de
//! uno guardado.
use super::*;
use crate::mail::mime;
use base64::{Engine, engine::general_purpose::STANDARD};
use pdf::document;
use web::{esc, find, start};

pub fn panel(c: &Contact, i: usize) -> String {
    use perms::{A, M};
    let id = c.id;
    let q = &c.quotes[i];
    let frozen = team::preview();
    let may = |m: M, a: A| team::on(m, a, c) && !frozen;
    if q.status != QuoteStatus::Accepted || !team::on(M::Contratos, A::Ver, c) {
        return String::new();
    }
    let mut s = String::from("<article><h2>Contrato de servicios</h2>");
    let mut body = String::new();
    if let Some(d) = &q.contract {
        body = esc(&d.body);
        s += &format!(
            "<p class=terms>{body}</p>{}{}",
            if may(M::Contratos, A::Descargar) {
                format!("<a class=link href='/crm/contrato/{id}/{i}'>Contrato en PDF ↓</a>")
            } else {
                String::new()
            },
            ui::proof(&d.hash)
        );
        if !d.versions.is_empty() {
            s += "<details><summary>Versiones anteriores</summary>";
            for v in &d.versions {
                s += &format!(
                    "<details><summary>Sustituida el {}</summary><p class=terms>{}</p>{}</details>",
                    ui::told(&v.replaced).0,
                    esc(&v.body),
                    ui::proof(&v.hash)
                )
            }
            s += "</details>";
        }
        if let Some(sig) = &d.signature {
            return s + &format!("<p>{}</p></article>", ui::told(sig).0);
        }
        s += &signing::panel(c, i, d);
        if may(M::Contratos, A::Aprobar) {
            s += &format!(
                "{}<input type=hidden name=index value={i}><input type=hidden name=status value='{}'><label class=wide>Nombre completo del firmante presencial<input name=name required maxlength=160></label><label class=wide><input type=checkbox name=stage value=acepto required> He leído y acepto las condiciones y los importes de este contrato. Firmo con mi nombre.</label><button>Registrar aceptación presencial</button></form><small>Sin comprobación de identidad ni certificado digital. La aceptación bloquea el contrato.</small>",
                start(id, Op::Sign),
                d.hash
            );
        }
    }
    if !may(
        M::Contratos,
        if q.contract.is_some() {
            A::Editar
        } else {
            A::Crear
        },
    ) {
        return s + "</article>";
    }
    let revision = q.contract.as_ref().map_or("nuevo", |d| d.hash.as_str());
    s + &format!(
        "{}<input type=hidden name=status value='{revision}'><input type=hidden name=index value={i}><label class=wide>Partes, alcance, plazos y cláusulas<textarea rows=6 name=text required maxlength=16000>{body}</textarea></label><button>Guardar versión del contrato</button></form></article>",
        start(id, Op::Contract)
    )
}
pub async fn pdf(
    State(db): State<Db>,
    Path((id, i)): Path<(u64, usize)>,
) -> Result<Response, StatusCode> {
    let c = web::find_on(&db, id, perms::M::Contratos, perms::A::Descargar)?;
    let q = c.quotes.get(i).ok_or(StatusCode::NOT_FOUND)?;
    let bytes = document(&c, q, true).map_err(|_| StatusCode::UNPROCESSABLE_ENTITY)?;
    Ok((
        [
            ("content-type", "application/pdf".to_string()),
            (
                "content-disposition",
                format!("attachment; filename=Contrato-{}.pdf", q.number),
            ),
        ],
        bytes,
    )
        .into_response())
}
pub async fn mail(
    State(db): State<Db>,
    Path((id, i)): Path<(u64, usize)>,
) -> Result<Response, StatusCode> {
    let c = web::find_on(&db, id, perms::M::Presupuestos, perms::A::Descargar)?;
    let q = c.quotes.get(i).ok_or(StatusCode::NOT_FOUND)?;
    // La dirección de hoy; la que tenía al hacer el presupuesto, solo si la ficha se ha quedado sin ella.
    let to = Some(c.email.as_str())
        .filter(|e| !e.is_empty())
        .unwrap_or(q.recipient(&c).1);
    if to
        .chars()
        .any(|ch| !ch.is_ascii_alphanumeric() && !"@._+-".contains(ch))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    let pdf =
        STANDARD.encode(document(&c, q, false).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?);
    let n = &q.number;
    let sign = control::current().name.clone();
    let vat = if q.tax > 0 { " con IVA" } else { "" };
    let mut msg = format!(
        "X-Unsent: 1\r\nTo: {to}\r\nSubject: Presupuesto {n}\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=pul_part\r\n\r\n--pul_part\r\nContent-Type: text/plain; charset=UTF-8\r\nContent-Transfer-Encoding: 8bit\r\n\r\nHola,\r\n\r\nTe adjunto el presupuesto {n} por un total de {}{vat}. Si tienes alguna duda, puedes responder a este correo.\r\n\r\nUn saludo,\r\n{sign}\r\n\r\n--pul_part\r\nContent-Type: application/pdf\r\nContent-Disposition: attachment; filename={n}.pdf\r\nContent-Transfer-Encoding: base64\r\n\r\n",
        web::amount(q.total)
    );
    for b in pdf.as_bytes().chunks(76) {
        msg += std::str::from_utf8(b).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        msg += "\r\n"
    }
    msg += "--pul_part--\r\n";
    Ok((
        [
            ("content-type", "message/rfc822"),
            (
                "content-disposition",
                "attachment; filename=presupuesto.eml",
            ),
        ],
        msg,
    )
        .into_response())
}
pub async fn import(
    State(db): State<Db>,
    Path(id): Path<u64>,
    form: axum::extract::Multipart,
) -> Result<Response, StatusCode> {
    let card = find(&db, id)?;
    if !team::card(perms::A::Editar, &card) || team::preview() {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(match keep(&db, id, form).await {
        Some(()) => Redirect::to(&format!("/crm/f/{id}")).into_response(),
        None => {
            let why = "Elige un correo guardado como .eml, con remitente y texto, y de menos de 16.000 letras";
            (StatusCode::UNPROCESSABLE_ENTITY, web::wrong("", why)).into_response()
        }
    })
}
/// Guarda el correo en el historial de la ficha. Nada, si no se puede leer.
async fn keep(db: &Database, id: u64, mut form: axum::extract::Multipart) -> Option<()> {
    let bytes = form.next_field().await.ok()??.bytes().await.ok()?;
    let (head, leaves) = mime::open(&bytes);
    let sender = mime::shown(&head, "from")?;
    let subject = mime::shown(&head, "subject").unwrap_or_default();
    let body = leaves.iter().find(|l| l.mime == "text/plain")?;
    let text = format!("De {sender} · {subject}\n{}", body.content());
    let note = Action {
        id,
        op: Op::Mail,
        text,
        ..Default::default()
    };
    change(db, note).ok().map(|_| ())
}
