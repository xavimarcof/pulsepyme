//! Facturas emitidas fuera del CRM, que se guardan como registro de consulta.
use super::*;
use records::far;

const OTHER: &str = "pertenece a otra factura";
const BY_NUMBER: &str = "la serie, el número y el ejercicio";
/// La factura tiene desglose de base e IVA.
const DETAIL: &str = "detail_known";
/// Lo que cabe en las observaciones.
const NOTES: usize = 1000;
const CLIENT: usize = 1;
const DATE: usize = 3;
const TOTAL: usize = 4;
const BASE: usize = 7;
/// Los datos de una factura en el orden de `SHAPE`.
const KEYS: [&str; 15] = [
    "ext", "client", "name", "date", "total", "series", "number", "base", "vat", "withheld", "due",
    "state", "paid", "tax", "notes",
];
pub(super) static SHAPE: Shape = Shape {
    names: &[
        BY_EXT,
        "el cliente",
        "el nombre del cliente",
        "la fecha",
        "el total",
        "la serie",
        "el número",
        "la base",
        "el IVA",
        "la retención",
        "el vencimiento",
        "el estado de cobro",
        "el importe cobrado",
        "el NIF",
        "las observaciones",
    ],
    key: BY_NUMBER,
    uniq: BY_NUMBER,
    alike: "El número coincide con el de la fila {} de este archivo. Comprueba que no sea la misma factura.",
    own: BASE,
    say: &[5, 6, CLIENT, DATE, TOTAL],
    pair: Some(Pair::Instead(CLIENT)),
    sums: &[TOTAL, BASE, 8, 9],
};
/// Lo que distingue a una factura: la serie, el número y el ejercicio son su clave, y solo suya. `client` es la ficha
/// de su cliente, si se sabe.
fn bill(id: u64, client: &str, get: impl Fn(&str) -> String) -> Thing {
    let mut facts = Facts::default();
    for (at, (fact, key)) in facts.iter_mut().zip(KEYS).enumerate() {
        let value = match key {
            "client" => client.to_owned(),
            "name" => values::company_key(&get(key)),
            _ => get(key),
        };
        *fact = match value.parse::<i64>() {
            Ok(cents) if SHAPE.sums.contains(&at) => sum(cents),
            _ => mark(&value),
        }
    }
    let (series, number, date) = (get("series"), get("number"), get("date"));
    let whole = !number.is_empty() && !date.is_empty();
    let key = whole.then(|| exact(&Past::key(&series, &number, &date)));
    let key = key.unwrap_or_default();
    Thing {
        id: (id, 0),
        key,
        uniq: key,
        facts,
        name: format!("{series}\n{number}"),
    }
}
/// La de una factura del CRM, sin lo que la persona no ve.
pub(super) fn thing(p: &Past) -> Thing {
    let client = match p.client {
        0 => String::new(),
        id => format!("#{id}"),
    };
    let see = |key: &str| records::visible(Kind::Invoices, key);
    // Un importe en cero es que no consta, salvo el total. La clave se ve siempre: es la que no se puede repetir.
    let blank =
        |key: &str, v: &str| v == "0" && matches!(key, "base" | "vat" | "withheld" | "paid");
    bill(p.id, &client, |key| {
        let v = records::past_get(p, key);
        let free = matches!(key, "series" | "number" | "date");
        if (free || see(key)) && !blank(key, &v) {
            v
        } else {
            String::new()
        }
    })
}
/// ¿Son el cliente, la fecha y el total los mismos? Si la fila no trae el total, los importes que trae.
fn fits(rel: Rel) -> [bool; 3] {
    let parts = [BASE, 8, 9];
    let sums = rel.has(BASE) && !parts.iter().any(|at| rel.differs(*at));
    let told = rel.has(TOTAL) || rel.differs(TOTAL) || rel.lacks >> TOTAL & 1 == 1;
    [
        rel.has(CLIENT),
        rel.has(DATE),
        rel.has(TOTAL) || !told && sums,
    ]
}
/// Dos con el mismo número son la misma si llevan el mismo código o coinciden en dos cosas de tres: el cliente, la
/// fecha y el total.
pub(super) fn agree(rel: Rel) -> bool {
    rel.has(0) || fits(rel).iter().filter(|fit| **fit).count() > 1
}

