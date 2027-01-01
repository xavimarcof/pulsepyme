//! Consulta de la bandeja sobre el índice en memoria: quién ve qué, vistas, filtros,
//! búsqueda y contadores.
use super::*;
use crate::search::Query as Find;

/// Lo que una persona puede ver. Se calcula una vez por petición (`mail::vis`).
#[derive(Default, Clone)]
pub struct Vis {
    /// Cuentas a las que tiene acceso.
    pub accounts: Ids,
    /// Cuentas en las que ve todos los mensajes (alcance de empresa o buzón propio).
    pub full: Ids,
    /// Personas cuyas conversaciones asignadas alcanza.
    pub people: HashSet<String>,
    /// Fichas cuyo correo alcanza.
    pub contacts: Ids,
    /// Cuentas de las que puede leer los mensajes, y no solo verlos en la bandeja.
    pub read: Ids,
}
impl Vis {
    pub fn sees(&self, r: &Row) -> bool {
        self.accounts.contains(&r.account)
            && (self.full.contains(&r.account)
                || (!r.assigned.is_empty() && self.people.contains(&*r.assigned))
                || (r.contact != 0 && self.contacts.contains(&r.contact)))
    }
    pub fn sees_msg(&self, m: &Msg) -> bool {
        self.accounts.contains(&m.account)
            && (self.full.contains(&m.account)
                || (!m.assigned.is_empty() && self.people.contains(&m.assigned))
                || m.contact.is_some_and(|c| self.contacts.contains(&c)))
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum View {
    #[default]
    Inbox,
    Unread,
    Starred,
    Sent,
    Archive,
    Spam,
    Trash,
    All,
    Clients,
    Leads,
    Deals,
    Quotes,
    Invoices,
    Payments,
    Suppliers,
    Waiting,
    FollowUp,
    Unlinked,
    Mine,
    Drafts,
}
impl View {
    /// Todas, en el orden de la enumeración.
    pub const EVERY: [View; 20] = [
        View::Inbox,
        View::Unread,
        View::Starred,
        View::Sent,
        View::Archive,
        View::Spam,
        View::Trash,
        View::All,
        View::Clients,
        View::Leads,
        View::Deals,
        View::Quotes,
        View::Invoices,
        View::Payments,
        View::Suppliers,
        View::Waiting,
        View::FollowUp,
        View::Unlinked,
        View::Mine,
        View::Drafts,
    ];
    pub const FOLDERS: [View; 8] = [
        View::Inbox,
        View::Unread,
        View::Starred,
        View::Sent,
        View::Archive,
        View::Spam,
        View::Trash,
        View::All,
    ];
    pub const CRM: [View; 11] = [
        View::Clients,
        View::Leads,
        View::Deals,
        View::Quotes,
        View::Invoices,
        View::Payments,
        View::Suppliers,
        View::Waiting,
        View::FollowUp,
        View::Unlinked,
        View::Mine,
    ];
    pub fn key(self) -> &'static str {
        match self {
            View::Inbox => "entrada",
            View::Unread => "noleidos",
            View::Starred => "destacados",
            View::Sent => "enviados",
            View::Archive => "archivados",
            View::Spam => "spam",
            View::Trash => "papelera",
            View::All => "todos",
            View::Drafts => "borradores",
            View::Clients => "clientes",
            View::Leads => "leads",
            View::Deals => "oportunidades",
            View::Quotes => "presupuestos",
            View::Invoices => "facturacion",
            View::Payments => "cobros",
            View::Suppliers => "proveedores",
            View::Waiting => "respuesta",
            View::FollowUp => "seguimiento",
            View::Unlinked => "sinvincular",
            View::Mine => "mios",
        }
    }
    pub fn parse(s: &str) -> Option<View> {
        Self::FOLDERS
            .into_iter()
            .chain(Self::CRM)
            .chain([View::Drafts])
            .find(|v| v.key() == s)
    }
    pub fn label(self) -> &'static str {
        match self {
            View::Inbox => "Bandeja de entrada",
            View::Unread => "No leídos",
            View::Starred => "Destacados",
            View::Sent => "Enviados",
            View::Archive => "Archivados",
            View::Spam => "Spam",
            View::Trash => "Papelera",
            View::All => "Todos los correos",
            View::Drafts => "Borradores",
            View::Clients => "Clientes",
            View::Leads => "Nuevos leads",
            View::Deals => "Oportunidades",
            View::Quotes => "Presupuestos",
            View::Invoices => "Facturación",
            View::Payments => "Cobros",
            View::Suppliers => "Proveedores",
            View::Waiting => "Pendientes de respuesta",
            View::FollowUp => "Pendientes de seguimiento",
            View::Unlinked => "Sin vincular",
            View::Mine => "Asignados a mí",
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            View::Inbox => "inbox",
            View::Unread => "mail",
            View::Starred => "star",
            View::Sent => "send",
            View::Archive => "archive",
            View::Spam => "shield-alert",
            View::Trash => "trash-2",
            View::All => "mails",
            View::Drafts => "pencil",
            View::Clients => "users",
            View::Leads => "user-plus",
            View::Deals => "target",
            View::Quotes => "file-text",
            View::Invoices => "receipt",
            View::Payments => "wallet",
            View::Suppliers => "truck",
            View::Waiting => "reply",
            View::FollowUp => "clock",
            View::Unlinked => "link-2-off",
            View::Mine => "user-check",
        }
    }
}
/// Datos de las fichas que necesitan las vistas del CRM.
#[derive(Default)]
pub struct Cards {
    /// Fichas en fase de lead.
    pub leads: Ids,
    /// Fichas con una oportunidad abierta.
    pub deals: Ids,
    /// Fichas que ve quien consulta; `None` si las ve todas.
    pub known: Option<Ids>,
}
impl Cards {
    /// Ficha a la que está vinculado el mensaje, o 0. Si quien consulta no la ve, para esa persona el
    /// mensaje está sin vincular: que su remitente tenga ficha también es un dato de la ficha.
    #[inline(always)]
    fn of(&self, r: &Row) -> u64 {
        match &self.known {
            Some(k) if r.contact != 0 && !k.contains(&r.contact) => 0,
            _ => r.contact,
        }
    }
}
#[derive(Default)]
pub struct Query {
    pub view: View,
    /// 0 = todas las cuentas visibles.
    pub account: u64,
    /// Huella de una carpeta propia del buzón (0 = ninguna).
    pub dir: u32,
    /// Lo que se busca en todo el mensaje, en el remitente, en los destinatarios y en el asunto.
    pub words: Find,
    pub from: Find,
    pub to: Find,
    pub subject: Find,
    pub unread: bool,
    pub starred: bool,
    pub att: bool,
    pub waiting: bool,
    /// 1 fichas de cliente · 2 con oportunidad abierta
    pub kind: u8,
    pub cat: Option<Cat>,
    pub label: String,
    pub assigned: String,
    pub contact: u64,
    pub since: i64,
    pub until: i64,
    /// Agrupar por conversación.
    pub threads: bool,
    /// La búsqueda ignora la carpeta.
    pub everywhere: bool,
}
impl Query {
    pub fn filtered(&self) -> bool {
        !self.words.is_empty()
            || !self.from.is_empty()
            || !self.to.is_empty()
            || !self.subject.is_empty()
            || self.unread
            || self.starred
            || self.att
            || self.waiting
            || self.kind != 0
            || self.cat.is_some()
            || !self.label.is_empty()
            || !self.assigned.is_empty()
            || self.contact != 0
            || self.since != 0
            || self.until != 0
    }
}
#[derive(Clone, Default)]
pub struct Hit {
    pub id: u64,
    pub thread: u64,
    /// Mensajes visibles de la conversación.
    pub count: u32,
    pub unread: u32,
    pub att: bool,
    pub star: bool,
    /// El último mensaje es de fuera y nadie ha contestado.
    pub waiting: bool,
}
pub struct Page {
    pub hits: Vec<Hit>,
    pub total: usize,
}
#[derive(Default, Clone)]
pub struct Counts {
    /// No leídos por carpeta o vista (clave de `View`).
    pub unread: HashMap<&'static str, u32>,
    pub total: HashMap<&'static str, u32>,
    /// No leídos en la entrada, por cuenta.
    pub accounts: HashMap<u64, u32, Fast>,
    /// (mensajes, no leídos) por carpeta propia de cada cuenta.
    pub dirs: HashMap<(u64, u32), (u32, u32), Fast>,
}

