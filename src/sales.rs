//! Presupuestos y catálogo: conceptos, importes en céntimos, IVA y cambios de estado.
use super::*;
pub const PRODUCTS: TableDefinition<u64, &str> = TableDefinition::new("productos");
#[derive(Clone, Serialize, Deserialize)]
pub struct Product {
    pub id: u64,
    pub name: String,
    pub unit: i64,
    pub rate: i64,
    pub active: bool,
    #[serde(default, skip_serializing_if = "blank")]
    pub reference: String,
    #[serde(default, skip_serializing_if = "blank")]
    pub detail: String,
    #[serde(default, skip_serializing_if = "blank")]
    pub category: String,
    /// Identificador en el programa de origen.
    #[serde(default, skip_serializing_if = "blank")]
    pub ext: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub struct Line {
    pub item: String,
    pub unit: i64,
    pub rate: i64,
    pub qty: i64,
}
/// Huella de unos conceptos, para saber si siguen siendo los que se enseñaron.
pub fn print(lines: &[Line]) -> String {
    hash(&lines)
}
fn hash<T: serde::Serialize>(what: &T) -> String {
    use sha2::{Digest, Sha256};
    let text = serde_json::to_vec(what).unwrap_or_default();
    let d = Sha256::digest(text);
    d[..8].iter().map(|b| format!("{b:02x}")).collect()
}
/// La de una tarifa, tal como está.
pub fn product_print(p: &Product) -> String {
    hash(p)
}
/// La de las condiciones, la validez y los días de seguimiento de un presupuesto.
pub fn terms_print(q: &Quote) -> String {
    hash(&(&q.terms, &q.expires, q.review_days))
}
impl Line {
    pub fn tax(&self) -> i64 {
        (self.unit * self.qty * self.rate + 50) / 100
    }
    pub fn total(&self) -> i64 {
        self.unit * self.qty + self.tax()
    }
}
pub(crate) fn default_review() -> u16 {
    7
}
impl Quote {
    pub(crate) fn expired(&self) -> bool {
        !self.expires.is_empty()
            && self.expires < chrono::Local::now().format("%F").to_string()
            && matches!(self.status, QuoteStatus::Draft | QuoteStatus::Sent)
    }
    pub(crate) fn validity(&self) -> String {
        if self.expires.is_empty() {
            String::new()
        } else {
            format!(
                " · {} {}",
                if self.expired() {
                    "Caducado el"
                } else {
                    "Válido hasta"
                },
                ui::date(&self.expires)
            )
        }
    }