/// Importes de una factura en céntimos. Sin base no hay desglose.
struct Amounts {
    base: Option<i64>,
    vat: Option<i64>,
    held: Option<i64>,
    total: i64,
}
/// Factura leída de una fila.
struct Bill {
    number: String,
    series: String,
    ext: String,
    /// Identificador de PulsePyme, si el archivo es una exportación nuestra.
    own: String,
    client: Target,
    /// Dice si está cobrada o cuánto se ha cobrado.
    collected: bool,
    /// Importes que no trae el archivo y se han calculado.
    worked: Vec<&'static str>,
    label: String,
    rec: Set,
    /// Lo que no cabe en su campo y, en una factura nueva, se anota en las observaciones.
    extra: String,
}

impl Amounts {
    /// Lee los importes y comprueba que cuadran. El total se calcula si no viene. Si la factura ya está en el
    /// CRM (`kept`), con el IVA y el IRPF que tenga si faltan en el archivo. Si no tiene desglose ni viene el
    /// IVA, no se puede ni calcular ni comprobar, y vale su total.
    fn read(r: &mut Row, kept: Option<&Past>) -> Self {
        let base = r.money("base", false);
        let vat = r.money("iva", false);
        let held = r.money("irpf", false);
        let vat_pct = r.typed("iva_pct", false, values::percent);
        let held_pct = r.typed("irpf_pct", false, values::percent);
        let share = |pct: Option<i64>| Some((base? * pct? + 50).div_euclid(100));
        let vat = vat.or_else(|| share(vat_pct));
        let held = held.or_else(|| share(held_pct));
        let mut total = r.money("total", false);
        let add = |v: i64, h: i64| base.map(|b| b + vat.unwrap_or(v) - held.unwrap_or(h));
        let alone = add(0, 0);
        let sum = kept.map_or(alone, |p| add(p.vat, p.withheld));
        let no_vat = kept.filter(|p| !p.broken_down() && vat.is_none());
        match (sum, total, no_vat) {
            (Some(sum), None, Some(p)) => {
                total = Some(p.total);
                if far(sum, p.total) {
                    r.warn("total", format!("Total: no viene en el archivo y, sin el IVA, no se puede calcular. Se conserva el que tiene la factura, {} €: comprueba que corresponde a esta base.", values::euros(p.total)))
                }
            }
            (Some(sum), None, None) => {
                total = Some(sum);
                r.warn(
                    "total",
                    format!(
                        "Total: no viene en el archivo y se calcula como base + IVA − IRPF = {} €.",
                        values::euros(sum)
                    ),
                )
            }
            (Some(sum), Some(t), None) if far(sum, t) => {
                if alone.is_some_and(|a| far(a, t)) {
                    r.error("total", format!("Los importes no cuadran: base + IVA − IRPF suma {} €, pero el total indicado es {} €.", values::euros(sum), values::euros(t)))
                } else {
                    r.warn("total", format!("Total: el archivo dice {} €, pero con el IVA o la retención que ya tiene la factura y el archivo no trae serían {} €.", values::euros(t), values::euros(sum)))
                }
            }
            (None, None, _) if !r.issues.iter().any(|i| i.f == "total" && i.e) => {
                r.error("total", "Falta el total de la factura.".into())
            }
            _ => {}
        }
        Amounts {
            base,
            vat,
            held,
            total: total.unwrap_or(0),
        }
    }
}
/// Estado de cobro e importe cobrado, deducidos de las columnas que traiga el archivo. Sin importe, no se
/// sabe. `clear` si una celda vacía quiere decir que no se ha cobrado nada; `was` y `kept`, el estado que ya
/// consta y lo cobrado.
fn collected(
    r: &mut Row,
    total: i64,
    clear: bool,
    was: Option<PastState>,
    kept: i64,
) -> (PastState, Option<i64>) {
    let state = r.choice("estado", payment, "Cobrada, Pendiente o Anulada");
    let paid = r.money("cobrado", false);
    let balance = r.money("saldo", false);
    // Si la fila no dice el estado, la anulada sigue anulada. Su saldo es cero, pero no por haberla cobrado.
    let stays = state.or(was);
    if stays == Some(PastState::Void) {
        return (PastState::Void, paid);
    }
    let claimed = state == Some(PastState::Paid);
    if let (Some(p), Some(b)) = (paid, balance) {
        if (p + b - total).abs() > 2 {
            r.error(
                "saldo",
                format!(
                    "Cobrado ({} €) más saldo pendiente ({} €) no coincide con el total ({} €).",
                    values::euros(p),
                    values::euros(b),
                    values::euros(total)
                ),
            )
        }
    }
    let amounts = ["cobrado", "saldo"];
    let known = match (paid, balance) {
        (Some(p), _) => Some(p),
        (None, Some(b)) => Some(total - b),
        (None, None) if claimed => Some(total),
        (None, None) if clear && r.given(&amounts) => Some(0),
        // «Pendiente», sin más, es que no se ha cobrado nada, o que lo cobrado no llega al total.
        (None, None) if state.is_some() && !amounts.iter().any(|k| r.filled(k)) => {
            Some(if kept.abs() < total.abs() { kept } else { 0 })
        }
        (None, None) => None,
    };
    let paid = known.unwrap_or(0);
    if total >= 0 && (paid < 0 || paid > total + 2) {
        r.error(
            "cobrado",
            format!(
                "Importe cobrado: {} € no puede ser negativo ni superar el total de la factura.",
                values::euros(paid)
            ),
        )
    }
    let settled = if total == 0 {
        stays == Some(PastState::Paid)
    } else {
        paid == total
    };
    if claimed && !settled {
        r.error("estado", format!("Estado de cobro: figura como cobrada, pero lo cobrado ({} €) no llega al total ({} €).", values::euros(paid), values::euros(total)))
    }
    let state = if settled {
        PastState::Paid
    } else {
        PastState::Pending
    };
    (state, known)
}