/// ¿El último mensaje de una conversación espera respuesta nuestra? Tiene que ser de
/// otra persona, seguir en la bandeja, ser reciente y tener interés comercial conocido:
/// viene de un contacto del CRM o su categoría lo indica. Un correo sin clasificar de un
/// desconocido no cuenta (está en «Sin vincular»); un boletín o un aviso automático, tampoco.
pub(super) fn awaits(r: &Row, cards: &Cards, now: i64) -> bool {
    !r.is(OUTBOUND)
        && !r.is(ANSWERED)
        && r.folder == INBOX
        && !r.cat().automatic()
        && now - r.date < 60 * 86400
        && (cards.of(r) != 0
            || matches!(
                r.cat(),
                Cat::Lead
                    | Cat::Quote
                    | Cat::Client
                    | Cat::Deal
                    | Cat::Accepted
                    | Cat::Rejected
                    | Cat::Issue
                    | Cat::Urgent
                    | Cat::Meeting
            ))
}

/// Estado de una conversación: tamaño, no leídos y último mensaje.
struct Thread {
    count: u32,
    unread: u32,
    att: bool,
    star: bool,
    latest_in: bool,
    latest_date: i64,
    wait: bool,
    mine: bool,
    linked: bool,
    /// Hay algo más que borradores.
    real: bool,
}
type Threads = HashMap<u64, Thread, Fast>;
/// Mensajes que aún tienen que encontrar algo de lo buscado en el cuerpo, con lo que ya se sabe de ellos.
pub(super) type Deep<'a> = HashMap<u64, &'a str, Fast>;

