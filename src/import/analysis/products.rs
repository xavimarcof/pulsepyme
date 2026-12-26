//! Productos y servicios del catálogo.
use super::*;

const OTHER: &str = "pertenece a otro producto";
const BY_REF: &str = "la referencia";
const BY_NAME: &str = "el nombre";
pub(super) const REF: usize = 1;
const PRICE: usize = 2;
const DETAIL: usize = 3;
/// Los datos de un producto en el orden de `SHAPE`.
const KEYS: [&str; 8] = [
    "ext",
    "reference",
    "unit",
    "detail",
    "category",
    "name",
    "rate",
    "active",
];
pub(super) static SHAPE: Shape = Shape {
    names: &[
        BY_EXT,
        BY_REF,
        "el precio",
        "la descripción",
        "la categoría",
        BY_NAME,
        "el IVA",
        "si está activo",
    ],
    key: BY_NAME,
    uniq: BY_REF,
    alike: "El nombre coincide con el de la fila {} de este archivo. Comprueba que no sea el mismo producto.",
    own: 5,
    say: &[1, 5, DETAIL, PRICE],
    pair: None,
    sums: &[],
};
/// Lo que distingue a un producto: su clave es el nombre y la que es solo suya, la referencia.
pub(super) fn thing(id: u64, get: impl Fn(&str) -> String) -> Thing {
    let mut facts = Facts::default();
    for (fact, key) in facts.iter_mut().zip(KEYS) {
        *fact = mark(&get(key))
    }
    Thing {
        id: (id, 0),
        key: facts[5],
        uniq: facts[1],
        facts,
        name: get("name"),
    }
}
/// Dos con la misma referencia son el mismo si algo más lo confirma: el código, el precio, la descripción o un
/// nombre que se parece.
pub(super) fn agree(a: &Thing, b: &Thing, rel: Rel) -> bool {
    let priced = rel.has(PRICE) && a.facts[PRICE] != mark("0");
    rel.has(0) || priced || rel.has(DETAIL) || clients::alike(&a.name, &b.name)
}
/// Producto leído de una fila. `rec` lleva solo los datos que el archivo trae.
struct Item {
    reference: String,
    ext: String,
    /// Identificador de Mostrador, si el archivo es una exportación nuestra.
    own: String,
    label: String,
    rec: Set,
}
impl Item {
    fn read(r: &mut Row) -> Self {
        let reference = r.id("referencia");
        let name = r.needed("nombre", "Falta el nombre del producto o servicio.");
        let detail = r.text("descripcion");
        let category = r.text("categoria");
        let unit = price(r);
        let rate = r.typed("iva", true, values::percent);
        let active = r.typed("activo", true, values::boolean).map(u8::from);
        let ext = r.id("id_externo");
        let own = r.text("id_crm");
        let mut rec: Set = vec![
            ("name".into(), name.clone()),
            ("unit".into(), unit.to_string()),
        ];
        r.collect(
            &mut rec,
            [
                ("rate", "iva", rate.map_or(String::new(), |v| v.to_string())),
                (
                    "active",
                    "activo",
                    active.map_or(String::new(), |v| v.to_string()),
                ),
                ("reference", "referencia", reference.clone()),
                ("detail", "descripcion", detail),
                ("category", "categoria", category),
                ("ext", "id_externo", ext.clone()),
            ],
        );
        Item {
            label: if reference.is_empty() {
                name.clone()
            } else {
                format!("{reference} · {name}")
            },
            reference,
            ext,
            own,
            rec,
        }
    }
}
fn price(r: &mut Row) -> i64 {
    let unit = r.money("precio", true);
    match unit {
        // Si el precio está escrito pero no se entiende, ya se ha dicho por qué.
        None if !r.failed() || !r.filled("precio") => {
            r.error("precio", "Falta el precio unitario.".into())
        }
        Some(v) if v < 0 => r.error("precio", "Precio unitario: no puede ser negativo.".into()),
        Some(v) if v > 999_999_999 => r.error(
            "precio",
            "Precio unitario: es demasiado alto para el catálogo.".into(),
        ),
        _ => {}
    }
    unit.unwrap_or(0)
}

