//! Corregir y reenviar un correo que no ha llegado: de dónde salen su texto y sus adjuntos, a quién va
//! y qué ficha tiene la dirección mala.
use super::*;
use crate::mail::store::Return;
use files::Withheld;

/// Un enviado, visto por quien lo va a repetir.
pub(super) struct Past {
    pub(super) m: Msg,
    /// Lo que escribió la persona en el redactor, si lo escribió ella. Es el original exacto.
    out: Option<Out>,
}
/// El enviado, si la persona puede leerlo o si lo escribió ella.
pub(super) fn past(me: &Me, id: u64) -> Option<Past> {
    if id == 0 || me.login.is_empty() || !may(Kind::New) {
        return None;
    }
    let mut outs = store().outs().ok()?.into_iter();
    let out = outs.find(|o| o.sent == id && o.author == me.login);
    let m = match me.msg(id).filter(|m| me.may(Do::Read, m)) {
        Some(m) => m,
        None if out.is_some() => store().msg(id).ok().flatten()?,
        None => return None,
    };
    let sends = me.sender(m.account).is_some();
    (m.outbound() && sends).then_some(Past { m, out })
}
/// ¿Puede la persona corregir y reenviar este correo?
pub fn repeats(me: &Me, m: &Msg) -> bool {
    m.returns.iter().any(Return::open) && past(me, m.id).is_some()
}
/// El reenvío de este correo que ya está en marcha, lo haya escrito quien lo haya escrito.
pub fn going(id: u64) -> Option<Out> {
    let busy = [OutState::Scheduled, OutState::Sending, OutState::Unsure];
    let mut outs = store().outs().ok()?.into_iter();
    outs.find(|o| o.again == id && busy.contains(&o.state))
}
/// Marca con la que se recuerda que la persona ya sabe que este correo se ha vuelto a enviar.
pub(super) fn token(o: &Out) -> String {
    format!("reenvio:{}", o.again)
}
/// Por qué conviene preguntar antes de volver a enviar un correo que rebotó.
pub(super) fn doubt(o: &Out) -> Option<&'static str> {
    if o.again == 0 {
        return None;
    }
    if going(o.again).is_some_and(|x| x.id != o.id) {
        return Some("Ya hay un reenvío de este correo en marcha");
    }
    let m = store().msg(o.again).ok().flatten()?;
    (!m.returns.iter().any(Return::open)).then_some(FIXED)
}
pub(super) const FIXED: &str =
    "Ese correo ya no tiene a nadie por arreglar: se ha vuelto a enviar o ya les ha llegado";