/// Una consulta en marcha sobre el índice.
struct Search<'a> {
    rows: &'a [Row],
    q: &'a Query,
    vis: &'a Vis,
    cards: &'a Cards,
    me: &'a str,
    now: i64,
}
impl<'a> Search<'a> {
    /// Reúne el estado de las conversaciones visibles; con `only`, solo el de esas.
    fn threads(&self, only: Option<&Ids>) -> Threads {
        let (me, cards, now) = (self.me, self.cards, self.now);
        let room = only.map_or(self.rows.len() / 2, Ids::len);
        let mut threads = Threads::with_capacity_and_hasher(room, Fast::default());
        for r in self.rows {
            if only.is_some_and(|o| !o.contains(&r.thread)) || !self.vis.sees(r) {
                continue;
            }
            if (r.folder == SPAM || r.folder == TRASH)
                && !matches!(self.q.view, View::Spam | View::Trash)
            {
                continue;
            }
            // Un borrador a medias no es lo último de la conversación: sigue esperando respuesta.
            let draft = r.folder == DRAFTS;
            let t = threads.entry(r.thread).or_insert_with(|| Thread {
                real: !draft,
                count: 0,
                unread: 0,
                att: false,
                star: false,
                // Las filas llegan de la más reciente a la más antigua: la primera es la última.
                latest_in: !r.is(OUTBOUND),
                latest_date: r.date,
                wait: awaits(r, cards, now),
                mine: false,
                linked: false,
            });
            if !draft && !t.real {
                t.real = true;
                t.latest_in = !r.is(OUTBOUND);
                t.latest_date = r.date;
                t.wait = awaits(r, cards, now)
            }
            t.count += 1;
            t.unread += r.is(UNREAD) as u32;
            t.att |= r.is(ATT);
            t.star |= r.is(STAR);
            t.mine |= !me.is_empty() && &*r.assigned == me;
            t.linked |= cards.of(r) != 0;
        }
        threads
    }
    /// ¿Está la conversación en la situación que pide la vista (o el filtro de pendientes)?
    fn wanted(&self, t: &Thread) -> bool {
        let ok = match self.q.view {
            View::Waiting => t.wait,
            View::FollowUp => !t.latest_in && t.linked && self.now - t.latest_date > 3 * 86400,
            View::Mine => t.mine,
            _ => true,
        };
        ok && (!self.q.waiting || t.wait)
    }
    /// Primer filtro: lo que se resuelve con el índice. Devuelve la posición de las filas
    /// elegidas y, de ellas, las que aún tienen que encontrar las palabras en el cuerpo.
    fn pick(&self, all: Option<&Threads>) -> (Vec<usize>, Deep<'a>) {
        let words = &self.q.words;
        let mut picked: Vec<usize> = Vec::new();
        let mut deep = Deep::default();
        for (i, r) in self.rows.iter().enumerate() {
            if !self.vis.sees(r) || !Store::matches(self.q, r, self.cards) {
                continue;
            }
            if let Some(threads) = all {
                if !threads.get(&r.thread).is_some_and(|t| self.wanted(t)) {
                    continue;
                }
            }
            if !words.picks(&[&r.hay], "", "") {
                // Encontrar un mensaje por su texto es saber qué dice: hay que poder leerlo.
                if !self.vis.read.contains(&r.account) {
                    continue;
                }
                deep.insert(r.id, &r.hay);
            }
            picked.push(i);
        }
        (picked, deep)
    }
    /// Las filas de la página pedida, una por conversación si se agrupan, y cuántas hay en total.
    fn page(
        &self,
        picked: Vec<usize>,
        deep: &Deep,
        in_body: &Ids,
        skip: usize,
        limit: usize,
    ) -> (Vec<&'a Row>, usize) {
        let grouped = self.q.threads;
        let mut shown: Vec<&Row> = Vec::new();
        let mut seen = Ids::with_capacity_and_hasher(
            if grouped { picked.len() / 2 } else { 0 },
            Fast::default(),
        );
        let mut total = 0;
        for i in picked {
            let r = &self.rows[i];
            if deep.contains_key(&r.id) && !in_body.contains(&r.id) {
                continue;
            }
            if grouped && !seen.insert(r.thread) {
                continue;
            }
            total += 1;
            if total > skip && shown.len() < limit {
                shown.push(r);
            }
        }
        (shown, total)
    }
    /// Lo que se enseña de una fila: el estado de su conversación o el del mensaje solo.
    fn hit(&self, r: &Row, t: &Thread) -> Hit {
        if self.q.threads {
            Hit {
                id: r.id,
                thread: r.thread,
                count: t.count,
                unread: t.unread,
                att: t.att,
                star: t.star,
                waiting: t.wait,
            }
        } else {
            Hit {
                id: r.id,
                thread: r.thread,
                count: 1,
                unread: r.is(UNREAD) as u32,
                att: r.is(ATT),
                star: r.is(STAR),
                waiting: t.wait && r.date == t.latest_date,
            }
        }
    }
}