impl Job<'_> {
    pub(super) fn invoices(&mut self, r: &mut Row) -> Res<(String, Verdict)> {
        let mut verdict = Verdict::new_record();
        let known = self.known(r.n, &mut verdict);
        let same = match &known {
            Known::Hit(hit) => Some(hit),
            Known::New | Known::Settled => None,
        };
        let bill = self.read_invoice(r, same)?;
        if r.failed() {
            return Ok((bill.label, Verdict::error()));
        }
        if matches!(known, Known::Settled) {
            return Ok((bill.label, verdict));
        }
        if !bill.own.is_empty() && self.own_invoice(&bill.own).is_none() {
            verdict.note(format!(
                "ID PulsePyme: «{}» no corresponde a ninguna factura y se ignora.",
                short(&bill.own)
            ))
        }
        if let Some(same) = same {
            self.existing_invoice(r.n, &bill, same, &mut verdict)?;
            if verdict.act != Action::Create {
                return Ok((bill.label, verdict));
            }
        }
        if !self.new_invoice(r.n, &bill, &mut verdict) {
            return Ok((bill.label, verdict));
        }
        verdict.status = Outcome::New;
        let date = given(&bill.rec, "date");
        let key = Past::key(&bill.series, &bill.number, &date);
        self.seen.refs.insert(&key, r.n);
        let mut set = bill.rec;
        let other = self.ix.all.coded(mark(&bill.ext)).next();
        let other = other.map(|_| OTHER.to_owned());
        self.leave_ext(&bill.ext, &mut set, other, &mut verdict);
        annotate(&mut set, &bill.extra, NOTES);
        self.create_client(r, bill.client)?;
        self.emit(&Op::Past {
            row: r.n,
            client: bill.client,
            label: bill.label.clone(),
            set,
        })?;
        Ok((bill.label, verdict))
    }
    /// Lo que distingue a la fila, antes de comprobarla.
    pub(super) fn invoice_thing(&self, r: &mut Row, sketch: &mut Sketch) -> Thing {
        let own = r.text("id_crm");
        sketch.tie = self.own_invoice(&own).map(Tie::given);
        let mut rec: Set = vec![
            ("number".into(), r.text("numero")),
            ("series".into(), r.text("serie")),
            ("date".into(), r.date("emision", true)),
            ("due".into(), r.date("vencimiento", false)),
            ("ext".into(), r.id("id_externo")),
            ("name".into(), r.text("cliente")),
            ("notes".into(), r.text("observaciones")),
        ];
        let client = self.cited(r);
        let sums = Amounts::read(r, None);
        let (state, paid) = collected(r, sums.total, self.input.policy.clear, None, 0);
        // El que se calcula no es el suyo si falta el IVA o la retención: ya se comparan la base y ellos.
        let cents = [
            ("total", r.filled("total").then_some(sums.total)),
            ("base", sums.base),
            ("vat", sums.vat.filter(|v| *v != 0)),
            ("withheld", sums.held.filter(|v| *v != 0)),
            ("paid", paid.filter(|v| *v != 0)),
        ];
        let cents = cents.into_iter();
        rec.extend(cents.filter_map(|(k, v)| Some((k.into(), v?.to_string()))));
        if r.filled("estado") {
            rec.push(("state".into(), state.to_string()))
        }
        annotate(&mut rec, &r.annotation(), NOTES);
        let card = if client.starts_with('#') {
            &*client
        } else {
            ""
        };
        bill(0, card, |key| given(&rec, key))
    }
    /// La factura con este identificador de PulsePyme.
    fn own_invoice(&self, own: &str) -> Option<Id> {
        let id = (own.parse().ok()?, 0);
        self.ix.all.find(id).map(|t| t.id)
    }
    /// La que tiene su número, si nada la desmiente. Si el cliente, la fecha y el total son los de la que lleva su
    /// código, y no los de esta, se ha corrido la numeración y puede ser cualquiera de las dos.
    pub(super) fn natural_invoice(&self, at: usize) -> Option<Tie> {
        let all = &self.ix.all;
        let known = all.keyed(self.row(at).uniq)?;
        let rel = self.against(at, known);
        let whole = |rel| fits(rel) == [true; 3];
        let coded = self.coded(at).filter(|id| *id != known.id);
        let coded = coded.and_then(|id| all.find(id)).is_some_and(|other| {
            let shared = self.order.shared(other.ext());
            !shared && known.ext() != 0 && whole(self.against(at, other))
        });
        let moved = coded && !whole(rel);
        let tie = Tie::new(known.id, BY_NUMBER, Rank::Unique, rel);
        (agree(rel) && !moved).then_some(tie)
    }
    /// ¿Es la que lleva su código, y solo le han corregido el año de la fecha? Todo lo demás que trae es igual, y el
    /// número también. No, si le pasa a más de una fila: será la numeración de otro año, con el número de línea como
    /// código. Tampoco si el código es el de un cliente.
    pub(super) fn redated_invoice(&self, at: usize, id: Id) -> bool {
        let row = self.row(at);
        let again = |at: usize| {
            let row = self.row(at);
            let known = self.coded(at).and_then(|id| self.ix.all.find(id))?;
            let rel = SHAPE.rel(&row.facts, &known.facts);
            let number = rel.has(6) && !rel.differs(5) && rel.lacks >> 5 & 1 == 0;
            (number && known.uniq != row.uniq).then_some(rel)
        };
        let Some(rel) = again(at).filter(|_| self.coded(at) == Some(id)) else {
            return false;
        };
        let dates = 1 << DATE | 1 << 10;
        let same = (rel.other & !dates) | rel.lacks == 0 && fits(rel)[0] && fits(rel)[2];
        let mut others = (0..self.order.rows.all.len()).filter(|other| *other != at);
        let card = self.ix.c_ext.hashed(row.ext());
        same && !card && !others.any(|other| again(other).is_some())
    }
    /// La que tiene su número y no es ella, o la que lleva su código con otro número. Una con el número que ya tiene
    /// otra no se puede crear aparte.
    pub(super) fn doubtful_invoice(&self, at: usize) -> Option<Hit> {
        let all = &self.ix.all;
        let row = self.row(at);
        let coded = self.trusted(at).and_then(|id| all.find(id));
        let by_code =
            |known: &Thing, alone| Hit::code(known.id, self.bill_fit(at, known, BY_EXT), alone);
        if let Some(known) = all.keyed(row.uniq) {
            let hit = Hit::like(known.id, BY_NUMBER, self.bill_fit(at, known, BY_NUMBER));
            let other = coded.filter(|other| other.id != known.id);
            return Some(Hit {
                fixed: true,
                ..other.map_or(hit, |other| by_code(other, false))
            });
        }
        let known = coded?;
        // La que ya está registrada con ese número es la que hay que mirar.
        let (series, number) = row.name.split_once('\n')?;
        (!self.registered(series, number)).then(|| by_code(known, true))
    }
    /// En qué coincide la fila con esta factura. Sin el total, dice si son los importes que trae.
    fn bill_fit(&self, at: usize, known: &Thing, by: &str) -> Match {
        let row = self.row(at);
        let rel = SHAPE.rel(&row.facts, &known.facts);
        let mut fit = SHAPE.fit(rel, by);
        fit.other.retain(|what| *what != BY_EXT);
        // No tener serie también es otra serie.
        let series = |bill: &Thing| fold(bill.name.lines().next().unwrap_or_default());
        if by == BY_EXT && !rel.differs(5) && series(row) != series(known) {
            fit.other.insert(0, SHAPE.names[5])
        }
        if row.facts[TOTAL] == 0 && row.facts[BASE] != 0 && known.facts[TOTAL] != 0 {
            let sums = if fits(rel)[2] {
                &mut fit.same
            } else {
                &mut fit.other
            };
            sums.push("los importes")
        }
        fit
    }
    fn read_invoice(&mut self, r: &mut Row, same: Option<&Hit>) -> Res<Bill> {
        let number = r.needed("numero", "Falta el número de factura.");
        let series = r.text("serie");
        let date = r.date("emision", true);
        if date.is_empty() && !r.issues.iter().any(|i| i.f == "emision") {
            r.error("emision", "Falta la fecha de emisión.".into())
        }
        let due = r.date("vencimiento", false);
        if !due.is_empty() && !date.is_empty() && due < date {
            r.warn(
                "vencimiento",
                "Fecha de vencimiento: es anterior a la de emisión. Se importa tal cual.".into(),
            )
        }
        let ext = r.id("id_externo");
        let kin = same.filter(|hit| self.lends(r, hit));
        let (was, kept) = self.kept(r, kin.map(|hit| hit.id.0))?;
        let sums = Amounts::read(r, kept.as_ref());
        let before = kept.map_or(0, |p| p.paid);
        let (state, paid) = collected(r, sums.total, self.input.policy.clear, was, before);
        let notes = r.text("observaciones");
        let (client, client_name, tax) = self.client(r, Need::Name)?;
        let detail = sums.base.map_or(String::new(), |_| "1".into());
        let cents = |v: Option<i64>| v.map_or(String::new(), |v| v.to_string());
        let label = format!("{} · {client_name}", reference(&series, &number));
        // De qué columnas sale cada campo. El que no traen, no se entiende o no se puede calcular, no se toca.
        let rec: [(_, &[&str], _); 15] = [
            ("number", &["numero"], number.clone()),
            ("series", &["serie"], series.clone()),
            ("name", &["cliente"], client_name),
            ("tax", &["cliente_nif"], tax),
            ("date", &["emision"], date),
            ("due", &["vencimiento"], due),
            (DETAIL, &["base"], detail),
            ("base", &["base"], cents(sums.base)),
            ("vat", &["iva", "iva_pct"], cents(sums.vat)),
            ("withheld", &["irpf", "irpf_pct"], cents(sums.held)),
            ("total", &["total"], sums.total.to_string()),
            ("state", &["estado"], state.to_string()),
            ("paid", &["cobrado", "saldo"], cents(paid)),
            ("notes", &["observaciones"], notes),
            ("ext", &["id_externo"], ext.clone()),
        ];
        Ok(Bill {
            label,
            rec: rec
                .into_iter()
                .filter(|(_, from, v)| !v.is_empty() || r.empty(from))
                .map(|(k, _, v)| (k.into(), v))
                .collect(),
            collected: paid.is_some() || state == PastState::Void,
            worked: [("total", "total"), ("paid", "cobrado")]
                .into_iter()
                .filter(|(_, from)| !r.filled(from))
                .map(|(key, _)| key)
                .collect(),
            number,
            series,
            ext,
            own: r.text("id_crm"),
            client,
            extra: r.annotation(),
        })
    }
    /// ¿Son los de la factura con la que coincide los datos que no trae la fila? Mientras no conste que es ella,
    /// o si se crea aparte, no. Salvo que los importes de la fila no cuadren por sí solos: con un error no se
    /// podría ni decidir.
    fn lends(&self, r: &Row, hit: &Hit) -> bool {
        let alone = || {
            let mut r = r.again();
            let total = Amounts::read(&mut r, None).total;
            collected(&mut r, total, self.input.policy.clear, None, 0);
            !r.failed()
        };
        !hit.weak
            || match self.decide(r.n, true, &hit.offered()) {
                Action::Fill | Action::Update => true,
                Action::Create => false,
                Action::Skip | Action::Review => !alone(),
            }
    }
    /// El estado y los importes de la factura del CRM con la que coincide la fila, para lo que no trae el
    /// archivo. Los importes que la fila vacía no cuentan. Nada de lo que la persona no ve: el total que se
    /// calcula, o un error, se lo diría.
    fn kept(&self, r: &Row, same: Option<u64>) -> Res<(Option<PastState>, Option<Past>)> {
        let Some(id) = same else {
            return Ok((None, None));
        };
        let (mut kept, _): (Past, _) = self.stored(records::PAST, id, "Factura inexistente")?;
        let policy = &self.input.policy;
        let clears = |key: &str, from| {
            policy.clear && policy.update.iter().any(|u| u == key) && r.empty(from)
        };
        if clears("vat", &["iva", "iva_pct"]) {
            kept.vat = 0
        }
        if clears("withheld", &["irpf", "irpf_pct"]) {
            kept.withheld = 0
        }
        let see = |k: &str| records::visible(Kind::Invoices, k);
        let state = see("state").then_some(kept.state);
        Ok((state, see("total").then_some(kept)))
    }
    /// Compara la fila con la factura con la que coincide y decide qué hacer con ella.
    fn existing_invoice(
        &mut self,
        n: u32,
        bill: &Bill,
        hit: &Hit,
        verdict: &mut Verdict,
    ) -> Res<()> {
        let id = hit.id.0;
        let (current, hash): (Past, _) = self.stored(records::PAST, id, "Factura inexistente")?;
        let can = hit.offered();
        let act = self.decide(n, hit.weak, &can);
        let shown_as = act.or_preview(Action::Update);
        let mut rec = bill.rec.clone();
        // Por decidir, lo que se ha calculado no se compara: con los datos de la otra sería distinto.
        let open = hit.weak && act == Action::Review;
        rec.retain(|(k, _)| {
            k != DETAIL
                && (k != "state" || bill.collected)
                && !(open && bill.worked.contains(&k.as_str()))
        });
        let owner = self.ix.all.coded(mark(&bill.ext)).next().map(|t| t.id);
        let uses = [("ext", EXT, owner, self.seen.ext.get(&bill.ext))];
        let stored = |k: &str| records::past_get(&current, k);
        let other = |_: &str, _| OTHER.to_owned();
        self.leave_taken(hit, &stored, &mut rec, &uses, &other, verdict);
        // Los importes en cero equivalen a «sin dato» al completar campos vacíos o al vaciarlos.
        let blank = |k: &str| rec.iter().any(|(f, v)| f == k && v.is_empty());
        let get = |k: &str| {
            let v = stored(k);
            if records::is_money(k) && v == "0" && (shown_as == Action::Fill || blank(k)) {
                String::new()
            } else {
                v
            }
        };
        let see = |k: &str| records::visible(Kind::Invoices, k);
        let (mut set, mut diffs) = patch(
            Kind::Invoices,
            &get,
            &rec,
            shown_as,
            &self.input.policy,
            &["number", "date", "total", "state"],
            see,
        );
        // El número que ya es de otra factura, o que otra fila ha dado a la suya, no se le pone a esta.
        let (now, new) = (current.own_key(), with(&current, &set).own_key());
        if let Some(why) = self.numbered(&new, id).filter(|_| new != now) {
            let year = |date: &str| date.get(..4) == current.date.get(..4);
            let free =
                |k: &str, v: &str| !["series", "number"].contains(&k) && (k != "date" || year(v));
            withhold(Kind::Invoices, &mut set, &mut diffs, free);
            if act != Action::Skip {
                verdict.note(format!("El número de esta fila {why} y no se cambiará."))
            }
        }
        let left = with(&current, &set);
        let new = left.own_key();
        if !current.detail && see("base") {
            if self.breaks_down(&current, &left, &rec, shown_as) {
                let sum = left.base + left.vat - left.withheld;
                if !far(sum, left.total) {
                    // Si ya se enseñaba y se sigue enseñando, no hay nada que cambiar.
                    if !current.broken_down() || !left.broken_down() {
                        set.push((DETAIL.into(), "1".into()));
                        let label = records::label(Kind::Invoices, DETAIL).to_owned();
                        diffs.push((label, "No".into(), "Sí".into(), true))
                    }
                } else if act == shown_as {
                    verdict.note(format!("Total: la factura queda con {} €, pero su base + IVA − IRPF suma {} €. El desglose no se enseñará mientras no cuadre.", values::euros(left.total), values::euros(sum)))
                }
            }
        }
        let dup = hit.dup(id.to_string(), cite(&current), diffs);
        verdict.keep_unseen(Kind::Invoices, &bill.rec, act, see);
        if let Some(set) = verdict.settle(dup, can, act, set, "") {
            let op = Op::PatchPast {
                row: n,
                id,
                hash,
                label: bill.label.clone(),
                set,
            };
            if self.emit_change(n, hit, &op, verdict)? && new != now {
                self.seen.refs.insert(&new, n);
            }
        }
        Ok(())
    }
    /// Quién tiene ya este número, si no es la factura `id`: otra del histórico, y cuál, o la de otra fila del
    /// archivo.
    fn numbered(&self, key: &str, id: u64) -> Option<String> {
        let row = self.seen.refs.get(key);
        let row = row.filter(|row| Some(*row) != self.seen.changed.get(&(id, 0)));
        match self.ix.all.keyed(exact(key)) {
            Some(owner) if owner.id.0 != id => {
                let other = self.stored::<Past>(records::PAST, owner.id.0, "").ok();
                let named =
                    other.map_or(String::new(), |(p, _)| format!(" ({})", short(&cite(&p))));
                Some(format!("{OTHER}{named}"))
            }
            _ => row.map(|row| used(*row)),
        }
    }
    /// ¿Se saben la base y el IVA de una factura sin marcar como desglosada, tal como queda con esta fila
    /// (`left`)? Los da la fila o, si no son cero, ya constaban. Sin que la fila dé al menos uno, solo si ya se
    /// enseñaban.
    fn breaks_down(&self, current: &Past, left: &Past, rec: &Set, act: Action) -> bool {
        let given = |key: &str| {
            let chosen = act == Action::Fill || self.input.policy.update.iter().any(|u| u == key);
            let same = |(k, v): &(String, String)| k == key && *v == records::past_get(left, key);
            chosen && rec.iter().any(same)
        };
        let (base, vat) = (given("base"), given("vat"));
        current.broken_down() || (base || vat) && (base || left.base != 0) && (vat || left.vat != 0)
    }
    /// ¿Se crea la factura? Si ya hay una registrada en el CRM con esa referencia, solo cuando se
    /// ha decidido expresamente.
    fn new_invoice(&self, n: u32, bill: &Bill, verdict: &mut Verdict) -> bool {
        if !self.registered(&bill.series, &bill.number) {
            return true;
        }
        let reference = reference(&bill.series, &bill.number);
        let can = vec![Action::Create, Action::Skip];
        let act = self.decide(n, true, &can);
        let dup = Dup {
            label: format!("factura registrada {reference}"),
            by: "la referencia de una factura registrada en el CRM".into(),
            weak: true,
            ..Dup::default()
        };
        verdict.create_anyway(dup, can, act)
    }
    /// ¿Hay una factura registrada en el CRM con esta referencia?
    fn registered(&self, series: &str, number: &str) -> bool {
        [&reference(series, number), number]
            .into_iter()
            .any(|v| self.ix.refs.contains(&invoice_ref(v)))
    }
}
/// Cómo se nombra una factura: su número y su cliente.
fn cite(p: &Past) -> String {
    format!("{} · {}", p.reference(), p.name)
}
/// La factura con estos cambios.
fn with(current: &Past, set: &Set) -> Past {
    let mut left = current.clone();
    for (k, v) in set {
        records::past_set(&mut left, k, v)
    }
    left
}
fn reference(series: &str, number: &str) -> String {
    if series.is_empty() {
        number.to_owned()
    } else {
        format!("{series}-{number}")
    }
}