/// A quiénes de los que no lo recibieron les llega con este envío.
pub(super) fn instead(o: &Out) -> Vec<String> {
    let Some(m) = store().msg(o.again).ok().flatten().filter(|_| o.again != 0) else {
        return vec![];
    };
    let open = m.returns.iter().filter(|r| r.open());
    let open: Vec<&str> = open.map(|r| r.a.as_str()).collect();
    let before = m.to.iter().chain(&m.cc).chain(&m.bcc);
    let before: Vec<&str> = before.map(|x| x.a.as_str()).collect();
    let now = o.to.iter().chain(&o.cc).chain(&o.bcc);
    let now: Vec<&str> = now.map(|x| x.a.as_str()).collect();
    replaced(&open, &before, &now)
}
/// Los que siguen en el correo y los que se han cambiado por otra dirección. Quien se ha quitado sin poner a
/// nadie en su lugar sigue sin recibirlo. `before` son todos los del primero.
fn replaced(open: &[&str], before: &[&str], now: &[&str]) -> Vec<String> {
    let (mut out, mut gone): (Vec<&str>, Vec<&str>) = open.iter().partition(|a| now.contains(a));
    let mut new: Vec<&str> = now
        .iter()
        .filter(|a| !before.contains(a))
        .copied()
        .collect();
    // Con menos direcciones nuevas que quitadas, cada una sustituye a la que más se le parece.
    while !gone.is_empty() && !new.is_empty() {
        let pairs = (0..gone.len()).flat_map(|g| (0..new.len()).map(move |n| (g, n)));
        let alike = |(g, n): &(usize, usize)| (alike(gone[*g], new[*n]), usize::MAX - g);
        let Some((g, n)) = pairs.max_by_key(alike) else {
            break;
        };
        out.push(gone.remove(g));
        new.remove(n);
    }
    out.into_iter().map(String::from).collect()
}
/// Letras iguales al principio y al final.
fn alike(a: &str, b: &str) -> usize {
    let head = a.chars().zip(b.chars());
    let tail = a.chars().rev().zip(b.chars().rev());
    head.take_while(|(x, y)| x == y).count() + tail.take_while(|(x, y)| x == y).count()
}
impl Past {
    /// Los que siguen sin recibirlo, cada uno en el campo en el que estaba.
    pub(super) fn address(&self, o: &mut Out) {
        let bad = |x: &&Addr| {
            let of = |r: &&Return| r.a == x.a && r.open();
            self.m.returns.iter().any(|r| of(&r))
        };
        let pick = |l: &[Addr]| l.iter().filter(bad).cloned().collect();
        o.to = pick(&self.m.to);
        o.cc = pick(&self.m.cc);
        o.bcc = pick(&self.m.bcc);
    }
    pub(super) fn html(&self) -> String {
        match &self.out {
            Some(o) => o.html.clone(),
            None => quoted(&self.m),
        }
    }
    /// Lo escribió la persona aquí: sus adjuntos son suyos.
    pub(super) fn own(&self) -> bool {
        self.out.is_some()
    }
    pub(super) fn files(&self) -> Vec<(usize, Att)> {
        enclosed(match &self.out {
            Some(o) => o.atts.clone(),
            None => store().body(self.m.id).unwrap_or_default().atts,
        })
    }
    /// Uno de ellos, guardado ya en el CRM. Si no se puede traer, por qué.
    pub(super) async fn file(&self, db: &Database, me: &Me, i: usize) -> Result<Att, String> {
        let own = self.out.as_ref().and_then(|o| o.atts.get(i)).cloned();
        if let Some(a) = own.filter(|a| files::load(&a.sha).is_some()) {
            return Ok(a);
        }
        original(db, me, self.m.id, i).await
    }
}
/// Los adjuntos que se pueden volver a enviar, cada uno con el número por el que se pide. Los que están
/// en cuarentena no se ofrecen.
pub(super) fn enclosed(all: Vec<Att>) -> Vec<(usize, Att)> {
    let safe = |a: &Att| !a.inline && files::name_risk(&a.name).is_empty() && a.risk.is_empty();
    let all = all.into_iter().enumerate();
    all.filter(|(_, a)| safe(a)).collect()
}
/// Copia en el CRM un adjunto de un mensaje, con el mismo control que su descarga: del borrador se
/// puede bajar. Si no va, por qué.
pub(super) async fn original(db: &Database, me: &Me, id: u64, i: usize) -> Result<Att, String> {
    let (att, data) = files::deliver(db, me, id, i)
        .await
        .map_err(|why| match why {
            Withheld::Refused(_) => "Un adjunto no se reenvía: no puedes descargarlo".to_owned(),
            Withheld::Unavailable(e) => format!("Un adjunto no se reenvía: {e}"),
            Withheld::Quarantined { name, risk } => format!("«{name}» no se reenvía: {risk}"),
        })?;
    Ok(Att {
        name: files::safe_name(&att.name),
        mime: att.mime,
        size: data.len() as u32,
        sha: files::keep(&data)?,
        ..Default::default()
    })
}

// ── La ficha que tiene la dirección mala ──

