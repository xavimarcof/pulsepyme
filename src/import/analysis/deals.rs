//! Oportunidades de venta, siempre dentro de la ficha de un cliente.
use super::clients::HIDDEN;
use super::index::Reach;
use super::*;

const BY_NAME: &str = "el cliente y el nombre";

/// Lo que cabe en las observaciones.
const NOTES: usize = 2000;
const NAME: usize = 4;
/// Los datos de una oportunidad en el orden de `SHAPE`, con la columna que los trae. El cliente va aparte.
const KEYS: [(&str, &str); 9] = [
    ("ext", "id_externo"),
    ("", "cliente"),
    ("amount", "importe"),
    ("close", "cierre"),
    ("name", "nombre"),
    ("status", "estado"),
    ("prob", "probabilidad"),
    ("owner", "responsable"),
    ("notes", "observaciones"),
];
pub(super) static SHAPE: Shape = Shape {
    names: &[
        BY_EXT,
        "el cliente",
        "el importe",
        "la fecha de cierre",
        "el nombre",
        "el estado",
        "la probabilidad",
        "el responsable",
        "las observaciones",
    ],
    key: BY_NAME,
    uniq: "",
    alike: "El cliente y el nombre coinciden con los de la fila {} de este archivo. Comprueba que no sea la misma oportunidad.",
    own: NAME,
    say: &[1, NAME, 2, 3],
    pair: None,
    sums: &[],
};
/// Lo que distingue a una oportunidad: su clave es el cliente (su ficha o, si aún no la tiene, cómo se le cita) y el
/// nombre.
pub(super) fn thing(id: Id, client: &str, get: impl Fn(&str) -> String) -> Thing {
    let mut facts = Facts::default();
    for (fact, (key, _)) in facts.iter_mut().zip(KEYS) {
        *fact = mark(&match key {
            "" => client.to_owned(),
            "amount" | "prob" => nonzero(get(key)),
            _ => get(key),
        })
    }
    Thing {
        id,
        key: exact(&format!("{}|{}", facts[1], facts[NAME])),
        facts,
        ..Thing::default()
    }
}
/// Lo que trae una fila de su oportunidad. El cliente se busca aparte.
struct Terms {
    name: String,
    amount: i64,
    status: Option<DealStatus>,
    prob: i64,
    close: String,
    owner: String,
    notes: String,
    ext: String,
    /// Identificador de PulsePyme, si el archivo es una exportación nuestra.
    own: String,
}
impl Terms {
    fn read(r: &mut Row) -> Self {
        let name = r.needed("nombre", "Falta el nombre de la oportunidad.");
        let amount = r.money("importe", false).unwrap_or(0);
        if amount < 0 {
            r.error("importe", "Importe estimado: no puede ser negativo.".into())
        }
        Terms {
            name,
            amount,
            status: r.choice("estado", deal_state, "Abierta, Ganada o Perdida"),
            prob: r.typed("probabilidad", false, values::percent).unwrap_or(0),
            close: r.date("cierre", false),
            owner: r.user("responsable"),
            notes: r.text("observaciones"),
            ext: r.id("id_externo"),
            own: r.text("id_crm"),
        }
    }
    /// Solo los datos que el archivo trae.
    fn rec(&self, r: &Row) -> Set {
        let mut rec: Set = vec![("name".into(), self.name.clone())];
        let status = self.status.map_or(String::new(), |s| s.to_string());
        r.collect(
            &mut rec,
            [
                ("status", "estado", status),
                ("amount", "importe", nonzero(self.amount.to_string())),
                ("prob", "probabilidad", nonzero(self.prob.to_string())),
                ("close", "cierre", self.close.clone()),
                ("owner", "responsable", self.owner.clone()),
                ("notes", "observaciones", self.notes.clone()),
                ("ext", "id_externo", self.ext.clone()),
            ],
        );
        rec
    }
}
/// Oportunidad leída de una fila. `rec` lleva solo los datos que el archivo trae.
struct Sale {
    ext: String,
    own: String,
    /// Estado con el que nace si es nueva.
    status: DealStatus,
    client: Target,
    label: String,
    rec: Set,
    /// Lo que no cabe en su campo y, en una oportunidad nueva, se anota en las observaciones.
    extra: String,
}
impl Job<'_> {
    pub(super) fn deals(&mut self, r: &mut Row) -> Res<(String, Verdict)> {
        let sale = self.read_deal(r)?;
        if r.failed() || sale.client == Target::None {
            return Ok((sale.label, Verdict::error()));
        }
        let mut verdict = Verdict::new_record();
        if !sale.own.is_empty() && self.own_deal(&sale.own).is_none() {
            verdict.note(format!(
                "ID PulsePyme: «{}» no corresponde a ninguna oportunidad y se ignora.",
                short(&sale.own)
            ))
        }
        match self.known(r.n, &mut verdict) {
            Known::Settled => return Ok((sale.label, verdict)),
            Known::New => {}
            Known::Hit(hit) => {
                let reach = self.ix.reach(hit.id.0);
                if hit.code && !hit.settles {
                    verdict.note("Su cliente ya tiene otra oportunidad con este nombre y con su propio identificador externo.")
                }
                if reach == Reach::Open {
                    self.existing_deal(r.n, &sale, &hit, &mut verdict)?
                } else if hit.weak {
                    self.locked_twin(r.n, &hit, "otra oportunidad del CRM", &mut verdict)
                } else {
                    // Por su identificador externo puede ser de otra ficha que la persona no alcanza.
                    verdict.refuse(HIDDEN)
                }
                if verdict.act != Action::Create {
                    return Ok((sale.label, verdict));
                }
                verdict.status = Outcome::New
            }
        }
        let stage = self.moves_stage(&sale, &mut verdict);
        if stage {
            self.counts.staged += 1
        }
        let mut set = sale.rec;
        set.retain(|(_, v)| !v.is_empty());
        let owner = self.ix.all.coded(mark(&sale.ext)).last();
        let other = owner.map(|deal| self.other_deal(deal.id.0));
        self.leave_ext(&sale.ext, &mut set, other, &mut verdict);
        annotate(&mut set, &sale.extra, NOTES);
        self.create_client(r, sale.client)?;
        self.emit(&Op::Deal {
            row: r.n,
            client: sale.client,
            label: sale.label.clone(),
            set,
            stage,
        })?;
        Ok((sale.label, verdict))
    }
    fn read_deal(&mut self, r: &mut Row) -> Res<Sale> {
        let mut terms = Terms::read(r);
        let (client, client_name, _) = self.client(r, Need::Card)?;
        if !import::owner_may(Kind::Deals, &terms.owner, self.say(client).owner) {
            r.unassigned("responsable", &std::mem::take(&mut terms.owner));
            r.unread.push("responsable".into())
        }
        Ok(Sale {
            label: format!("{} · {client_name}", terms.name),
            rec: terms.rec(r),
            ext: terms.ext,
            own: terms.own,
            status: terms.status.unwrap_or(DealStatus::Open),
            client,
            extra: r.annotation(),
        })
    }
    /// Lo que distingue a la fila, antes de comprobarla.
    pub(super) fn deal_thing(&self, r: &mut Row, sketch: &mut Sketch) -> Thing {
        let terms = Terms::read(r);
        let client = self.cited(r);
        let mut rec = terms.rec(r);
        annotate(&mut rec, &r.annotation(), NOTES);
        let card = client.strip_prefix('#').and_then(|id| id.parse().ok());
        let card = card.unwrap_or(0);
        sketch.own = self.own_deal(&terms.own);
        let kept = sketch.own.filter(|id| id.0 == card);
        sketch.tie = kept.map(Tie::given);
        thing((0, card), &client, |key| given(&rec, key))
    }
    /// La oportunidad con este identificador de PulsePyme, el de su ficha y el suyo, si la persona la ve.
    fn own_deal(&self, own: &str) -> Option<Id> {
        let (card, deal) = own.split_once('-')?;
        let id = (card.trim().parse().ok()?, deal.trim().parse().ok()?);
        let shown = self.ix.deals_reach(id.0) != Reach::Hidden;
        self.ix.all.find(id).filter(|_| shown).map(|t| t.id)
    }
    /// Lo que puede la persona con la ficha de este cliente. La que crea este lote nace como en `create_client`.
    fn say(&self, client: Target) -> import::Say {
        let known = match client {
            Target::Id(id) => self.ix.people.get(&id),
            Target::New(_) | Target::None => None,
        };
        let new = || Contact {
            stage: Stage::Client,
            assigned: import::responsible(Kind::Clients),
            ..Default::default()
        };
        known.map_or_else(|| import::Say::on(&new()), |p| p.say)
    }
    pub(super) fn natural_deal(&self, at: usize) -> Option<Tie> {
        self.namesake(at, BY_NAME, |_, _| true)
    }
    /// ¿Es la que lleva su código, y solo le han cambiado el nombre? El cliente, el importe, el cierre y lo demás que
    /// trae el archivo son los suyos, aunque sea que no constan. Sin importe, el código no puede ser el de la ficha
    /// de su cliente, que lo llevan todas las suyas. Lo que la persona no ve no lo confirma.
    pub(super) fn renamed_deal(&self, at: usize, id: Id) -> bool {
        let row = self.row(at);
        let (Some(known), Some(card)) = (self.ix.all.find(id), self.ix.people.get(&id.0)) else {
            return false;
        };
        let has = |column: &str| self.pos.contains_key(column);
        let same = KEYS
            .iter()
            .enumerate()
            .skip(1)
            .all(|(fact, (key, column))| {
                *key == "name" || !has(column) || row.facts[fact] == known.facts[fact]
            });
        let own = row.facts[2] != 0 || mark(&card.ext) != row.ext();
        row.id.1 == id.0 && has("importe") && has("cierre") && card.amounts && same && own
    }
    /// La que lleva su código sin que lo demás lo confirme, o la que se llama igual con otros datos.
    pub(super) fn doubtful_deal(&self, at: usize) -> Option<Hit> {
        let all = &self.ix.all;
        let fit = |known: &Thing, by| SHAPE.fit(self.against(at, known), by);
        if let Some(known) = self.order.notes[at].own.and_then(|id| all.find(id)) {
            let by = Tie::given(known.id).by;
            return Some(Hit::like(known.id, by, fit(known, by)));
        }
        let shown = |id: &Id| self.ix.deals_reach(id.0) != Reach::Hidden;
        let coded = self.trusted(at).filter(shown);
        let coded = coded.and_then(|id| all.find(id));
        let named = self.nearest(at).map(|n| n.0);
        match (named, coded) {
            // Entró sin el identificador externo porque era de otra, o no hay ninguna que lo lleve.
            (Some(known), code) if known.ext() == 0 || code.is_none() => {
                Some(Hit::like(known.id, BY_NAME, fit(known, BY_NAME)))
            }
            (named, code) => {
                let known = code?;
                Some(Hit::code(known.id, fit(known, BY_EXT), named.is_none()))
            }
        }
    }
    /// Por qué no se puede usar un identificador externo que ya es de una oportunidad de esta ficha.
    fn other_deal(&self, client: u64) -> String {
        match self.ix.deals_reach(client) {
            Reach::Hidden => "no se puede usar",
            Reach::Seen | Reach::Open => "pertenece a otra oportunidad",
        }
        .into()
    }
    /// Compara la fila con la oportunidad con la que coincide y decide qué hacer con ella.
    fn existing_deal(&mut self, n: u32, sale: &Sale, hit: &Hit, verdict: &mut Verdict) -> Res<()> {
        let (client, id) = hit.id;
        let (current, _) = self.contact(client)?;
        let deal = current
            .deals
            .iter()
            .find(|d| d.id == id)
            .cloned()
            .unwrap_or_default();
        let see = |k: &str| records::deal_visible(&current, k);
        let hash = records::hash(&records::json(&deal)?);
        let can = hit.offered();
        let act = self.decide(n, hit.weak, &can);
        let mut rec = sale.rec.clone();
        let same = self.ix.all.coded(mark(&sale.ext)).map(|t| t.id);
        let owner = same.clone().find(|deal| *deal == hit.id).or(same.last());
        let uses = [("ext", EXT, owner, self.seen.ext.get(&sale.ext))];
        let other = |_: &str, owner| self.other_deal(owner);
        let get = |k: &str| records::deal_get(&deal, k);
        self.leave_taken(hit, &get, &mut rec, &uses, &other, verdict);
        // Sin responsable propio, el suyo es el de la ficha, y así se exporta.
        rec.retain(|(k, v)| k != "owner" || !deal.owner.is_empty() || *v != current.assigned);
        let (mut set, mut diffs) = patch(
            Kind::Deals,
            &|k| match k {
                "amount" | "prob" => nonzero(get(k)),
                _ => get(k),
            },
            &rec,
            act.or_preview(Action::Update),
            &self.input.policy,
            &["name", "status"],
            see,
        );
        verdict.keep_unseen(Kind::Deals, &sale.rec, act, see);
        verdict.keep_locked(Kind::Deals, &mut set, &mut diffs, act, |k, v| {
            import::field_may(&current, k, v)
        });
        let label = format!("{} · {}", deal.name, self.ix.who(client));
        let dup = hit.dup(format!("{client}/{id}"), label, diffs);
        if let Some(set) = verdict.settle(dup, can, act, set, "") {
            let op = Op::PatchDeal {
                row: n,
                client,
                deal: id,
                hash,
                label: sale.label.clone(),
                set,
            };
            self.emit_change(n, hit, &op, verdict)?;
        }
        Ok(())
    }
    /// La fase del contacto acompaña a sus oportunidades, si así se ha elegido. Pasarlo a Cliente pide poder
    /// hacerlo en su ficha, y si no, se avisa; a Oportunidad, no, como al abrirla a mano.
    fn moves_stage(&self, sale: &Sale, verdict: &mut Verdict) -> bool {
        let Target::Id(id) = sale.client else {
            return false;
        };
        let to = self
            .ix
            .people
            .get(&id)
            .and_then(|p| p.stage.after(sale.status));
        let moves = self.input.policy.move_stage && to.is_some();
        let may = to != Some(Stage::Client) || self.say(sale.client).client;
        if moves && !may {
            verdict.note("La oportunidad entra como ganada, pero la ficha no pasa a Cliente: tu perfil no puede hacer ese cambio.")
        }
        moves && may
    }
}
/// Un importe o una probabilidad en cero equivalen a «sin dato».
fn nonzero(v: String) -> String {
    if v == "0" { String::new() } else { v }
}
