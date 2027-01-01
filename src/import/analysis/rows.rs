//! Lectura de una fila: cada dato se limpia y se valida según su campo, y lo que no vale queda
//! anotado como error o como aviso, en el orden en que se lee.
use super::*;

/// Lo que va delante de las cuentas del equipo en el aviso de un responsable desconocido.
pub const ACCOUNTS: &str = " Cuentas disponibles: ";
/// Columna de cada campo asociado.
pub(super) type Columns = HashMap<&'static str, usize>;
/// Caracteres que se guardan de un dato que no se importa. El diario de cada importación se lee entero en
/// memoria, y una celda puede traer miles.
const KEPT: usize = 200;
/// Lectura de una fila: valores por campo, correcciones del usuario e incidencias encontradas.
pub(super) struct Row<'a> {
    input: &'a Input,
    pos: &'a Columns,
    pub n: u32,
    cells: &'a [String],
    pub issues: Vec<Issue>,
    /// Todo lo que traía la fila y no se importa. Queda en el informe, que se lee con sus permisos.
    pub lost: Vec<String>,
    /// La parte que puede leer quien ve las observaciones.
    dropped: Vec<String>,
    /// Campos que traen algo que no se ha podido leer o que no dice nada. No están vacíos.
    pub unread: Vec<String>,
    pub lenient_used: bool,
    pub ambiguous_date: bool,
    pub ambiguous_number: bool,
}
impl<'a> Row<'a> {
    pub fn new(input: &'a Input, pos: &'a Columns, n: u32, cells: &'a [String]) -> Self {
        Row {
            input,
            pos,
            n,
            cells,
            issues: vec![],
            lost: vec![],
            dropped: vec![],
            unread: vec![],
            lenient_used: false,
            ambiguous_date: false,
            ambiguous_number: false,
        }
    }
    /// La misma fila sin nada anotado, para leer un dato aparte sin repetir sus avisos.
    pub fn again(&self) -> Self {
        Row::new(self.input, self.pos, self.n, self.cells)
    }
    pub fn mapped(&self, key: &str) -> bool {
        self.pos.contains_key(key) || self.fix(key).is_some()
    }
    /// ¿Se sabe lo que dice el archivo en estas columnas, aunque sea que están vacías? Si no trae ninguna, o
    /// alguna no se ha podido leer, al actualizar se conserva lo que haya.
    pub fn given(&self, keys: &[&str]) -> bool {
        keys.iter().any(|k| self.mapped(k))
            && !self.unread.iter().any(|u| keys.contains(&u.as_str()))
    }
    /// ¿Trae el archivo estas columnas y están todas vacías?
    pub fn empty(&self, keys: &[&str]) -> bool {
        self.given(keys) && !keys.iter().any(|k| self.filled(k))
    }
    /// Lo escrito a mano en la revisión. Vale aunque el archivo no traiga esa columna.
    fn fix(&self, key: &str) -> Option<&String> {
        self.input.fixes.get(&(self.n, key.to_owned()))
    }
    /// ¿Se ha escrito a mano alguno de estos campos en la revisión?
    pub fn by_hand(&self, keys: &[&str]) -> bool {
        keys.iter().any(|k| self.fix(k).is_some())
    }
    pub fn cell(&self, key: &str) -> Option<(CellKind, String)> {
        if let Some(fix) = self.fix(key) {
            return Some((CellKind::Text, fix.trim().to_owned()));
        }
        let i = *self.pos.get(key)?;
        let c = Cell::raw(self.cells.get(i).map(String::as_str).unwrap_or_default());
        // Nuestras exportaciones CSV anteponen un apóstrofo a los textos que empiezan como una
        // fórmula («'+34 600…»). Al volver a importarlos se retira para recuperar el dato original.
        let v = match c.v.strip_prefix('\'') {
            Some(rest) if c.kind == CellKind::Text && rest.starts_with(['=', '+', '-', '@']) => {
                rest
            }
            _ => c.v,
        };
        Some((c.kind, v.to_owned()))
    }
    /// ¿Trae la fila algo escrito en este campo, aunque no sea válido?
    pub fn filled(&self, key: &str) -> bool {
        self.cell(key).is_some_and(|c| !c.1.trim().is_empty())
    }
    fn label(&self, key: &str) -> &'static str {
        fields::field(self.input.kind, key).map_or("Dato", |f| f.label)
    }
    /// Nombre legible de la fila sin validarla: para las que se excluyen a mano.
    pub fn title(&self) -> String {
        let get = |key: &str| {
            self.cell(key)
                .map(|(k, v)| Cell { kind: k, v: &v }.show())
                .unwrap_or_default()
        };
        let both = |a: &str, b: &str| {
            [get(a), get(b)]
                .into_iter()
                .filter(|v| !v.is_empty())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let parts = match self.input.kind {
            Kind::Clients => [both("nombre", "apellidos"), get("empresa")],
            Kind::Products => [get("referencia"), get("nombre")],
            Kind::Deals => [get("nombre"), get("cliente")],
            Kind::Projects => [get("proyecto"), get("cliente")],
            Kind::Invoices => [both("serie", "numero"), get("cliente")],
        };
        parts
            .into_iter()
            .filter(|v| !v.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
    }
    pub fn error(&mut self, key: &str, msg: String) {
        self.issues.push(Issue {
            f: key.into(),
            m: msg,
            e: true,
        })
    }
    pub fn warn(&mut self, key: &str, msg: String) {
        self.issues.push(Issue {
            f: key.into(),
            m: msg,
            e: false,
        })
    }
    /// Un dato opcional incorrecto bloquea la fila, salvo que el usuario haya elegido importarla sin él.
    pub fn invalid(&mut self, key: &str, value: &str, reason: &str) {
        let (label, shown) = (self.label(key), short(value));
        if self.input.policy.lenient {
            let guarded = fields::field(self.input.kind, key).is_some_and(fields::Field::guarded);
            self.lenient_used = true;
            self.unread.push(key.into());
            self.discard(format!("{label}: {value}"), guarded);
            self.warn(
                key,
                format!("{label}: «{shown}» {reason}. La fila se importa sin este dato; el valor original queda en el informe de la importación."),
            )
        } else {
            self.error(key, format!("{label}: «{shown}» {reason}."))
        }
    }
    /// Apunta un dato de la fila que no se importa. `guarded` si tiene un permiso propio de lectura.
    pub fn discard(&mut self, what: String, guarded: bool) {
        let what = kept(&what);
        if !guarded {
            self.dropped.push(what.clone())
        }
        self.lost.push(what)
    }
    /// Texto libre. Comprueba longitud, celdas recortadas, errores de Excel y fórmulas.
    pub fn text(&mut self, key: &str) -> String {
        let Some((kind, v)) = self.cell(key) else {
            return String::new();
        };
        let label = self.label(key);
        let max = fields::field(self.input.kind, key).map_or(200, |f| f.max);
        match kind {
            CellKind::Error => {
                self.warn(
                    key,
                    format!("{label}: la celda contiene un error de Excel y se deja vacía."),
                );
                self.unread.push(key.into());
                return String::new();
            }
            CellKind::Cut => {
                self.error(
                    key,
                    format!("{label}: el texto es demasiado largo (máximo {max} caracteres)."),
                );
                return String::new();
            }
            _ => {}
        }
        let cell = Cell { kind, v: &v };
        let out = match kind {
            CellKind::Bool => cell.show(),
            _ => cell.plain(),
        };
        let long = fields::field(self.input.kind, key).is_some_and(|f| f.ty == fields::Ty::Long);
        let out: String = if long {
            out
        } else {
            out.split_whitespace().collect::<Vec<_>>().join(" ")
        };
        if values::formula_like(&out) {
            self.error(key, format!("{label}: «{}» empieza como una fórmula. Escribe el texto sin el signo inicial.", short(&out)));
            return String::new();
        }
        if out.chars().count() > max {
            self.error(
                key,
                format!("{label}: el texto es demasiado largo (máximo {max} caracteres)."),
            );
            return String::new();
        }
        out
    }
    /// Identificador o referencia. Uno hecho solo de signos, como un guion, es no tenerlo: ni se guarda ni
    /// quita el que haya.
    pub fn id(&mut self, key: &str) -> String {
        let v = self.text(key);
        if fold(&v).is_empty() && !v.is_empty() {
            self.unread.push(key.into());
            return String::new();
        }
        v
    }
    /// Texto imprescindible: si falta, la fila no se importa.
    pub fn needed(&mut self, key: &str, missing: &str) -> String {
        let v = self.text(key);
        if v.is_empty() {
            self.error(key, missing.into())
        }
        v
    }
    /// Dato con formato propio. `required` decide si un valor incorrecto se puede descartar.
    pub fn typed<T>(
        &mut self,
        key: &str,
        required: bool,
        parse: impl Fn(Cell) -> Result<T, &'static str>,
    ) -> Option<T> {
        let (kind, v) = self.cell(key)?;
        let cell = Cell { kind, v: &v };
        if cell.is_empty() {
            return None;
        }
        match parse(cell) {
            Ok(value) => Some(value),
            Err(reason) => {
                let shown = cell.show();
                if required {
                    let label = self.label(key);
                    self.error(key, format!("{label}: «{}» {reason}.", short(&shown)))
                } else {
                    self.invalid(key, &shown, reason)
                }
                None
            }
        }
    }
    pub fn percent(&mut self, key: &str, required: bool) -> Option<i64> {
        // Lo escrito a mano en la revisión se lee como está: «1» es el 1 %.
        let parts = self.input.parts.contains(key) && self.fix(key).is_none();
        self.typed(key, required, |c| values::percent_of(c, parts))
    }
    pub fn date(&mut self, key: &str, required: bool) -> String {
        let order = self.input.dates;
        if let Some((kind, v)) = self.cell(key) {
            if !matches!(kind, CellKind::Date | CellKind::Number)
                && order == Dates::Auto
                && values::date_ambiguous(&v)
            {
                self.ambiguous_date = true
            }
        }
        self.typed(key, required, |c| values::date(c, order))
            .unwrap_or_default()
    }
    pub fn money(&mut self, key: &str, required: bool) -> Option<i64> {
        let style = self.input.numbers;
        if let Some((kind, v)) = self.cell(key) {
            if kind != CellKind::Number
                && style == Numbers::Auto
                && !v.trim().is_empty()
                && values::number_hint(&v).is_none()
                && v.contains(['.', ','])
            {
                self.ambiguous_number = true
            }
        }
        let got = self.typed(key, required, |c| values::money(c, style))?;
        if got.1 {
            let label = self.label(key);
            self.warn(
                key,
                format!(
                    "{label}: tiene más de dos decimales y se redondea a {} €.",
                    values::euros(got.0)
                ),
            );
        }
        Some(got.0)
    }
    /// Cuenta de usuario del CRM a partir de lo escrito en el archivo. Vacío es el propietario, también
    /// cuando quien ve toda la empresa se nombra a sí mismo.
    pub fn user(&mut self, key: &str) -> String {
        let v = self.text(key);
        if v.is_empty() {
            return String::new();
        }
        let f = fold(&v);
        let input = self.input;
        let local = |login: &str| fold(login.split('@').next().unwrap_or_default());
        if f == "yo" || fold(&input.owner) == f || local(&input.owner) == f {
            return input.mine.clone();
        }
        if matches!(f.as_str(), "propietario" | "owner" | "direccion") {
            return String::new();
        }
        let Some(users) = &input.users else {
            self.unassigned(key, &v);
            return String::new();
        };
        let hits: Vec<&String> = users
            .iter()
            .filter(|u| {
                fold(u) == f || local(u) == f || local(u).split(' ').next() == Some(f.as_str())
            })
            .collect();
        if hits.len() == 1 {
            return hits[0].clone();
        }
        let known = if users.is_empty() {
            " No hay comerciales dados de alta: deja la celda vacía para asignarlo al propietario"
                .to_owned()
        } else {
            format!("{ACCOUNTS}{}", users.join(", "))
        };
        self.invalid(
            key,
            &v,
            &format!("no corresponde a ninguna cuenta del equipo.{known}"),
        );
        String::new()
    }
    /// El responsable del archivo no se usa: la persona no puede asignar el registro. Dice lo mismo exista o
    /// no la cuenta.
    pub fn unassigned(&mut self, key: &str, value: &str) {
        let label = self.label(key);
        self.discard(format!("{label}: {value}"), true);
        self.warn(key, format!("{label}: tu perfil no puede asignar este registro a otra persona y este dato no se usa."))
    }
    /// Valor de una lista cerrada, si la fila lo trae y existe.
    pub fn choice<T>(
        &mut self,
        key: &str,
        resolve: impl Fn(&str) -> Option<T>,
        allowed: &str,
    ) -> Option<T> {
        let v = self.text(key);
        if v.is_empty() {
            return None;
        }
        let found = resolve(&fold(&v));
        if found.is_none() {
            let label = self.label(key);
            self.error(
                key,
                format!(
                    "{label}: «{}» no existe en el CRM. Valores admitidos: {allowed}.",
                    short(&v)
                ),
            )
        }
        found
    }
    /// Lo que se anota en las observaciones si el registro es nuevo (`annotate`), una línea por dato.
    pub fn annotation(&self) -> String {
        let lines: Vec<String> = self
            .dropped
            .iter()
            .map(|d| format!("No importado · {d}"))
            .collect();
        lines.join("\n")
    }
    /// Añade al registro los datos que trae el archivo (`given`): campo del CRM, columna y valor.
    pub fn collect<const N: usize>(&self, rec: &mut Set, data: [(&str, &str, String); N]) {
        for (key, column, v) in data {
            if self.given(&[column]) {
                rec.push((key.into(), v))
            }
        }
    }
    /// Lo leído en cada campo, para enseñarlo y corregirlo en la revisión.
    pub fn values(&self) -> Vec<(String, String)> {
        let mut out = vec![];
        for f in fields::fields(self.input.kind) {
            if let Some((kind, v)) = self.cell(f.key) {
                let shown = Cell { kind, v: &v }.show();
                if !shown.is_empty() || self.issues.iter().any(|i| i.f == f.key) {
                    out.push((f.key.to_owned(), short_n(&shown, 300)))
                }
            }
        }
        out
    }
    pub fn failed(&self) -> bool {
        self.issues.iter().any(|i| i.e)
    }
}
/// Añade a las observaciones de un registro nuevo lo que traía la fila y no cabe en su campo. En uno que
/// ya existe no se hace: pisaría las suyas.
pub(super) fn annotate(set: &mut Set, extra: &str, max: usize) {
    if extra.is_empty() {
        return;
    }
    let notes = match set.iter().position(|(k, _)| k == "notes") {
        Some(i) => set.remove(i).1,
        None => String::new(),
    };
    let gap = if notes.is_empty() { "" } else { "\n" };
    set.push(("notes".into(), cap(format!("{notes}{gap}{extra}"), max)))
}
/// Valor recortado para citarlo en un mensaje.
pub(super) fn short(v: &str) -> String {
    short_n(v, 60)
}
/// Valor recortado para guardarlo en el informe de la importación.
pub(super) fn kept(v: &str) -> String {
    short_n(v, KEPT)
}
fn short_n(v: &str, max: usize) -> String {
    if v.chars().count() > max {
        format!("{}…", v.chars().take(max).collect::<String>())
    } else {
        v.to_owned()
    }
}
/// Primeros `max` caracteres de un texto.
fn cap(v: String, max: usize) -> String {
    if v.chars().count() > max {
        v.chars().take(max).collect()
    } else {
        v
    }
}
