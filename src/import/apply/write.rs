//! Aplicación de un plan: una función por tipo de operación y, al final, el cierre del lote.
use super::*;
use std::io::{BufRead, BufReader};
use std::path::Path;

const INCOHERENT: &str = "Plan incoherente";
/// Bytes de datos no importados que se guardan de un lote. El diario se lee entero en memoria al abrir la
/// importación, al deshacerla y en cada copia de seguridad.
const LOST_MAX: usize = 2 << 20;
const LOST_REST: &str = "Su valor no cabe en el informe y sigue en el archivo original.";
/// Clave y valor de los campos que trae una fila, ya comprobados.
type Values = [(String, String)];

pub struct Request<'a> {
    pub kind: Kind,
    pub plan: &'a Path,
    pub review: &'a Path,
    pub stamp: &'a str,
    pub file: &'a str,
    pub digest: &'a str,
    pub counts: &'a Counts,
    pub who: &'a str,
    /// Milisegundos que tardó la comprobación previa; se suman al tiempo del lote.
    pub spent: u64,
}
/// Aplica el plan. Devuelve el número de lote.
///
/// Los permisos se miran otra vez, registro a registro: pudieron cambiar después de la comprobación. Si
/// alguno ya no alcanza, el plan no vale y hay que comprobar el archivo de nuevo.
pub fn commit(db: &Database, q: Request) -> Res<u64> {
    let started = std::time::Instant::now();
    if !import::kind_may(q.kind) {
        return Err(FORBIDDEN.into());
    }
    {
        let read = db.begin_read().map_err(err)?;
        if analysis::stamp(&read, q.kind)? != q.stamp {
            return Err(STALE.into());
        }
    }
    let _flushing = import::Flushing::start();
    let tx = db.begin_write().map_err(err)?;
    let batch;
    {
        let mut batches = tx.open_table(BATCHES).map_err(err)?;
        batch = next(&batches)?;
        let mut lot = Lot::open(&tx, batch, &q)?;
        lot.run(q.plan)?;
        lot.seal()?;
        (lot.journal.rows, lot.journal.lost) = incomplete(q.review)?;
        let record = lot.record(&q, started);
        let what = format!(
            "N.º {batch} · {}, {}",
            crate::import::wizard::plural(record.created, "creado", "creados"),
            crate::import::wizard::plural(record.updated, "actualizado", "actualizados")
        );
        log(&tx, q.who, q.kind, what)?;
        save_settings(&tx, &lot.settings)?;
        save(&mut batches, batch, &record)?;
        let mut journals = tx.open_table(JOURNALS).map_err(err)?;
        save(&mut journals, batch, &lot.journal)?;
    }
    tx.commit().map_err(err)?;
    Ok(batch)
}
/// Primer identificador libre de una tabla.
fn next(t: &Rows) -> Res<u64> {
    Ok(t.last().map_err(err)?.map_or(1, |row| row.0.value() + 1))
}
fn take(next: &mut u64) -> u64 {
    let id = *next;
    *next += 1;
    id
}

