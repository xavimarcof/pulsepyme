//! El cliente citado en una fila de oportunidades, proyectos o facturas: se enlaza con su ficha,
//! se crea si así se ha elegido, o se explica por qué no se puede.
use super::clients::{HELD, hold_mail};
use super::index::Reach;
use super::*;

/// Qué ocurre si el cliente falta o no tiene ficha.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Need {
    /// Sin ficha no hay registro: oportunidades.
    Card,
    /// Hace falta el cliente, pero basta con su nombre: facturas.
    Name,
    /// Puede no haber cliente: proyectos.
    Optional,
}
/// Datos del cliente tal como los trae la fila.
#[derive(Clone)]
pub(super) struct Cited {
    name: String,
    tax: String,
    mail: String,
}
/// Ficha del CRM a la que corresponde el cliente citado, entre las que la persona puede usar.
enum Found {
    One(u64),
    Many(usize),
    /// Hay alguna, pero esta persona no puede usarla.
    Closed,
    Missing,
}
impl Cited {
    fn read(r: &mut Row, ix: &Index) -> Self {
        // Aquí no hay columna de país: uno que no es español vale si es el de una ficha que la persona ve.
        let known = |tax: &String| {
            let mut ids = ix.by_tax(tax).iter();
            ids.any(|id| ix.reach(*id) != Reach::Hidden)
        };
        let tax = |c: Cell| {
            let tax = c.plain();
            values::tax_id(&tax, true)
                .or_else(|why| values::tax_id(&tax, false).ok().filter(known).ok_or(why))
        };
        Cited {
            name: r.text("cliente"),
            tax: r.typed("cliente_nif", false, tax).unwrap_or_default(),
            mail: r
                .typed("cliente_email", false, |c| values::email(c.v))
                .unwrap_or_default(),
        }
    }
    /// El dato con el que se le nombra en los mensajes.
    fn shown(&self) -> String {
        let known = [&self.name, &self.tax, &self.mail];
        short(
            known
                .into_iter()
                .find(|v| !v.is_empty())
                .unwrap_or(&self.mail),
        )
    }
    /// Clave para no crear dos veces la ficha de un mismo cliente.
    fn key(&self) -> String {
        if !self.tax.is_empty() {
            self.tax.clone()
        } else if !self.mail.is_empty() {
            self.mail.clone()
        } else {
            fold(&self.name)
        }
    }
}
impl Job<'_> {
    /// El cliente citado en la fila. En un proyecto, «Interno» es no tenerlo, como en el tablero y en lo que se
    /// exporta, salvo que haya una ficha que se llame así.
    fn cite(&self, r: &mut Row) -> Cited {
        let who = Cited::read(r, &self.ix);
        let bare = who.tax.is_empty() && who.mail.is_empty() && fold(&who.name) == "interno";
        let inner = bare && self.input.kind == Kind::Projects;
        if inner && !self.ix.c_name.contains_key("interno") {
            return Cited {
                name: String::new(),
                ..who
            };
        }
        who
    }
    /// Localiza la ficha del cliente citado. Devuelve el destino, su nombre y su NIF.
    pub(super) fn client(&mut self, r: &mut Row, need: Need) -> Res<(Target, String, String)> {
        let who = self.cite(r);
        let target = self.link(r, &who, need)?;
        Ok((target, who.name, who.tax))
    }
    /// Quién es el cliente de una fila, para compararlo con el de otra: su ficha o, si no se sabe, como se le
    /// cita.
    pub(super) fn cited(&self, r: &mut Row) -> String {
        let who = self.cite(r);
        match self.find(&who) {
            Found::One(id) => format!("#{id}"),
            Found::Many(_) | Found::Closed | Found::Missing => who.key(),
        }
    }
    fn link(&mut self, r: &mut Row, who: &Cited, need: Need) -> Res<Target> {
        if who.name.is_empty() && who.tax.is_empty() && who.mail.is_empty() {
            if need != Need::Optional {
                r.error(
                    "cliente",
                    "Falta el cliente. Indica su nombre, su NIF o su correo.".into(),
                )
            }
            return Ok(Target::None);
        }
        let shown = who.shown();
        // Sale siempre que la fila trae un NIF, haya lo que haya en el CRM.
        let blind = !who.tax.is_empty() && !self.ix.tax_shown;
        if blind {
            r.warn("cliente_nif", "NIF del cliente: tu perfil no ve los NIF, así que el cliente se busca por su nombre. Comprueba que es el correcto.".into())
        }
        match self.find(who) {
            Found::One(id) => return Ok(Target::Id(id)),
            Found::Missing => {}
            Found::Closed => {
                if need == Need::Name {
                    r.warn("cliente", format!("Cliente: no se puede enlazar la factura con «{shown}» y se guarda sin enlazar. Consulta con tu responsable."))
                } else {
                    r.error(
                        "cliente",
                        format!(
                            "Cliente: no se puede usar «{shown}». Consulta con tu responsable."
                        ),
                    )
                }
                return Ok(Target::None);
            }
            Found::Many(many) => {
                if blind && need == Need::Name {
                    r.warn("cliente", format!("Cliente: hay {many} fichas llamadas «{shown}». La factura se guarda sin enlazar a ninguna."))
                } else if blind {
                    r.error("cliente", format!("Cliente: hay {many} fichas llamadas «{shown}» y tu perfil no ve los NIF para distinguirlas. Pide a tu responsable que importe esta fila."))
                } else if need == Need::Name {
                    r.warn("cliente", format!("Cliente: hay {many} fichas llamadas «{shown}». La factura se guarda sin enlazar a ninguna; añade el NIF del cliente para enlazarla."))
                } else {
                    r.error("cliente", format!("Cliente: hay {many} fichas que coinciden con «{shown}». Añade una columna con el NIF o el correo del cliente para saber cuál es."))
                }
                return Ok(Target::None);
            }
        }
        self.counts.missing_clients += 1;
        if self.input.policy.new_clients() && !who.name.is_empty() {
            return self.new_client(r, who);
        }
        if need == Need::Name {
            r.warn("cliente", format!("Cliente: «{shown}» no tiene ficha en el CRM. La factura se guarda con el nombre, sin enlazar."))
        } else {
            let how = if import::stage_may(Stage::Client) {
                "Activa «Crear las fichas de los clientes que falten», corrige el nombre o excluye la fila."
            } else {
                "Corrige el nombre, excluye la fila o pide a tu responsable que dé de alta su ficha."
            };
            r.error(
                "cliente",
                format!("Cliente: no encuentro a «{shown}» en el CRM. {how}"),
            )
        }
        Ok(Target::None)
    }
    /// La ficha de este cliente: por su NIF, si no por su correo y si no por su nombre.
    ///
    /// Un nombre no identifica: si solo lo lleva una ficha que la persona no ve, para ella no existe. Un
    /// NIF o un correo sí, y entonces no se puede usar ni crear otra ficha con él.
    fn find(&self, who: &Cited) -> Found {
        let mail = self.ix.c_mail.get(&who.mail);
        let known = match (self.ix.by_tax(&who.tax), mail) {
            ([], Some(id)) => std::slice::from_ref(id),
            (ids, _) => ids,
        };
        if !known.is_empty() {
            return self.usable(known.iter().copied(), Reach::Hidden);
        }
        let mut hits: Vec<u64> = vec![];
        if !who.name.is_empty() {
            for key in [fold(&who.name), values::company_key(&who.name)] {
                for id in self.ix.c_name.get(&key).into_iter().flatten() {
                    if !hits.contains(id) {
                        hits.push(*id)
                    }
                }
            }
        }
        match self.usable(hits.into_iter(), Reach::Seen) {
            Found::Missing if self.ix.tax_secret(&who.tax) => Found::Closed,
            found => found,
        }
    }
    /// De estas fichas, las que la persona puede usar. Si no hay ninguna, las que alcanza al menos hasta
    /// `known` impiden dar al cliente por desconocido.
    fn usable(&self, ids: impl Iterator<Item = u64> + Clone, known: Reach) -> Found {
        let mut open = ids.clone().filter(|id| self.ix.reach(*id) == Reach::Open);
        match (open.next(), open.count()) {
            (Some(id), 0) => Found::One(id),
            (Some(_), rest) => Found::Many(rest + 1),
            (None, _) if ids.clone().any(|id| self.ix.reach(id) >= known) => Found::Closed,
            (None, _) => Found::Missing,
        }
    }
    /// La ficha que ya ha creado otra fila para un cliente que falta o, si no, una provisional, que no se
    /// crea hasta que la fila entra (`create_client`).
    fn new_client(&mut self, r: &mut Row, who: &Cited) -> Res<Target> {
        let key = who.key();
        if let Some(tmp) = self.seen.clients.get(&key) {
            return Ok(Target::New(*tmp));
        }
        if !who.mail.is_empty() && self.seen.mail.contains_key(&who.mail) {
            r.error(
                "cliente_email",
                format!(
                    "Correo del cliente: «{}» ya se usa en otra fila para un cliente distinto.",
                    who.mail
                ),
            );
            return Ok(Target::None);
        }
        self.next_tmp += 1;
        self.draft = Some((self.next_tmp, who.clone()));
        Ok(Target::New(self.next_tmp))
    }
    /// Lleva al plan la ficha del cliente de una fila que entra, si faltaba y aún no se ha creado.
    pub(super) fn create_client(&mut self, r: &mut Row, client: Target) -> Res<()> {
        let draft = self.draft.take();
        let Some((tmp, who)) = draft.filter(|(tmp, _)| client == Target::New(*tmp)) else {
            return Ok(());
        };
        self.seen.clients.insert(who.key(), tmp);
        let mut set: Set = vec![
            ("name".into(), who.name.clone()),
            ("stage".into(), Stage::Client.to_string()),
        ];
        if !who.tax.is_empty() {
            set.push(("tax".into(), who.tax.clone()))
        }
        if !who.mail.is_empty() {
            self.seen.mail.insert(who.mail.clone(), r.n);
            set.push(("email".into(), who.mail.clone()))
        }
        self.owned(&mut set);
        if hold_mail(&mut set) {
            r.warn("cliente_email", HELD.into())
        }
        self.emit(&Op::Contact {
            row: r.n,
            tmp,
            label: who.name.clone(),
            set,
        })?;
        self.counts.clients_new += 1;
        r.warn(
            "cliente",
            format!(
                "Cliente: «{}» no existe en el CRM y se creará su ficha.",
                short(&who.name)
            ),
        );
        Ok(())
    }
}
