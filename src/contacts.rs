//! La ficha: quién es el contacto, sus oportunidades, sus presupuestos y sus seguimientos.
//! Aquí están los tipos y la búsqueda de una ficha con permiso; los cambios se hacen en `cards`, y la
//! lectura y el guardado, en `store`.
use super::*;

pub mod erase;
pub mod optout;
pub mod store;

/// Por qué no se entrega una ficha.
#[derive(Debug)]
pub enum Refusal {
    /// No existe, o quien pregunta no la alcanza: nunca se distingue.
    Missing,
    /// Falla la base.
    Broken,
}
/// Una ficha que la persona alcanza. La que no alcanza no existe para ella.
pub fn find(db: &Database, id: u64) -> Result<Contact, Refusal> {
    store::find(db, id)
        .map_err(|_| Refusal::Broken)?
        .filter(team::sees)
        .ok_or(Refusal::Missing)
}
/// Ficha a la que alcanza, además, un permiso concreto de un módulo.
/// Lo que no se alcanza no existe para quien pregunta.
pub fn find_on(db: &Database, id: u64, m: perms::M, a: perms::A) -> Result<Contact, Refusal> {
    let c = find(db, id)?;
    if team::on(m, a, &c) {
        Ok(c)
    } else {
        Err(Refusal::Missing)
    }
}

