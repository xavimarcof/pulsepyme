//! Clientes y contactos: lectura de la fila y búsqueda de fichas repetidas.
use super::index::Reach;
use super::*;
use who::Fit;

mod who;
pub(super) use who::{Likeness, Who, alike};

/// La fila es de una ficha que la persona no ve. No se le dice de cuál, ni por qué dato.
pub(super) const HIDDEN: &str =
    "No se pueden usar los datos de esta fila. Consulta con tu responsable.";
/// La fila es de una ficha que la persona ve, pero no puede cambiar.
const LOCKED: &str = "Ya tiene ficha en el CRM y tu perfil no puede cambiarla al importar.";
/// Datos por los que se reconoce una ficha.
const BY_MAIL: &str = "el correo electrónico";
const BY_TAX: &str = "el NIF";
const BY_CALL: &str = "el nombre y el teléfono";
const NAME_FIRM: &str = "el nombre y la empresa";
const BY_NAME: &str = "el nombre";
/// Se avisa, aunque puede ser el de su empresa.
const SHARED_TAX: &str =
    "El NIF de esta fila también lo tiene otra ficha. Comprueba que sean de la misma empresa.";
/// Lo que cabe en las observaciones.
const NOTES: usize = 4000;
/// Los datos de una ficha en el orden de `SHAPE`.
const KEYS: [&str; 20] = [
    "ext", "email", "tax", "phone", "phone2", "company", "address", "zip", "city", "person",
    "since", "name", "region", "country", "site", "stage", "source", "tags", "notes", "assigned",
];
pub(super) const MAIL: usize = 1;
const TAX: usize = 2;
const CALL: usize = 3;
const FIRM: usize = 5;
const ADDRESS: usize = 6;
const PERSON: usize = 9;
pub(super) static SHAPE: Shape = Shape {
    names: &[
        BY_EXT,
        "el correo",
        "el NIF",
        "el teléfono",
        "el otro teléfono",
        "la empresa",
        "la dirección",
        "el código postal",
        "la ciudad",
        "la persona de contacto",
        "la fecha de alta",
        "el nombre",
        "la provincia",
        "el país",
        "la web",
        "el estado comercial",
        "el origen",
        "las etiquetas",
        "las observaciones",
        "el responsable",
    ],
    key: BY_NAME,
    uniq: BY_MAIL,
    alike: "",
    own: 11,
    say: &[11, FIRM, MAIL, CALL, TAX],
    pair: Some(Pair::Either(CALL)),
    sums: &[],
};
/// Lo que distingue a una ficha: su clave es el nombre, con las palabras en cualquier orden y sin forma jurídica, y la
/// que es solo suya, el correo.
pub(super) fn thing(id: u64, get: impl Fn(&str) -> String) -> Thing {
    let name = sorted(&values::company_key(&get("name")));
    let mut facts = Facts::default();
    for (fact, key) in facts.iter_mut().zip(KEYS) {
        let v = get(key);
        *fact = match key {
            "email" => exact(&v.to_lowercase()),
            "phone" | "phone2" => exact(&values::phone_key(&v)),
            "name" => exact(&name),
            // La empresa que se llama como la ficha no añade nada, y su contacto tampoco.
            "company" | "person" => exact(
                &Some(sorted(&values::company_key(&v)))
                    .filter(|v| *v != name)
                    .unwrap_or_default(),
            ),
            "address" => exact(&street(&v)),
            "zip" => mark(v.trim_start_matches('0')),
            "country" if values::spain(&v) => 0,
            _ => mark(&v),
        }
    }
    Thing {
        id: (id, 0),
        key: exact(&name),
        uniq: facts[MAIL],
        facts,
        ..Thing::default()
    }
}
fn sorted(words: &str) -> String {
    let mut words: Vec<&str> = words.split(' ').collect();
    words.sort_unstable();
    words.join(" ")
}
/// Una dirección sin lo que se abrevia de muchas formas: el tipo de vía y la palabra «número».
fn street(v: &str) -> String {
    const NOISE: [&str; 22] = [
        "c",
        "cl",
        "calle",
        "av",
        "avd",
        "avda",
        "avenida",
        "pl",
        "pza",
        "plaza",
        "ctra",
        "carretera",
        "p",
        "pº",
        "paseo",
        "n",
        "no",
        "nº",
        "num",
        "numero",
        "de",
        "s",
    ];
    let words = fold(v);
    let words: Vec<&str> = words.split(' ').filter(|w| !NOISE.contains(w)).collect();
    sorted(&words.join(" "))
}

/// Ficha leída de una fila. `rec` lleva solo los datos cuya columna trae el archivo.
pub(super) struct Card {
    pub who: Who,
    ext: String,
    /// Identificador de PulsePyme, si el archivo es una exportación nuestra.
    own: String,
    label: String,
    /// Fase con la que nace si es nueva.
    stage: Stage,
    /// El código postal va como lo trae la fila: hasta saber de qué ficha es, no se sabe si es español (`zip`).
    rec: Set,
    /// Lo que no cabe en su campo y, en una ficha nueva, se anota en las observaciones.
    extra: String,
}
/// Quién usa ya el correo de una fila. Un correo identifica una sola ficha.
struct MailUse {
    /// Ficha del CRM que lo tiene.
    owner: Option<u64>,
    /// Lo tiene una ficha del CRM o una fila anterior del archivo.
    taken: bool,
}

