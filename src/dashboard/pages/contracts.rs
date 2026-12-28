//! Los contratos de los presupuestos aceptados, por estado.
use super::*;
use work::accepted;

fn link(c: &Contact, i: usize, q: &Quote) -> String {
    format!(
        "{}<p>{}</p>",
        quote_link(
            c,
            i,
            " class=link",
            &format!("{} · {}", esc(&c.name), esc(&q.number))
        ),
        esc(&q.item)
    )
}
pub async fn contracts(
    State(db): State<Db>,
    Query(view): Query<web::Sections>,
) -> Result<Html<String>, StatusCode> {
    use perms::{A, M};
    let mut cs = crate::directory::quotes(&db).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    cs.retain(|c| team::on(M::Contratos, A::Ver, c));
    let frozen = team::preview();
    let mut html = ui::header(
        "Comercial",
        "Contratos",
        "Firma presencial · Revisa el contenido y la versión con el cliente antes de registrar su aceptación.",
        "",
    ) + "<div class='board three'>";
    for (stage, label) in ["Por preparar", "Pendientes de firma", "Firmados"]
        .iter()
        .enumerate()
    {
        let rows: Vec<_> = accepted(&cs)
            .filter(|(_, _, q)| {
                q.contract
                    .as_ref()
                    .map_or(0, |d| if d.signature.is_some() { 2 } else { 1 })
                    == stage
            })
            .collect();
        html += &format!(
            "<section id=grupo-{stage}><h2>{label} · {}</h2>",
            rows.len()
        );
        let (skip, take, nav) = view.window(stage, rows.len(), "contratos");
        html += &nav;
        if rows.is_empty() {
            html += "<p class=lane-empty>Sin contratos</p>"
        }
        for (c, i, q) in rows.into_iter().skip(skip).take(take) {
            html += &format!("<article>{}", link(c, i, q));
            if let Some(d) = &q.contract {
                if docs::valid(q, d) {
                    html += &format!(
                        "<small>Versión verificada</small><p>{}</p>{}",
                        ui::told(d.signature.as_deref().unwrap_or("Sin firmar")).0,
                        ui::proof(&d.hash),
                    );
                    if team::on(M::Contratos, A::Descargar, c) && !frozen {
                        html += &format!(
                            "<a class=link href='/crm/contrato/{}/{i}'>Descargar contrato ↓</a>",
                            c.id
                        );
                    }
                } else {
                    html += "<p class=warn>La versión no coincide. Revisa el documento.</p>"
                }
            } else if team::on(M::Contratos, A::Crear, c) && !frozen {
                html += &format!(
                    "<a class='btn sm' href='/crm/p/{}/{i}'>Preparar contrato</a>",
                    c.id
                )
            }
            if !frozen {
                html += &crate::mail::write_link(c.id, "Contrato", "link");
            }
            html += "</article>";
        }
        html += "</section>";
    }
    Ok(Html(web::page(&(html + "</div>"))))
}
