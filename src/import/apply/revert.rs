//! Reversión de un lote: devuelve los valores anteriores y retira lo creado, salvo lo que
//! alguien haya cambiado después.
use super::*;

const LATER: &str = "Se ha modificado después de importar y se conserva.";
pub const LINKED: &str = "Tiene proyectos o facturas asociados y se conserva.";
const TALKED: &str = "Tiene conversaciones de WhatsApp y se conserva.";
const UNSEEN: &str = "Tu perfil no ve estos datos y se conservan tal como están";
const CLOSED: &str = "No está al alcance de quien deshace la importación y se conserva.";
/// El correo que se iba a devolver es ahora de otra ficha: una que ve quien deshace, o una que no.
const TAKEN: &str = "El correo que tenía lo usa ahora otra ficha y se conserva el que hay.";
const REFUSED: &str = "No se puede devolver el correo que tenía y se conserva el que hay.";
pub const MISSING: &str = "Lote inexistente";

#[derive(Default)]
pub struct Undo {
    /// Registros que se eliminan.
    pub removed: Vec<Line>,
    /// Registros a los que se devuelven sus valores anteriores.
    pub restored: Vec<Line>,
    /// Lo que se conserva, con el motivo.
    pub kept: Vec<Line>,
    pub done: bool,
}
/// Calcula la reversión de un lote y, si `apply` es verdadero, la ejecuta.
pub fn undo(db: &Database, id: u64, who: &str, apply: bool) -> Res<Undo> {
    let _flushing = import::Flushing::start();
    let tx = db.begin_write().map_err(err)?;
    let mut out;
    {
        let mut batches = tx.open_table(BATCHES).map_err(err)?;
        let mut record: Batch = read(&batches, id)?.ok_or(MISSING)?;
        if record.state == BatchState::Undone {
            return Err("Esta importación ya está deshecha.".into());
        }
        let mut journals = tx.open_table(JOURNALS).map_err(err)?;
        let journal: Journal = read(&journals, id)?.ok_or("Lote sin diario")?;
        let mut r = Reversal::open(&tx, &record, who, &journal)?;
        // Del último cambio al primero: si el archivo tocó dos veces el mismo campo, el valor
        // que hay que devolver es el de antes de la primera.
        for ch in journal.changed.iter().rev() {
            r.restore(ch)?
        }
        // El informe y el diario siguen en el orden del archivo.
        r.out.restored.reverse();
        r.out.kept.reverse();
        r.left.changed.reverse();
        for m in removal_order(&journal) {
            r.remove(m)?
        }
        if apply {
            r.close(&mut record);
            let what = format!(
                "N.º {id} · {} · {} eliminados, {} restaurados, {} conservados",
                record.state.text().to_lowercase(),
                r.out.removed.len(),
                r.out.restored.len(),
                r.out.kept.len()
            );
            log(&tx, who, r.kind, what)?;
            save_settings(&tx, &r.settings)?;
            save(&mut batches, id, &record)?;
            save(&mut journals, id, &r.left)?;
        }
        out = r.out;
    }
    if apply {
        tx.commit().map_err(err)?;
        out.done = true
    } else {
        tx.abort().map_err(err)?
    }
    Ok(out)
}
/// Lo creado, empezando por lo que depende de otras fichas.
fn removal_order(journal: &Journal) -> Vec<&Made> {
    let mut made: Vec<&Made> = journal.made.iter().collect();
    made.sort_by_key(|m| match m.t {
        Entry::Deal => 0,
        Entry::Project => 1,
        Entry::Invoice => 2,
        Entry::Product => 3,
        Entry::Contact | Entry::Other(_) => 4,
    });
    made
}

