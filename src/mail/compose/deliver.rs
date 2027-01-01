//! Envío real, en segundo plano. Aquí es donde un correo sale de verdad.
use super::super::store;
use super::*;

pub(super) fn failure(f: &Fail) -> (OutState, String) {
    if f.sent == Some(false)
        || (f.sent.is_none()
            && matches!(
                f.code.as_str(),
                "auth"
                    | "scope"
                    | "invalid"
                    | "large"
                    | "account"
                    | "config"
                    | "client"
                    | "storage"
                    | "unsupported"
            ))
    {
        (OutState::Failed, provider::unsent(f).to_owned())
    } else {
        // No hay certeza de que no saliera: no se reintenta solo.
        (OutState::Unsure, bounce::UNSURE.to_owned())
    }
}
/// Cuánto se insiste si no hay conexión con el servidor de correo.
const INSIST: i64 = 3600;
const OFFLINE: &str =
    "Ahora mismo no hay conexión con el servidor de correo. Se vuelve a intentar solo.";
/// Consta que no ha salido y es porque no se ha podido llegar al servidor: se espera un poco, cada vez más, y
/// se repite. Una invitación no: quien la manda está delante y tiene el enlace para darlo de otra manera.
fn waits(o: &mut Out, f: &Fail, now: i64) -> bool {
    let offline = f.sent == Some(false) && matches!(f.code.as_str(), "network" | "missing");
    let since = if o.stalled == 0 { now } else { o.stalled };
    if !offline || o.invites != 0 || now - since >= INSIST {
        return false;
    }
    o.stalled = since;
    o.due = now + (now - since).clamp(20, 300);
    true
}
/// Envía los correos cuya hora ha llegado. Cada uno pasa a «enviando» en una escritura
/// propia antes de llamar al proveedor; si el proceso muere en medio, al arrancar queda
/// «por comprobar» en lugar de repetirse.
pub async fn tick(db: &Db) {
    let at = now();
    let Ok(outs) = store().outs() else { return };
    for o in outs
        .into_iter()
        .filter(|o| o.state == OutState::Scheduled && o.due <= at)
        .take(2)
    {
        if let Some(why) = carried::halted(db, &o) {
            let held = store().move_out(o.id, &[OutState::Scheduled], |o| {
                o.state = OutState::Failed;
                o.error = why;
            });
            if let Ok(Some(o)) = held {
                left(&o)
            }
            continue;
        }
        let Ok(Some(o)) = store().move_out(o.id, &[OutState::Scheduled], |o| {
            o.state = OutState::Sending;
            o.updated = now();
            if o.mid.is_empty() {
                let mut b = [0u8; 12];
                let _ = getrandom::getrandom(&mut b);
                o.mid = format!(
                    "{}.{}@pulsepyme.crm",
                    b.iter().map(|x| format!("{x:02x}")).collect::<String>(),
                    o.id
                );
            }
        }) else {
            continue;
        };
        let result = deliver(&o).await;
        let _ = store().move_out(o.id, &[OutState::Sending], |x| {
            x.updated = now();
            match &result {
                Ok(r) => {
                    x.state = OutState::Sent;
                    x.receipt = r.id.clone();
                    x.stalled = 0;
                    x.error.clear();
                }
                // Consta que no ha salido y solo hacía falta esperar turno: sale en la
                // siguiente vuelta.
                Err(f) if f.code == "busy" && f.sent == Some(false) => {
                    x.state = OutState::Scheduled;
                    x.due = now() + 15;
                }
                Err(f) if waits(x, f, now()) => {
                    x.state = OutState::Scheduled;
                    x.error = OFFLINE.into();
                }
                Err(f) => {
                    let (state, text) = failure(f);
                    x.state = state;
                    x.error = text;
                }
            }
        });
        match (&result, store().account(o.account)) {
            (Ok(r), _) => filed(db, &o, r),
            (Err(f), Some(a)) if f.sent == Some(false) && !f.refused.is_empty() => {
                let list = bounce::refused(db, &a, &o, f);
                if let Some(text) = bounce::explain(&o, &list) {
                    let _ = store().move_out(o.id, &[OutState::Failed], |x| {
                        x.error = text;
                        x.returns = list;
                    });
                }
            }
            _ => {}
        }
        if let Ok(Some(o)) = store().out(o.id) {
            match o.state {
                OutState::Failed | OutState::Unsure => left(&o),
                _ => invite::wipe(&o),
            }
        }
    }
}
/// No ha salido, o no se sabe si ha salido. Quien lo escribió ya no está mirando: se le recuerda en Inicio.
pub fn left(o: &Out) {
    bounce::stuck(o);
    invite::wipe(o)
}
async fn deliver(o: &Out) -> Result<provider::Receipt, Fail> {
    let fail = |code: &str| Fail {
        code: code.into(),
        sent: Some(false),
        ..Default::default()
    };
    let a = store()
        .account(o.account)
        .filter(Account::active)
        .ok_or_else(|| fail("account"))?;
    let origin = if o.origin != 0 {
        store()
            .msg(o.origin)
            .ok()
            .flatten()
            .filter(|m| m.account == a.id)
    } else {
        None
    };
    let mut files = vec![];
    for att in &o.atts {
        let data = files::load(&att.sha).ok_or_else(|| fail("files"))?;
        files.push(provider::File {
            name: att.name.clone(),
            mime: att.mime.clone(),
            data,
            cid: String::new(),
            inline: false,
        });
    }
    let key = send_key(o);
    let name = match a.name.as_str() {
        "" if o.invites != 0 => control::brand(),
        "" => org::name_of(&o.author),
        name => name.to_owned(),
    };
    let kind = Kind::of(o);
    provider::send(
        &a,
        provider::Letter {
            key: &key,
            // Si el alias se ha retirado desde que se escribió, sale desde la cuenta.
            from: if a.aliases.contains(&o.alias) {
                &o.alias
            } else {
                ""
            },
            from_name: &name,
            to: &o.to,
            cc: &o.cc,
            bcc: &o.bcc,
            subject: &o.subject,
            text: &o.text,
            html: &o.html,
            mid: &o.mid,
            keep: o.invites == 0,
            files,
            reply: if kind == Kind::Reply {
                origin.as_ref()
            } else {
                None
            },
            forward: if kind == Kind::Forward {
                origin.as_ref()
            } else {
                None
            },
        },
    )
    .await
}
/// Clave con la que el proveedor reconoce un envío repetido. No cambia en reintentos
/// automáticos, recargas ni reinicios: solo cuando una persona, tras un resultado dudoso,
/// decide que el correo no salió y lo manda otra vez.
fn send_key(o: &Out) -> String {
    if o.round == 0 {
        format!("salida-{}-{}", o.id, o.created)
    } else {
        format!("salida-{}-{}-v{}", o.id, o.created, o.round)
    }
}
/// Tras un envío correcto: copia en Enviados, marca del original e historial de la ficha.
fn filed(db: &Database, o: &Out, r: &provider::Receipt) {
    if o.invites != 0 {
        return;
    }
    let Some(a) = store().account(o.account) else {
        return;
    };
    let origin = if o.origin != 0 {
        store().msg(o.origin).ok().flatten()
    } else {
        None
    };
    let kind = Kind::of(o);
    let threaded = origin.as_ref().filter(|_| kind == Kind::Reply);
    let copy = sent_copy(&a, o, r, threaded);
    let linker = Linker::new(db);
    if let Ok(done) = take(&a, copy, &linker, &rules::Set::default()) {
        let _ = store().edit(done.id, |m| {
            if m.contact.is_none() && o.contact.is_some() {
                m.contact = o.contact;
                m.link = 2;
            }
            m.by = o.author.clone();
        });
        let _ = store().move_out(o.id, &[OutState::Sent], |x| x.sent = done.id);
        if o.again != 0 {
            bounce::resent(o.again, done.id, &o.instead)
        }
    }
    noted(db, o)
}
/// Lo que se apunta de un correo que ha salido, se sepa cuando se sepa: el original queda contestado y la ficha,
/// con su línea.
pub(super) fn noted(db: &Database, o: &Out) {
    if o.invites != 0 {
        return;
    }
    let origin = (o.origin != 0).then(|| store().msg(o.origin).ok().flatten());
    if let Some(m) = origin.flatten() {
        let flag = if Kind::of(o) == Kind::Forward {
            store::FORWARDED
        } else {
            store::ANSWERED
        };
        let _ = store().edit(m.id, |m| m.flags |= flag);
    }
    // Apunte en la ficha. Solo asunto y cuenta: el texto está en el correo.
    if let (Some(id), Some(a)) = (o.contact, store().account(o.account)) {
        let _ = annotate(db, id, &a, o);
    }
}
/// El envío como mensaje de Enviados. `threaded`: el mensaje al que responde.
fn sent_copy(
    a: &Account,
    o: &Out,
    r: &provider::Receipt,
    threaded: Option<&Msg>,
) -> store::Incoming {
    store::Incoming {
        // Sin identificador del proveedor la copia es provisional: la sincronización traerá
        // la definitiva y `reconcile` las une.
        pid: if r.id.is_empty() {
            format!("local:{}", o.id)
        } else {
            r.id.clone()
        },
        thread: if r.thread.is_empty() {
            threaded.map_or(String::new(), |m| m.pthread.clone())
        } else {
            r.thread.clone()
        },
        folder: store::Role::Sent,
        date: now(),
        from: Addr::new(
            &a.name,
            if o.alias.is_empty() {
                &a.address
            } else {
                &o.alias
            },
        ),
        to: o.to.clone(),
        cc: o.cc.clone(),
        bcc: o.bcc.clone(),
        subject: o.subject.clone(),
        mid: o.mid.clone(),
        irt: threaded.map_or(String::new(), |m| m.mid.clone()),
        refs: threaded.map_or(vec![], |m| {
            let mut v = m.refs.clone();
            if !m.mid.is_empty() {
                v.push(m.mid.clone())
            }
            v
        }),
        text: o.text.clone(),
        html: o.html.clone(),
        atts: o.atts.clone(),
        ..Default::default()
    }
}
/// Une las copias provisionales de Enviados con las que trae la sincronización (proveedores
/// que no devuelven identificador al enviar). Empareja por su Message-ID y, si el proveedor lo ha
/// cambiado, por asunto, primer destinatario y una ventana de quince minutos (`pairs`); si hay duda, no une.
pub fn reconcile(account: u64) {
    let mut locals: Vec<Msg> = vec![];
    let mut sent: Vec<u64> = vec![];
    let since = now() - 2 * 86400;
    store().scan(|r| {
        if r.date < since {
            return false;
        }
        if r.account == account && r.folder == store::SENT {
            sent.push(r.id)
        }
        true
    });
    let all = store().msgs(&sent).unwrap_or_default();
    for m in &all {
        if m.pid.starts_with("local:") {
            locals.push(m.clone())
        }
    }
    // Dos correos iguales seguidos solo se distinguen por su identificador: primero, los que lo conservan.
    let mut used: Vec<u64> = vec![];
    locals.retain(|l| {
        let same = |m: &&Msg| !m.pid.starts_with("local:") && !l.mid.is_empty() && m.mid == l.mid;
        let Some(real) = all.iter().find(same) else {
            return true;
        };
        used.push(real.id);
        let _ = store().absorb(real.id, l.id);
        false
    });
    // Los que ya se han unido a otro envío no vuelven a contar.
    used.extend(store().outs().unwrap_or_default().iter().map(|o| o.sent));
    let free: Vec<&Msg> = (all.iter())
        .filter(|m| !m.pid.starts_with("local:") && !used.contains(&m.id))
        .collect();
    let alike = |a: &Msg, b: &Msg| {
        a.subject.trim() == b.subject.trim()
            && a.to.first().map(|x| &x.a) == b.to.first().map(|x| &x.a)
    };
    while let Some(l) = locals.first().cloned() {
        let (mine, rest): (Vec<Msg>, Vec<Msg>) = locals.into_iter().partition(|x| alike(x, &l));
        locals = rest;
        let when = |m: &Msg| (m.id, m.date);
        let mine: Vec<_> = mine.iter().map(when).collect();
        let real: Vec<_> = (free.iter())
            .filter(|m| alike(m, &l) && mine.iter().any(|x| (x.1 - m.date).abs() <= NEAR))
            .map(|m| when(m))
            .collect();
        // La copia provisional se funde con la definitiva: no queda un duplicado.
        for (real, local) in pairs(mine, real) {
            let _ = store().absorb(real, local);
        }
    }
}
/// Lo que puede tardar un correo en aparecer en Enviados, en segundos.
const NEAR: i64 = 900;