/// Fila del archivo de la que sale una operación, para el diario.
struct Origin {
    row: u32,
    label: String,
}
/// El lote mientras se guarda: las tablas abiertas y lo que se va anotando.
struct Lot<'a> {
    id: u64,
    kind: Kind,
    mark: String,
    who: &'a str,
    file: &'a str,
    contacts: Rows<'a>,
    products: Rows<'a>,
    past: Rows<'a>,
    next_contact: u64,
    next_product: u64,
    next_past: u64,
    settings: dashboard::Settings,
    journal: Journal,
    /// Fichas creadas por el lote: número provisional del plan e identificador definitivo.
    tmp: HashMap<u32, u64>,
    made_deals: HashSet<(u64, u64)>,
    /// Fichas creadas por el lote que después reciben oportunidades: su huella se fija al final.
    touched: HashSet<u64>,
    /// Fichas a las que ya se ha comprobado que la persona llega, y lo que puede con ellas. Se mira antes
    /// del primer cambio: el propio lote puede pasarlas de fase y con ella cambia el permiso que cuenta.
    reached: HashMap<u64, import::Say>,
}
impl<'a> Lot<'a> {
    fn open(tx: &'a redb::WriteTransaction, id: u64, q: &Request<'a>) -> Res<Self> {
        // El índice de contactos se rehace entero después de una importación.
        directory::mark(tx, 0)?;
        let contacts = tx.open_table(TABLE).map_err(err)?;
        let products = tx.open_table(sales::PRODUCTS).map_err(err)?;
        let past = tx.open_table(PAST).map_err(err)?;
        Ok(Lot {
            id,
            kind: q.kind,
            mark: marker(id),
            who: q.who,
            file: q.file,
            next_contact: next(&contacts)?,
            next_product: next(&products)?,
            next_past: next(&past)?,
            contacts,
            products,
            past,
            settings: settings(tx)?,
            journal: Journal::default(),
            tmp: HashMap::new(),
            made_deals: HashSet::new(),
            touched: HashSet::new(),
            reached: HashMap::new(),
        })
    }
    /// Aplica las operaciones del plan, una por línea y en su orden.
    fn run(&mut self, plan: &Path) -> Res<()> {
        let file = BufReader::new(std::fs::File::open(plan).map_err(err)?);
        for raw in file.lines() {
            self.step(serde_json::from_str(&raw.map_err(err)?).map_err(err)?)?
        }
        Ok(())
    }
    fn step(&mut self, op: Op) -> Res<()> {
        match op {
            Op::Contact {
                row,
                tmp,
                label,
                set,
            } => self.contact(Origin { row, label }, tmp, &set),
            Op::PatchContact {
                row,
                id,
                hash,
                label,
                set,
            } => self.patch_contact(Origin { row, label }, id, &hash, &set),
            Op::Product { row, label, set } => self.product(Origin { row, label }, &set),
            Op::PatchProduct {
                row,
                id,
                hash,
                label,
                set,
            } => self.patch_product(Origin { row, label }, id, &hash, &set),
            Op::Deal {
                row,
                client,
                label,
                set,
                stage,
            } => self.deal(Origin { row, label }, client, &set, stage),
            Op::PatchDeal {
                row,
                client,
                deal,
                hash,
                label,
                set,
            } => self.patch_deal(Origin { row, label }, (client, deal), &hash, &set),
            Op::Project {
                row,
                client,
                label,
                sheet,
            } => self.project(Origin { row, label }, client, sheet),
            Op::Past {
                row,
                client,
                label,
                set,
            } => self.past(Origin { row, label }, client, &set),
            Op::PatchPast {
                row,
                id,
                hash,
                label,
                set,
            } => self.patch_past(Origin { row, label }, id, &hash, &set),
        }
    }

    // ── Apuntes ──

    /// Línea del historial de una ficha.
    fn line(&self, event: &str) -> String {
        format!("{} UTC · {} · {} {event}", stamp(), self.who, self.mark)
    }
    fn made(&mut self, t: Entry, id: impl ToString, sub: u64, hash: String, from: Origin) {
        self.journal.made.push(Made {
            t,
            id: id.to_string(),
            sub,
            hash,
            row: from.row,
            label: from.label,
        })
    }
    fn changed(&mut self, t: Entry, id: u64, sub: u64, from: Origin, fields: Vec<Diff>) {
        self.journal.changed.push(Changed {
            t,
            id: id.to_string(),
            sub,
            row: from.row,
            label: from.label,
            fields,
        })
    }
    fn resolve(&mut self, client: Target) -> Res<u64> {
        match client {
            Target::None => Ok(0),
            Target::Id(id) => self.reach(id).map(|()| id),
            Target::New(n) => Ok(*self.tmp.get(&n).ok_or(INCOHERENT)?),
        }
    }
    /// Comprueba que la persona sigue llegando a esta ficha.
    fn reach(&mut self, id: u64) -> Res<()> {
        if self.reached.contains_key(&id) {
            return Ok(());
        }
        let c: Contact = read(&self.contacts, id)?.ok_or(STALE)?;
        if !import::card_may(self.kind, &c) {
            return Err(STALE.into());
        }
        self.reached.insert(id, import::Say::on(&c));
        Ok(())
    }
    /// Lo que la persona puede con esta ficha. Las que ha creado el lote no están en `reached`.
    fn say(&self, c: &Contact) -> import::Say {
        let known = self.reached.get(&c.id).copied();
        known.unwrap_or_else(|| import::Say::on(c))
    }
    /// Comprueba que la persona sigue viendo los campos que se van a cambiar.
    fn sees(&self, set: &Values) -> Res<()> {
        if set.iter().all(|(k, _)| records::visible(self.kind, k)) {
            Ok(())
        } else {
            Err(STALE.into())
        }
    }