/// Resultado de devolver los valores anteriores a un registro.
enum Restored {
    Missing(&'static str),
    /// No está al alcance de la persona: queda como está, y otra puede deshacerlo después.
    Closed,
    /// Nombres de los campos devueltos, campos que alguien cambió después y, si ya no se puede devolver, el
    /// correo con su motivo. Al final, los que la persona no ve.
    Fields(
        Vec<String>,
        Vec<Diff>,
        Option<(Diff, &'static str)>,
        Vec<Diff>,
    ),
}
/// Resultado de retirar un registro creado por el lote.
enum Removed {
    Done,
    Gone,
    Kept(&'static str),
}
/// La reversión en curso: las tablas abiertas, lo ya hecho y lo que queda sin deshacer.
struct Reversal<'a> {
    tx: &'a redb::WriteTransaction,
    id: u64,
    kind: Kind,
    who: &'a str,
    mark: String,
    contacts: Rows<'a>,
    products: Rows<'a>,
    past: Rows<'a>,
    settings: dashboard::Settings,
    /// Oportunidades que creó el lote: no cuentan como actividad posterior de su ficha.
    made_deals: HashSet<(u64, u64)>,
    /// Si la persona alcanza cada ficha. Se mira antes del primer cambio, como al guardar.
    reached: HashMap<u64, bool>,
    /// Fichas con proyectos o facturas. Se reúnen la primera vez que hacen falta.
    linked: Option<HashSet<u64>>,
    /// Ficha que tiene cada correo. Se reúnen igual.
    mails: Option<HashMap<String, u64>>,
    /// Diario que queda guardado: lo que no se ha podido deshacer.
    left: Journal,
    out: Undo,
}
impl<'a> Reversal<'a> {
    fn open(
        tx: &'a redb::WriteTransaction,
        record: &Batch,
        who: &'a str,
        journal: &Journal,
    ) -> Res<Self> {
        // El índice de contactos se rehace entero después de deshacer.
        directory::mark(tx, 0)?;
        Ok(Reversal {
            tx,
            id: record.id,
            kind: record.kind().unwrap_or(Kind::Clients),
            who,
            mark: marker(record.id),
            contacts: tx.open_table(TABLE).map_err(err)?,
            products: tx.open_table(sales::PRODUCTS).map_err(err)?,
            past: tx.open_table(PAST).map_err(err)?,
            settings: settings(tx)?,
            made_deals: journal
                .made
                .iter()
                .filter(|m| m.t == Entry::Deal)
                .filter_map(|m| Some((m.id.parse().ok()?, m.sub)))
                .collect(),
            reached: HashMap::new(),
            linked: None,
            mails: None,
            left: Journal {
                rows: journal.rows.clone(),
                lost: journal.lost.clone(),
                ..Default::default()
            },
            out: Undo::default(),
        })
    }
    /// Línea del historial de una ficha.
    fn line(&self, event: &str) -> String {
        format!(
            "{} UTC · {} · {} deshecha · {event}",
            stamp(),
            self.who,
            self.mark
        )
    }
    /// ¿Puede la persona cambiar esta ficha con este tipo de importación?
    fn reaches(&mut self, c: &Contact) -> bool {
        let kind = self.kind;
        *(self.reached.entry(c.id)).or_insert_with(|| import::card_may(kind, c))
    }
    fn keep(&mut self, t: Entry, row: u32, label: &str, why: &str) {
        self.out.kept.push(Line {
            row,
            status: t.name().into(),
            label: label.into(),
            notes: vec![why.into()],
        })
    }

    // ── 1. Devolver los valores anteriores a los registros modificados ──

    fn restore(&mut self, ch: &Changed) -> Res<()> {
        let id: u64 = ch.id.parse().unwrap_or(0);
        let result = match ch.t {
            Entry::Contact | Entry::Deal => self.restore_contact(id, ch)?,
            Entry::Product => restore_row(&mut self.products, &PRODUCTS, id, ch)?,
            // Una importación nunca cambia un proyecto que ya existía.
            Entry::Invoice | Entry::Project | Entry::Other(_) => {
                restore_row(&mut self.past, &INVOICES, id, ch)?
            }
        };
        let (back, mut pending, taken, unseen) = match result {
            Restored::Missing(why) => {
                self.keep(ch.t, ch.row, &ch.label, why);
                return Ok(());
            }
            Restored::Closed => {
                self.keep(ch.t, ch.row, &ch.label, CLOSED);
                self.left.changed.push(ch.clone());
                return Ok(());
            }
            Restored::Fields(back, pending, taken, unseen) => (back, pending, taken, unseen),
        };
        if !back.is_empty() {
            self.out.restored.push(Line {
                row: ch.row,
                status: ch.t.name().into(),
                label: ch.label.clone(),
                notes: back,
            })
        }
        let names = |list: &[Diff]| -> String {
            let v: Vec<&str> = (list.iter())
                .map(|f| records::label(ch.t.kind(), &f.0))
                .collect();
            v.join(", ")
        };
        for (list, why) in [
            (
                &pending,
                "Se ha modificado después de importar y se conserva tal como está",
            ),
            // Ni siquiera si sigue como lo dejó la importación.
            (&unseen, UNSEEN),
        ] {
            if !list.is_empty() {
                let why = format!("{why} ({}).", names(list));
                self.keep(ch.t, ch.row, &ch.label, &why)
            }
        }
        pending.extend(unseen);
        if let Some((mail, why)) = taken {
            self.keep(ch.t, ch.row, &ch.label, why);
            pending.push(mail)
        }
        if !pending.is_empty() {
            self.left.changed.push(Changed {
                fields: pending,
                ..ch.clone()
            })
        }
        Ok(())
    }
    /// Los campos de una ficha o de una de sus oportunidades.
    fn restore_contact(&mut self, id: u64, ch: &Changed) -> Res<Restored> {
        let Some(mut c) = read::<Contact>(&self.contacts, id)? else {
            return Ok(Restored::Missing("El registro ya no existe."));
        };
        if !self.reaches(&c) {
            return Ok(Restored::Closed);
        }
        let mut taken = None;
        // Lo que la persona no ve tampoco lo cambia, como al importar.
        let see = |k: &str| match ch.t {
            Entry::Deal => records::deal_visible(&c, k),
            _ => records::visible(Kind::Clients, k),
        };
        let (mut fields, unseen): (Vec<Diff>, Vec<Diff>) =
            ch.fields.iter().cloned().partition(|f| see(&f.0));
        let (back, pending) = if ch.t == Entry::Contact {
            let mail =
                |(k, before, after): &Diff| k == "email" && !before.is_empty() && *after == c.email;
            if let Some(i) = fields.iter().position(mail) {
                if let Some(why) = self.mail_taken(id, &fields[i].1)? {
                    taken = Some((fields.remove(i), why))
                }
            }
            CONTACTS.give_back(&mut c, &fields)
        } else if let Some(d) = c.deals.iter_mut().find(|d| d.id == ch.sub) {
            DEALS.give_back(d, &fields)
        } else {
            return Ok(Restored::Missing("La oportunidad ya no existe."));
        };
        if !back.is_empty() {
            c.history
                .push(self.line(&format!("Datos restaurados: {}", back.join(", "))));
            save(&mut self.contacts, id, &c)?;
        }
        Ok(Restored::Fields(back, pending, taken, unseen))
    }
    /// Por qué no se le puede devolver a esta ficha su correo, si ya es de otra: dos no lo comparten. Si se
    /// puede, queda apuntado.
    fn mail_taken(&mut self, id: u64, mail: &str) -> Res<Option<&'static str>> {
        #[derive(Deserialize)]
        struct Known {
            email: String,
        }
        let mut mails = match self.mails.take() {
            Some(mails) => mails,
            None => {
                let mut mails = HashMap::new();
                for row in self.contacts.iter().map_err(err)? {
                    let (id, raw) = row.map_err(err)?;
                    let c: Known = serde_json::from_str(raw.value()).map_err(err)?;
                    mails.insert(c.email, id.value());
                }
                mails
            }
        };
        let owner = *mails.entry(mail.into()).or_insert(id);
        self.mails = Some(mails);
        if owner == id {
            return Ok(None);
        }
        let other: Option<Contact> = read(&self.contacts, owner)?;
        let seen = other.is_some_and(|c| team::sees(&c));
        Ok(Some(if seen { TAKEN } else { REFUSED }))
    }

    // ── 2. Retirar lo creado ──

    fn remove(&mut self, m: &Made) -> Res<()> {
        let id: u64 = m.id.parse().unwrap_or(0);
        let result = match m.t {
            Entry::Deal => self.remove_deal(id, m)?,
            Entry::Project => self.remove_project(m)?,
            Entry::Invoice => remove_row(&mut self.past, id, &m.hash)?,
            Entry::Product => remove_row(&mut self.products, id, &m.hash)?,
            Entry::Contact | Entry::Other(_) => self.remove_contact(id, m)?,
        };
        match result {
            Removed::Done => self.out.removed.push(Line {
                row: m.row,
                status: m.t.name().into(),
                label: m.label.clone(),
                notes: vec![],
            }),
            Removed::Gone => self.keep(m.t, m.row, &m.label, "Ya no existe."),
            Removed::Kept(why) => {
                self.keep(m.t, m.row, &m.label, why);
                self.left.made.push(m.clone())
            }
        }
        Ok(())
    }
    fn remove_deal(&mut self, id: u64, m: &Made) -> Res<Removed> {
        let Some(mut c) = read::<Contact>(&self.contacts, id)? else {
            return Ok(Removed::Gone);
        };
        let Some(i) = c.deals.iter().position(|d| d.id == m.sub) else {
            return Ok(Removed::Gone);
        };
        if !self.reaches(&c) {
            return Ok(Removed::Kept(CLOSED));
        }
        if records::hash(&records::json(&c.deals[i])?) != m.hash {
            return Ok(Removed::Kept(LATER));
        }
        let d = c.deals.remove(i);
        c.history
            .push(self.line(&format!("Oportunidad retirada · {}", d.name)));
        save(&mut self.contacts, id, &c)?;
        Ok(Removed::Done)
    }
    fn remove_project(&mut self, m: &Made) -> Res<Removed> {
        let Some(p) = self.settings.projects().get(&m.id) else {
            return Ok(Removed::Gone);
        };
        if records::hash(&records::json(p)?) != m.hash {
            return Ok(Removed::Kept(
                "Tiene cambios, tareas o archivos posteriores y se conserva.",
            ));
        }
        let client: Option<Contact> = read(&self.contacts, p.sheet(&m.id).client)?;
        if !kanban::reaches(perms::A::Importar, p, client.as_ref()) {
            return Ok(Removed::Kept(CLOSED));
        }
        self.settings.projects_mut().remove(&m.id);
        Ok(Removed::Done)
    }
    fn remove_contact(&mut self, id: u64, m: &Made) -> Res<Removed> {
        let Some(c) = read::<Contact>(&self.contacts, id)? else {
            return Ok(Removed::Gone);
        };
        if core(&c, self.id, &self.made_deals)? != m.hash {
            return Ok(Removed::Kept(
                "Tiene actividad posterior (notas, tareas, presupuestos, oportunidades o cambios) y se conserva.",
            ));
        }
        if self.linked()?.contains(&id) {
            return Ok(Removed::Kept(LINKED));
        }
        // Una ficha se retira con el permiso de las fichas, aunque la creara otro tipo de importación.
        if !import::card_may(Kind::Clients, &c) {
            return Ok(Removed::Kept(CLOSED));
        }
        if whatsapp::talks(self.tx, id)? {
            return Ok(Removed::Kept(TALKED));
        }
        // Los números de ficha se dan por el último que hay: el de la última se queda en blanco, como al
        // borrar un contacto. Si se repitiera, un enlace viejo llevaría a otra persona.
        if self.contacts.last().map_err(err)?.map(|row| row.0.value()) == Some(id) {
            let blank = Contact {
                id,
                erased: true,
                stage: Stage::Archived,
                ..Default::default()
            };
            save(&mut self.contacts, id, &blank)?;
        } else {
            self.contacts.remove(id).map_err(err)?;
        }
        Ok(Removed::Done)
    }
    /// Dependencias vivas: proyectos y facturas históricas que apuntan a una ficha.
    fn linked(&mut self) -> Res<&HashSet<u64>> {
        let set = match self.linked.take() {
            Some(set) => set,
            None => {
                let mut set: HashSet<u64> = self
                    .settings
                    .projects()
                    .iter()
                    .map(|(k, p)| p.sheet(k).client)
                    .collect();
                for row in self.past.iter().map_err(err)? {
                    let p: Past = serde_json::from_str(row.map_err(err)?.1.value()).map_err(err)?;
                    set.insert(p.client);
                }
                set
            }
        };
        Ok(self.linked.insert(set))
    }

    // ── 3. Dejar constancia ──

    /// Anota en el lote y en el diario lo que se ha deshecho y lo que queda.
    fn close(&mut self, record: &mut Batch) {
        self.left.kept = self.out.kept.clone();
        record.state = if self.left.made.is_empty() && self.left.changed.is_empty() {
            BatchState::Undone
        } else {
            BatchState::PartlyUndone
        };
        record.undone_at = chrono::Local::now().to_rfc3339();
        record.undone_by = self.who.into();
    }
}
impl<T: Clone> Access<T> {
    /// Devuelve su valor anterior a los campos que siguen con el importado. Los demás los ha
    /// cambiado alguien después: se quedan como están y se devuelven aparte.
    fn give_back(&self, item: &mut T, fields: &[Diff]) -> (Vec<String>, Vec<Diff>) {
        let (mut back, mut pending) = (vec![], vec![]);
        let current = item.clone();
        for (k, before, after) in fields {
            if (self.get)(&current, k) == *after {
                (self.set)(item, k, before);
                back.push(records::label(self.kind, k).to_owned())
            } else {
                pending.push((k.clone(), before.clone(), after.clone()))
            }
        }
        (back, pending)
    }
}
/// Los campos de un producto o de una factura histórica.
fn restore_row<T: Clone + Serialize + serde::de::DeserializeOwned>(
    t: &mut Rows,
    access: &Access<T>,
    id: u64,
    ch: &Changed,
) -> Res<Restored> {
    let Some(mut item) = read::<T>(t, id)? else {
        return Ok(Restored::Missing("El registro ya no existe."));
    };
    let see = |f: &Diff| records::visible(ch.t.kind(), &f.0);
    let (fields, unseen): (Vec<Diff>, Vec<Diff>) = ch.fields.iter().cloned().partition(see);
    let (back, pending) = access.give_back(&mut item, &fields);
    if !back.is_empty() {
        save(t, id, &item)?;
    }
    Ok(Restored::Fields(back, pending, None, unseen))
}
/// Retira un producto o una factura histórica, que se comparan tal como están guardados.
fn remove_row(t: &mut Rows, id: u64, hash: &str) -> Res<Removed> {
    let current = t.get(id).map_err(err)?.map(|v| records::hash(v.value()));
    Ok(match current {
        None => Removed::Gone,
        Some(now) if now != hash => Removed::Kept(LATER),
        Some(_) => {
            t.remove(id).map_err(err)?;
            Removed::Done
        }
    })
}