/// Qué copia provisional es cada correo de verdad, entre los que se parecen: la más cercana en el tiempo. Con más
/// correos que copias, alguno ha salido de otro programa: no se sabe cuál y no se une ninguno.
fn pairs(mut local: Vec<(u64, i64)>, mut real: Vec<(u64, i64)>) -> Vec<(u64, u64)> {
    if real.len() > local.len() {
        return vec![];
    }
    for v in [&mut local, &mut real] {
        v.sort_by_key(|x| (x.1, x.0))
    }
    let mut out = vec![];
    for (id, date) in real {
        let far = |x: &(u64, i64)| (x.1 - date).abs();
        let Some(at) = (0..local.len()).min_by_key(|i| far(&local[*i])) else {
            break;
        };
        if far(&local[at]) <= NEAR {
            out.push((id, local.remove(at).0))
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cada_correo_con_su_copia_provisional() {
        // Uno, dos iguales seguidos, y dos de los que solo ha llegado el segundo.
        assert_eq!(pairs(vec![(1, 100)], vec![(9, 130)]), [(9, 1)]);
        let two = vec![(1, 100), (2, 160)];
        assert_eq!(
            pairs(two.clone(), vec![(8, 162), (7, 103)]),
            [(7, 1), (8, 2)]
        );
        assert_eq!(pairs(two.clone(), vec![(8, 161)]), [(8, 2)]);
        // En el mismo segundo, por orden.
        let same = vec![(1, 100), (2, 100)];
        assert_eq!(pairs(same, vec![(7, 101), (8, 101)]), [(7, 1), (8, 2)]);
        // Uno de más, o demasiado lejos: no se une.
        assert!(pairs(vec![(1, 100)], vec![(7, 90), (8, 110)]).is_empty());
        assert!(pairs(vec![(1, 100)], vec![(7, 5000)]).is_empty());
    }

    fn fail(code: &str, sent: Option<bool>) -> Fail {
        Fail {
            code: code.into(),
            sent,
            ..Default::default()
        }
    }
    #[test]
    fn sin_conexion_se_insiste_una_hora() {
        let mut o = Out::default();
        let off = fail("network", Some(false));
        assert!(waits(&mut o, &off, 1000) && o.due == 1020 && o.stalled == 1000);
        assert!(waits(&mut o, &off, 1100) && o.due == 1200);
        assert!(waits(&mut o, &off, 4000) && o.due == 4300);
        assert!(!waits(&mut o, &off, 4600), "ya ha pasado una hora");
    }
    #[test]
    fn solo_si_consta_que_no_ha_salido() {
        for f in [
            fail("network", None),
            fail("network", Some(true)),
            fail("auth", Some(false)),
            fail("limit", Some(false)),
        ] {
            assert!(!waits(&mut Out::default(), &f, 1000), "{}", f.code);
        }
        let mut invite = Out {
            invites: 3,
            ..Default::default()
        };
        assert!(!waits(&mut invite, &fail("missing", Some(false)), 1000));
    }
}