    // ── Contactos ──

    fn contact(&mut self, from: Origin, tmp: u32, set: &Values) -> Res<()> {
        let id = take(&mut self.next_contact);
        let mut c = records::contact_from(id, set);
        if c.name.trim().is_empty() {
            return Err(INCOHERENT.into());
        }
        if !import::stage_may(c.stage)
            || !import::card_owner_may(&c)
            || !import::field_may(&c, "email", &c.email)
        {
            return Err(STALE.into());
        }
        let mut said = format!("Ficha creada al importar «{}»", self.file);
        if c.stage != Stage::Lead {
            said += &format!(" · {}", c.stage)
        }
        c.history.push(self.line(&said));
        save(&mut self.contacts, id, &c)?;
        self.tmp.insert(tmp, id);
        let hash = core(&c, self.id, &self.made_deals)?;
        self.made(Entry::Contact, id, 0, hash, from);
        Ok(())
    }
    fn patch_contact(&mut self, from: Origin, id: u64, hash: &str, set: &Values) -> Res<()> {
        self.reach(id)?;
        self.sees(set)?;
        let mut c: Contact = reviewed(&self.contacts, id, hash)?;
        if !set.iter().all(|(k, v)| import::field_may(&c, k, v)) {
            return Err(STALE.into());
        }
        let fields = CONTACTS.patch(&mut c, set);
        // De la fase se dice a cuál: es lo que cuenta cuándo pasó a cliente.
        let names: Vec<String> = fields
            .iter()
            .map(
                |(k, _, now)| match (records::label(Kind::Clients, k), k.as_str()) {
                    (label, "stage") => format!("{label} · {now}"),
                    (label, _) => label.to_owned(),
                },
            )
            .collect();
        c.history
            .push(self.line(&format!("Datos actualizados: {}", names.join(", "))));
        save(&mut self.contacts, id, &c)?;
        self.changed(Entry::Contact, id, 0, from, fields);
        Ok(())
    }

    // ── Productos ──

    fn product(&mut self, from: Origin, set: &Values) -> Res<()> {
        let id = take(&mut self.next_product);
        let mut p = sales::Product {
            id,
            name: String::new(),
            unit: 0,
            rate: 0,
            active: true,
            reference: String::new(),
            detail: String::new(),
            category: String::new(),
            ext: String::new(),
        };
        for (k, v) in set {
            records::product_set(&mut p, k, v)
        }
        if p.name.trim().is_empty() || !(0..=100).contains(&p.rate) || p.unit < 0 {
            return Err(INCOHERENT.into());
        }
        let json = save(&mut self.products, id, &p)?;
        self.made(Entry::Product, id, 0, records::hash(&json), from);
        Ok(())
    }
    fn patch_product(&mut self, from: Origin, id: u64, hash: &str, set: &Values) -> Res<()> {
        self.sees(set)?;
        let mut p: sales::Product = reviewed(&self.products, id, hash)?;
        let fields = PRODUCTS.patch(&mut p, set);
        save(&mut self.products, id, &p)?;
        self.changed(Entry::Product, id, 0, from, fields);
        Ok(())
    }

    // ── Oportunidades ──

