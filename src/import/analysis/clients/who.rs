//! Cuánto se parece la persona o la empresa de una fila a una ficha o a la de otra fila.
use super::*;

const NAME: &str = "el nombre";
/// Quién es la persona o la empresa de una fila.
#[derive(Clone)]
pub(in super::super) struct Who {
    pub name: String,
    pub company: String,
    pub tax: String,
    pub email: String,
    pub phone: String,
    /// De qué dato sale el nombre si el archivo no lo trae: los apellidos, la persona de contacto o la
    /// empresa. Sirve para crear la ficha, no para cambiar la que ya está.
    pub lent: Option<&'static str>,
}
/// Cómo queda un dato de la fila frente al de la ficha.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Fit {
    /// La fila no lo trae.
    Blank,
    Same,
    /// Es el mismo, pero lo comparten varias: no dice de cuál es la fila.
    Shared,
    /// La ficha no lo tiene.
    New,
    Other,
}
impl Fit {
    pub fn of(given: &str, same: bool, had: bool) -> Self {
        match (given.is_empty(), same, had) {
            (true, ..) => Fit::Blank,
            (_, true, _) => Fit::Same,
            (_, _, true) => Fit::Other,
            (_, _, false) => Fit::New,
        }
    }
    /// ¿Es el mismo? Nada, si la fila no lo trae.
    fn same(self) -> Option<bool> {
        match self {
            Fit::Blank => None,
            Fit::Same | Fit::Shared => Some(true),
            Fit::New | Fit::Other => Some(false),
        }
    }
}
/// Cuánto se parece una fila a una ficha.
pub(in super::super) struct Likeness {
    /// Se llama igual.
    pub named: bool,
    /// Se llama igual o parecido.
    pub near: bool,
    /// Lo es el nombre, y no la empresa en su lugar.
    pub person: bool,
    /// Si lleva además su identificador externo, es ella.
    pub proven: bool,
    pub fit: Match,
}

impl Who {
    /// ¿Se llama igual que una ficha con este nombre y esta empresa? Vale también la razón social en lugar del
    /// nombre, como en el listado de un programa de facturación. Si la fila no trae nombre de persona, cuenta la
    /// empresa.
    fn named(&self, name: &str, company: &str) -> bool {
        let unnamed = matches!(self.lent, Some("person" | "company"));
        words(&fold(&self.name)) == words(&fold(name))
            || firm(&self.name, name)
            || firm(&self.name, company)
            || unnamed && (firm(&self.company, name) || firm(&self.company, company))
    }
    /// Se llamen igual o no, basta con que lleve su identificador externo si algo más lo confirma. Llamarse igual
    /// lo confirma. Parecerse, si no la contradice ningún dato que tengan las dos. El teléfono y el NIF los
    /// comparten las personas de una empresa: solo valen si el correo no dice otra cosa, o si además el nombre se
    /// parece.
    pub(super) fn likeness(
        &self,
        name: &str,
        company: &str,
        [mail, phone, tax]: [Fit; 3],
    ) -> Likeness {
        let near = alike(&self.name, name);
        let place = alike(
            &values::company_key(&self.company),
            &values::company_key(company),
        );
        // En una ficha de empresa, la empresa es el nombre.
        let place = place || firm(&self.company, name);
        let place = Fit::of(&self.company, place, !company.is_empty());
        // La ficha de la empresa no es la de una persona suya que trae su propio correo o su teléfono.
        let apart = [mail, phone].iter().any(|f| f.same() == Some(false));
        let named = self.named(name, company) || !apart && firm(&self.company, name);
        // Con otro nombre, también cuenta en contra lo que la ficha no tenía.
        let against = |fit: &Fit| *fit == Fit::Other || *fit == Fit::New && !near;
        let denied = [mail, tax].iter().any(against);
        let vouched = phone == Fit::Same || tax == Fit::Same;
        let proven = named
            || mail == Fit::Same
            || near && tax.same() == Some(true)
            || !denied && (vouched || near && ![phone, place].iter().any(against));
        Likeness {
            named,
            near: near || named,
            person: near,
            proven,
            fit: Match::of([
                (NAME, Some(named)),
                ("la empresa", place.same()),
                ("el correo", mail.same()),
                ("el teléfono", phone.same()),
                ("el NIF", tax.same()),
            ]),
        }
    }
    /// Lo mismo con la de otra fila del archivo. Con otro nombre, el mismo teléfono es el de la empresa: dos filas
    /// no son una corregida.
    pub fn beside(&self, other: &Who) -> Likeness {
        let fit = |a: &str, b: &str| Fit::of(a, a == b, !b.is_empty());
        let [mine, its] = [self, other].map(|who| values::phone_key(&who.phone));
        let phone = match fit(&mine, &its) {
            Fit::Same => Fit::Shared,
            fit => fit,
        };
        let fits = [
            fit(&self.email, &other.email),
            phone,
            fit(&self.tax, &other.tax),
        ];
        self.likeness(&other.name, &other.company, fits)
    }
}
/// ¿Es la misma empresa, con su forma jurídica o sin ella?
fn firm(a: &str, b: &str) -> bool {
    let key = values::company_key(a);
    !key.is_empty() && key == values::company_key(b)
}
fn words(name: &str) -> HashSet<&str> {
    name.split(' ').collect()
}
/// ¿Es el mismo nombre, corregido? Uno está en el otro o hay una errata. Dos números distintos nunca son una errata.
pub(in super::super) fn alike(a: &str, b: &str) -> bool {
    let (x, y) = (fold(a), fold(b));
    let digits = |s: &str| s.replace(|c: char| !c.is_ascii_digit(), "");
    let long = |s: &str| s.chars().count();
    let near = long(&x).min(long(&y)) > 3 && long(&x).abs_diff(long(&y)) < 2;
    partly(a, b) || near && digits(&x) == digits(&y) && fields::distance(&x, &y) < 2
}
/// ¿Están las palabras de uno en el otro, en cualquier orden, enteras o solo la inicial?
pub(super) fn partly(a: &str, b: &str) -> bool {
    let (a, b) = (fold(a), fold(b));
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (x, y) = (words(&a), words(&b));
    let within = |a: &HashSet<&str>, b: &HashSet<&str>| {
        a.iter().all(|w| {
            let initial = w.len() == 1 && w.starts_with(|c: char| c.is_alphabetic());
            b.contains(w) || initial && b.iter().any(|o| o.starts_with(w))
        })
    };
    within(&x, &y) || within(&y, &x)
}
