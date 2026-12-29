//! Adjuntos: se descargan del proveedor solo cuando alguien los pide, se guardan en disco
//! (nunca en los ajustes del CRM) y se inspecciona su contenido real antes de servirlos.
//! Nada se ejecuta ni se interpreta: un archivo dudoso queda en cuarentena.
use super::provider;
use super::store::{ATT, Account, Att, Download, Msg, SPAM, TRASH};
use super::*;

mod inspect;
mod pages;
mod store;
pub use inspect::{ext, inspect, name_risk, safe_name, scan};
pub use pages::{attachment, disposition, inline, original};
pub use store::{discard, init, keep, load, sweep, usage};

/// Descarga por adelantado los adjuntos de los mensajes recibidos hace poco, en las cuentas
/// que lo piden. Unos pocos por pasada, dentro del límite de tamaño y de espacio.
pub async fn prefetch(id: u64) {
    let Some(a) = store()
        .account(id)
        .filter(|a| a.active() && a.files == Download::Auto && a.caps.attachments)
    else {
        return;
    };
    let (since, mark) = (now() - 14 * 86400, a.files_mark);
    let mut list = vec![];
    let mut top = mark;
    store().scan(|r| {
        if r.date < since {
            return false;
        }
        if r.account == id && r.id > mark {
            top = top.max(r.id);
            if r.is(ATT) && r.folder != SPAM && r.folder != TRASH {
                list.push(r.id);
            }
        }
        true
    });
    list.sort();
    let cap = settings().cache_mb as u64 * 1_048_576;
    let mut done = 0;
    for mid in list {
        if done >= 5 || usage().0 >= cap {
            top = mid - 1;
            break;
        }
        let (Ok(Some(m)), Ok(b)) = (store().msg(mid), store().body(mid)) else {
            continue;
        };
        for (i, att) in b.atts.iter().enumerate().take(10) {
            if att.sha.is_empty() && name_risk(&att.name).is_empty() {
                let _ = fetch(&a, &m, i).await;
                done += 1;
            }
        }
    }
    if top > mark {
        let _ = store().edit_account(id, |a| a.files_mark = top);
    }
}
/// Contenido de un adjunto: de la caché o, si no está, del proveedor. Deja anotados la
/// huella, el resultado de la inspección y el del antivirus.
async fn fetch(a: &Account, m: &Msg, i: usize) -> Result<(Att, Vec<u8>), String> {
    let body = store().body(m.id)?;
    let att = body.atts.get(i).cloned().ok_or("Adjunto inexistente")?;
    if let Some(data) = load(&att.sha) {
        return Ok((att, data));
    }
    let max = settings().max_att_mb as u64 * 1_048_576;
    if att.size as u64 > max {
        return Err(format!(
            "El adjunto ocupa {} y el máximo configurado es {} MB.",
            size(att.size as u64),
            settings().max_att_mb
        ));
    }
    let data = provider::attachment(a, m, &att, max)
        .await
        .map_err(|f| f.text().to_owned())?;
    // En las cuentas que no guardan adjuntos, el archivo pasa de largo: no queda copia.
    let sha = if a.files == Download::Never {
        String::new()
    } else {
        keep(&data)?
    };
    let kind = inspect(&att.name, &data);
    let scanned = scan(&data).await;
    let mut out = att.clone();
    let _ = store().edit_body(m.id, |b| {
        if let Some(x) = b.atts.get_mut(i) {
            x.sha = sha.clone();
            x.size = data.len() as u32;
            x.risk = kind.risk.to_owned();
            x.scan = match scanned {
                Some(true) => 1,
                Some(false) => 2,
                None => 0,
            };
            if scanned == Some(false) {
                x.risk = "El antivirus ha detectado una amenaza.".into()
            }
            out = x.clone();
        }
    });
    Ok((out, data))
}
/// Por qué no se entrega un archivo.
pub(super) enum Withheld {
    Refused(Refusal),
    /// No se ha podido traer del proveedor.
    Unavailable(String),
    /// Está en cuarentena.
    Quarantined {
        name: String,
        risk: String,
    },
}
/// Un adjunto, para verlo, descargarlo o reenviarlo. Los que están en cuarentena no se entregan: se
/// anota que se han pedido.
pub(super) async fn deliver(
    db: &Database,
    me: &Me,
    id: u64,
    i: usize,
) -> Result<(Att, Vec<u8>), Withheld> {
    let Some(m) = me.msg(id) else {
        return Err(Withheld::Refused(Refusal::Missing));
    };
    if !me.may(Do::Download, &m) || !me.may(Do::Read, &m) {
        return Err(Withheld::Refused(Refusal::Forbidden));
    }
    let Some(a) = me.account(m.account) else {
        return Err(Withheld::Refused(Refusal::Missing));
    };
    if store().body(m.id).is_ok_and(|b| i >= b.atts.len()) {
        return Err(Withheld::Refused(Refusal::Missing));
    }
    let (att, data) = match fetch(a, &m, i).await {
        Ok(x) => x,
        Err(e) => return Err(Withheld::Unavailable(e)),
    };
    if !att.risk.is_empty() {
        let name = safe_name(&att.name);
        org::record(
            db,
            &team::login(),
            org::Origin::Interface,
            org::Draft::new(org::Action::MailBlocked, format!("mensaje {id} · {name}"))
                .result("denegado: en cuarentena"),
        );
        return Err(Withheld::Quarantined {
            name,
            risk: att.risk,
        });
    }
    Ok((att, data))
}
/// Una imagen incrustada en el cuerpo (cid) y su tipo. Solo imágenes reales y pequeñas.
async fn picture(me: &Me, id: u64, i: usize) -> Result<(&'static str, Vec<u8>), Refusal> {
    let Some(m) = me.msg(id) else {
        return Err(Refusal::Missing);
    };
    if !me.may(Do::Read, &m) {
        return Err(Refusal::Forbidden);
    }
    let Some(a) = me.account(m.account) else {
        return Err(Refusal::Missing);
    };
    let Ok((att, data)) = fetch(a, &m, i).await else {
        return Err(Refusal::Missing);
    };
    let kind = inspect(&att.name, &data);
    if !kind.image || !att.risk.is_empty() || data.len() > 5 * 1_048_576 {
        return Err(Refusal::Missing);
    }
    Ok((kind.mime, data))
}
/// Mensaje original (RFC 822), tal como lo guarda el proveedor. Queda anotado.
async fn raw(db: &Database, me: &Me, id: u64) -> Result<Vec<u8>, Withheld> {
    let Some(m) = me.msg(id) else {
        return Err(Withheld::Refused(Refusal::Missing));
    };
    if !me.may(Do::Export, &m) || !me.may(Do::Read, &m) {
        return Err(Withheld::Refused(Refusal::Forbidden));
    }
    let Some(a) = me.account(m.account) else {
        return Err(Withheld::Refused(Refusal::Missing));
    };
    if !a.caps.raw {
        return Err(Withheld::Unavailable(
            "Este proveedor no entrega el mensaje original.".into(),
        ));
    }
    match provider::raw(a, &m, 30 * 1_048_576).await {
        Ok(data) => {
            org::record(
                db,
                &team::login(),
                org::Origin::Interface,
                org::Draft::new(
                    org::Action::MailOriginal,
                    format!("mensaje {id} · {}", a.address),
                ),
            );
            Ok(data)
        }
        Err(f) => Err(Withheld::Unavailable(f.text().into())),
    }
}
