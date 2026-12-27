//! Lo que ya hay en el CRM, ordenado por los datos con los que se reconoce un duplicado.
use super::*;

/// Hasta dónde llega con una ficha la persona que importa.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Reach {
    /// No la ve: para ella no existe.
    Hidden,
    /// La ve, pero no puede cambiarla ni colgarle nada con esta importación.
    Seen,
    Open,
}
impl Reach {
    fn of(kind: Kind, c: &Contact) -> Self {
        if import::card_may(kind, c) {
            Reach::Open
        } else if team::sees(c) {
            Reach::Seen
        } else {
            Reach::Hidden
        }
    }
}
pub(super) struct Person {
    pub name: String,
    pub company: String,
    pub tax: String,
    /// Si tiene correo y teléfono.
    pub mail: bool,
    pub phone: bool,
    pub ext: String,
    /// ¿Ve la persona sus oportunidades, además de la ficha? ¿Y sus importes?
    pub deals: bool,
    pub amounts: bool,
    pub stage: Stage,
    pub say: import::Say,
    reach: Reach,
}
/// Registros por un dato que los identifica, escrito como se escriba. Lo que solo tiene signos, como un guion,
/// no identifica a ninguno: ni se guarda ni se encuentra.
pub(super) struct Ids<T>(HashMap<String, T>);
impl<T> Default for Ids<T> {
    fn default() -> Self {
        Ids(HashMap::new())
    }
}
impl<T> Ids<T> {
    pub fn insert(&mut self, v: &str, item: T) {
        let key = fold(v);
        if !key.is_empty() {
            self.0.insert(key, item);
        }
    }
    pub fn get(&self, v: &str) -> Option<&T> {
        self.0.get(&fold(v))
    }
    /// ¿Hay alguno con el dato de esta huella (`mark`)?
    pub fn hashed(&self, fact: u64) -> bool {
        fact != 0 && self.0.keys().any(|key| exact(key) == fact)
    }
}
#[derive(Default)]
pub(super) struct Index {
    /// ¿Ve la persona el NIF de las fichas? Si no, tampoco puede averiguar de quién es uno.
    pub tax_shown: bool,
    /// Proyectos que ya existen en el tablero.
    pub project_count: usize,
    pub people: HashMap<u64, Person>,
    pub c_ext: Ids<u64>,
    pub c_tax: HashMap<String, Vec<u64>>,
    pub c_mail: HashMap<String, u64>,
    pub c_phone: HashMap<String, Vec<u64>>,
    pub c_name: HashMap<String, Vec<u64>>,
    /// Los registros del tipo que se importa, con lo que los distingue. No están los que la persona no ve, salvo si
    /// son fichas u oportunidades: su código o su correo no se pueden usar otra vez.
    pub all: Shelf,
    /// Identificadores externos de los proyectos que la persona no ve.
    pub k_hidden: Ids<()>,
    pub columns: Vec<String>,
    pub refs: HashSet<String>,
}
fn push(map: &mut HashMap<String, Vec<u64>>, key: String, id: u64) {
    if !key.is_empty() {
        let list = map.entry(key).or_default();
        if !list.contains(&id) {
            list.push(id)
        }
    }
}
/// Referencia de una factura para compararla con las registradas en el CRM.
pub(super) fn invoice_ref(v: &str) -> String {
    fold(v).replace(' ', "")
}
/// Huella de lo que se consulta para comprobar un archivo de este tipo: lo que lee `Index::read`, y nada
/// más. Lo demás puede cambiar mientras se revisa. El registro que se actualiza se compara aparte, entero,
/// al guardar.
pub fn stamp(tx: &redb::ReadTransaction, kind: Kind) -> Res<String> {
    let mut h = Sha256::new();
    if kind == Kind::Products {
        feed(tx, sales::PRODUCTS, &mut h)?
    } else {
        each(&tx.open_table(TABLE).map_err(err)?, |mut c: Known| {
            let board = kind == Kind::Projects;
            c.quotes
                .retain(|q| board && q.status == QuoteStatus::Accepted);
            h.update(records::json(&c).unwrap_or_default())
        })?
    }
    match kind {
        Kind::Clients | Kind::Products | Kind::Deals => {}
        Kind::Projects => {
            let s = settings(tx)?;
            h.update(records::json(&(kanban::column_names(&s), s.projects()))?)
        }
        Kind::Invoices => {
            feed(tx, records::PAST, &mut h)?;
            h.update(records::json(&settings(tx)?.references())?)
        }
    }
    Ok(h.finalize()[..12]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}
/// Añade a la huella una tabla entera. Puede no existir todavía.
fn feed(tx: &redb::ReadTransaction, table: TableDefinition<u64, &str>, h: &mut Sha256) -> Res<()> {
    let t = match tx.open_table(table) {
        Ok(t) => t,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(()),
        Err(e) => return Err(err(e)),
    };
    for row in t.iter().map_err(err)? {
        let (k, v) = row.map_err(err)?;
        h.update(k.value().to_be_bytes());
        h.update(v.value().as_bytes());
    }
    Ok(())
}
/// Lo que `Index::contact` usa de una ficha, con los mismos nombres que en `Contact`. El historial, las
/// tareas o los presupuestos cambian sin que eso afecte a la comprobación, salvo en la de proyectos, que nacen de los
/// aceptados. Lo que no es un dato propio, como las observaciones o las etiquetas, tampoco está: solo desempata entre las
/// que se llaman igual. Es un tipo aparte porque leer la ficha entera tarda más, y al confirmar se espera por ello.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Known {
    id: u64,
    #[serde(skip_serializing_if = "contacts::not")]
    erased: bool,
    name: String,
    company: String,
    email: String,
    pending_email: String,
    phone: String,
    stage: Stage,
    assigned: String,
    shared: Vec<String>,
    profile: KnownProfile,
    deals: Vec<KnownDeal>,
    quotes: Vec<KnownQuote>,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct KnownProfile {
    phone2: String,
    tax: String,
    address: String,
    zip: String,
    city: String,
    person: String,
    since: String,
    ext: String,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct KnownDeal {
    id: u64,
    name: String,
    amount: i64,
    close: String,
    ext: String,
}
/// De los aceptados nace un proyecto.
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct KnownQuote {
    number: String,
    item: String,
    status: QuoteStatus,
}
fn settings(tx: &redb::ReadTransaction) -> Res<dashboard::Settings> {
    let t = tx.open_table(dashboard::SETTINGS).map_err(err)?;
    match t.get(0).map_err(err)? {
        Some(v) => serde_json::from_str(v.value()).map_err(err),
        None => Ok(dashboard::Settings::default()),
    }
}
/// Recorre una tabla registro a registro, sin tenerlos todos en memoria.
fn each<T: for<'a> Deserialize<'a>>(
    t: &redb::ReadOnlyTable<u64, &'static str>,
    mut f: impl FnMut(T),
) -> Res<()> {
    for row in t.iter().map_err(err)? {
        let (_, v) = row.map_err(err)?;
        f(serde_json::from_str(v.value()).map_err(err)?)
    }
    Ok(())
}
impl Index {
    /// Carga solo lo que hace falta para comprobar este tipo de datos. Lo que se lea aquí tiene que estar
    /// también en la huella (`stamp`), o se guardaría con una comprobación caducada.
    pub fn read(tx: &redb::ReadTransaction, kind: Kind) -> Res<Self> {
        let mut all = vec![];
        let mut ix = Index {
            tax_shown: records::visible(Kind::Clients, "tax"),
            ..Index::default()
        };
        if kind == Kind::Products {
            each(
                &tx.open_table(sales::PRODUCTS).map_err(err)?,
                |p: sales::Product| {
                    all.push(products::thing(p.id, |k| records::product_get(&p, k)))
                },
            )?
        } else {
            let board = match kind {
                Kind::Projects => Some(settings(tx)?),
                _ => None,
            };
            each(&tx.open_table(TABLE).map_err(err)?, |c: Contact| {
                // Un contacto borrado no se reconoce: si vuelve, entra como nuevo.
                if c.erased {
                    return;
                }
                if let Some(s) = &board {
                    quoted(s, &c, &mut all)
                }
                ix.contact(kind, c, &mut all)
            })?
        }
        if matches!(kind, Kind::Projects | Kind::Invoices) {
            ix.board(tx, kind, &mut all)?
        }
        if kind == Kind::Invoices {
            if let Ok(t) = tx.open_table(records::PAST) {
                each(&t, |p: Past| all.push(invoices::thing(&p)))?
            }
        }
        ix.all = Shelf::of(all);
        Ok(ix)
    }
    /// Lo que se use de la ficha tiene que estar en `Known`.
    fn contact(&mut self, kind: Kind, c: Contact, all: &mut Vec<Thing>) {
        let (reach, say) = (Reach::of(kind, &c), import::Say::on(&c));
        let deals = kind == Kind::Deals && team::on(perms::M::Oportunidades, perms::A::Ver, &c);
        let amounts = kind == Kind::Deals && records::deal_visible(&c, "amount");
        let p = &c.profile;
        self.c_ext.insert(&p.ext, c.id);
        push(&mut self.c_tax, p.tax.clone(), c.id);
        if !c.email.is_empty() {
            self.c_mail.insert(c.email.to_lowercase(), c.id);
        }
        // Quien propuso un correo reconoce por él su ficha aunque siga pendiente de revisión.
        let mine = reach == Reach::Open && private_email_review();
        if !c.pending_email.is_empty() && mine {
            let mail = c.pending_email.to_lowercase();
            self.c_mail.entry(mail).or_insert(c.id);
        }
        push(&mut self.c_phone, values::phone_key(&c.phone), c.id);
        push(&mut self.c_phone, values::phone_key(&p.phone2), c.id);
        push(&mut self.c_name, fold(&c.name), c.id);
        push(&mut self.c_name, values::company_key(&c.company), c.id);
        match kind {
            Kind::Clients => all.push(clients::thing(c.id, |k| match k {
                "email" if c.email.is_empty() && mine => c.pending_email.clone(),
                k if records::visible(Kind::Clients, k) => records::contact_get(&c, k),
                _ => String::new(),
            })),
            Kind::Deals => all.extend(c.deals.iter().map(|d| {
                let see = |k: &str| records::deal_visible(&c, k);
                deals::thing((c.id, d.id), &format!("#{}", c.id), |k| match see(k) {
                    true => records::deal_get(d, k),
                    false => String::new(),
                })
            })),
            Kind::Products | Kind::Projects | Kind::Invoices => {}
        }
        self.people.insert(
            c.id,
            Person {
                mail: !c.email.is_empty(),
                phone: !c.phone.is_empty() || !p.phone2.is_empty(),
                ext: fold(&p.ext),
                deals,
                amounts,
                name: c.name,
                company: c.company,
                tax: c.profile.tax,
                stage: c.stage,
                say,
                reach,
            },
        );
    }
    /// Proyectos, columnas del tablero y referencias de las facturas registradas.
    fn board(&mut self, tx: &redb::ReadTransaction, kind: Kind, all: &mut Vec<Thing>) -> Res<()> {
        let s = settings(tx)?;
        self.columns = kanban::column_names(&s);
        self.project_count = s.projects().len();
        let contacts = tx.open_table(TABLE).map_err(err)?;
        for (at, (key, p)) in s.projects().iter().enumerate() {
            if !key.starts_with("K-") || kind != Kind::Projects {
                continue;
            }
            let mut sheet = p.sheet(key);
            let client: Option<Contact> = match contacts.get(sheet.client).map_err(err)? {
                Some(v) => Some(serde_json::from_str(v.value()).map_err(err)?),
                None => None,
            };
            if !kanban::reaches(perms::A::Ver, p, client.as_ref()) {
                self.k_hidden.insert(&sheet.ext, ());
                continue;
            }
            // Como se exporta: en los de un cliente manda su responsable.
            if let Some(c) = client {
                sheet.assigned = c.assigned
            }
            let client = match sheet.client {
                0 => String::new(),
                id => format!("#{id}"),
            };
            all.push(projects::thing(at as u64, &client, &sheet))
        }
        self.refs = s.references().iter().map(|r| invoice_ref(r)).collect();
        Ok(())
    }
    pub fn reach(&self, id: u64) -> Reach {
        self.people.get(&id).map_or(Reach::Hidden, |p| p.reach)
    }
    /// Lo mismo con las oportunidades de esta ficha: puede verla sin ver lo que se le vende.
    pub fn deals_reach(&self, id: u64) -> Reach {
        match self.people.get(&id) {
            Some(p) if p.reach == Reach::Open || p.deals => p.reach,
            _ => Reach::Hidden,
        }
    }
    /// ¿Hay fichas con este NIF que la persona no puede saber cuáles son?
    pub fn tax_secret(&self, tax: &str) -> bool {
        !self.tax_shown && self.c_tax.contains_key(tax)
    }
    /// Fichas con este NIF. Ninguna si la persona no ve los NIF: enlazar o comparar por él se lo diría.
    pub fn by_tax(&self, tax: &str) -> &[u64] {
        match self.c_tax.get(tax) {
            Some(ids) if self.tax_shown => ids,
            _ => &[],
        }
    }
    /// ¿Tiene la ficha un NIF que no es este?
    pub fn other_tax(&self, id: u64, tax: &str) -> bool {
        (self.people.get(&id)).is_some_and(|p| !p.tax.is_empty() && p.tax != tax)
    }
    /// Nombre con el que se cita una ficha existente.
    pub fn who(&self, id: u64) -> String {
        match self.people.get(&id) {
            None => format!("ficha {id}"),
            Some(p) => titled(&p.name, &p.company),
        }
    }
}
/// Los proyectos que han nacido de los presupuestos aceptados de una ficha, con los datos con que se exportan.
fn quoted(s: &dashboard::Settings, c: &Contact, all: &mut Vec<Thing>) {
    let none = kanban::Project::default();
    let quotes = (1..).zip(&c.quotes);
    for (at, q) in quotes.filter(|(_, q)| q.status == QuoteStatus::Accepted) {
        let p = s.projects().get(&q.number).unwrap_or(&none);
        if !kanban::reaches(perms::A::Ver, p, Some(c)) {
            continue;
        }
        let mut sheet = p.sheet(&q.number);
        if sheet.title.is_empty() {
            sheet.title = q.item.clone()
        }
        sheet.assigned = c.assigned.clone();
        let mut project = projects::thing(c.id, &format!("#{}", c.id), &sheet);
        // Los demás llevan un cero.
        project.id.1 = at;
        all.push(project)
    }
}
/// «Persona · Empresa», o solo el nombre si la empresa no añade nada.
pub(super) fn titled(name: &str, company: &str) -> String {
    if company.is_empty() || company == name {
        name.to_owned()
    } else {
        format!("{name} · {company}")
    }
}