impl Card {
    pub fn read(r: &mut Row) -> Card {
        let first = r.text("nombre");
        let last = r.text("apellidos");
        let company = r.text("empresa");
        let person = r.text("persona");
        let (name, lent) = name(r, &first, &last, &company, &person);
        let country = r.text("pais");
        let es = values::spain(&country);
        let tax = r
            .typed("nif", false, |c| values::tax_id(&c.plain(), es))
            .unwrap_or_default();
        let email = email(r);
        let phone = r
            .typed("telefono", false, values::phone)
            .unwrap_or_default();
        let phone2 = r
            .typed("telefono2", false, values::phone)
            .unwrap_or_default();
        let address = r.text("direccion");
        let zip = r.text("cp");
        let city = r.text("ciudad");
        let region = r.text("provincia");
        let site = r
            .typed("web", false, |c| values::url(c.v))
            .unwrap_or_default();
        let stage = r.choice("estado", stage_of, "Lead, Oportunidad, Cliente o Archivado");
        let source = r.text("origen");
        let tags = r.text("etiquetas");
        for t in values::tags_lost(&tags) {
            r.discard(format!("Etiquetas: {t}"), false);
            r.warn(
                "etiquetas",
                format!(
                    "Etiquetas: caben {} de {} letras como mucho. «{}» no se guarda entera.",
                    values::TAGS,
                    values::TAG,
                    short(&t)
                ),
            )
        }
        let tags = values::tags(&tags).join(", ");
        let notes = r.text("observaciones");
        let since = r.date("alta", false);
        let assigned = r.user("responsable");
        let ext = r.id("id_externo");
        let own = r.text("id_crm");
        let mut rec: Set = vec![("name".into(), name.clone())];
        r.collect(
            &mut rec,
            [
                ("company", "empresa", company.clone()),
                ("tax", "nif", tax.clone()),
                ("email", "email", email.clone()),
                ("phone", "telefono", phone.clone()),
                ("phone2", "telefono2", phone2),
                ("address", "direccion", address),
                ("zip", "cp", zip),
                ("city", "ciudad", city),
                ("region", "provincia", region),
                ("country", "pais", country),
                ("site", "web", site),
                ("person", "persona", person),
                (
                    "stage",
                    "estado",
                    stage.map_or(String::new(), |s| s.to_string()),
                ),
                ("source", "origen", source),
                ("tags", "etiquetas", tags),
                ("notes", "observaciones", notes),
                ("since", "alta", since),
                ("assigned", "responsable", assigned),
                ("ext", "id_externo", ext.clone()),
            ],
        );
        Card {
            label: titled(&name, &company),
            who: Who {
                name,
                company,
                tax,
                email,
                phone,
                lent,
            },
            ext,
            own,
            stage: stage.unwrap_or(Stage::Lead),
            rec,
            extra: r.annotation(),
        }
    }
}
/// Nombre de la ficha: el de la persona o, si no hay, sus apellidos, el del contacto (que entonces deja de
/// serlo) o el de la empresa. Dice también de cuál de los tres ha salido.
fn name(
    r: &mut Row,
    first: &str,
    last: &str,
    company: &str,
    person: &str,
) -> (String, Option<&'static str>) {
    let own = format!("{first} {last}").trim().to_owned();
    let (name, lent) = if !own.is_empty() {
        (own, first.is_empty().then_some("last"))
    } else if !person.is_empty() {
        (person.to_owned(), Some("person"))
    } else {
        (company.to_owned(), Some("company"))
    };
    if name.is_empty() {
        r.error(
            "nombre",
            "Falta el nombre o la empresa. Sin ese dato no se puede crear la ficha.".into(),
        )
    } else if name.chars().count() > 160 {
        r.error(
            "nombre",
            "Nombre: es demasiado largo (máximo 160 caracteres).".into(),
        )
    }
    (name, lent)
}
/// Varias direcciones en una celda: se usa la primera y el resto se anota.
fn email(r: &mut Row) -> String {
    let Some((_, raw)) = r.cell("email") else {
        return String::new();
    };
    let parts: Vec<&str> = raw
        .split([';', ',', ' ', '/', '\n'])
        .filter(|p| p.contains('@'))
        .collect();
    if parts.len() > 1 {
        if let Ok(first) = values::email(parts[0]) {
            let rest = kept(&parts[1..].join(", "));
            r.warn("email", format!("Correo electrónico: la celda tiene varias direcciones. Se usa la primera; las demás («{rest}») quedan en el informe de la importación y, si la ficha es nueva, en sus observaciones."));
            r.discard(format!("Otros correos: {rest}"), false);
            return first;
        }
    }
    r.typed("email", false, |c| values::email(c.v))
        .unwrap_or_default()
}
/// El código postal de una fila, con lo que se sabe de su dirección y de la ficha que va a cambiar. En España se
/// recupera el cero inicial que se comen las hojas de cálculo. Sin país también, salvo que se sepa que es de otro
/// (`values::local`), y aun entonces si es el que ya tiene la ficha o el de su provincia. El que no vale se quita.
fn zip(r: &mut Row, rec: &mut Set, current: Option<&Contact>) {
    let Some(at) = rec.iter().position(|(k, v)| k == "zip" && !v.is_empty()) else {
        return;
    };
    let current = current.filter(|_| records::visible(Kind::Clients, "zip"));
    let mut there = current.cloned().unwrap_or_default();
    let had = std::mem::take(&mut there.profile.zip);
    let raw = rec[at].1.clone();
    for (k, v) in rec.iter().filter(|(_, v)| !v.is_empty()) {
        records::contact_set(&mut there, k, v)
    }
    let p = &there.profile;
    let spain = values::local(&p.country, [&there.phone, &p.phone2], &p.tax);
    let digits = raw.bytes().all(|b| b.is_ascii_digit());
    if digits && raw.len() == 4 {
        let full = format!("0{raw}");
        let here = || p.country.is_empty() && values::zip_fits(&full, &p.region, &p.city);
        if spain || had == full || here() {
            r.warn(
                "cp",
                format!("Código postal: se ha añadido el cero inicial que faltaba ({full})."),
            );
            rec[at].1 = full
        }
    } else if spain && !(digits && raw.len() == 5) {
        r.invalid("cp", &raw, "no es un código postal español de cinco cifras");
        rec.remove(at);
    }
}