impl Job<'_> {
    pub(super) fn products(&mut self, r: &mut Row) -> Res<(String, Verdict)> {
        let mut item = Item::read(r);
        if r.failed() {
            return Ok((item.label, Verdict::error()));
        }
        let mut verdict = Verdict::new_record();
        if !item.own.is_empty() && self.own_product(&item.own).is_none() {
            verdict.note(format!(
                "ID Mostrador: «{}» no corresponde a ningún producto y se ignora.",
                short(&item.own)
            ))
        }
        let hit = match self.known(r.n, &mut verdict) {
            Known::Settled => return Ok((item.label, verdict)),
            Known::Hit(hit) => Some(hit),
            Known::New => None,
        };
        if let Some(hit) = hit {
            self.existing_product(r.n, &item, &hit, &mut verdict)?;
            if verdict.act != Action::Create {
                return Ok((item.label, verdict));
            }
        }
        let other = self.ix.all.coded(mark(&item.ext)).next();
        let other = other.map(|_| OTHER.to_owned());
        self.leave_ext(&item.ext, &mut item.rec, other, &mut verdict);
        // Dos productos distintos con la misma referencia entran los dos, y se la queda el primero.
        let owner = self.ix.all.keyed(mark(&item.reference));
        let owner = owner.map(|t| format!("{OTHER} ({})", short(&t.name)));
        let row = || self.seen.refs.get(&item.reference);
        let row = || row().map(|row| format!("ya la usa la fila {row} de este archivo"));
        if let Some(why) = owner.or_else(row) {
            item.rec.retain(|(k, _)| k != "reference");
            verdict.note(format!(
                "La referencia de esta fila {why} y no se guardará."
            ))
        } else {
            self.seen.refs.insert(&item.reference, r.n)
        }
        // Lo que no viene solo tiene valor por defecto en un producto nuevo: en uno que ya está, se conserva.
        let mut set = item.rec;
        set.retain(|(_, v)| !v.is_empty());
        if !set.iter().any(|(k, _)| k == "rate") {
            let rate = self.input.policy.default_rate;
            set.push(("rate".into(), rate.to_string()))
        }
        self.emit(&Op::Product {
            row: r.n,
            label: item.label.clone(),
            set,
        })?;
        verdict.status = Outcome::New;
        Ok((item.label, verdict))
    }
    /// Lo que distingue a la fila, antes de comprobarla.
    pub(super) fn product_thing(&self, r: &mut Row, sketch: &mut Sketch) -> Thing {
        let item = Item::read(r);
        sketch.tie = self.own_product(&item.own).map(Tie::given);
        thing(0, |key| given(&item.rec, key))
    }
    /// El producto con este identificador de Mostrador.
    fn own_product(&self, own: &str) -> Option<Id> {
        let id = (own.parse().ok()?, 0);
        self.ix.all.find(id).map(|t| t.id)
    }
    /// El que lleva su referencia, si se llama igual o algo más lo confirma y el archivo no la trae en productos distintos.
    /// Si otro se llama como la fila, es él: lleva su código o se quedó sin la referencia. Sin ella, el que se llama igual
    /// y tampoco la tiene.
    pub(super) fn natural_product(&self, at: usize) -> Option<Tie> {
        let (row, all) = (self.row(at), &self.ix.all);
        let own = all.coded(row.ext()).rfind(|t| t.key == row.key);
        let own = own.map(|t| Tie::new(t.id, BY_EXT, Rank::Own, self.against(at, t)));
        if row.uniq == 0 {
            return self.namesake(at, BY_NAME, |known, _| known.uniq == 0);
        }
        let Some(known) = all.keyed(row.uniq) else {
            return own;
        };
        let rel = self.against(at, known);
        let same = Some(Tie::new(known.id, BY_REF, Rank::Unique, rel));
        if known.key == row.key {
            return same;
        }
        if all.named(row.key).next().is_some() {
            return self.namesake(at, BY_NAME, |known, _| known.uniq == 0);
        }
        let elsewhere = self.coded(at).filter(|id| *id != known.id);
        let elsewhere = elsewhere.is_some_and(|id| self.renamed_product(at, id));
        same.filter(|_| agree(row, known, rel) && !elsewhere && !self.divided(at))
    }
    /// ¿Es el que lleva su código, con otro nombre? Lo confirman la referencia o, si no la contradice, la descripción o
    /// el precio. Si otro se llama como la fila, el precio no basta.
    pub(super) fn renamed_product(&self, at: usize, id: Id) -> bool {
        let (row, all) = (self.row(at), &self.ix.all);
        let Some(known) = all.find(id) else {
            return false;
        };
        let rel = SHAPE.rel(&row.facts, &known.facts);
        let told = rel.has(DETAIL) || rel.differs(DETAIL);
        let priced = rel.has(PRICE) && row.facts[PRICE] != mark("0");
        let rest = rel.has(DETAIL) || priced && !told;
        rel.has(1) || !rel.differs(1) && rest && all.named(row.key).next().is_none()
    }
    /// El que lleva su código o su referencia sin que lo demás lo confirme, o el que solo se llama igual.
    pub(super) fn doubtful_product(&self, at: usize) -> Option<Hit> {
        let (row, all) = (self.row(at), &self.ix.all);
        let coded = self.trusted(at).and_then(|id| all.find(id));
        // La casilla no basta si otro se llama igual o tiene su referencia (`Job::told`).
        let by_code = |known: &Thing, alone| {
            let fit = SHAPE.fit(self.against(at, known), BY_EXT);
            Hit::code(known.id, fit, alone)
        };
        let named = self.nearest(at);
        // Si la referencia es de uno y otro se llama como la fila, puede ser el segundo, que se quedó sin ella.
        let owner = all.keyed(row.uniq);
        let owner =
            owner.filter(|known| coded.is_some() || named.is_none_or(|n| n.0.id == known.id));
        if let Some(known) = owner {
            let rel = self.against(at, known);
            let hit = Hit::like(known.id, BY_REF, SHAPE.fit(rel, BY_REF));
            // Aparte entra sin la referencia, si en el archivo es de varios productos o el que la tiene ya es otra fila.
            let several = self.divided(at) || self.order.claimed(known.id, at);
            return Some(Hit {
                fixed: !several,
                ..coded.map_or(hit, |known| by_code(known, false))
            });
        }
        let alone = named.is_none();
        let named = named.filter(|(known, _)| coded.is_none() || known.ext() == 0);
        let Some((known, rel)) = named else {
            return coded.map(|known| by_code(known, alone));
        };
        let mut fit = SHAPE.fit(rel, BY_NAME);
        // Con referencia solo en uno de los dos tampoco se sabe.
        if row.uniq != known.uniq && !rel.differs(1) {
            fit.other.insert(0, BY_REF)
        }
        Some(Hit::like(known.id, BY_NAME, fit))
    }
    /// Compara la fila con el producto con el que coincide y decide qué hacer con ella.
    fn existing_product(
        &mut self,
        n: u32,
        item: &Item,
        hit: &Hit,
        verdict: &mut Verdict,
    ) -> Res<()> {
        let id = hit.id.0;
        let (current, hash): (sales::Product, _) =
            self.stored(sales::PRODUCTS, id, "Producto inexistente")?;
        let can = hit.offered();
        let act = self.decide(n, hit.weak, &can);
        let get = |k: &str| records::product_get(&current, k);
        let all = &self.ix.all;
        let uses = [
            (
                "reference",
                "La referencia",
                all.keyed(mark(&item.reference)).map(|t| t.id),
                self.seen.refs.get(&item.reference),
            ),
            (
                "ext",
                EXT,
                all.coded(mark(&item.ext)).next().map(|t| t.id),
                self.seen.ext.get(&item.ext),
            ),
        ];
        let mut rec = item.rec.clone();
        // La referencia de otro dice de cuál es.
        let other = |key: &str, id| match self.stored(sales::PRODUCTS, id, "") {
            Ok((p, _)) if key == "reference" => {
                let p: sales::Product = p;
                format!("{OTHER} ({})", short(&p.name))
            }
            _ => OTHER.to_owned(),
        };
        self.leave_taken(hit, &get, &mut rec, &uses, &other, verdict);
        let (set, diffs) = patch(
            Kind::Products,
            &get,
            &rec,
            act.or_preview(Action::Update),
            &self.input.policy,
            &["name", "unit", "rate", "active"],
            |k| records::visible(Kind::Products, k),
        );
        let dup = hit.dup(id.to_string(), current.name.clone(), diffs);
        let unchanged = "El catálogo ya tiene estos datos: no hay nada que cambiar.";
        if let Some(set) = verdict.settle(dup, can, act, set, unchanged) {
            let moved = set.iter().any(|(k, _)| k == "reference");
            let op = Op::PatchProduct {
                row: n,
                id,
                hash,
                label: item.label.clone(),
                set,
            };
            if self.emit_change(n, hit, &op, verdict)? && moved {
                self.seen.refs.insert(&item.reference, n)
            }
        }
        Ok(())
    }
}
