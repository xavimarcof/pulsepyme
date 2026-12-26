//! De quién es una fila. La misma regla para los cinco tipos (`docs/interno/importacion.md`, «De quién es una
//! fila»): el CRM solo decide solo cuando es seguro, porque perder o pisar un registro en silencio es peor que preguntar.
//!
//! Cada registro del CRM y cada fila del archivo se reducen a lo mismo (`Thing`): cómo se llama, la clave que es solo
//! suya y la huella de cada dato. Antes de comprobar ninguna fila se lee el archivo entero (`Order`), y así el
//! resultado no depende de en qué orden vengan.
use super::*;
use std::hash::{Hash, Hasher};

/// Un registro. De una oportunidad, su ficha y ella; en lo demás, la segunda parte es 0.
pub(super) type Id = (u64, u64);
const FACTS: usize = 20;
/// Huella de cada dato de un registro o de una fila, en el orden de su `Shape`. Cero es que no consta.
pub(super) type Facts = [u64; FACTS];
/// Los que se llaman igual que se miran para reconocer una fila entre las demás del archivo.
const LOOK: usize = 100;
/// Lo que pesa, al elegir entre registros iguales, que uno sea de otra fila.
const FAR: u32 = 100;
const GIVEN: &str = "el identificador de Mostrador";
/// Y los que tienen la misma clave única o el mismo código: más no son de uno solo.
const FEW: usize = 10;