impl Job<'_> {
    pub(super) fn clients(&mut self, r: &mut Row) -> Res<(String, Verdict)> {
        let mut card = Card::read(r);
        if r.failed() {
            return Ok((card.label, Verdict::error()));
        }
        let mut verdict = Verdict::new_record();
        if !card.own.is_empty() && self.own_card(&card.own).is_none() {
            verdict.note(format!(
                "ID PulsePyme: «{}» no corresponde a ninguna ficha y se ignora.",
                short(&card.own)
            ))
        }
        let told = verdict.notes.len();
        let known = self.known(r.n, &mut verdict);
        let (hit, settled) = match known {
            Known::Hit(hit) => (Some(hit), false),
            Known::Settled => (None, true),
            Known::New => (None, false),
        };
        let mail = self.mail_use(&card.who.email);
        let at = self.order.at(r.n).unwrap_or_default();
        if let Some(why) = self.closed(at, &card.who, hit.as_ref()) {
            verdict.notes.truncate(told);
            verdict.refuse(why);
            return Ok((card.label, verdict));
        }
        if settled {
            return Ok((card.label, verdict));
        }
        // A quien no ve los NIF no se le puede decir si el de la fila ya es de otra ficha: si se reconoce por otro
        // dato, no se crea aparte con él. Si solo se parece, ya consta que está libre (`closed`).
        let blind = !card.who.tax.is_empty() && !self.ix.tax_shown;
        let several = self.several(at, &card.who, hit.as_ref());
        if several.len() > 1 {
            verdict.notes.truncate(told);
            if !self.conflict(r.n, &several, blind, &mut verdict) {
                return Ok((card.label, verdict));
            }
        } else if let Some(hit) = hit {
            if self.ix.reach(hit.id.0) == Reach::Open {
                let blind = blind && (!hit.weak || hit.code);
                self.existing_card(r, &card, &hit, &mail, blind, &mut verdict)?
            } else {
                self.locked_twin(r.n, &hit, "otra ficha del CRM", &mut verdict)
            }
            if r.failed() {
                return Ok((card.label, Verdict::error()));
            }
            if verdict.act != Action::Create {
                return Ok((card.label, verdict));
            }
        }
        let label = card.label.clone();
        zip(r, &mut card.rec, None);
        if r.failed() {
            return Ok((label, Verdict::error()));
        }
        if import::stage_may(card.stage) {
            self.new_card(r, card, &mail, &mut verdict)?
        } else {
            r.error("estado", closed_stage(card.stage).into())
        }
        Ok((label, verdict))
    }
    fn mail_use(&self, email: &str) -> MailUse {
        if email.is_empty() {
            return MailUse {
                owner: None,
                taken: false,
            };
        }
        let owner = self.ix.c_mail.get(email).copied();
        MailUse {
            owner,
            taken: owner.is_some() || self.seen.mail.contains_key(email),
        }
    }
    /// Lo que distingue a la fila, antes de comprobarla.
    pub(super) fn card_thing(&self, r: &mut Row, sketch: &mut Sketch) -> Thing {
        let Card {
            who,
            own,
            mut rec,
            extra,
            ..
        } = Card::read(r);
        zip(r, &mut rec, None);
        annotate(&mut rec, &extra, NOTES);
        if who.lent == Some("person") {
            rec.retain(|(k, _)| k != "person")
        }
        let ix = &self.ix;
        let hidden = |id: &u64| ix.reach(*id) == Reach::Hidden;
        let owners = ix.by_tax(&who.tax);
        sketch.shut = ix.c_mail.get(&who.email).is_some_and(hidden)
            || ix.tax_secret(&who.tax)
            || !owners.is_empty() && owners.iter().all(hidden);
        sketch.tie = self.own_card(&own).map(Tie::given);
        sketch.who = Some(Box::new(who));
        thing(0, |key| given(&rec, key))
    }
    /// La ficha con este identificador de PulsePyme.
    fn own_card(&self, own: &str) -> Option<Id> {
        let id = own.parse().ok()?;
        self.ix.people.contains_key(&id).then_some((id, 0))
    }
    pub(super) fn who(&self, at: usize) -> Option<&Who> {
        self.order.notes[at].who.as_deref()
    }
    /// ¿Dice algo que el correo de la fila no sea el de esta ficha? No, si lo tiene pendiente de revisión, o si no
    /// tiene ninguno porque ya era de otra.
    pub(super) fn mail_counts(&self, at: usize, known: &Thing) -> bool {
        let owner = self.who(at).and_then(|who| self.ix.c_mail.get(&who.email));
        match owner {
            Some(id) if *id == known.id.0 => self.row(at).uniq == known.uniq,
            Some(_) => known.uniq != 0,
            None => true,
        }
    }
    /// La ficha que lleva el código de la fila, si la persona la ve.
    fn coded_card(&self, at: usize) -> Option<u64> {
        let (id, _) = self.coded(at)?;
        (self.ix.reach(id) != Reach::Hidden).then_some(id)
    }
    /// La que tiene su correo, si el nombre no lo desmiente. Si no, la que se llama igual y lleva su código, o tiene su
    /// NIF, su teléfono o su empresa y nada la contradice, o la única con su NIF que se llama parecido.
    pub(super) fn natural_card(&self, at: usize) -> Option<Tie> {
        let (ix, who) = (&self.ix, self.who(at)?);
        let known = |id: u64| ix.all.find((id, 0));
        let code = self.coded_card(at);
        if let Some(id) = ix.c_mail.get(&who.email).copied() {
            let like = self.likeness(who, id);
            // Sin nombre de persona, basta con que la empresa no sea otra.
            let firm = ix.people.get(&id).is_some_and(|p| !p.company.is_empty());
            let lent = who.lent.is_some() && !(firm && like.fit.other.contains(&SHAPE.names[FIRM]));
            let own = code == Some(id);
            let shown = ix.reach(id) != Reach::Hidden;
            // Otra que se llama igual, lleva su código y no tiene correo también puede ser ella.
            let other = code.filter(|code| *code != id).is_some_and(|code| {
                let bare = ix.people.get(&code).is_some_and(|p| !p.mail);
                bare && self.likeness(who, code).named
            });
            let (by, rank) = match own {
                true => (BY_EXT, Rank::Own),
                false => (BY_MAIL, Rank::Unique),
            };
            let tie = Tie::new((id, 0), by, rank, self.against(at, known(id)?));
            if own || like.near || lent || !shown {
                return (shown && !other).then_some(tie);
            }
            // Lo comparte con otra persona, y la suya entró sin él.
        }
        let beside = |rel: Rel| rel.has(TAX) || rel.has(CALL) || rel.has(FIRM);
        let named = self.namesake(at, BY_NAME, |_, rel| beside(rel));
        let named = named.map(|tie| {
            let rel = known(tie.id.0).map_or_else(Rel::default, |t| self.against(at, t));
            Tie {
                by: if tie.by == BY_EXT {
                    BY_EXT
                } else {
                    by_what(rel)
                },
                ..tie
            }
        });
        // Con el código de una que tiene otro NIF, manda la que tiene el suyo.
        let taxed = |id: &u64| {
            let Some(card) = known(*id) else { return false };
            let clear = !SHAPE.denied(self.against(at, card));
            ix.reach(*id) != Reach::Hidden && clear && self.same_owner(who, at, card)
        };
        let kept = named.filter(|tie| tie.rank != Rank::Own || !ix.other_tax(tie.id.0, &who.tax));
        let mut owners = ix.by_tax(&who.tax).iter().filter(|id| taxed(id));
        let owner = match (owners.next(), owners.next()) {
            (Some(id), None) => Some(Tie {
                id: (*id, 0),
                by: BY_TAX,
                rank: Rank::Soft,
            }),
            _ => None,
        };
        kept.or(owner).or(named)
    }
    /// ¿Es la persona o la empresa de la fila la de esta ficha, que tiene su NIF? El de una persona es solo suyo, y
    /// basta con que el nombre se parezca. El de una empresa lo tienen todos sus contactos: tiene que ser el mismo o,
    /// si es la empresa la que da nombre a las dos, el mismo más corto.
    fn same_owner(&self, who: &Who, at: usize, card: &Thing) -> bool {
        let id = card.id.0;
        let name = self.ix.people.get(&id).map_or("", |p| &p.name);
        let person = who
            .tax
            .starts_with(|c: char| c.is_ascii_digit() || "KLMXYZ".contains(c));
        let firm = self.row(at).facts[FIRM] == 0 && card.facts[FIRM] == 0;
        let like = self.likeness(who, id);
        match person {
            true => like.near && like.person,
            false => like.named && like.person || firm && who::partly(&who.name, name),
        }
    }
    /// La que lleva su código, si algo más lo confirma o se ha dicho que basta.
    pub(super) fn told_card(&self, at: usize, id: Id, own_ids: bool) -> Option<Tie> {
        let shown = self.ix.reach(id.0) != Reach::Hidden;
        let proven = self.likeness(self.who(at)?, id.0).proven;
        let sure = shown && (proven || own_ids);
        // Si su correo es de otra, no se sabe de cuál es.
        let mail = self.ix.c_mail.contains_key(&self.who(at)?.email);
        (sure && !mail).then_some(Tie {
            id,
            by: BY_EXT,
            rank: Rank::Code,
        })
    }
    /// Las fichas distintas a las que lleva la fila por datos que son de una sola: su código, su correo y su NIF. Las
    /// personas de una empresa comparten el NIF: si otro dato ya dice de quién es la fila, que lo tenga otra solo lo
    /// contradice cuando la suya tiene uno distinto.
    fn several(&self, at: usize, who: &Who, hit: Option<&Hit>) -> Vec<(u64, &'static str)> {
        let ix = &self.ix;
        let sure = hit.filter(|hit| !hit.weak);
        if self.order.notes[at]
            .tie
            .is_some_and(|t| t.rank == Rank::Given)
        {
            return vec![];
        }
        let code = self.coded_card(at).filter(|id| {
            let person = self.likeness(who, *id).person;
            person || !self.order.claimed((*id, 0), at)
        });
        let mut all: Vec<(u64, &'static str)> = match sure {
            Some(hit) => vec![(hit.id.0, hit.by)],
            None => code.into_iter().map(|id| (id, BY_EXT)).collect(),
        };
        // El de la suya puede faltar porque ya era de esta otra: entonces no lo contradice.
        let card = sure.and_then(|hit| ix.people.get(&hit.id.0));
        let mail = ix.c_mail.get(&who.email);
        if let Some(id) = mail.filter(|_| card.is_none_or(|p| p.mail)) {
            if !all.iter().any(|known| known.0 == *id) {
                all.push((*id, BY_MAIL))
            }
        }
        if all.iter().all(|known| ix.other_tax(known.0, &who.tax)) {
            let owners = ix.by_tax(&who.tax).iter().map(|id| (*id, BY_TAX));
            all.extend(owners)
        }
        all
    }
    /// La ficha que podría ser la de la fila: la que tiene su correo con otro nombre, la que se llama igual con otros
    /// datos, la que lleva su código, la que tiene su NIF o la que tiene su teléfono. De una que la persona no ve no
    /// se dice nada: parecerse no impide crearla, y avisar descubriría que existe.
    pub(super) fn doubtful_card(&self, at: usize) -> Option<Hit> {
        let (ix, who) = (&self.ix, self.who(at)?);
        let shown = |id: &u64| ix.reach(*id) != Reach::Hidden;
        let like = |id: u64, by| Hit::like((id, 0), by, self.card_fit(at, who, id, by));
        if let Some(id) = ix.c_mail.get(&who.email).copied().filter(shown) {
            return Some(like(id, BY_MAIL));
        }
        let code = self.coded_card(at).filter(|id| {
            let person = self.likeness(who, *id).person;
            person || !self.order.claimed((*id, 0), at)
        });
        // La que se llama igual y coincide en algo más, o entró sin código, antes que la que solo lo lleva.
        let named = self.nearest(at);
        let nearer =
            |(t, rel): &(&Thing, Rel)| t.ext() == 0 || rel.same & ((1 << SHAPE.own) - 1) != 0;
        if let Some((t, rel)) = named.filter(|n| code.is_none() || nearer(n)) {
            return Some(like(t.id.0, by_what(rel)));
        }
        // El NIF de una que se llama parecido dice más que un código que lleva otra.
        let mut owners = ix.by_tax(&who.tax).iter().copied().filter(shown);
        let near = owners.clone().find(|id| self.likeness(who, *id).near);
        let far = code.is_none_or(|id| !self.likeness(who, id).near);
        if let Some(id) = near.filter(|_| far) {
            return Some(like(id, BY_TAX));
        }
        if let Some(id) = code {
            let settles = self.trusted(at) == Some((id, 0)) && named.is_none();
            let fit = self.card_fit(at, who, id, BY_EXT);
            return Some(Hit::code((id, 0), fit, settles));
        }
        let phones = ix.c_phone.get(&values::phone_key(&who.phone));
        let mut phones = phones.into_iter().flatten().copied().filter(shown);
        let open = phones.clone().find(|id| ix.reach(*id) == Reach::Open);
        let firm = || {
            // En el listado de un programa de facturación, la empresa va en lugar del nombre.
            let company = ix.c_name.get(&values::company_key(&who.company));
            let mut same = company.into_iter().flatten().copied().filter(shown);
            same.find(|id| self.likeness(who, *id).named)
        };
        owners
            .next()
            .map(|id| like(id, BY_TAX))
            .or_else(|| open.or(phones.next()).map(|id| like(id, "el teléfono")))
            .or_else(|| firm().map(|id| like(id, NAME_FIRM)))
    }
    /// En qué coinciden la fila y una ficha, con lo que no dice `likeness`.
    fn card_fit(&self, at: usize, who: &Who, id: u64, by: &str) -> Match {
        let mut fit = self.likeness(who, id).fit;
        fit.same.retain(|what| !by.contains(what));
        let rel = self.ix.all.find((id, 0)).map(|t| self.against(at, t));
        // Lo demás, si es lo único que no cuadra. El código, siempre.
        let alone = fit.other.is_empty();
        let rest = [ADDRESS, 7, 8, PERSON, 10, 0].into_iter();
        let rest =
            rest.filter(|fact| (alone || *fact == 0) && rel.is_some_and(|rel| rel.differs(*fact)));
        let rest = rest.map(|fact| SHAPE.names[fact]);
        fit.other.extend(rest.filter(|what| *what != by));
        fit
    }
    /// Por qué no se puede tocar lo que ya hay, si la fila coincide con alguna ficha que la persona no
    /// puede cambiar. Crear otra duplicaría un dato que identifica a una sola ficha. Si su identificador externo
    /// es de una que sí puede cambiar, el NIF que no ve no la cierra.
    fn closed(&self, at: usize, who: &Who, hit: Option<&Hit>) -> Option<&'static str> {
        let ix = &self.ix;
        let hidden = |id: &u64| ix.reach(*id) == Reach::Hidden;
        let sure = hit.filter(|hit| !hit.weak).map(|hit| hit.id.0);
        let given = self.order.notes[at]
            .tie
            .is_some_and(|t| t.rank == Rank::Given);
        match sure.map(|id| ix.reach(id)) {
            Some(Reach::Hidden) => return Some(HIDDEN),
            Some(Reach::Seen) => return Some(LOCKED),
            _ if given => return None,
            _ => {}
        }
        let code = self.coded(at).filter(|_| sure.is_none()).map(|id| id.0);
        let mail = ix.c_mail.get(&who.email).copied();
        let kept = sure.is_some_and(|id| !ix.other_tax(id, &who.tax));
        let owners = ix.by_tax(&who.tax).iter().copied().filter(|_| !kept);
        let mut secret = code.into_iter().chain(mail).chain(owners);
        let open =
            hit.is_some_and(|hit| (!hit.weak || hit.code) && ix.reach(hit.id.0) == Reach::Open);
        (secret.any(|id| hidden(&id)) || !open && ix.tax_secret(&who.tax)).then_some(HIDDEN)
    }
    /// La fila coincide con varias fichas a la vez: no hay forma de saber a cuál corresponde. Devuelve si se crea
    /// aparte.
    fn conflict(
        &self,
        n: u32,
        several: &[(u64, &'static str)],
        blind: bool,
        verdict: &mut Verdict,
    ) -> bool {
        let names = several
            .iter()
            .map(|(id, by)| format!("{} (por {by})", self.ix.who(*id)))
            .collect::<Vec<_>>()
            .join(" y ");
        verdict.note(format!("Esta fila coincide con fichas distintas: {names}. No se puede saber a cuál corresponde; revísalas en el CRM."));
        let mut can = vec![Action::Create, Action::Skip];
        can.retain(|a| *a != Action::Create || !blind);
        let act = self.decide(n, true, &can);
        let dup = Dup {
            id: several[0].0.to_string(),
            label: names,
            by: "varios datos".into(),
            weak: true,
            ..Dup::default()
        };
        verdict.create_anyway(dup, can, act)
    }
    /// Cuánto se parece la fila a esta ficha del CRM.
    pub(super) fn likeness(&self, who: &Who, id: u64) -> Likeness {
        let ix = &self.ix;
        let Some(p) = ix.people.get(&id) else {
            return who.likeness("", "", [Fit::Blank; 3]);
        };
        // El que comparten varias fichas no dice nada de ninguna. Las que no ve la persona no cuentan.
        let fit = |given: &str, ids: &[u64], had| {
            let other = |o: &u64| *o != id && ix.reach(*o) != Reach::Hidden;
            match Fit::of(given, ids.contains(&id), had) {
                Fit::Same if ids.iter().any(other) => Fit::Shared,
                fit => fit,
            }
        };
        let phones = ix.c_phone.get(&values::phone_key(&who.phone));
        let phones = phones.map_or(&[][..], Vec::as_slice);
        let tax = if ix.tax_shown { &*who.tax } else { "" };
        let mail = ix.c_mail.get(&who.email) == Some(&id);
        let fits = [
            Fit::of(&who.email, mail, p.mail),
            fit(&who.phone, phones, p.phone),
            fit(tax, ix.by_tax(tax), !p.tax.is_empty()),
        ];
        who.likeness(&p.name, &p.company, fits)
    }
    /// La fila se parece a algo que la persona ve pero no puede cambiar: se crea aparte o se omite, sin
    /// comparar nada.
    pub(super) fn locked_twin(&self, n: u32, hit: &Hit, label: &str, verdict: &mut Verdict) {
        let mut can = vec![Action::Create, Action::Skip];
        can.retain(|a| *a != Action::Create || !hit.fixed);
        let act = self.decide(n, true, &can);
        let mut dup = hit.dup(String::new(), label.into(), vec![]);
        dup.weak = true;
        verdict.create_anyway(dup, can, act);
    }
    /// Por qué no se puede usar un dato que ya es de esta ficha.
    fn whose(&self, _: &str, owner: u64) -> String {
        match self.ix.reach(owner) {
            Reach::Hidden => "no se puede usar",
            Reach::Seen | Reach::Open => "pertenece a otra ficha",
        }
        .into()
    }
    /// Compara la fila con la ficha con la que coincide y decide qué hacer con ella.
    fn existing_card(
        &mut self,
        r: &mut Row,
        card: &Card,
        hit: &Hit,
        mail: &MailUse,
        blind: bool,
        verdict: &mut Verdict,
    ) -> Res<()> {
        let (n, id) = (r.n, hit.id.0);
        let (current, hash) = self.contact(id)?;
        let mut can = hit.offered();
        if !hit.weak && !hit.fixed && !mail.taken {
            can.push(Action::Create)
        }
        let alone = !blind;
        can.retain(|a| *a != Action::Create || alone);
        if blind && hit.weak {
            verdict.note("Tu perfil no ve los NIF, así que no se puede comprobar si el de esta fila ya es de otra ficha ni crear una aparte con él.")
        }
        let act = self.decide(n, hit.weak, &can);
        let get = |k: &str| records::contact_get(&current, k);
        let seen = &self.seen;
        let one = |id: u64| (id, 0);
        let uses = [
            (
                "email",
                "El correo",
                mail.owner.map(one),
                seen.mail.get(&card.who.email),
            ),
            (
                "ext",
                EXT,
                self.ix.c_ext.get(&card.ext).copied().map(one),
                seen.ext.get(&card.ext),
            ),
        ];
        let other = |key: &str, owner| self.whose(key, owner);
        let mut rec = card.rec.clone();
        if card.who.lent.is_some() {
            rec.retain(|(k, v)| k != "name" && (k != "person" || *v != current.name))
        }
        if act != Action::Create {
            zip(r, &mut rec, Some(&current));
            if r.failed() {
                return Ok(());
            }
        }
        // Si se crea aparte, ya dirá la ficha nueva qué se le quita.
        let mut moot = Verdict::new_record();
        let notes = match act {
            Action::Create => &mut moot,
            _ => &mut *verdict,
        };
        self.leave_taken(hit, &get, &mut rec, &uses, &other, notes);
        // Pedir otra vez el correo que ya está pendiente de revisión no cambia nada.
        if private_email_review() {
            rec.retain(|(k, v)| k != "email" || v.is_empty() || *v != current.pending_email)
        }
        let see = |k: &str| records::visible(Kind::Clients, k);
        let (mut set, mut diffs) = patch(
            Kind::Clients,
            &get,
            &rec,
            act.or_preview(Action::Fill),
            &self.input.policy,
            &["name", "stage"],
            see,
        );
        let whole = |k: &str, _: &str| k != "name" || !self.cuts(r, card, &current.name);
        let long = !withhold(Kind::Clients, &mut set, &mut diffs, whole).is_empty();
        if long {
            verdict.note(format!("Nombre: la fila no trae los apellidos y se conserva el de la ficha, «{}». Para acortarlo, hazlo en ella o marca la casilla de vaciar.", short(&current.name)))
        }
        let held = hold_mail(&mut set);
        let unseen = verdict.keep_unseen(Kind::Clients, &rec, act, see);
        let locked = verdict.keep_locked(Kind::Clients, &mut set, &mut diffs, act, |k, v| {
            import::field_may(&current, k, v)
        });
        let dup = hit.dup(id.to_string(), self.ix.who(id), diffs);
        let unchanged = if unseen || locked || long {
            "No hay nada más que cambiar."
        } else {
            "La ficha del CRM ya tiene estos datos: no hay nada que cambiar."
        };
        if let Some(set) = verdict.settle(dup, can, act, set, unchanged) {
            let given = |key: &str| set.iter().any(|(k, v)| k == key && !v.is_empty());
            let (email, tax) = (held || given("email"), given("tax"));
            let op = Op::PatchContact {
                row: n,
                id,
                hash,
                label: card.label.clone(),
                set,
            };
            if self.emit_change(n, hit, &op, verdict)? {
                if held {
                    verdict.note(HELD)
                }
                let shared = |o: &u64| *o != id && self.ix.reach(*o) != Reach::Hidden;
                if tax && self.ix.by_tax(&card.who.tax).iter().any(shared) {
                    verdict.note(SHARED_TAX)
                }
                let seen = &mut self.seen;
                if email {
                    seen.mail.insert(card.who.email.clone(), n);
                }
                if tax {
                    seen.tax.entry(card.who.tax.clone()).or_insert(n);
                }
            }
        }
        Ok(())
    }
    /// ¿Dejaría esta fila el nombre de la ficha sin apellidos? Pasa si el archivo trae su columna y ella no los
    /// trae. Escrito a mano o con la casilla de vaciar, es lo que se quiere.
    fn cuts(&self, r: &Row, card: &Card, name: &str) -> bool {
        let last = "apellidos";
        let missing = r.mapped(last) && r.again().text(last).is_empty();
        let meant = r.by_hand(&["nombre", last]) || self.input.policy.clear && r.empty(&[last]);
        missing && !meant && fold(name).starts_with(&(fold(&card.who.name) + " "))
    }
    /// Ficha nueva. Sus datos quedan apuntados para reconocer las filas que la repitan.
    fn new_card(
        &mut self,
        r: &mut Row,
        mut card: Card,
        mail: &MailUse,
        verdict: &mut Verdict,
    ) -> Res<()> {
        let (n, who) = (r.n, card.who);
        // El correo es de una sola ficha: la segunda entra sin él.
        let row = self.seen.mail.get(&who.email);
        let why = mail.owner.map(|id| self.whose("email", id));
        if let Some(why) = why.or(row.map(|row| used(*row))) {
            card.rec.retain(|(k, _)| k != "email");
            verdict.note(format!("El correo de esta fila {why} y no se guardará."))
        }
        let other = self.ix.c_ext.get(&card.ext);
        let other = other.map(|id| self.whose("ext", *id));
        self.leave_ext(&card.ext, &mut card.rec, other, verdict);
        // Se ha pedido aparte: ya la tiene otra de su empresa.
        let shown = |id: &u64| self.ix.reach(*id) != Reach::Hidden;
        if self.ix.by_tax(&who.tax).iter().any(shown) {
            verdict.note(SHARED_TAX)
        }
        self.next_tmp += 1;
        if !who.tax.is_empty() {
            let row = *self.seen.tax.entry(who.tax.clone()).or_insert(n);
            if row != n {
                verdict.note(format!("El NIF de esta fila también lo trae la fila {row} de este archivo. Comprueba que sean de la misma empresa."))
            }
        }
        if !who.email.is_empty() && !mail.taken {
            self.seen.mail.insert(who.email.clone(), n);
        }
        verdict.status = Outcome::New;
        let mut set: Set = card.rec;
        set.retain(|(k, v)| !v.is_empty() && (k != "person" || who.lent != Some("person")));
        annotate(&mut set, &card.extra, NOTES);
        if hold_mail(&mut set) {
            verdict.note(HELD)
        }
        if let Some(who) = self.owned(&mut set) {
            r.unassigned("responsable", &who)
        }
        self.emit(&Op::Contact {
            row: n,
            tmp: self.next_tmp,
            label: card.label,
            set,
        })
    }
    /// Una ficha nueva sin responsable queda a cargo de quien la importa, si no ve las de todos. También si
    /// lleva uno que la persona no puede ponerle, que se quita y se devuelve.
    pub(super) fn owned(&self, set: &mut Set) -> Option<String> {
        let asked = set.iter().position(|(k, _)| k == "assigned");
        if asked.is_some() && import::card_owner_may(&records::contact_from(0, set)) {
            return None;
        }
        let refused = asked.map(|i| set.remove(i).1);
        // Es una ficha, se importe lo que se importe.
        let mine = import::responsible(Kind::Clients);
        if !mine.is_empty() {
            set.push(("assigned".into(), mine))
        }
        refused
    }
}
/// Por qué dato se reconoce una ficha que se llama como la fila.
fn by_what(rel: Rel) -> &'static str {
    if rel.has(TAX) {
        BY_TAX
    } else if rel.has(CALL) {
        BY_CALL
    } else if rel.has(FIRM) {
        NAME_FIRM
    } else {
        BY_NAME
    }
}
/// ¿Es otra persona que se llama igual? Lo es si tiene otro correo, otro teléfono, otro NIF u otra empresa y no coincide
/// en ninguno, ni en la dirección.
pub(super) fn homonym(rel: Rel) -> bool {
    let facts = [MAIL, TAX, CALL, FIRM];
    let same = rel.has(ADDRESS) || facts.iter().any(|fact| rel.has(*fact));
    !same && facts.iter().any(|fact| rel.differs(*fact))
}
/// Lo que se avisa de una fila nueva que se llama como la fila `row`, si también tienen el mismo teléfono o la misma
/// empresa, o ninguna.
pub(super) fn alike_note(rel: Rel, row: u32) -> Option<String> {
    let what = if rel.has(CALL) {
        "el teléfono"
    } else if rel.differs(FIRM) || rel.lacks >> FIRM & 1 == 1 {
        return None;
    } else {
        "la empresa"
    };
    Some(format!(
        "El nombre y {what} coinciden con la fila {row} de este archivo. Comprueba que no sea la misma persona."
    ))
}
/// Lo que se avisa de un correo que se queda pendiente (`hold_mail`).
pub(super) const HELD: &str =
    "El correo de esta fila queda pendiente hasta que lo apruebe un propietario.";
/// El correo que pone quien solo ve parte de las fichas lo revisa un propietario, como a mano. Dice si es
/// el caso.
pub(super) fn hold_mail(set: &mut Set) -> bool {
    let mail = set.iter_mut().find(|(k, v)| k == "email" && !v.is_empty());
    match mail {
        Some((key, _)) if private_email_review() => {
            *key = "pending_email".into();
            true
        }
        _ => false,
    }
}
/// Por qué no se puede crear una ficha en esta fase.
fn closed_stage(stage: Stage) -> &'static str {
    if stage == Stage::Lead {
        "Estado comercial: tu perfil no puede crear leads al importar. Escribe «Oportunidad», «Cliente» o «Archivado», o pide a tu responsable que importe esta fila."
    } else {
        "Estado comercial: tu perfil solo puede crear leads al importar. Deja la celda vacía o escribe «Lead», o pide a tu responsable que importe esta fila."
    }
}