/// (mensajes, no leídos) de cada vista, por su posición en la enumeración. Se usa una vez por
/// mensaje guardado, y el programa se compila sin integrar por su cuenta las funciones
/// pequeñas: de ahí los `inline(always)`.
struct Tally([(u32, u32); View::EVERY.len()]);
impl Tally {
    #[inline(always)]
    fn add(&mut self, v: View, unread: bool) {
        let s = &mut self.0[v as usize];
        s.0 += 1;
        s.1 += unread as u32;
    }
    /// Suma el mensaje en las vistas que solo dependen de él: destacados y las del CRM.
    #[inline(always)]
    fn views(&mut self, r: &Row, u: bool, cards: &Cards) {
        self.add(View::All, false);
        if r.is(STAR) {
            self.add(View::Starred, false);
        }
        let (cat, card) = (r.cat(), cards.of(r));
        if card != 0 {
            if cards.leads.contains(&card) {
                self.add(View::Leads, u);
            } else {
                self.add(View::Clients, u);
            }
        }
        if (card != 0 && cards.deals.contains(&card)) || cat == Cat::Deal {
            self.add(View::Deals, u);
        }
        match cat {
            Cat::Quote | Cat::Accepted | Cat::Rejected => self.add(View::Quotes, u),
            Cat::Invoice => self.add(View::Invoices, u),
            Cat::Payment => self.add(View::Payments, u),
            Cat::Supplier => self.add(View::Suppliers, u),
            _ => {}
        }
        if card == 0 && !cat.automatic() && r.folder == INBOX && !r.is(OUTBOUND) {
            self.add(View::Unlinked, u);
        }
    }
    /// Pasa las sumas a los contadores; una vista vacía no aparece.
    fn publish(&self, c: &mut Counts) {
        for v in View::EVERY {
            let (total, unread) = self.0[v as usize];
            if total > 0 {
                c.total.insert(v.key(), total);
            }
            if unread > 0 {
                c.unread.insert(v.key(), unread);
            }
        }
    }
}