#[derive(Default, Serialize, Deserialize, Clone)]
pub struct Contact {
    // Solo una propuesta. Nunca se usa como destinatario o clave para enlazar mensajes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub pending_email: String,
    #[serde(default)]
    pub company: String,
    #[serde(default)]
    pub proposals: Vec<approvals::Proposal>,
    #[serde(default)]
    pub assigned: String,
    /// Personas con las que el responsable ha compartido la ficha de forma expresa.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shared: Vec<String>,
    /// Contacto borrado: de él solo quedan sus facturas y no lo ve nadie (`erase`).
    #[serde(default, skip_serializing_if = "not")]
    pub erased: bool,
    /// Datos ampliados de la ficha. No se escriben si están vacíos.
    #[serde(default, skip_serializing_if = "Profile::is_empty")]
    pub profile: Profile,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deals: Vec<Deal>,
    pub id: u64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub stage: Stage,
    pub quotes: Vec<Quote>,
    pub tasks: Vec<Task>,
    pub history: Vec<String>,
}
pub fn blank(v: &String) -> bool {
    v.is_empty()
}
pub fn not(v: &bool) -> bool {
    !v
}
pub fn zero(v: &i64) -> bool {
    *v == 0
}
/// Datos fiscales, postales y comerciales que acompañan a una ficha.
#[derive(Default, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Profile {
    #[serde(skip_serializing_if = "blank")]
    pub tax: String,
    #[serde(skip_serializing_if = "blank")]
    pub address: String,
    #[serde(skip_serializing_if = "blank")]
    pub zip: String,
    #[serde(skip_serializing_if = "blank")]
    pub city: String,
    #[serde(skip_serializing_if = "blank")]
    pub region: String,
    #[serde(skip_serializing_if = "blank")]
    pub country: String,
    #[serde(skip_serializing_if = "blank")]
    pub site: String,
    #[serde(skip_serializing_if = "blank")]
    pub person: String,
    #[serde(skip_serializing_if = "blank")]
    pub phone2: String,
    #[serde(skip_serializing_if = "blank")]
    pub source: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "blank")]
    pub notes: String,
    #[serde(skip_serializing_if = "blank")]
    pub since: String,
    /// Identificador en el programa de origen.
    #[serde(skip_serializing_if = "blank")]
    pub ext: String,
}
impl Profile {
    pub fn is_empty(&self) -> bool {
        *self == Profile::default()
    }
}
/// Oportunidad comercial asociada a una ficha.
#[derive(Default, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Deal {
    pub id: u64,
    pub name: String,
    /// Importe estimado sin IVA, en céntimos.
    #[serde(skip_serializing_if = "zero")]
    pub amount: i64,
    pub status: DealStatus,
    #[serde(skip_serializing_if = "zero")]
    pub prob: i64,
    #[serde(skip_serializing_if = "blank")]
    pub close: String,
    #[serde(skip_serializing_if = "blank")]
    pub notes: String,
    #[serde(skip_serializing_if = "blank")]
    pub owner: String,
    #[serde(skip_serializing_if = "blank")]
    pub ext: String,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Quote {
    #[serde(default)]
    pub expires: String,
    #[serde(default = "sales::default_review")]
    pub review_days: u16,
    #[serde(default)]
    pub contract: Option<docs::Contract>,
    pub number: String,
    pub date: String,
    pub item: String,
    pub qty: i64,
    pub unit: i64,
    pub rate: i64,
    pub tax: i64,
    pub total: i64,
    pub status: QuoteStatus,
    #[serde(default)]
    pub extra: Vec<sales::Line>,
    #[serde(default)]
    pub client: Option<(String, String)>,
    #[serde(default)]
    pub terms: String,
}
#[derive(Serialize, Deserialize, Clone)]
pub struct Task {
    #[serde(default)]
    pub revision: u64,
    #[serde(default)]
    pub schedule: activities::Schedule,
    #[serde(default)]
    pub cancelled: bool,
    /// Identificador para los conectores y los formularios: no cambia al reprogramarla.
    pub uid: String,
    pub date: String,
    pub text: String,
    pub done: bool,
    #[serde(default)]
    pub quote: Option<usize>,
}
#[derive(Default, Deserialize)]
#[serde(default)]
pub struct Action {
    /// Huella de lo que enseñaba la pantalla: si ya no es lo que hay, no se guarda encima. Un conector no la manda.
    pub seen: String,
    #[serde(skip)]
    pub expected_revision: Option<u64>,
    /// Por dónde llega el cambio, si no es por una pantalla. Se añade a lo que queda en el historial.
    #[serde(skip)]
    pub via: &'static str,
    pub tipo: String,
    pub hora: String,
    pub duracion: String,
    pub lugar: String,
    pub aviso: String,
    pub expires: Option<String>,
    pub review_days: Option<u16>,
    pub company: String,
    pub op: Op,
    pub id: u64,
    pub name: String,
    pub email: String,
    pub phone: String,
    pub stage: String,
    pub text: String,
    pub date: String,
    pub qty: i64,
    pub price: String,
    pub rate: i64,
    pub index: usize,
    pub product: u64,
    pub row: usize,
    pub status: String,
    pub reference: String,
    pub category: String,
    pub detail: String,
    pub tax: String,
    pub address: String,
    pub zip: String,
    pub city: String,
    pub region: String,
    pub country: String,
    pub site: String,
    pub person: String,
    pub phone2: String,
    pub source: String,
    pub tags: String,
    pub notes: String,
}
impl Task {
    pub fn new_uid() -> Res<String> {
        let mut bytes = [0u8; 16];
        getrandom::getrandom(&mut bytes).map_err(err)?;
        Ok(format!("seg-{:032x}", u128::from_be_bytes(bytes)))
    }
}
/// ¿Tiene algo atrasado o para hoy? `today`, en AAAA-MM-DD.
pub(crate) fn due(c: &Contact, today: &str) -> bool {
    (c.tasks.iter()).any(|t| t.pending() && t.date.as_str() <= today)
}
/// Las letras de un texto, contadas como las cuenta el campo en el que se escribe: el salto de renglón es una,
/// aunque el navegador lo mande como dos.
pub(crate) fn letters(text: &str) -> usize {
    text.chars().filter(|c| *c != '\r').count()
}
/// El día en que se aceptó un presupuesto, en AAAA-MM-DD. Lo dice el historial de la ficha; si no lo dice, el de
/// su emisión.
pub(crate) fn accepted_on(c: &Contact, q: &Quote) -> String {
    let event = format!(" · {} · {}", q.number, QuoteStatus::Accepted);
    let line = c.history.iter().rev().find(|h| h.contains(&event));
    line.and_then(|h| crate::dates::split(h)).map_or_else(
        || q.date.clone(),
        |(at, _)| at.format("%Y-%m-%d").to_string(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn un_salto_de_renglon_es_una_letra() {
        assert_eq!((letters("año\r\nuno"), letters("año\nuno")), (7, 7));
    }
    #[test]
    fn el_dia_de_la_aceptacion_lo_dice_el_historial() {
        let q: Quote = serde_json::from_value(serde_json::json!({
            "number": "P-0001-001", "date": "2027-01-20", "item": "Web", "qty": 1, "unit": 100, "rate": 21,
            "tax": 21, "total": 121, "status": "Aceptado"
        }))
        .unwrap();
        let mut c = Contact::default();
        assert_eq!(accepted_on(&c, &q), "2027-01-20");
        c.history = vec![
            "20/01/2027 10:00 UTC · ana · P-0001-001 · Enviado".into(),
            "03/02/2027 10:00 UTC · ana · P-0001-001 · Aceptado".into(),
            "05/02/2027 10:00 UTC · ana · P-0001-002 · Aceptado".into(),
        ];
        assert_eq!(accepted_on(&c, &q), "2027-02-03");
    }
}