    fn deal(&mut self, from: Origin, client: Target, set: &Values, stage: bool) -> Res<()> {
        let id = self.resolve(client)?;
        let mut c: Contact = read(&self.contacts, id)?.ok_or(STALE)?;
        let mut d = Deal {
            id: c.deals.iter().map(|d| d.id).max().unwrap_or(0) + 1,
            status: DealStatus::Open,
            ..Default::default()
        };
        for (k, v) in set {
            records::deal_set(&mut d, k, v)
        }
        if d.name.trim().is_empty() || c.deals.len() >= 200 {
            return Err("Una ficha no admite más oportunidades.".into());
        }
        let say = self.say(&c);
        if !import::owner_may(self.kind, &d.owner, say.owner)
            || stage && d.status == DealStatus::Won && !say.client
        {
            return Err(STALE.into());
        }
        c.history
            .push(self.line(&format!("Oportunidad importada · {}", d.name)));
        if stage {
            self.advance(id, &mut c, &d, from.row)
        }
        self.made_deals.insert((id, d.id));
        if matches!(client, Target::New(_)) {
            self.touched.insert(id);
        }
        let hash = records::hash(&records::json(&d)?);
        self.made(Entry::Deal, id, d.id, hash, from);
        c.deals.push(d);
        save(&mut self.contacts, id, &c)?;
        Ok(())
    }
    /// Pasa la ficha a la fase que corresponde a su nueva oportunidad.
    fn advance(&mut self, id: u64, c: &mut Contact, d: &Deal, row: u32) {
        let Some(next) = c.stage.after(d.status) else {
            return;
        };
        let label = c.name.clone();
        let fields = vec![("stage".into(), c.stage.to_string(), next.to_string())];
        self.changed(Entry::Contact, id, 0, Origin { row, label }, fields);
        c.stage = next;
        c.history.push(self.line(&format!("Fase · {next}")));
    }
    fn patch_deal(
        &mut self,
        from: Origin,
        (client, deal): (u64, u64),
        hash: &str,
        set: &Values,
    ) -> Res<()> {
        self.reach(client)?;
        let mut c: Contact = read(&self.contacts, client)?.ok_or(STALE)?;
        let may = self.say(&c).owner;
        if !set
            .iter()
            .all(|(k, _)| records::deal_visible(&c, k) && (may || k != "owner"))
        {
            return Err(STALE.into());
        }
        let d = c.deals.iter_mut().find(|d| d.id == deal).ok_or(STALE)?;
        if records::hash(&records::json(&*d)?) != hash {
            return Err(STALE.into());
        }
        let fields = DEALS.patch(d, set);
        let event = format!("Oportunidad actualizada · {}", d.name);
        c.history.push(self.line(&event));
        save(&mut self.contacts, client, &c)?;
        self.changed(Entry::Deal, client, deal, from, fields);
        Ok(())
    }

    // ── Proyectos ──

    fn project(&mut self, from: Origin, client: Target, mut sheet: kanban::Sheet) -> Res<()> {
        sheet.client = self.resolve(client)?;
        if !import::owner_may(self.kind, &sheet.assigned, import::assigns(self.kind)) {
            return Err(STALE.into());
        }
        let mut buf = [0; 8];
        getrandom::getrandom(&mut buf).map_err(err)?;
        let key = format!("K-{:016x}", u64::from_be_bytes(buf));
        let p = kanban::Project::imported(
            sheet,
            format!(
                "{} · {} · Importado · lote #{}",
                chrono::Local::now().format("%d/%m/%Y %H:%M"),
                self.who,
                self.id
            ),
        );
        let hash = records::hash(&records::json(&p)?);
        self.made(Entry::Project, &key, 0, hash, from);
        self.settings.projects_mut().insert(key, p);
        Ok(())
    }

    // ── Facturas históricas ──

    fn past(&mut self, from: Origin, client: Target, set: &Values) -> Res<()> {
        let id = take(&mut self.next_past);
        let mut p = Past {
            id,
            batch: self.id,
            client: self.resolve(client)?,
            ..Default::default()
        };
        for (k, v) in set {
            records::past_set(&mut p, k, v)
        }
        let json = save(&mut self.past, id, &p)?;
        self.made(Entry::Invoice, id, 0, records::hash(&json), from);
        Ok(())
    }
    fn patch_past(&mut self, from: Origin, id: u64, hash: &str, set: &Values) -> Res<()> {
        self.sees(set)?;
        let mut p: Past = reviewed(&self.past, id, hash)?;
        let fields = INVOICES.patch(&mut p, set);
        save(&mut self.past, id, &p)?;
        self.changed(Entry::Invoice, id, 0, from, fields);
        Ok(())
    }