    pub fn lines(&self) -> Vec<Line> {
        let mut l = vec![Line {
            item: self.item.clone(),
            qty: self.qty,
            unit: self.unit,
            rate: self.rate,
        }];
        l.extend(self.extra.clone());
        l
    }
    pub fn recipient<'a>(&'a self, c: &'a Contact) -> (&'a str, &'a str) {
        match &self.client {
            Some((n, e)) => (n, e),
            None => (&c.name, &c.email),
        }
    }
}
/// Un importe escrito por una persona, en céntimos: «1452», «1452,5», «1452.50», «1.452,00» o
/// «1.452,00 €». El punto separa miles solo si todos los grupos son de tres cifras.
pub fn cents(s: &str) -> Res<i64> {
    const BAD: &str = "No se entiende el importe. Escríbelo como 1200,50 o 1.200,50";
    let s = s.trim().trim_end_matches('€').trim_end();
    let (whole, frac) = s.split_once(',').unwrap_or((s, ""));
    let s = match thousands(whole) {
        Some(whole) => format!("{whole}.{frac}"),
        None => s.replace(',', "."),
    };
    let (eu, frac) = s.split_once('.').unwrap_or((&s, ""));
    if frac.len() > 2
        || eu.is_empty()
        || !eu.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit())
    {
        return Err(BAD.into());
    }
    if eu.len() > 7 {
        return Err("El importe es demasiado grande: como mucho, 9.999.999,99 €".into());
    }
    format!("{eu}{frac:0<2}").parse().map_err(|_| BAD.into())
}
/// «1.452» sin los puntos, si de verdad separan miles.
fn thousands(s: &str) -> Option<String> {
    let mut groups = s.split('.');
    let first = groups.next().filter(|g| (1..=3).contains(&g.len()))?;
    let rest: Vec<&str> = groups.collect();
    (!first.starts_with('0') && !rest.is_empty() && rest.iter().all(|g| g.len() == 3))
        .then(|| format!("{first}{}", rest.concat()))
}
pub fn catalog(db: &Database) -> Res<Vec<Product>> {
    let r = db.begin_read().map_err(err)?;
    let t = r.open_table(PRODUCTS).map_err(err)?;
    t.iter()
        .map_err(err)?
        .map(|x| serde_json::from_str(x.map_err(err)?.1.value()).map_err(err))
        .collect()
}
pub fn product(db: &Database, a: Action) -> Res<u64> {
    let w = db.begin_write().map_err(err)?;
    let id;
    {
        let mut t = w.open_table(PRODUCTS).map_err(err)?;
        id = if a.product == 0 {
            t.last().map_err(err)?.map(|v| v.0.value() + 1).unwrap_or(1)
        } else {
            a.product
        };
        let p = if a.op == Op::Activate {
            let mut p: Product = serde_json::from_str(
                t.get(id)
                    .map_err(err)?
                    .ok_or("Servicio inexistente")?
                    .value(),
            )
            .map_err(err)?;
            p.active = !p.active;
            p
        } else {
            if a.text.trim().is_empty()
                || contacts::letters(a.text.trim()) > 160
                || !(0..=100).contains(&a.rate)
            {
                return Err("Revisa el concepto y el IVA".into());
            }
            let previous: Option<Product> = match t.get(id).map_err(err)? {
                Some(v) => Some(serde_json::from_str(v.value()).map_err(err)?),
                None => None,
            };
            if a.product != 0 && previous.is_none() {
                return Err("Servicio inexistente".into());
            }
            let clean = |v: &str, max: usize| {
                // El navegador manda cada salto de renglón como dos letras.
                let v = v.trim().replace("\r\n", "\n");
                (v.chars().count() <= max && !v.chars().any(|c| c.is_control() && c != '\n'))
                    .then_some(v)
                    .ok_or("Revisa la referencia, la categoría y la descripción")
            };
            // Una pestaña abierta antes no deshace lo que haya cambiado otra persona.
            if let Some(old) = previous.as_ref().filter(|_| !a.seen.is_empty()) {
                if a.seen != product_print(old) {
                    return Err(format!(
                        "La tarifa ha cambiado mientras la tenías abierta: ahora es «{}», {} + {} % de IVA{}. Comprueba lo que has escrito. Si guardas otra vez, queda lo tuyo",
                        old.name,
                        web::money(old.unit),
                        old.rate,
                        if old.active {
                            ""
                        } else {
                            ", y está archivada"
                        }
                    ));
                }
            }
            let active = previous.as_ref().is_none_or(|p| p.active);
            Product {
                id,
                name: a.text.trim().into(),
                unit: cents(&a.price)?,
                rate: a.rate,
                active,
                reference: clean(&a.reference, 60)?,
                detail: clean(&a.detail, 1000)?,
                category: clean(&a.category, 60)?,
                ext: previous.map(|p| p.ext).unwrap_or_default(),
            }
        };
        t.insert(id, serde_json::to_string(&p).map_err(err)?.as_str())
            .map_err(err)?;
    }
    w.commit().map_err(err)?;
    Ok(id)
}
pub fn line(db: &Database, a: &Action) -> Res<Line> {
    if !(1..=10000).contains(&a.qty) {
        return Err("Indica entre 1 y 10.000 unidades".into());
    }
    if a.product != 0 {
        let p = catalog(db)?
            .into_iter()
            .find(|p| p.id == a.product && p.active)
            .ok_or("Servicio no disponible")?;
        Ok(Line {
            item: p.name,
            unit: p.unit,
            rate: p.rate,
            qty: a.qty,
        })
    } else {
        if a.text.trim().is_empty() || !(0..=100).contains(&a.rate) {
            return Err("Falta el concepto o el IVA".into());
        }
        Ok(Line {
            item: a.text.trim().into(),
            unit: cents(&a.price)?,
            rate: a.rate,
            qty: a.qty,
        })
    }
}
pub fn update(db: &Database, c: &mut Contact, a: &Action, date: String) -> Res<String> {
    let idx = if a.op == Op::Quote {
        c.quotes.len()
    } else {
        a.index
    };
    if a.op == Op::Quote {
        let l = line(db, a)?;
        c.quotes.push(Quote {
            expires: String::new(),
            review_days: default_review(),
            contract: None,
            number: format!("P-{:04}-{:03}", c.id, idx + 1),
            date,
            item: l.item,
            qty: l.qty,
            unit: l.unit,
            rate: l.rate,
            tax: 0,
            total: 0,
            status: QuoteStatus::Draft,
            extra: vec![],
            client: Some((c.name.clone(), c.email.clone())),
            terms: String::new(),
        });
    }
    let q = c.quotes.get_mut(idx).ok_or("Presupuesto inexistente")?;
    if a.op == Op::Terms && !a.seen.is_empty() && a.seen != terms_print(q) {
        let now: String = q.terms.chars().take(120).collect();
        return Err(format!(
            "Las condiciones han cambiado mientras las tenías abiertas. Ahora pone: «{now}»{}. Si guardas otra vez, queda lo tuyo",
            if q.expires.is_empty() {
                String::new()
            } else {
                format!(", válido hasta el {}", ui::date(&q.expires))
            }
        ));
    }
    if q.status == QuoteStatus::Draft && matches!(a.op, Op::Quote | Op::Terms) {
        if let Some(expires) = &a.expires {
            if !expires.is_empty()
                && (expires.parse::<NaiveDate>().is_err()
                    || expires.len() != 10
                    || expires < &q.date)
            {
                return Err("La validez debe ser igual o posterior a la emisión".into());
            }
            q.expires = expires.clone()
        }
        if let Some(days) = a.review_days {
            if !(1..=365).contains(&days) {
                return Err("Elige entre 1 y 365 días para el seguimiento".into());
            }
            q.review_days = days;
        }
    }
    let event = match a.op {
        Op::QuoteStatus => {
            let next = QuoteStatus::parse(&a.status).unwrap_or_default();
            match (q.status, next) {
                (QuoteStatus::Draft, QuoteStatus::Sent) => {
                    if q.expired() {
                        return Err(
                            "Actualiza la fecha de validez del borrador antes de enviarlo".into(),
                        );
                    }
                    let mut due =
                        chrono::Local::now().date_naive() + chrono::Days::new(q.review_days as u64);
                    if let Ok(end) = q.expires.parse::<NaiveDate>() {
                        due = due.min(end)
                    }
                    c.tasks.push(Task {
                        uid: Task::new_uid()?,
                        revision: 0,
                        cancelled: false,
                        schedule: activities::Schedule::default(),
                        date: due.to_string(),
                        text: format!("Revisar respuesta a {}", q.number),
                        done: false,
                        quote: Some(idx),
                    })
                }
                (QuoteStatus::Sent, QuoteStatus::Accepted | QuoteStatus::Rejected) => {
                    for t in &mut c.tasks {
                        if t.quote == Some(idx) && t.pending() {
                            t.done = true
                        }
                    }
                }
                _ => return Err("Cambio de estado no permitido".into()),
            }
            q.status = next;
            next.text()
        }
        _ if q.status != QuoteStatus::Draft => return Err("El presupuesto está cerrado".into()),
        Op::Quote => "Borrador creado",
        Op::Line => {
            if q.extra.len() >= 49 {
                return Err("Máximo de 50 líneas".into());
            }
            q.extra.push(line(db, a)?);
            "Concepto añadido"
        }
        Op::Unline => {
            let mut lines = q.lines();
            // Quien pulsa dos veces no quita también el siguiente, que ha pasado a ocupar su sitio.
            if !a.seen.is_empty() && a.seen != print(&lines) {
                return Err("Los conceptos han cambiado: comprueba cuál quieres quitar".into());
            }
            if lines.len() < 2 || a.row >= lines.len() {
                return Err("Debe quedar al menos un concepto".into());
            }
            lines.remove(a.row);
            let l = lines.remove(0);
            q.item = l.item;
            q.qty = l.qty;
            q.unit = l.unit;
            q.rate = l.rate;
            q.extra = lines;
            "Concepto retirado"
        }
        Op::Terms => {
            q.terms = a.text.trim().into();
            "Condiciones guardadas"
        }
        _ => return Err("Acción inválida".into()),
    };
    let lines = q.lines();
    q.total = lines.iter().map(Line::total).sum();
    q.tax = lines.iter().map(Line::tax).sum();
    Ok(format!("{} · {event}", q.number))
}
/// Lo contrario de marcarlo como enviado: el presupuesto vuelve a ser un borrador y su seguimiento se cancela.
pub fn recall(c: &mut Contact, idx: usize, number: &str) -> Res<String> {
    let q = c.quotes.get_mut(idx).filter(|q| q.number == number);
    let q = q.ok_or("Presupuesto inexistente")?;
    if q.status != QuoteStatus::Sent || q.contract.is_some() {
        return Err("Su estado ha cambiado mientras tanto".into());
    }
    q.status = QuoteStatus::Draft;
    let ours = |t: &&mut Task| t.quote == Some(idx) && t.pending();
    for t in c.tasks.iter_mut().filter(ours) {
        t.revision = t.revision.checked_add(1).ok_or("Revisión inválida")?;
        t.cancelled = true
    }
    Ok(format!(
        "{number} · Vuelve a borrador: su correo se ha parado antes de salir"
    ))
}