impl Store {
    /// ¿Entra el mensaje en la vista o carpeta de la consulta?
    fn in_view(q: &Query, r: &Row, cards: &Cards) -> bool {
        let searching = q.everywhere && q.filtered();
        let card = cards.of(r);
        match q.view {
            _ if q.dir != 0 => true,
            _ if searching => r.folder != SPAM && r.folder != TRASH,
            View::Inbox => r.folder == INBOX,
            View::Unread => r.folder == INBOX && r.is(UNREAD),
            View::Starred => r.is(STAR) && r.folder != TRASH && r.folder != SPAM,
            View::Sent => r.folder == SENT,
            View::Archive => r.folder == ARCHIVE,
            View::Spam => r.folder == SPAM,
            View::Trash => r.folder == TRASH,
            View::All => r.folder != SPAM && r.folder != TRASH && r.folder != DRAFTS,
            View::Drafts => r.folder == DRAFTS,
            // Las vistas del CRM no enseñan spam ni papelera.
            _ if r.folder == SPAM || r.folder == TRASH => false,
            View::Clients => card != 0 && !cards.leads.contains(&card),
            View::Leads => card != 0 && cards.leads.contains(&card),
            View::Deals => (card != 0 && cards.deals.contains(&card)) || r.cat() == Cat::Deal,
            View::Quotes => matches!(r.cat(), Cat::Quote | Cat::Accepted | Cat::Rejected),
            View::Invoices => r.cat() == Cat::Invoice,
            View::Payments => r.cat() == Cat::Payment,
            View::Suppliers => r.cat() == Cat::Supplier,
            View::Unlinked => {
                card == 0 && !r.cat().automatic() && r.folder == INBOX && !r.is(OUTBOUND)
            }
            // Dependen del último mensaje de la conversación: se resuelven al agrupar.
            View::Waiting | View::FollowUp | View::Mine => true,
        }
    }
    /// ¿Está el mensaje en la vista y pasa los filtros? Las palabras sueltas se miran aparte.
    pub(super) fn matches(q: &Query, r: &Row, cards: &Cards) -> bool {
        if q.account != 0 && r.account != q.account {
            return false;
        }
        if q.dir != 0 {
            // Una carpeta propia se mira tal cual: ni vistas ni reglas de la entrada.
            if r.folder != OTHER || r.dir != q.dir {
                return false;
            }
        }
        if !Self::in_view(q, r, cards) {
            return false;
        }
        let card = cards.of(r);
        if (q.unread && !r.is(UNREAD)) || (q.starred && !r.is(STAR)) || (q.att && !r.is(ATT)) {
            return false;
        }
        if q.kind == 1 && (card == 0 || cards.leads.contains(&card)) {
            return false;
        }
        if q.kind == 2 && !(card != 0 && cards.deals.contains(&card)) {
            return false;
        }
        if q.cat.is_some_and(|c| c != r.cat())
            || (q.contact != 0 && card != q.contact)
            || (!q.assigned.is_empty() && *r.assigned != *q.assigned)
            || (q.since != 0 && r.date < q.since)
            || (q.until != 0 && r.date >= q.until)
        {
            return false;
        }
        if !q.label.is_empty() && !r.labels.split('\x01').any(|l| l == q.label) {
            return false;
        }
        [&q.from, &q.to, &q.subject]
            .iter()
            .enumerate()
            .all(|(n, find)| find.is_empty() || find.picks(&[r.field(n)], "", ""))
    }
    /// Los candidatos que llevan todas las palabras entre el cuerpo y lo demás.
    pub(super) fn in_text(&self, words: &Find, candidates: &Deep) -> Ids {
        let mut found = Ids::default();
        if candidates.is_empty() {
            return found;
        }
        let Ok(r) = self.db.begin_read() else {
            return found;
        };
        let Ok(t) = r.open_table(TEXT) else {
            return found;
        };
        let has = |hay: &str, text: &str| words.picks(&[hay, text], "", "");
        // Pocos candidatos: lecturas sueltas. Muchos: un recorrido secuencial, que es más rápido.
        if candidates.len() < 2000 {
            for (id, hay) in candidates {
                if let Ok(Some(v)) = t.get(*id) {
                    if has(hay, v.value()) {
                        found.insert(*id);
                    }
                }
            }
        } else if let Ok(iter) = t.iter() {
            for (k, v) in iter.flatten() {
                let hay = candidates.get(&k.value());
                if hay.is_some_and(|hay| has(hay, v.value())) {
                    found.insert(k.value());
                }
            }
        }
        found
    }
    /// Lista de mensajes o conversaciones que una persona puede ver.
    pub fn list(
        &self,
        q: &Query,
        vis: &Vis,
        cards: &Cards,
        me: &str,
        skip: usize,
        limit: usize,
    ) -> Page {
        let Ok(idx) = self.idx.read() else {
            return Page {
                hits: vec![],
                total: 0,
            };
        };
        let search = Search {
            rows: &idx.rows,
            q,
            vis,
            cards,
            me,
            now: Utc::now().timestamp(),
        };
        // Solo unas pocas vistas dependen del estado de todas las conversaciones. En las demás
        // basta con reunir, al final, el de las que se van a enseñar.
        let all = (q.waiting || matches!(q.view, View::Waiting | View::FollowUp | View::Mine))
            .then(|| search.threads(None));
        let (picked, deep) = search.pick(all.as_ref());
        let in_body = if deep.is_empty() {
            Ids::default()
        } else {
            self.in_text(&q.words, &deep)
        };
        let (shown, total) = search.page(picked, &deep, &in_body, skip, limit);
        let threads = all.unwrap_or_else(|| {
            search.threads(Some(&shown.iter().map(|r| r.thread).collect::<Ids>()))
        });
        let hits = shown
            .into_iter()
            .map(|r| search.hit(r, &threads[&r.thread]))
            .collect();
        Page { hits, total }
    }
    /// Contadores del menú de carpetas, solo con lo que la persona puede ver.
    pub fn counts(&self, vis: &Vis, cards: &Cards, me: &str, account: u64) -> Counts {
        let mut c = Counts::default();
        let Ok(idx) = self.idx.read() else {
            return c;
        };
        let now = Utc::now().timestamp();
        let mut latest = Ids::with_capacity_and_hasher(idx.rows.len() / 2, Fast::default());
        let mut mine = Ids::default();
        let mut sums = Tally([(0, 0); View::EVERY.len()]);
        for r in &idx.rows {
            if !vis.sees(r) {
                continue;
            }
            let u = r.is(UNREAD);
            if r.folder == INBOX && u {
                *c.accounts.entry(r.account).or_default() += 1;
            }
            if account != 0 && r.account != account {
                continue;
            }
            match r.folder {
                INBOX => {
                    sums.add(View::Inbox, u);
                    if u {
                        sums.add(View::Unread, true);
                    }
                }
                SENT => sums.add(View::Sent, false),
                ARCHIVE => sums.add(View::Archive, false),
                SPAM => sums.add(View::Spam, u),
                TRASH => sums.add(View::Trash, false),
                OTHER => {
                    let d = c.dirs.entry((r.account, r.dir)).or_default();
                    d.0 += 1;
                    d.1 += u as u32;
                }
                _ => {}
            }
            // Igual que la vista «Todos los correos»: sin spam, papelera ni borradores.
            if r.folder == SPAM || r.folder == TRASH || r.folder == DRAFTS {
                continue;
            }
            sums.views(r, u, cards);
            if !me.is_empty() && &*r.assigned == me && mine.insert(r.thread) {
                sums.add(View::Mine, true);
            }
            // Solo el último mensaje de cada conversación decide si está pendiente.
            if latest.insert(r.thread) {
                if awaits(r, cards, now) {
                    sums.add(View::Waiting, true);
                }
                if r.is(OUTBOUND) && cards.of(r) != 0 && now - r.date > 3 * 86400 {
                    sums.add(View::FollowUp, true);
                }
            }
        }
        sums.publish(&mut c);
        c
    }
    /// Correos sin leer en la bandeja de entrada que la persona puede ver.
    pub fn unread(&self, vis: &Vis) -> u32 {
        self.idx.read().map_or(0, |i| {
            i.rows
                .iter()
                .filter(|r| r.folder == INBOX && r.is(UNREAD) && vis.sees(r))
                .count() as u32
        })
    }
}