/// La ficha en la que se puede guardar la dirección que se escriba.
pub(super) struct Offer {
    pub(super) card: u64,
    pub(super) name: String,
    /// La dirección que no vale, o nada si no tenía.
    pub(super) old: String,
}
/// Solo si ha fallado una dirección y es la de una ficha, o si se escribe a una ficha cuya dirección no sirve.
/// Y si la persona puede cambiarla.
pub(super) fn offer(db: &Database, me: &Me, o: &Out) -> Option<Offer> {
    let returns = match past(me, o.again) {
        Some(p) if o.returns.is_empty() => p.m.returns,
        _ => o.returns.clone(),
    };
    let mut bad = returns.iter().filter(|r| r.open() && r.why.dead());
    let (card, old) = match (bad.next(), bad.next()) {
        (Some(r), None) => {
            let (card, _) = me.people.iter().find(|(_, c)| c.email == r.a)?;
            (*card, r.a.clone())
        }
        (None, _) => (o.contact?, useless(db, me, o)?),
        _ => return None,
    };
    let c = contacts::find(db, card).ok()?;
    team::card(A::Editar, &c).then_some(Offer {
        card: c.id,
        name: c.name,
        old,
    })
}
/// La dirección de la ficha a la que se escribe, si no se le puede escribir a ella: falta, está mal, parece una
/// errata o ya se sabe que no existe.
fn useless(db: &Database, me: &Me, o: &Out) -> Option<String> {
    let c = me.people.get(&o.contact?)?;
    let dead = || bounce::known(db, me, &c.email).is_some_and(|s| s.why.dead());
    let bad = !address_ok(&c.email) || address::typo(&c.email).is_some() || dead();
    (bad && Kind::of(o) == Kind::New).then(|| c.email.clone())
}
/// Guarda en la ficha la dirección corregida. Devuelve lo que ha pasado, si hay algo que decir.
pub(super) fn correct(db: &Database, x: &Offer, o: &Out) -> Told {
    let all: Vec<&Addr> = o.to.iter().chain(&o.cc).chain(&o.bcc).collect();
    let [new] = all.as_slice() else {
        return Told::bad(&format!(
            "La ficha de {} sigue igual: con varios destinatarios no se sabe cuál es su dirección",
            x.name
        ));
    };
    if new.a == x.old {
        return Told::default();
    }
    match cards::readdress(db, x.card, &new.a) {
        Ok(c) if c.email == new.a => {
            Told::good(&format!("La ficha de {} ya tiene {}", x.name, new.a))
        }
        Ok(_) => Told::bad(&format!(
            "La dirección nueva de {} espera la aprobación del propietario",
            x.name
        )),
        Err(e) => Told::bad(&format!("La ficha de {} sigue igual. {e}", x.name)),
    }
}
#[cfg(test)]
mod tests {
    use super::replaced;
    #[test]
    fn solo_se_da_por_reenviado_a_quien_va() {
        let mal = ["pepe@empresa.es", "rosa@tienda.es", "luis@taller.es"];
        let todos = [&mal[..], &["bien@empresa.es"]].concat();
        let van = |now: &[&str]| replaced(&mal, &todos, now);
        // Los que siguen, tal cual o corregidos.
        assert_eq!(van(&["pepe@empresa.es"]), ["pepe@empresa.es"]);
        assert_eq!(van(&["rosa@tienda.com"]), ["rosa@tienda.es"]);
        assert_eq!(
            van(&["luis@taller.es", "pepe.ruiz@empresa.es"]),
            ["luis@taller.es", "pepe@empresa.es"]
        );
        // Una dirección que no se parece en nada sustituye a la única que falta.
        assert_eq!(van(&[mal[0], mal[1], "otro@x.com"]).len(), 3);
        // Quien ya lo había recibido no sustituye a nadie, ni quien se quita se da por arreglado.
        assert!(van(&["bien@empresa.es"]).is_empty());
        assert!(replaced(&[], &todos, &["nuevo@x.es"]).is_empty());
        assert_eq!(van(&["a@x.es", "b@x.es", "c@x.es", "d@x.es"]).len(), 3);
    }
}