/// Huella de un dato, escrito como se escriba. Lo que solo tiene signos no dice nada.
pub(super) fn mark(v: &str) -> u64 {
    exact(&fold(v))
}
/// Lo mismo, ya limpio.
pub(super) fn exact(v: &str) -> u64 {
    if v.is_empty() {
        return 0;
    }
    let mut h = std::hash::DefaultHasher::new();
    v.hash(&mut h);
    h.finish().max(1)
}
/// Huella de un importe que se compara con un margen de céntimos (`Shape::sums`).
pub(super) fn sum(v: i64) -> u64 {
    (v as u64) ^ (1 << 63)
}
/// Dos datos que valen por uno, por la posición del primero.
pub(super) enum Pair {
    /// Cualquiera de los dos es el mismo, como los teléfonos.
    Either(usize),
    /// Se compara el primero y, si le falta a alguno, el segundo: la ficha de un cliente y su nombre.
    Instead(usize),
}
/// Los datos de un tipo de registro.
pub(super) struct Shape {
    /// Cómo se nombran. El primero es el identificador externo.
    pub names: &'static [&'static str],
    /// Cómo se nombran su clave natural y la que es solo suya (`Thing`).
    pub key: &'static str,
    pub uniq: &'static str,
    /// Lo que se avisa de una fila nueva que se llama como otra anterior (`{}`).
    pub alike: &'static str,
    /// Cuántos son propios: si no coinciden en uno, no es el mismo.
    pub own: usize,
    /// En qué orden se dice en qué coinciden y en qué no.
    pub say: &'static [usize],
    pub pair: Option<Pair>,
    pub sums: &'static [usize],
}
/// Cómo queda una fila frente a un registro o a otra fila, dato a dato.
#[derive(Clone, Copy, Default)]
pub(super) struct Rel {
    pub same: u32,
    pub other: u32,
    /// Lo trae la fila y al otro le falta.
    pub lacks: u32,
}
impl Rel {
    /// ¿Dice la fila algo que no diga el otro?
    pub fn within(self) -> bool {
        self.other | self.lacks == 0
    }
    pub fn has(self, fact: usize) -> bool {
        self.same >> fact & 1 == 1
    }
    pub fn differs(self, fact: usize) -> bool {
        self.other >> fact & 1 == 1
    }
    /// Los datos de la fila que el otro no tiene o tiene distintos.
    pub fn news(self, shape: &'static Shape) -> impl Iterator<Item = &'static str> {
        let new = self.other | self.lacks;
        let names = shape.names.iter().enumerate();
        names
            .filter(move |(at, _)| new >> at & 1 == 1)
            .map(|n| *n.1)
    }
    /// Sin contar estos datos.
    fn without(self, facts: u32) -> Rel {
        Rel {
            same: self.same & !facts,
            other: self.other & !facts,
            lacks: self.lacks & !facts,
        }
    }
}
impl Shape {
    pub fn rel(&self, row: &Facts, other: &Facts) -> Rel {
        let mut rel = Rel::default();
        let mut skip = usize::MAX;
        for at in 0..self.names.len() {
            if at == skip {
                continue;
            }
            let mut verdict = |x: u64, y: u64| {
                let bit = 1 << at;
                if x == 0 {
                } else if y == 0 {
                    rel.lacks |= bit
                } else if x == y || self.sums.contains(&at) && !apart(x, y) {
                    rel.same |= bit
                } else {
                    rel.other |= bit
                }
            };
            match self.pair {
                Some(Pair::Instead(first)) if first == at => {
                    skip = at + 1;
                    match (row[at], other[at]) {
                        (x, y) if x != 0 && y != 0 => verdict(x, y),
                        _ => verdict(row[at + 1], other[at + 1]),
                    }
                }
                Some(Pair::Either(first)) if first == at => {
                    skip = at + 1;
                    let has = |v: u64| other[at..at + 2].contains(&v);
                    let given = || row[at..at + 2].iter().copied().filter(|v| *v != 0);
                    match given().find(|v| has(*v)) {
                        None => verdict(row[at].max(row[at + 1]), other[at].max(other[at + 1])),
                        Some(v) => {
                            verdict(v, v);
                            if !given().all(has) {
                                rel.lacks |= 1 << at
                            }
                        }
                    }
                }
                _ => verdict(row[at], other[at]),
            }
        }
        rel
    }
    /// ¿Hay algún dato propio que lo contradiga?
    pub fn denied(&self, rel: Rel) -> bool {
        rel.other & ((1 << self.own) - 1) != 0
    }
    /// En qué coinciden, y en qué dato propio no, sin repetir por cuál se han reconocido (`by`).
    pub fn fit(&self, rel: Rel, by: &str) -> Match {
        let named = |at: &usize| !by.contains(self.names[*at]);
        let say = || self.say.iter().copied();
        let rest = (0..self.own).filter(|at| !self.say.contains(at));
        let names = |facts: &mut dyn Iterator<Item = usize>| {
            let facts = facts.filter(named);
            facts.map(|at| self.names[at]).collect::<Vec<_>>()
        };
        Match {
            same: names(&mut say().filter(|at| rel.has(*at))),
            other: names(&mut say().chain(rest).filter(|at| rel.differs(*at))),
        }
    }
}
fn apart(x: u64, y: u64) -> bool {
    let cents = |v: u64| (v ^ (1 << 63)) as i64;
    records::far(cents(x), cents(y))
}
/// En qué coincide una fila con un registro y en qué no, para decirlo.
#[derive(Clone, Default)]
pub(super) struct Match {
    pub same: Vec<&'static str>,
    pub other: Vec<&'static str>,
}
impl Match {
    /// De cada dato, si es el mismo. Los que no traen los dos no dicen nada.
    pub fn of(parts: impl IntoIterator<Item = (&'static str, Option<bool>)>) -> Self {
        let mut found = Match::default();
        for (what, same) in parts {
            match same {
                Some(true) => found.same.push(what),
                Some(false) => found.other.push(what),
                None => {}
            }
        }
        found
    }
}
/// Un registro del CRM o una fila del archivo, con lo que lo distingue de los demás.
#[derive(Clone, Default)]
pub(super) struct Thing {
    pub id: Id,
    /// Su clave natural: cómo se llama y, si es de un cliente, de cuál. No es solo suya.
    pub key: u64,
    /// La que sí lo es: el correo, la referencia o la serie y el número. Cero, si no tiene.
    pub uniq: u64,
    pub facts: Facts,
    /// Cómo se llama, si hace falta compararlo palabra a palabra.
    pub name: String,
}
impl Thing {
    pub fn ext(&self) -> u64 {
        self.facts[0]
    }
    /// Todo lo que dice, menos el código y la clave única, que no siempre se pueden guardar.
    fn whole(&self) -> u64 {
        let mut h = std::hash::DefaultHasher::new();
        (self.key, &self.facts[2..]).hash(&mut h);
        h.finish()
    }
}
/// Posiciones por clave, ordenadas para buscar en ellas.
#[derive(Default)]
struct Keyed(Vec<(u64, u32)>);
impl Keyed {
    fn of(keys: impl Iterator<Item = u64>) -> Self {
        let keys = keys.zip(0..).filter(|(key, _)| *key != 0);
        let mut all: Vec<_> = keys.collect();
        all.sort_unstable();
        Keyed(all)
    }
    fn get(&self, key: u64) -> impl DoubleEndedIterator<Item = usize> + Clone + '_ {
        let from = self.0.partition_point(|k| k.0 < key);
        let to = from + self.0[from..].partition_point(|k| k.0 == key);
        self.0[from..to].iter().map(|k| k.1 as usize)
    }
}
/// Los registros del CRM, o las filas del archivo, por lo que los distingue.
#[derive(Default)]
pub(super) struct Shelf {
    /// En el orden de su identificador.
    pub all: Vec<Thing>,
    key: Keyed,
    uniq: Keyed,
    ext: Keyed,
    whole: Keyed,
}
impl Shelf {
    pub fn of(mut all: Vec<Thing>) -> Self {
        all.sort_by_key(|t| t.id);
        Shelf {
            key: Keyed::of(all.iter().map(|t| t.key)),
            uniq: Keyed::of(all.iter().map(|t| t.uniq)),
            ext: Keyed::of(all.iter().map(Thing::ext)),
            whole: Keyed::of(all.iter().map(Thing::whole)),
            all,
        }
    }
    /// El registro con este identificador.
    pub fn find(&self, id: Id) -> Option<&Thing> {
        let at = self.all.binary_search_by_key(&id, |t| t.id).ok()?;
        self.all.get(at)
    }
    pub fn named(&self, key: u64) -> impl DoubleEndedIterator<Item = &Thing> + Clone + '_ {
        self.key.get(key).map(|at| &self.all[at])
    }
    /// Los que dicen lo mismo que esta fila.
    fn equal(&self, row: &Thing) -> impl Iterator<Item = &Thing> + '_ {
        self.whole.get(row.whole()).map(|at| &self.all[at])
    }
    pub fn keyed(&self, uniq: u64) -> Option<&Thing> {
        self.uniq.get(uniq).next().map(|at| &self.all[at])
    }
    pub fn coded(&self, ext: u64) -> impl DoubleEndedIterator<Item = &Thing> + Clone + '_ {
        self.ext.get(ext).map(|at| &self.all[at])
    }
}
/// Por qué es una fila un registro del CRM, de menos a más seguro.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Rank {
    /// Lleva su código con otro nombre, y lo demás lo confirma o se ha dicho que basta.
    Code,
    /// Se llama igual y nada la contradice.
    Soft,
    /// Tiene su clave única.
    Unique,
    /// Lleva su código y se llama igual.
    Own,
    /// Es igual en todo lo que trae.
    Exact,
    /// Trae su identificador de Mostrador.
    Given,
}
#[derive(Clone, Copy)]
pub(super) struct Tie {
    pub id: Id,
    pub by: &'static str,
    pub rank: Rank,
}
impl Tie {
    /// Si además es igual en todo lo que trae la fila, no hay otro que encaje mejor.
    pub fn new(id: Id, by: &'static str, rank: Rank, rel: Rel) -> Self {
        let rank = if rel.within() { Rank::Exact } else { rank };
        Tie { id, by, rank }
    }
    pub fn given(id: Id) -> Self {
        Tie {
            id,
            by: GIVEN,
            rank: Rank::Given,
        }
    }
}
/// Lo que se sabe de una fila antes de comprobar ninguna. Va en la misma posición que su `Thing`, que lleva en
/// `id` su número y, si es una oportunidad, la ficha de su cliente.
#[derive(Default)]
pub(super) struct Sketch {
    /// No entra: la han quitado, es un adorno o se ha elegido omitirla.
    pub out: bool,
    pub failed: bool,
    /// Coincide con algo que la persona no ve, y no entra.
    pub shut: bool,
    /// El registro cuyo identificador de Mostrador trae.
    pub own: Option<Id>,
    pub tie: Option<Tie>,
    pub who: Option<Box<clients::Who>>,
}
/// Otra fila del archivo que encaja mejor con el registro de esta.
#[derive(Clone, Copy)]
pub(super) struct Rival {
    pub row: u32,
    /// Son la misma: esta la repite. Si no, son dos y solo una puede ser el registro.
    pub twin: bool,
}
/// Registro del CRM con el que coincide una fila y dato por el que coincide.
#[derive(Clone)]
pub(super) struct Hit {
    pub id: Id,
    pub by: &'static str,
    /// No es seguro: nunca se fusionan sin decisión.
    pub weak: bool,
    /// Aparte repetiría una clave que solo puede tener uno, o el registro entero.
    pub fixed: bool,
    /// Lo dice su identificador externo y nada más.
    pub code: bool,
    /// Con la casilla «Cada registro tiene su propio ID externo» sería seguro.
    pub settles: bool,
    pub rival: Option<Rival>,
    pub fit: Match,
}
impl Hit {
    pub fn sure(id: Id, by: &'static str) -> Self {
        Hit {
            id,
            by,
            weak: false,
            fixed: false,
            code: false,
            settles: false,
            rival: None,
            fit: Match::default(),
        }
    }
    pub fn like(id: Id, by: &'static str, fit: Match) -> Self {
        Hit {
            weak: true,
            fit,
            ..Hit::sure(id, by)
        }
    }
    pub fn code(id: Id, fit: Match, settles: bool) -> Self {
        Hit {
            code: true,
            settles,
            ..Hit::like(id, BY_EXT, fit)
        }
    }
    /// ¿Se conserva su código aunque la fila traiga otro? Si es seguro por lo demás; con su identificador de Mostrador,
    /// se corrige como cualquier dato.
    pub fn keeps(&self) -> bool {
        !self.weak && self.by != GIVEN
    }
    /// Lo que se puede hacer con la fila: aparte, si no repite una clave que es de uno solo; cambiar el registro, si
    /// no es otra fila.
    pub fn offered(&self) -> Vec<Action> {
        let mut can = Action::offered(self.weak);
        let taken = self.rival.is_some_and(|r| !r.twin);
        can.retain(|a| match a {
            Action::Create => !self.fixed,
            Action::Fill | Action::Update => !taken,
            Action::Skip | Action::Review => true,
        });
        can
    }
    /// Lo que se enseña de la coincidencia: el registro (`id`, `label`) y lo que cambiaría.
    pub fn dup(&self, id: String, label: String, diffs: Vec<Shown>) -> Dup {
        Dup {
            id,
            label,
            by: self.by.into(),
            also: listed(&self.fit.same, " y en "),
            but: listed(&self.fit.other, " ni en "),
            weak: self.weak,
            code: self.code,
            settles: self.settles,
            row: 0,
            diffs,
        }
    }
}
/// «el número, en la fecha ni en el total».
pub(super) fn listed(parts: &[&str], last: &str) -> String {
    match parts {
        [rest @ .., end] if !rest.is_empty() => format!("{}{last}{end}", rest.join(", en ")),
        _ => parts.concat(),
    }
}
/// El dato `key` de una fila, si lo trae.
pub(super) fn given(rec: &[(String, String)], key: &str) -> String {
    let found = rec.iter().find(|(k, _)| k == key);
    found.map_or_else(String::new, |(_, v)| v.clone())
}
/// Lo que queda por hacer con una fila cuando ya se sabe qué es.
pub(super) enum Known {
    /// Nada: ya lo dice el veredicto.
    Settled,
    /// Compararla con este registro.
    Hit(Hit),
    New,
}
/// Qué es cada fila frente a las demás del archivo. Una que entra no es la repetida de nadie, y a ella apuntan las que lo
/// son: ninguna apunta a otra que tampoco entra, ni a sí misma.
#[derive(Clone, Copy, Default)]
enum Spot {
    #[default]
    Unread,
    /// Entra o es un registro del CRM. Si otra lleva ya su clave única, cuál.
    Enters(Option<usize>),
    /// Es la misma que esta.
    Repeats(usize),
    /// Lleva la clave única de esta sin ser la misma, y solo cabe una.
    Clash(usize),
}
/// Qué es una fila.
enum Fate {
    /// Un registro del CRM, o puede serlo.
    Known(Hit),
    /// La misma que otra fila que entra, y en qué no coinciden.
    Repeats {
        by: &'static str,
        row: u32,
        but: Vec<&'static str>,
    },
    /// Otra distinta que lleva la clave única de una fila que entra: no caben las dos.
    Clash { row: u32, fit: Match },
    /// Nueva. Si hay una fila anterior que se llama igual, cuál.
    New(Option<String>),
}
/// Lo que dice el archivo entero.
#[derive(Default)]
pub(super) struct Order {
    pub rows: Shelf,
    pub notes: Vec<Sketch>,
    /// Códigos que llevan filas distintas, como una columna «Código» con la serie: no dicen de quién son.
    loose: HashSet<u64>,
    /// Códigos que el archivo ha repartido de nuevo, como un número de línea: el registro que lo tenía es otra fila,
    /// con otro.
    moved: HashSet<u64>,
    /// Filas que son cada registro del CRM.
    claims: HashMap<Id, Vec<u32>>,
    /// En la misma posición que `rows`.
    spots: Vec<Spot>,
}
impl Order {
    pub fn at(&self, n: u32) -> Option<usize> {
        let rows = &self.rows.all;
        rows.binary_search_by_key(&u64::from(n), |t| t.id.0).ok()
    }
    /// ¿Lo lleva el archivo en registros distintos?
    pub fn shared(&self, ext: u64) -> bool {
        self.loose.contains(&ext)
    }
    fn vague(&self, ext: u64) -> bool {
        self.loose.contains(&ext) || self.moved.contains(&ext)
    }
    /// ¿Es otra fila este registro? Cuentan también las excluidas, para que quitar una no cambie a quién va otra.
    pub fn claimed(&self, id: Id, at: usize) -> bool {
        let rows = self.claims.get(&id).into_iter().flatten();
        rows.into_iter().any(|row| *row as usize != at)
    }
    fn number(&self, at: usize) -> u32 {
        self.rows.all[at].id.0 as u32
    }
    /// ¿Entra esta fila, si nada más lo impide?
    fn stands(&self, at: usize) -> bool {
        let note = &self.notes[at];
        !(note.out || note.failed || note.shut)
    }
    /// ¿Entra, y no como otra?
    fn enters(&self, at: usize) -> bool {
        self.stands(at) && matches!(self.spots[at], Spot::Enters(_))
    }
}
impl Job<'_> {
    pub(super) fn shape(&self) -> &'static Shape {
        match self.input.kind {
            Kind::Clients => &clients::SHAPE,
            Kind::Products => &products::SHAPE,
            Kind::Deals => &deals::SHAPE,
            Kind::Projects => &projects::SHAPE,
            Kind::Invoices => &invoices::SHAPE,
        }
    }
    /// Lee el archivo entero antes de comprobarlo.
    pub(super) fn read_order(&mut self) -> Res<()> {
        let (mut rows, mut notes) = (vec![], vec![]);
        for row in lines(self.input)? {
            let (n, cells) = row?;
            if self.blank(n, &cells) {
                continue;
            }
            let mut r = Row::new(self.input, self.pos, n, &cells);
            let mut sketch = Sketch::default();
            let mut thing = match self.input.kind {
                Kind::Clients => self.card_thing(&mut r, &mut sketch),
                Kind::Products => self.product_thing(&mut r, &mut sketch),
                Kind::Deals => self.deal_thing(&mut r, &mut sketch),
                Kind::Projects => self.project_thing(&mut r, &mut sketch),
                Kind::Invoices => self.invoice_thing(&mut r, &mut sketch),
            };
            thing.id.0 = n.into();
            sketch.failed = r.failed();
            sketch.out |= self.left_out(n, &cells);
            rows.push(thing);
            notes.push(sketch)
        }
        self.order.rows = Shelf::of(rows);
        self.order.notes = notes;
        self.read_codes();
        // Primero lo que trae su identificador de Mostrador, luego lo que se reconoce sin el código y después, con lo que
        // queda libre, lo que solo dice él.
        let all = 0..self.order.notes.len();
        let given = all.clone().map(|at| (at, self.order.notes[at].tie));
        self.claim(given.collect());
        for at in all.clone() {
            if self.order.notes[at].tie.is_none() {
                self.claim(vec![(at, self.natural(at))])
            }
        }
        let rest = all.filter(|at| self.order.notes[*at].tie.is_none());
        self.claim(rest.map(|at| (at, self.told(at))).collect());
        self.read_spots();
        Ok(())
    }
    /// Qué es cada fila frente a las demás. Primero las que son un registro del CRM, luego las que ninguna otra dice
    /// enteras, en su orden, y al final las demás, de la que más dice a la que menos: cuando le toca a una, ya se sabe si
    /// entran todas las que podrían ser ella.
    fn read_spots(&mut self) {
        let all = 0..self.order.notes.len();
        self.order.spots = vec![Spot::Unread; all.len()];
        // Las filas de un proyecto lo forman entre todas (`projects`).
        let group = self.input.kind == Kind::Projects;
        let turn = |at: usize| {
            if group || self.settled(at) {
                return (0, std::cmp::Reverse(0), at);
            }
            match self.wider(at, |other| self.order.stands(other)) {
                None => (1, std::cmp::Reverse(0), at),
                Some(_) => (2, std::cmp::Reverse(self.said(at)), at),
            }
        };
        let mut turns: Vec<_> = all.map(turn).collect();
        turns.sort_unstable();
        for (turn, _, at) in turns {
            self.order.spots[at] = match turn {
                0 => Spot::Enters(None),
                _ => self.spot(at),
            }
        }
    }
    /// ¿Es un registro del CRM y no otra fila mejor que ella?
    fn settled(&self, at: usize) -> bool {
        let tie = self.order.notes[at].tie;
        tie.is_some_and(|tie| self.rival(at, tie).is_none_or(|rival| rival.twin))
    }
    fn spot(&self, at: usize) -> Spot {
        let same = self.wider(at, |other| self.order.enters(other));
        if let Some(other) = same.or_else(|| self.chosen(at)) {
            return Spot::Repeats(other);
        }
        match self.clash(at) {
            Some(other) if self.order.notes[at].tie.is_none() && self.doubt(at).is_none() => {
                Spot::Clash(other)
            }
            clash => Spot::Enters(clash),
        }
    }
    /// Apunta de qué registro es cada fila.
    fn claim(&mut self, ties: Vec<(usize, Option<Tie>)>) {
        for (at, tie) in ties {
            self.order.notes[at].tie = tie;
            if let Some(tie) = tie {
                let rows = self.order.claims.entry(tie.id).or_default();
                rows.push(at as u32)
            }
        }
    }
    /// Los códigos que no dicen de quién es una fila.
    fn read_codes(&mut self) {
        let rows = &self.order.rows;
        let (mut loose, mut moved) = (HashSet::new(), HashSet::new());
        for (at, row) in rows.all.iter().enumerate() {
            let ext = row.ext();
            if ext == 0 || loose.contains(&ext) {
                continue;
            }
            let mut earlier = rows.ext.get(ext).take_while(|other| *other < at).take(FEW);
            if earlier.any(|other| !(self.kin(at, other) && self.kin(other, at))) {
                loose.insert(ext);
                continue;
            }
            let elsewhere = |known: &Thing| {
                let mut rows = rows.named(known.key).take(LOOK);
                known.key != row.key && rows.any(|r| r.ext() != 0 && r.ext() != ext)
            };
            if self.ix.all.coded(ext).any(elsewhere) {
                moved.insert(ext);
            }
        }
        (self.order.loose, self.order.moved) = (loose, moved);
    }
    /// ¿Son la misma dos filas con el mismo código?
    fn kin(&self, at: usize, other: usize) -> bool {
        let (rows, notes) = (&self.order.rows.all, &self.order.notes);
        let (a, b) = (&rows[at], &rows[other]);
        match (self.input.kind, &notes[at].who, &notes[other].who) {
            (Kind::Clients, Some(a), Some(b)) => a.beside(b).proven,
            (Kind::Products, ..) => {
                a.key == b.key && (a.uniq == 0 || b.uniq == 0 || a.uniq == b.uniq)
            }
            _ => a.key == b.key,
        }
    }
    pub(super) fn row(&self, at: usize) -> &Thing {
        &self.order.rows.all[at]
    }
    /// Cómo queda una fila frente a un registro del CRM. No cuentan los códigos que no dicen de quién son, ni lo que
    /// al registro le falta porque ya era de otro.
    pub(super) fn against(&self, at: usize, known: &Thing) -> Rel {
        let (row, all) = (self.row(at), &self.ix.all);
        let vague = self.order.vague(row.ext()) || self.order.vague(known.ext());
        let coded = |id: Id| known.ext() == 0 && all.coded(row.ext()).any(|t| t.id != id);
        let mut skip = u32::from(vague || row.ext() != known.ext() && coded(known.id));
        match self.input.kind {
            Kind::Clients => skip |= u32::from(!self.mail_counts(at, known)) << clients::MAIL,
            Kind::Products => {
                let owner = all.keyed(row.uniq).filter(|_| known.uniq == 0);
                skip |= u32::from(owner.is_some()) << products::REF
            }
            Kind::Deals | Kind::Projects | Kind::Invoices => {}
        }
        self.shape().rel(&row.facts, &known.facts).without(skip)
    }
    /// ¿Ve la persona este registro?
    fn shown(&self, known: &Thing) -> bool {
        let id = known.id.0;
        match self.input.kind {
            Kind::Clients => self.ix.reach(id) != index::Reach::Hidden,
            Kind::Deals => self.ix.deals_reach(id) != index::Reach::Hidden,
            Kind::Products | Kind::Projects | Kind::Invoices => true,
        }
    }
    /// De los registros que se llaman como la fila, el que es ella: el que lleva su código, el que ya dice todo lo
    /// que trae o el único que nada contradice (`soft`, si basta con eso).
    pub(super) fn namesake(
        &self,
        at: usize,
        by: &'static str,
        soft: impl Fn(&Thing, Rel) -> bool,
    ) -> Option<Tie> {
        let (row, all, shape) = (self.row(at), &self.ix.all, self.shape());
        let is = |known: &&Thing| known.key == row.key && self.shown(known);
        let own = all.coded(row.ext()).rfind(is);
        let own = own.map(|t| Tie::new(t.id, BY_EXT, Rank::Own, self.against(at, t)));
        // Un código que el archivo desmiente no manda sobre el registro que ya es igual.
        if own.is_some() && !self.order.vague(row.ext()) {
            return own;
        }
        let tie = |id, rank| Some(Tie { id, by, rank });
        let (mut whole, mut free): (Option<(u32, Id)>, Option<Id>) = (None, None);
        let (mut found, mut many) = (0, false);
        // Primero los que no dicen nada más, que se encuentran sin mirarlos todos.
        for known in all.equal(row).chain(all.named(row.key)).filter(is) {
            let rel = self.against(at, known);
            if rel.within() {
                let far = self.farness(at, known);
                if whole.is_none_or(|best| far < best.0) {
                    whole = Some((far, known.id))
                }
                found += 1;
                if far == 0 || found > LOOK {
                    break;
                }
            } else if !shape.denied(rel) && soft(known, rel) && free != Some(known.id) {
                many |= free.is_some();
                free = Some(known.id)
            }
        }
        let whole = whole.map(|(_, id)| Tie {
            id,
            by: own.filter(|own| own.id == id).map_or(by, |own| own.by),
            rank: Rank::Exact,
        });
        let soft = free.filter(|_| !many).and_then(|id| tie(id, Rank::Soft));
        whole.or(own).or(soft)
    }
    /// Entre los registros que ya dicen todo lo que trae la fila, el suyo es el que menos dice de más y no es ya otra ni
    /// lleva el código de otra.
    fn farness(&self, at: usize, known: &Thing) -> u32 {
        let row = self.row(at);
        let coded = row.ext() != 0 && known.ext() != 0 && row.ext() != known.ext();
        let rows = self.order.claims.get(&known.id).into_iter().flatten();
        let mut rows = rows.take(FEW).map(|row| *row as usize);
        let taken = rows.any(|other| !self.yields(at, other) && !self.yields(other, at));
        let facts = row.facts.iter().zip(&known.facts).take(self.shape().own);
        let more = facts
            .filter(|(mine, its)| **mine == 0 && **its != 0)
            .count();
        more as u32 + if coded || taken { FAR } else { 0 }
    }
    /// El registro que es la fila sin preguntar, por algo más que su código.
    fn natural(&self, at: usize) -> Option<Tie> {
        if let Some(tie) = self.order.notes[at].tie {
            return Some(tie);
        }
        match self.input.kind {
            Kind::Clients => self.natural_card(at),
            Kind::Products => self.natural_product(at),
            Kind::Deals => self.natural_deal(at),
            Kind::Projects => self.natural_project(at),
            Kind::Invoices => self.natural_invoice(at),
        }
    }
    /// El que lleva su código, si vale para reconocerlo y lo demás lo confirma o se ha dicho que basta.
    fn told(&self, at: usize) -> Option<Tie> {
        let id = self.trusted(at)?;
        // Aunque se haya dicho que basta, no si se llama como otro o tiene su clave: puede ser cualquiera de los dos.
        let keyed = self.ix.all.keyed(self.row(at).uniq);
        let mut others = self.named(at).map(|n| n.0).chain(keyed);
        let other = others.any(|known| known.id != id && self.shown(known));
        let own_ids = self.input.policy.own_ids && !other;
        let proven = match self.input.kind {
            Kind::Clients => return self.told_card(at, id, own_ids),
            Kind::Products => self.renamed_product(at, id),
            Kind::Deals => self.renamed_deal(at, id),
            Kind::Projects => false,
            Kind::Invoices => self.redated_invoice(at, id),
        };
        (proven || own_ids).then_some(Tie {
            id,
            by: BY_EXT,
            rank: Rank::Code,
        })
    }
    /// El registro que lleva el código de la fila, si ni el archivo lo reparte entre varias ni es ya otra.
    pub(super) fn trusted(&self, at: usize) -> Option<Id> {
        let ext = self.row(at).ext();
        let id = self.coded(at)?;
        (!self.order.shared(ext) && !self.order.claimed(id, at)).then_some(id)
    }
    /// El que lleva su código, se fíe uno de él o no. De varios, el de su mismo cliente.
    pub(super) fn coded(&self, at: usize) -> Option<Id> {
        let row = self.row(at);
        let all = self.ix.all.coded(row.ext());
        let own = |t: &&Thing| t.id.1 != 0 && t.id.0 == row.id.1;
        let shown = |t: &&Thing| self.shown(t);
        let mine = all.clone().rfind(own).or(all.clone().rfind(shown));
        mine.or(all.last()).map(|t| t.id)
    }
    /// ¿Dice la fila menos que esta otra, o lo mismo? De dos iguales, la que repite es la segunda.
    fn inside(&self, at: usize, other: usize) -> bool {
        let shape = self.shape();
        let (a, b) = (&self.row(at).facts, &self.row(other).facts);
        at != other && shape.rel(a, b).within() && (other < at || !shape.rel(b, a).within())
    }
    /// ¿Le deja a esta otra el registro que podría ser de las dos? Si dice menos, también sin contar los códigos que no
    /// dicen de quién son.
    fn yields(&self, at: usize, other: usize) -> bool {
        let (a, b) = (self.row(at), self.row(other));
        let vague = self.order.vague(a.ext()) || self.order.vague(b.ext());
        let within = |a: &Thing, b: &Thing| {
            let rel = self.shape().rel(&a.facts, &b.facts);
            rel.without(1).within()
        };
        self.inside(at, other) || vague && within(a, b) && !within(b, a)
    }
    /// ¿Dicen su identificador de Mostrador, su clave única o su código que son la misma?
    fn bound(&self, at: usize, other: usize) -> Option<&'static str> {
        let (a, b) = (self.row(at), self.row(other));
        let given = |at: usize| self.order.notes[at].tie.filter(|t| t.rank == Rank::Given);
        if let (Some(mine), Some(its)) = (given(at), given(other)) {
            return (mine.id == its.id).then_some(mine.by);
        }
        if a.uniq != 0 && a.uniq == b.uniq && self.agree(at, other) {
            return Some(self.shape().uniq);
        }
        let coded = a.ext() != 0 && a.ext() == b.ext() && !self.order.shared(a.ext());
        (coded && self.kin(at, other)).then_some(BY_EXT)
    }
    /// ¿Pueden ser la misma dos filas con la misma clave única?
    fn agree(&self, at: usize, other: usize) -> bool {
        let (row, other_row) = (self.row(at), self.row(other));
        let shared = u32::from(self.order.shared(row.ext()));
        let rel = self
            .shape()
            .rel(&row.facts, &other_row.facts)
            .without(shared);
        match self.input.kind {
            Kind::Clients => {
                let notes = &self.order.notes;
                match (&notes[at].who, &notes[other].who) {
                    (Some(a), Some(b)) => a.beside(b).near,
                    _ => false,
                }
            }
            // Con otro nombre son dos, y la referencia se la queda la primera.
            Kind::Products => row.key == other_row.key,
            Kind::Invoices => invoices::agree(rel),
            Kind::Deals | Kind::Projects => true,
        }
    }
    /// Cuántos datos trae la fila.
    fn said(&self, at: usize) -> usize {
        self.row(at).facts.iter().filter(|f| **f != 0).count()
    }
    /// La fila que dice todo lo que dice esta, de las que valen (`fits`).
    fn wider(&self, at: usize, fits: impl Fn(usize) -> bool) -> Option<usize> {
        let (rows, row) = (&self.order.rows, self.row(at));
        let equal = rows.whole.get(row.whole()).take(LOOK);
        let named = rows.key.get(row.key).take(LOOK);
        equal
            .chain(named)
            .filter(|other| fits(*other) && self.inside(at, *other))
            .max_by_key(|other| (self.said(*other), std::cmp::Reverse(*other)))
    }
    /// La primera fila que entra y es la misma por su clave única o su código. Si esta lleva el código de un registro y
    /// la otra no, primero hay que ver si es ese.
    fn chosen(&self, at: usize) -> Option<usize> {
        let (rows, row) = (&self.order.rows, self.row(at));
        let own = self.trusted(at).is_some();
        let coded = rows.ext.get(row.ext()).take(FEW);
        let bound = rows.uniq.get(row.uniq).take(FEW).chain(coded);
        let bound = bound.filter(|other| {
            let elsewhere = own && self.row(*other).ext() != row.ext();
            *other != at && !elsewhere && self.order.enters(*other)
        });
        bound.filter(|other| self.bound(at, *other).is_some()).min()
    }
    /// ¿Llevan su clave única otras filas que se llaman de otra manera?
    pub(super) fn divided(&self, at: usize) -> bool {
        let row = self.row(at);
        let mut same = self.order.rows.uniq.get(row.uniq).take(LOOK);
        same.any(|other| self.row(other).key != row.key)
    }
    /// ¿Son del mismo proyecto? Varias filas forman uno.
    pub(super) fn grouped(&self, at: usize, other: usize) -> bool {
        let (a, b) = (self.row(at), self.row(other));
        let apart = a.ext() != 0 && b.ext() != 0 && a.ext() != b.ext();
        self.input.kind == Kind::Projects && a.key == b.key && !apart
    }
    /// La fila que encaja mejor que esta con su registro. A una le cede el sitio la que dice menos y, si no, la que lo
    /// reconoce por menos. Si ninguna lo es más, no se sabe cuál de las dos es.
    fn rival(&self, at: usize, tie: Tie) -> Option<Rival> {
        let claims = self.order.claims.get(&tie.id)?;
        let mut best: Option<(bool, Rank, usize)> = None;
        for other in claims.iter().map(|row| *row as usize) {
            let Some(its) = self.order.notes[other].tie else {
                continue;
            };
            // Una con errores no puede cambiarlo en lugar de la que es la misma.
            let (note, bound) = (&self.order.notes[other], self.bound(at, other).is_some());
            if other == at || note.out || note.failed && bound || self.grouped(at, other) {
                continue;
            }
            let twin = self.order.stands(other) && self.inside(at, other);
            let wins = twin
                || !self.yields(other, at) && {
                    let even = its.rank == tie.rank && !bound;
                    let even = even && tie.rank <= Rank::Soft;
                    its.rank > tie.rank || even || its.rank == tie.rank && other < at
                };
            let found = (twin, its.rank, other);
            if wins && best.is_none_or(|b| (found.0, found.1) > (b.0, b.1)) {
                best = Some(found)
            }
            if twin {
                break;
            }
        }
        best.map(|(twin, _, other)| Rival {
            row: self.order.number(other),
            twin: twin || self.bound(at, other).is_some(),
        })
    }
    /// De quién es la fila `n`, con lo que haya que avisar. Es la única puerta: todos los tipos preguntan aquí.
    pub(super) fn known(&self, n: u32, verdict: &mut Verdict) -> Known {
        let shape = self.shape();
        match self.fate(n) {
            Fate::Known(hit) => {
                match hit.rival {
                    Some(rival) if !rival.twin => verdict.note(format!(
                        "La fila {} de este archivo encaja mejor con ese registro: esta no lo cambiará.",
                        rival.row
                    )),
                    _ if hit.fixed && hit.weak => {
                        let spot = self.order.at(n).map(|at| self.order.spots[at]);
                        verdict.note(match spot {
                            Some(Spot::Enters(Some(row))) => {
                                used_key(shape, self.order.number(row))
                            }
                            _ => format!("No se puede crear aparte: en el CRM ya está {}.", shape.uniq),
                        })
                    }
                    _ => {}
                }
                return Known::Hit(hit);
            }
            Fate::Repeats { by, row, but } => verdict.repeated(by, row, &but),
            Fate::Clash { row, fit } => {
                let can = vec![Action::Skip];
                let act = self.decide(n, true, &can);
                let dup = Hit::like((0, 0), shape.uniq, fit);
                let dup = Dup {
                    row,
                    ..dup.dup(String::new(), Dup::earlier("", row).label, vec![])
                };
                verdict.create_anyway(dup, can, act);
                verdict.note(used_key(shape, row))
            }
            Fate::New(None) => return Known::New,
            Fate::New(Some(alike)) => {
                verdict.note(alike);
                return Known::New;
            }
        }
        Known::Settled
    }
    /// Qué es la fila `n`.
    fn fate(&self, n: u32) -> Fate {
        let Some(at) = self.order.at(n) else {
            return Fate::New(None);
        };
        let tie = self.order.notes[at].tie;
        let rival = tie.and_then(|tie| self.rival(at, tie));
        if let Some(tie) = tie.filter(|_| rival.is_none_or(|r| r.twin)) {
            return Fate::Known(Hit {
                rival,
                fixed: tie.rank >= Rank::Exact,
                ..Hit::sure(tie.id, tie.by)
            });
        }
        let shape = self.shape();
        let rel = |other: usize| shape.rel(&self.row(at).facts, &self.row(other).facts);
        let clash = match self.order.spots[at] {
            Spot::Repeats(other) => {
                let by = self.bound(at, other).unwrap_or(shape.key);
                let but = rel(other).news(shape).filter(|name| *name != by);
                return Fate::Repeats {
                    by,
                    row: self.order.number(other),
                    but: but.collect(),
                };
            }
            Spot::Clash(other) => {
                return Fate::Clash {
                    row: self.order.number(other),
                    fit: shape.fit(rel(other), shape.uniq),
                };
            }
            Spot::Enters(clash) => clash,
            Spot::Unread => None,
        };
        let lost = || {
            Some(Hit {
                rival,
                ..Hit::like(tie?.id, tie?.by, Match::default())
            })
        };
        match self.doubt(at).or_else(lost) {
            // Aparte no puede repetir la clave única de otra fila.
            Some(hit) => Fate::Known(Hit {
                fixed: hit.fixed || clash.is_some(),
                ..hit
            }),
            None => Fate::New(self.alike(at)),
        }
    }
    /// Otra fila que entra con su clave única, si solo cabe una con ella. Un producto entra sin su referencia.
    fn clash(&self, at: usize) -> Option<usize> {
        if self.input.kind != Kind::Invoices {
            return None;
        }
        let rows = self.order.rows.uniq.get(self.row(at).uniq);
        rows.take(LOOK)
            .find(|other| *other != at && self.order.enters(*other))
    }
    /// Lo que se avisa de una fila nueva, si una anterior que entra se llama igual.
    fn alike(&self, at: usize) -> Option<String> {
        let rows = self.order.rows.key.get(self.row(at).key).take(LOOK);
        // Dos productos con referencia ya dicen que son dos.
        let bare = |other: usize| {
            let refs = [at, other].iter().any(|row| self.row(*row).uniq != 0);
            self.input.kind != Kind::Products || !refs
        };
        let shape = self.shape();
        let clients = self.input.kind == Kind::Clients;
        rows.filter(|o| *o < at && self.order.enters(*o) && bare(*o))
            .find_map(|other| {
                let rel = shape.rel(&self.row(at).facts, &self.row(other).facts);
                let row = self.order.number(other);
                match clients {
                    true => clients::alike_note(rel, row),
                    false => Some(shape.alike.replace("{}", &row.to_string())),
                }
            })
    }
    /// El registro del CRM que podría ser la fila.
    fn doubt(&self, at: usize) -> Option<Hit> {
        let hit = match self.input.kind {
            Kind::Clients => self.doubtful_card(at),
            Kind::Products => self.doubtful_product(at),
            Kind::Deals => self.doubtful_deal(at),
            Kind::Projects => self.doubtful_project(at),
            Kind::Invoices => self.doubtful_invoice(at),
        }?;
        // Si ya es otra fila, esta no lo cambia.
        let rows = self.order.claims.get(&hit.id).into_iter().flatten();
        let mut rows = rows.map(|row| *row as usize);
        let taken = rows.find(|row| *row != at && !self.order.notes[*row].out);
        let rival = taken.map(|row| Rival {
            row: self.order.number(row),
            twin: false,
        });
        Some(Hit { rival, ..hit })
    }
    /// Los que se llaman como la fila, sin las personas que a la vista está que son otras.
    fn named(&self, at: usize) -> impl Iterator<Item = (&Thing, Rel)> {
        let clients = self.input.kind == Kind::Clients;
        let known = self.ix.all.named(self.row(at).key);
        let known = known.filter(|t| self.shown(t));
        let known = known.map(move |t| (t, self.against(at, t)));
        known.filter(move |(_, rel)| !clients || !clients::homonym(*rel))
    }
    /// De los que se llaman como la fila sin serlo, el que más se le parece: el que no es ya otra y en más coincide.
    pub(super) fn nearest(&self, at: usize) -> Option<(&Thing, Rel)> {
        self.named(at).max_by_key(|(t, rel)| {
            let bare = t.ext() == 0 && self.row(at).ext() != 0;
            let free = !self.order.claimed(t.id, at);
            (free, bare, rel.same.count_ones(), std::cmp::Reverse(t.id))
        })
    }
}
/// Por qué no se crea aparte una fila cuya clave única ya lleva otra.
fn used_key(shape: &Shape, row: u32) -> String {
    format!(
        "No se puede crear aparte: ya usa {} la fila {row}.",
        shape.uniq
    )
}
