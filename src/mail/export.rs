//! Exportación a CSV de los mensajes de la bandeja.
use super::store::{self, Query, View};
use super::*;

fn csv(s: &str) -> String {
    // Sin fórmulas: una celda que empieza por = + - @ se neutraliza.
    let s = s.replace('"', "\"\"").replace(['\r', '\n'], " ");
    if s.starts_with(['=', '+', '-', '@', '\t']) {
        format!("\"'{s}\"")
    } else {
        format!("\"{s}\"")
    }
}
/// Los mensajes que encuentra la consulta (hasta 5.000), sin cuerpos. Queda anotado cuántos salen
/// y qué se estaba viendo (`shown`).
pub(super) fn table(db: &Database, me: &Me, q: &Query, shown: String) -> String {
    let page = store().list(q, &me.vis, &me.cards, &me.login, 0, 5000);
    let ids: Vec<u64> = page.hits.iter().map(|h| h.id).collect();
    let mut out = String::from(
        "\u{feff}Fecha;Cuenta;Carpeta;De;Para;Asunto;Extracto;Categoría;Etiquetas;Ficha;Asignado\r\n",
    );
    let mut n = 0;
    for m in store().msgs(&ids).unwrap_or_default() {
        // Cada mensaje vuelve a pasar el permiso de exportación con su alcance.
        if !me.may(Do::Export, &m) {
            continue;
        }
        n += 1;
        let account = me.account(m.account).map_or("", |a| a.address.as_str());
        out += &[
            csv(&when_input(m.date).replace('T', " ")),
            csv(account),
            // Una carpeta propia del buzón sale con su nombre, no como «Entrada».
            csv(if m.folder == store::OTHER {
                me.account(m.account)
                    .map_or(m.path.as_str(), |a| a.dir_name(&m.path))
            } else {
                match m.folder {
                    store::SENT => View::Sent,
                    store::ARCHIVE => View::Archive,
                    store::SPAM => View::Spam,
                    store::TRASH => View::Trash,
                    store::DRAFTS => View::Drafts,
                    _ => View::Inbox,
                }
                .label()
            }),
            csv(&format!("{} <{}>", m.from.n, m.from.a)),
            csv(&m
                .to
                .iter()
                .map(|a| a.a.clone())
                .collect::<Vec<_>>()
                .join(", ")),
            csv(&m.subject),
            csv(&m.snippet),
            csv(m.cat.label()),
            csv(&m.labels.join(", ")),
            csv(&me.card(&m).map_or(String::new(), |(_, c)| c.name.clone())),
            csv(&m.assigned),
        ]
        .join(";");
        out += "\r\n";
    }
    org::record(
        db,
        &team::login(),
        org::Origin::Interface,
        org::Draft::new(org::Action::MailExport, count(n, "mensaje")).change("", shown),
    );
    out
}