    // ── Cierre ──

    /// Fija la huella de las fichas que han recibido oportunidades después de crearse.
    fn seal(&mut self) -> Res<()> {
        for m in self
            .journal
            .made
            .iter_mut()
            .filter(|m| m.t == Entry::Contact)
        {
            let id: u64 = m.id.parse().map_err(err)?;
            if self.touched.contains(&id) {
                let c: Contact = read(&self.contacts, id)?.ok_or(STALE)?;
                m.hash = core(&c, self.id, &self.made_deals)?
            }
        }
        Ok(())
    }
    /// Resumen del lote para el historial.
    fn record(&self, q: &Request, started: std::time::Instant) -> Batch {
        // Una ficha puede cambiar varias veces en el mismo lote y cuenta una sola.
        let updated: HashSet<(Entry, &str, u64)> = self
            .journal
            .changed
            .iter()
            .map(|c| (c.t, c.id.as_str(), c.sub))
            .collect();
        Batch {
            id: self.id,
            kind: q.kind.slug().into(),
            file: q.file.into(),
            by: q.who.into(),
            at: chrono::Local::now().to_rfc3339(),
            ms: q.spent + started.elapsed().as_millis() as u64,
            rows: q.counts.rows,
            created: self.journal.made.len(),
            updated: updated.len(),
            duplicates: q.counts.dup,
            errors: q.counts.errors,
            ignored: q.counts.excluded + q.counts.ignored + q.counts.review,
            state: BatchState::Done,
            digest: q.digest.into(),
            ..Default::default()
        }
    }
}
/// El registro que se va a actualizar, si sigue como cuando se revisó el archivo.
fn reviewed<T: serde::de::DeserializeOwned>(t: &Rows, id: u64, hash: &str) -> Res<T> {
    let raw = t.get(id).map_err(err)?.ok_or(STALE)?;
    if records::hash(raw.value()) != hash {
        return Err(STALE.into());
    }
    serde_json::from_str(raw.value()).map_err(err)
}
impl<T> Access<T> {
    /// Cambia los campos y devuelve, de cada uno, el valor que tenía y el que ha quedado.
    fn patch(&self, item: &mut T, set: &Values) -> Vec<Diff> {
        let mut fields = vec![];
        for (k, v) in set {
            let before = (self.get)(item, k);
            (self.set)(item, k, v);
            fields.push((k.clone(), before, (self.get)(item, k)));
        }
        fields
    }
}
/// Para el informe: las filas que no cambiaron nada y las que se importaron sin algún dato.
fn incomplete(review: &Path) -> Res<(Vec<Line>, Vec<Line>)> {
    let (mut rows, mut lost, mut size) = (vec![], vec![], 0);
    let file = BufReader::new(std::fs::File::open(review).map_err(err)?);
    for raw in file.lines() {
        let raw = raw.map_err(err)?;
        let mut parts = raw.splitn(3, '\t');
        let (Some(status), Some(warned), Some(json)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let status = Outcome::parse(status).and_then(Outcome::left_out);
        if status.is_none() && warned != "w" {
            continue;
        }
        let r: analysis::Review = serde_json::from_str(json).map_err(err)?;
        let Some(status) = status else {
            if !r.lost.is_empty() {
                size += r.lost.iter().map(String::len).sum::<usize>();
                lost.push(Line {
                    row: r.n,
                    label: r.label,
                    notes: if size > LOST_MAX {
                        vec![LOST_REST.into()]
                    } else {
                        r.lost
                    },
                    ..Default::default()
                })
            }
            continue;
        };
        let mut notes: Vec<String> = r.issues.iter().map(|i| i.m.clone()).collect();
        if let Some(d) = &r.dup {
            notes.push(format!("Coincide con {} por {}.", d.label, d.reason()))
        }
        rows.push(Line {
            row: r.n,
            status: status.into(),
            label: r.label,
            notes,
        });
    }
    Ok((rows, lost))
}
