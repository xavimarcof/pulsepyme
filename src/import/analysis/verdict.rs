//! Qué pasará con cada fila: se crea, se actualiza, se omite o queda por decidir.
use super::*;
use crate::states::states;

states! {
    /// Resultado de una fila. Va delante de ella en el archivo de la revisión.
    pub enum Outcome {
        New = "N",
        Updated = "U",
        Duplicate = "D",
        /// A la espera de que alguien decida.
        Undecided = "R",
        Failed = "E",
        /// La ha quitado quien importa.
        Excluded = "X",
        /// Fila de ejemplo o de totales.
        Ignored = "I",
    }
}
impl Outcome {
    /// Cómo se cuenta en el informe una fila que no cambia nada.
    pub fn left_out(self) -> Option<&'static str> {
        match self {
            Outcome::New | Outcome::Updated | Outcome::Other(_) => None,
            Outcome::Duplicate => Some("Duplicado omitido"),
            Outcome::Undecided => Some("Sin importar · pendiente de revisar"),
            Outcome::Failed => Some("Sin importar · con errores"),
            Outcome::Excluded => Some("Excluida"),
            Outcome::Ignored => Some("Ignorada"),
        }
    }
}
/// Resultado de comparar una fila con lo que ya existe.
pub(super) struct Verdict {
    pub status: Outcome,
    pub dup: Option<Dup>,
    pub act: Action,
    pub can: Vec<Action>,
    pub notes: Vec<Issue>,
}
impl Verdict {
    pub fn new_record() -> Self {
        Verdict {
            status: Outcome::New,
            dup: None,
            act: Action::Create,
            can: vec![],
            notes: vec![],
        }
    }
    pub fn error() -> Self {
        Verdict {
            status: Outcome::Failed,
            ..Verdict::new_record()
        }
    }
    pub fn note(&mut self, m: impl Into<String>) {
        self.notes.push(note(m.into()))
    }
    /// La fila coincide con un registro del CRM: anota con cuál, qué se puede hacer con ella y
    /// qué se hará. Devuelve los cambios que hay que guardar, si los hay. Con `Action::Create`
    /// la fila sigue su camino como registro nuevo.
    pub fn settle(
        &mut self,
        dup: Dup,
        can: Vec<Action>,
        act: Action,
        set: Set,
        unchanged: &str,
    ) -> Option<Set> {
        let coded = dup.code && !dup.diffs.is_empty();
        self.dup = Some(dup);
        self.can = can;
        self.act = act;
        match act {
            Action::Create => {}
            Action::Skip => self.status = Outcome::Duplicate,
            Action::Review => self.status = Outcome::Undecided,
            Action::Fill | Action::Update if set.is_empty() => {
                self.status = Outcome::Duplicate;
                if coded && act == Action::Update {
                    self.note("No se cambiará nada: marca en «Campos que se pueden actualizar» los que quieras cambiar.")
                } else if coded {
                    self.note("No se cambiará nada: el que ya está no tiene vacío ninguno de estos datos.")
                } else if !unchanged.is_empty() {
                    self.note(unchanged)
                }
            }
            Action::Fill | Action::Update => {
                self.status = Outcome::Updated;
                return Some(set);
            }
        }
        None
    }
    /// La fila se parece a algo que no se puede actualizar: o se crea aparte, o se omite, o se
    /// deja por decidir. Devuelve si se crea.
    pub fn create_anyway(&mut self, dup: Dup, can: Vec<Action>, act: Action) -> bool {
        self.settle(dup, can, act, vec![], "");
        act == Action::Create
    }
    /// La fila coincide con algo que la persona no puede cambiar: se omite, diga lo que diga el
    /// formulario, y no se nombra ni se enseña con qué coincide.
    pub fn refuse(&mut self, why: &str) {
        self.status = Outcome::Duplicate;
        self.act = Action::Skip;
        self.can = vec![Action::Skip];
        self.note(why)
    }
    /// Avisa, si se va a cambiar un registro, de los datos del archivo que se quedan fuera porque la
    /// persona no los ve. Sale solo de lo que trae el archivo, haya lo que haya en el CRM.
    pub fn keep_unseen(
        &mut self,
        kind: Kind,
        rec: &[(String, String)],
        act: Action,
        see: impl Fn(&str) -> bool,
    ) -> bool {
        let unseen: Vec<&str> = rec
            .iter()
            .filter(|(k, v)| !v.is_empty() && !see(k))
            .map(|(k, _)| records::label(kind, k))
            .collect();
        self.kept("no ve estos datos", &unseen, act)
    }
    /// Quita de los cambios los que la persona no puede hacer en ese registro y, si se va a cambiar, lo
    /// avisa.
    pub fn keep_locked(
        &mut self,
        kind: Kind,
        set: &mut Set,
        diffs: &mut [Shown],
        act: Action,
        may: impl Fn(&str, &str) -> bool,
    ) -> bool {
        let locked = withhold(kind, set, diffs, may);
        self.kept("no puede cambiar estos datos", &locked, act)
    }
    fn kept(&mut self, why: &str, fields: &[&str], act: Action) -> bool {
        let warn = matches!(act, Action::Fill | Action::Update) && !fields.is_empty();
        if warn {
            self.note(format!(
                "Tu perfil {why} y se conserva lo que haya en el CRM: {}.",
                fields.join(", ")
            ))
        }
        warn
    }
    /// La fila repite otra del mismo archivo: se omite sin más opciones. `but`, los datos en que no coinciden.
    pub fn repeated(&mut self, by: &str, row: u32, but: &[&str]) {
        self.create_anyway(Dup::earlier(by, row), vec![Action::Skip], Action::Skip);
        if !but.is_empty() {
            self.note(format!(
                "Se importa la fila {row}. De esta no se guarda lo que trae distinto: {}.",
                but.join(", ")
            ))
        }
    }
    /// Otra fila del archivo ya cambia este registro: esta se omite. Crear uno aparte sigue pudiéndose, si
    /// se podía.
    pub fn already(&mut self, row: u32) {
        self.status = Outcome::Duplicate;
        self.act = Action::Skip;
        self.can
            .retain(|a| matches!(a, Action::Skip | Action::Create));
        for diff in self.dup.iter_mut().flat_map(|d| &mut d.diffs) {
            diff.3 = false
        }
        self.note(format!("La fila {row} de este archivo ya actualiza este registro y esta se omite. Si prefieres aplicar esta, excluye la fila {row}."))
    }
}
impl Dup {
    /// Por qué dato coincide y, si no es seguro, en qué más y en qué no: «el identificador externo, y también en el
    /// cliente, pero no en el nombre ni en el importe».
    pub fn reason(&self) -> String {
        let part = |link: &str, what: &str| match what {
            "" => String::new(),
            what => format!(", {link} en {what}"),
        };
        let (also, but) = (part("y también", &self.also), part("pero no", &self.but));
        format!("{}{also}{but}", self.by)
    }
    /// Coincidencia con otra fila del propio archivo.
    pub(super) fn earlier(by: &str, row: u32) -> Self {
        Dup {
            by: by.into(),
            row,
            label: format!("fila {row} de este archivo"),
            ..Dup::default()
        }
    }
}
impl Action {
    /// Lo que se puede hacer con una fila que coincide con un registro: si solo se parece, también crearla
    /// aparte.
    pub(super) fn offered(weak: bool) -> Vec<Action> {
        if weak {
            vec![Action::Create, Action::Fill, Action::Update, Action::Skip]
        } else {
            vec![Action::Skip, Action::Fill, Action::Update]
        }
    }
    /// Con qué acción se calcula la comparación que se enseña: con la elegida o, si no cambia
    /// nada, con la que mejor explica qué aportaría la fila.
    pub(super) fn or_preview(self, preview: Action) -> Action {
        if matches!(self, Action::Fill | Action::Update) {
            self
        } else {
            preview
        }
    }
}
pub(super) fn note(m: String) -> Issue {
    Issue {
        f: String::new(),
        m,
        e: false,
    }
}
/// Quita de los cambios los que no se van a hacer (`may`) y devuelve cuáles eran.
pub(super) fn withhold(
    kind: Kind,
    set: &mut Set,
    diffs: &mut [Shown],
    may: impl Fn(&str, &str) -> bool,
) -> Vec<&'static str> {
    let mut held = vec![];
    set.retain(|(k, v)| {
        let ok = may(k, v);
        if !ok {
            held.push(records::label(kind, k))
        }
        ok
    });
    for diff in diffs.iter_mut().filter(|d| held.contains(&d.0.as_str())) {
        diff.3 = false
    }
    held
}
/// Las etiquetas que hay más las del archivo que falten.
fn merge_tags(current: &str, new: &str) -> String {
    let mut merged = values::tags(current);
    for t in values::tags(new) {
        if !merged.iter().any(|m| fold(m) == fold(&t)) {
            merged.push(t)
        }
    }
    merged.join(", ")
}
/// Cambios que una fila aportaría a un registro existente, según la acción elegida.
///
/// Los datos que la persona no ve (`see`) no se comparan ni se escriben, tampoco al completar: que un
/// campo se rellene o no ya diría si estaba vacío.
pub(super) fn patch(
    kind: Kind,
    current: &dyn Fn(&str) -> String,
    rec: &[(String, String)],
    act: Action,
    policy: &Policy,
    protect: &[&str],
    see: impl Fn(&str) -> bool,
) -> (Set, Vec<Shown>) {
    let mut set = vec![];
    let mut diffs = vec![];
    for (k, v) in rec.iter().filter(|(k, _)| see(k)) {
        let cur = current(k);
        let (apply, new) = if k == "tags" && act == Action::Fill {
            let joined = merge_tags(&cur, v);
            (joined != cur, joined)
        } else {
            let apply = match act {
                Action::Fill => cur.is_empty() && !v.is_empty(),
                Action::Update => {
                    policy.update.contains(k)
                        && *v != cur
                        && (!v.is_empty() || (policy.clear && !protect.contains(&k.as_str())))
                }
                _ => false,
            };
            (apply, v.clone())
        };
        if new == cur || (new.is_empty() && !apply) {
            continue;
        }
        diffs.push((
            records::label(kind, k).to_owned(),
            records::shown(k, &cur),
            records::shown(k, &new),
            apply,
        ));
        if apply {
            set.push((k.clone(), new))
        }
    }
    (set, diffs)
}
