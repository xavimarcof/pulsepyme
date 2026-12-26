//! Lo que la revisión escribe en la base del CRM: la ficha de quien escribe, sus preferencias y la propuesta.
use super::*;

/// La ficha de quien escribe, por su dirección.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Card {
    None,
    Here,
    Archived,
}
pub(super) fn card(db: &Database, address: &str) -> Res<Card> {
    let r = db.begin_read().map_err(err)?;
    let list = with_address(&r.open_table(TABLE).map_err(err)?, address)?;
    Ok(if list.iter().any(|c| c.stage == Stage::Archived) {
        Card::Archived
    } else if list.is_empty() {
        Card::None
    } else {
        Card::Here
    })
}
fn with_address(
    t: &impl redb::ReadableTable<u64, &'static str>,
    address: &str,
) -> Res<Vec<Contact>> {
    let mut out = vec![];
    for row in t.iter().map_err(err)? {
        let (_, v) = row.map_err(err)?;
        let c: Contact = serde_json::from_str(v.value()).map_err(err)?;
        if c.email.trim().eq_ignore_ascii_case(address) {
            out.push(c)
        }
    }
    Ok(out)
}
/// Aplica una respuesta en una sola escritura. Devuelve qué es el correo, visto lo que hay en el CRM, y la
/// ficha de quien escribe, si tiene o se le ha hecho una.
pub(super) fn file(db: &Database, m: &Msg, x: &Answer, text: &str) -> Res<(Topic, Option<u64>)> {
    let address = m.from.a.as_str();
    let tx = db.begin_write().map_err(err)?;
    let (mut list, fresh) = {
        let t = tx.open_table(TABLE).map_err(err)?;
        let last = t.last().map_err(err)?.map_or(0, |p| p.0.value());
        (with_address(&t, address)?, last + 1)
    };
    let known = !list.is_empty();
    let what = match x.verdict {
        Verdict::Lead if known => Topic::Known,
        Verdict::Lead => Topic::Lead,
        Verdict::Client if known => Topic::Client,
        Verdict::Supplier => Topic::Supplier,
        Verdict::Spam => Topic::Spam,
        Verdict::Client | Verdict::Manual | Verdict::Unknown => Topic::Manual,
    };
    let commercial = matches!(x.verdict, Verdict::Lead | Verdict::Client);
    if commercial || x.intent != Intent::Interested {
        contacts::optout::record(db, &tx, address, m.date, x.intent)?
    }
    if what == Topic::Lead {
        list.push(Contact {
            id: fresh,
            name: address.chars().take(120).collect(),
            email: address.to_owned(),
            stage: Stage::Lead,
            ..Default::default()
        })
    }
    // Con dos fichas de la misma dirección no se sabe a cuál va, y con quien se ha archivado ya no se trata.
    let card = match list.as_mut_slice() {
        [c] if c.stage != Stage::Archived => {
            let at = chrono::DateTime::from_timestamp(m.date, 0)
                .map(|d| d.format("%d/%m/%Y %H:%M UTC").to_string())
                .unwrap_or_default();
            if commercial {
                approvals::prepare(c, m.id, at.clone(), &x.summary, &x.proposal, text)
            }
            c.history
                .push(format!("{SUMMARY}{at} · {what} · {}", x.summary));
            crate::directory::mark(&tx, c.id)?;
            tx.open_table(TABLE)
                .map_err(err)?
                .insert(c.id, serde_json::to_string(c).map_err(err)?.as_str())
                .map_err(err)?;
            Some(c.id)
        }
        _ => None,
    };
    tx.commit().map_err(err)?;
    Ok((what, card))
}
