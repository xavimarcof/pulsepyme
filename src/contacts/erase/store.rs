//! La escritura que borra un contacto: la ficha y lo que cuelga de ella, de una vez.
use super::*;
use crate::contacts::store::TABLE;
use import::records::{Entry, JOURNALS, Journal, Line, PAST, Past};

/// Cuántas facturas de otro programa hay a nombre de esta ficha.
pub(super) fn past(db: &Database, id: u64) -> Res<usize> {
    let list: Vec<Past> = import::records::list(db, PAST)?;
    Ok(list.iter().filter(|p| p.client == id).count())
}
/// Quita la ficha, o deja de ella lo que piden sus facturas. `mails`: los correos que ya se han borrado, para
/// apuntarlo. Da los archivos de sus proyectos, que se borran del disco cuando esto ya está guardado.
pub(super) fn take(db: &Database, c: &Contact, mails: usize) -> Res<Vec<String>> {
    let mut s = dashboard::read(db)?;
    let left = remains(&s, c);
    let gone = projects(&s, c);
    let mut files = vec![];
    let tx = db.begin_write().map_err(err)?;
    {
        let mut papers = (tx.open_table(dashboard::facturas::archive::FILES)).map_err(err)?;
        for q in &c.quotes {
            if s.billed_to(&q.number).is_none() {
                for paper in s.unbill(&q.number) {
                    papers.remove(paper.as_str()).map_err(err)?;
                }
            }
        }
        for key in &gone {
            if let Some(p) = s.projects_mut().remove(key) {
                files.extend(p.file_ids())
            }
        }
        s.optouts.forget(&c.email.trim().to_ascii_lowercase());
        let mut cards = tx.open_table(TABLE).map_err(err)?;
        // Los números de ficha se dan por el último que hay. El de la última se queda en blanco: si se
        // repitiera, un enlace viejo llevaría a otra persona.
        let last = cards.last().map_err(err)?.map(|row| row.0.value()) == Some(c.id);
        let blank = || Contact {
            id: c.id,
            erased: true,
            stage: Stage::Archived,
            ..Default::default()
        };
        let stub = left.clone().or_else(|| last.then(blank));
        let print = match &stub {
            Some(stub) => {
                let text = serde_json::to_string(stub).map_err(err)?;
                cards.insert(c.id, text.as_str()).map_err(err)?;
                Some(import::records::hash(&text))
            }
            None => {
                cards.remove(c.id).map_err(err)?;
                None
            }
        };
        directory::mark(&tx, c.id)?;
        if let Some(sample) = s.start.sample.as_mut() {
            sample.drop_card(c, &gone, print.filter(|_| left.is_some()))
        }
        if left.is_none() {
            unlink(&tx, c.id)?
        }
        scrub(&tx, c, &gone)?;
    }
    let chats = whatsapp::erase(&tx, c.id)?;
    dashboard::keep(&tx, &s)?;
    let kept = left.map_or(0, |l| l.quotes.len());
    let said = format!(
        "Borrado con su correo ({mails}){}. Se conservan sus facturas ({kept})",
        if chats > 0 { " y su WhatsApp" } else { "" }
    );
    let draft = org::Draft::new(org::Action::ContactErase, format!("Ficha {}", c.id));
    org::note(
        &tx,
        &team::login(),
        org::Origin::Interface,
        draft.change("", said),
    )?;
    tx.commit().map_err(err)?;
    whatsapp::stale();
    nivel::learn(&s);
    Ok(files)
}
/// Las facturas de otro programa llevan dentro el nombre y el NIF: se quedan, sin ficha.
fn unlink(tx: &redb::WriteTransaction, id: u64) -> Res<()> {
    let mut t = tx.open_table(PAST).map_err(err)?;
    let mut list: Vec<Past> = vec![];
    for row in t.iter().map_err(err)? {
        let p: Past = serde_json::from_str(row.map_err(err)?.1.value()).map_err(err)?;
        if p.client == id {
            list.push(p)
        }
    }
    for mut p in list {
        p.client = 0;
        t.insert(p.id, import::records::json(&p)?.as_str())
            .map_err(err)?;
    }
    Ok(())
}
/// Lo que las importaciones recuerdan de la ficha: sus datos de antes y de después, y su nombre.
fn scrub(tx: &redb::WriteTransaction, c: &Contact, gone: &BTreeSet<String>) -> Res<()> {
    let id = c.id.to_string();
    let own = |t: Entry, key: &str| match t {
        Entry::Contact | Entry::Deal => key == id,
        Entry::Project => gone.contains(key),
        Entry::Product | Entry::Invoice | Entry::Other(_) => false,
    };
    let words: Vec<String> = [&c.name, &c.company, &c.email, &c.phone, &c.profile.tax]
        .iter()
        .map(|w| search::fold(w.trim()))
        .filter(|w| w.chars().count() > 3)
        .collect();
    let named = |l: &Line| {
        let text = search::fold(&format!("{}\n{}", l.label, l.notes.join("\n")));
        words.iter().any(|w| text.contains(w))
    };
    let mut t = tx.open_table(JOURNALS).map_err(err)?;
    let mut list: Vec<(u64, Journal)> = vec![];
    for row in t.iter().map_err(err)? {
        let (k, v) = row.map_err(err)?;
        list.push((k.value(), serde_json::from_str(v.value()).map_err(err)?))
    }
    for (k, mut j) in list {
        let before = import::records::json(&j)?;
        j.made.retain(|m| !own(m.t, &m.id));
        j.changed.retain(|m| !own(m.t, &m.id));
        for lines in [&mut j.rows, &mut j.lost, &mut j.kept] {
            for l in lines.iter_mut().filter(|l| named(l)) {
                l.label = "Contacto borrado".into();
                l.notes.clear()
            }
        }
        let after = import::records::json(&j)?;
        if after != before {
            t.insert(k, after.as_str()).map_err(err)?;
        }
    }
    Ok(())
}
