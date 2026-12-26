//! Registros persistentes de la importación y acceso uniforme a los campos de cada tipo de dato.
use super::fields::Kind;
use super::values;
use crate::states::states;
use crate::*;
use redb::ReadableTableMetadata;
use sha2::{Digest, Sha256};

/// Facturas emitidas fuera del CRM e importadas como histórico. No intervienen en la lógica fiscal.
pub const PAST: TableDefinition<u64, &str> = TableDefinition::new("facturas_historicas");
pub const BATCHES: TableDefinition<u64, &str> = TableDefinition::new("importaciones");
pub const JOURNALS: TableDefinition<u64, &str> = TableDefinition::new("importaciones_diario");
pub const PRESETS: TableDefinition<&str, &str> = TableDefinition::new("importaciones_mapas");

states! {
    /// Estado de cobro de una factura histórica.
    pub enum PastState {
        Paid = "Cobrada",
        Pending = "Pendiente",
        Void = "Anulada",
    }
}
#[derive(Default, Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
pub struct Past {
    pub id: u64,
    pub number: String,
    pub series: String,
    /// Ficha del cliente; 0 si no se ha enlazado con ninguna.
    pub client: u64,
    pub name: String,
    pub tax: String,
    pub date: String,
    pub due: String,
    /// Se importó con el desglose de base, IVA y retención. Se consulta con `broken_down()`.
    pub detail: bool,
    pub base: i64,
    pub vat: i64,
    pub withheld: i64,
    pub total: i64,
    pub state: PastState,
    pub paid: i64,
    pub notes: String,
    pub ext: String,
    /// Lote de importación que la creó.
    pub batch: u64,
}
/// ¿No cuadran la suma y el total? Hasta dos céntimos, es el redondeo.
pub fn far(sum: i64, total: i64) -> bool {
    (sum - total).abs() > 2
}
impl Past {
    /// ¿Hay desglose que enseñar? También el de las que recibieron la base y el IVA sin que cuadraran, y por eso
    /// no se marcaron, si ahora constan los dos y dan el total.
    pub fn broken_down(&self) -> bool {
        let sum = self.base + self.vat - self.withheld;
        self.detail || self.base != 0 && self.vat != 0 && !far(sum, self.total)
    }
    pub fn balance(&self) -> i64 {
        if self.state == PastState::Void {
            0
        } else {
            self.total - self.paid
        }
    }
    pub fn reference(&self) -> String {
        if self.series.is_empty() {
            self.number.clone()
        } else {
            format!("{}-{}", self.series, self.number)
        }
    }
    pub fn own_key(&self) -> String {
        Past::key(&self.series, &self.number, &self.date)
    }
    /// Clave de duplicado: serie, número y ejercicio. El emisor es siempre la propia empresa.
    pub fn key(series: &str, number: &str, date: &str) -> String {
        format!(
            "{}|{}|{}",
            values::fold(series),
            values::fold(number).replace(' ', ""),
            date.get(..4).unwrap_or_default()
        )
    }
}
states! {
    /// En qué ha quedado una importación.
    pub enum BatchState {
        Done = "Completada",
        Undone = "Deshecha",
        /// Se deshizo, pero algo se conservó.
        PartlyUndone = "Deshecha en parte",
    }
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Batch {
    pub id: u64,
    /// Tipo de datos (`Kind::slug`). Se consulta con `kind()`.
    pub kind: String,
    pub file: String,
    pub by: String,
    pub at: String,
    /// Milisegundos empleados en aplicar el lote.
    pub ms: u64,
    pub rows: usize,
    pub created: usize,
    pub updated: usize,
    pub duplicates: usize,
    pub errors: usize,
    pub ignored: usize,
    pub state: BatchState,
    pub undone_at: String,
    pub undone_by: String,
    /// Huella del archivo y del tipo, para avisar de importaciones repetidas.
    pub digest: String,
}
impl Batch {
    pub fn kind(&self) -> Option<Kind> {
        Kind::parse(&self.kind)
    }
}
states! {
    /// De qué es un apunte del diario de una importación.
    pub enum Entry {
        Contact = "c",
        Product = "p",
        Deal = "d",
        Project = "k",
        /// Factura histórica.
        Invoice = "f",
    }
}
impl Entry {
    pub fn name(self) -> &'static str {
        match self {
            Entry::Contact => "Contacto",
            Entry::Product => "Producto",
            Entry::Deal => "Oportunidad",
            Entry::Project => "Proyecto",
            Entry::Invoice | Entry::Other(_) => "Factura histórica",
        }
    }
    /// Tipo de datos del que son sus campos.
    pub fn kind(self) -> Kind {
        match self {
            Entry::Contact => Kind::Clients,
            Entry::Product => Kind::Products,
            Entry::Deal => Kind::Deals,
            Entry::Project => Kind::Projects,
            Entry::Invoice | Entry::Other(_) => Kind::Invoices,
        }
    }
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Made {
    pub t: Entry,
    pub id: String,
    /// Identificador de la oportunidad dentro de la ficha.
    pub sub: u64,
    pub hash: String,
    pub row: u32,
    pub label: String,
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Changed {
    pub t: Entry,
    pub id: String,
    pub sub: u64,
    pub row: u32,
    pub label: String,
    /// Campo, valor anterior y valor importado.
    pub fields: Vec<(String, String, String)>,
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Line {
    pub row: u32,
    /// Qué pasó con la fila o, al deshacer, de qué era el registro. Solo se enseña.
    pub status: String,
    pub label: String,
    pub notes: Vec<String>,
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Journal {
    pub made: Vec<Made>,
    pub changed: Vec<Changed>,
    /// Filas que no produjeron cambios: duplicados omitidos, errores, excluidas.
    pub rows: Vec<Line>,
    /// Filas que sí se importaron, pero sin algún dato: en las notas, lo que traía el archivo.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<Line>,
    /// Lo que quedó sin deshacer en una reversión parcial, con su motivo.
    pub kept: Vec<Line>,
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Preset {
    /// Tipo de datos (`Kind::slug`). Se consulta con `kind()`.
    pub kind: String,
    pub name: String,
    /// Encabezado plegado → campo.
    pub map: Vec<(String, String)>,
    pub saved: String,
    pub by: String,
}
impl Preset {
    pub fn kind(&self) -> Option<Kind> {
        Kind::parse(&self.kind)
    }
}

pub fn hash(json: &str) -> String {
    let d = Sha256::digest(json.as_bytes());
    d[..8].iter().map(|b| format!("{b:02x}")).collect()
}
/// Los registros de una tabla con su número, de uno en uno. Ninguno si aún no existe.
pub fn rows<T: serde::de::DeserializeOwned>(
    tx: &redb::ReadTransaction,
    table: TableDefinition<u64, &'static str>,
) -> Res<impl DoubleEndedIterator<Item = Res<(u64, T)>> + use<T>> {
    let rows = match tx.open_table(table) {
        Ok(t) => Some(t.range::<u64>(..).map_err(err)?),
        Err(redb::TableError::TableDoesNotExist(_)) => None,
        Err(e) => return Err(err(e)),
    };
    Ok(rows.into_iter().flatten().map(|x| {
        let (k, v) = x.map_err(err)?;
        Ok((k.value(), serde_json::from_str(v.value()).map_err(err)?))
    }))
}
pub fn list<T: serde::de::DeserializeOwned>(
    db: &Database,
    table: TableDefinition<u64, &'static str>,
) -> Res<Vec<T>> {
    let tx = db.begin_read().map_err(err)?;
    rows(&tx, table)?.map(|row| Ok(row?.1)).collect()
}
pub fn one<T: for<'a> Deserialize<'a>>(
    db: &Database,
    table: TableDefinition<u64, &str>,
    id: u64,
) -> Res<Option<T>> {
    let r = db.begin_read().map_err(err)?;
    let t = match r.open_table(table) {
        Ok(t) => t,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(None),
        Err(e) => return Err(err(e)),
    };
    match t.get(id).map_err(err)? {
        Some(v) => serde_json::from_str(v.value()).map(Some).map_err(err),
        None => Ok(None),
    }
}
pub fn presets(db: &Database) -> Res<Vec<Preset>> {
    let r = db.begin_read().map_err(err)?;
    let t = match r.open_table(PRESETS) {
        Ok(t) => t,
        Err(redb::TableError::TableDoesNotExist(_)) => return Ok(vec![]),
        Err(e) => return Err(err(e)),
    };
    t.iter()
        .map_err(err)?
        .map(|x| serde_json::from_str(x.map_err(err)?.1.value()).map_err(err))
        .collect()
}
/// Guarda una configuración de columnas con su nombre. Sustituye a la que lo tuviera.
pub fn keep_preset(db: &Database, p: &Preset) -> Res<()> {
    let tx = db.begin_write().map_err(err)?;
    {
        let mut t = tx.open_table(PRESETS).map_err(err)?;
        let key = preset_key(&p.kind, &p.name);
        if t.len().map_err(err)? >= 40 && t.get(key.as_str()).map_err(err)?.is_none() {
            return Err("Hay demasiadas configuraciones guardadas.".into());
        }
        t.insert(key.as_str(), json(p)?.as_str()).map_err(err)?;
    }
    tx.commit().map_err(err)
}
/// Borra una configuración de columnas guardada. Si no existe, no pasa nada.
pub fn forget_preset(db: &Database, kind: &str, name: &str) -> Res<()> {
    let tx = db.begin_write().map_err(err)?;
    tx.open_table(PRESETS)
        .map_err(err)?
        .remove(preset_key(kind, name).as_str())
        .map_err(err)?;
    tx.commit().map_err(err)
}

/// Vuelca en una base recién creada los datos de importación de una copia de seguridad.
pub fn restore(
    tx: &redb::WriteTransaction,
    past: &[Past],
    batches: &[Batch],
    journals: &[(u64, Journal)],
    presets: &[Preset],
) -> Res<()> {
    let mut t = tx.open_table(PAST).map_err(err)?;
    for p in past {
        t.insert(p.id, json(p)?.as_str()).map_err(err)?;
    }
    let mut t = tx.open_table(BATCHES).map_err(err)?;
    for b in batches {
        t.insert(b.id, json(b)?.as_str()).map_err(err)?;
    }
    let mut t = tx.open_table(JOURNALS).map_err(err)?;
    for (id, j) in journals {
        t.insert(*id, json(j)?.as_str()).map_err(err)?;
    }
    let mut t = tx.open_table(PRESETS).map_err(err)?;
    for p in presets {
        t.insert(preset_key(&p.kind, &p.name).as_str(), json(p)?.as_str())
            .map_err(err)?;
    }
    Ok(())
}
pub fn preset_key(kind: &str, name: &str) -> String {
    format!("{kind}/{}", values::fold(name))
}
pub fn json<T: Serialize>(v: &T) -> Res<String> {
    serde_json::to_string(v).map_err(err)
}
/// Campos de una ficha de contacto: clave interna y nombre visible.
pub const CONTACT: [(&str, &str); 20] = [
    ("name", "Nombre"),
    ("company", "Empresa"),
    ("tax", "NIF/CIF"),
    ("email", "Correo electrónico"),
    ("phone", "Teléfono"),
    ("phone2", "Teléfono 2"),
    ("address", "Dirección"),
    ("zip", "Código postal"),
    ("city", "Ciudad"),
    ("region", "Provincia"),
    ("country", "País"),
    ("site", "Página web"),
    ("person", "Persona de contacto"),
    ("stage", "Estado comercial"),
    ("source", "Origen"),
    ("tags", "Etiquetas"),
    ("notes", "Observaciones"),
    ("since", "Fecha de alta"),
    ("assigned", "Responsable"),
    ("ext", "ID externo"),
];
pub const PRODUCT: [(&str, &str); 8] = [
    ("reference", "Referencia"),
    ("name", "Nombre"),
    ("detail", "Descripción"),
    ("category", "Categoría"),
    ("unit", "Precio unitario"),
    ("rate", "IVA %"),
    ("active", "Activo"),
    ("ext", "ID externo"),
];
pub const DEAL: [(&str, &str); 8] = [
    ("name", "Oportunidad"),
    ("amount", "Importe estimado"),
    ("status", "Estado"),
    ("prob", "Probabilidad %"),
    ("close", "Fecha prevista de cierre"),
    ("owner", "Responsable"),
    ("notes", "Observaciones"),
    ("ext", "ID externo"),
];
pub const INVOICE: [(&str, &str); 14] = [
    ("number", "Número de factura"),
    ("series", "Serie"),
    ("name", "Cliente"),
    ("tax", "NIF del cliente"),
    ("date", "Fecha de emisión"),
    ("due", "Fecha de vencimiento"),
    ("base", "Base imponible"),
    ("vat", "IVA"),
    ("withheld", "Retención IRPF"),
    ("total", "Total"),
    ("state", "Estado de cobro"),
    ("paid", "Importe cobrado"),
    ("notes", "Observaciones"),
    ("ext", "ID externo"),
];
/// Nombre visible de un campo interno.
pub fn label(kind: Kind, key: &str) -> &'static str {
    let list: &[(&str, &str)] = match kind {
        Kind::Clients => &CONTACT,
        Kind::Products => &PRODUCT,
        Kind::Deals => &DEAL,
        Kind::Invoices => &INVOICE,
        Kind::Projects => &[],
    };
    let other = match key {
        "pending_email" => "Correo pendiente de revisión",
        "detail_known" => "Desglose",
        _ => "Campo",
    };
    list.iter().find(|f| f.0 == key).map_or(other, |f| f.1)
}
/// Verdadero si el campo guarda un importe en céntimos.
pub fn is_money(key: &str) -> bool {
    matches!(
        key,
        "unit" | "amount" | "base" | "vat" | "withheld" | "total" | "paid"
    )
}
/// ¿Puede la persona ver este campo de un registro que ya está en el CRM? Los mismos permisos que lo
/// enseñan o lo callan en la pantalla de ese registro. Necesita a la persona: en un hilo aparte hay
/// que llevarla (`team::USER.sync_scope`), o contesta que no.
pub fn visible(kind: Kind, key: &str) -> bool {
    use perms::{A, Field, M};
    let allowed = match key {
        "notes" => team::shows(Field::Notas),
        "tax" | "address" | "zip" | "city" | "region" | "country" => team::shows(Field::Fiscal),
        _ => true,
    };
    allowed
        && match kind {
            // Los precios del catálogo se ven con el propio módulo.
            Kind::Clients | Kind::Projects | Kind::Products => true,
            Kind::Deals => !is_money(key) || team::can(M::Oportunidades, A::Importes),
            Kind::Invoices => {
                team::scope(M::Facturacion, A::Ver) == perms::ALL
                    && (!is_money(key) || team::sums(M::Facturacion))
            }
        }
}
/// Lo mismo, para una oportunidad de la ficha `c`: ver los importes también tiene alcance.
pub fn deal_visible(c: &Contact, key: &str) -> bool {
    visible(Kind::Deals, key) && (!is_money(key) || team::priced(perms::M::Oportunidades, c))
}
/// Valor de un campo tal como se enseña a una persona.
pub fn shown(key: &str, value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    if is_money(key) {
        return value
            .parse()
            .map(web::amount)
            .unwrap_or_else(|_| value.to_owned());
    }
    match key {
        "active" | "detail_known" => if value == "1" { "Sí" } else { "No" }.into(),
        "rate" | "prob" => format!("{value} %"),
        "assigned" | "owner" if value.is_empty() => "Propietario".into(),
        _ => match chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d") {
            Ok(d) if value.len() == 10 => d.format("%d/%m/%Y").to_string(),
            _ => value.to_owned(),
        },
    }
}
pub fn contact_get(c: &Contact, key: &str) -> String {
    let p = &c.profile;
    match key {
        "name" => &c.name,
        "company" => &c.company,
        "email" => &c.email,
        "pending_email" => &c.pending_email,
        "phone" => &c.phone,
        "stage" => return c.stage.to_string(),
        "assigned" => &c.assigned,
        "tax" => &p.tax,
        "address" => &p.address,
        "zip" => &p.zip,
        "city" => &p.city,
        "region" => &p.region,
        "country" => &p.country,
        "site" => &p.site,
        "person" => &p.person,
        "phone2" => &p.phone2,
        "source" => &p.source,
        "notes" => &p.notes,
        "since" => &p.since,
        "ext" => &p.ext,
        "tags" => return p.tags.join(", "),
        _ => return String::new(),
    }
    .clone()
}
pub fn contact_set(c: &mut Contact, key: &str, value: &str) {
    let v = value.to_owned();
    let p = &mut c.profile;
    match key {
        "name" => c.name = v,
        "company" => c.company = v,
        "email" => {
            if c.email != v {
                // Las propuestas pendientes dependen de la dirección, igual que al editar la ficha.
                c.proposals.clear();
                c.pending_email.clear();
            }
            c.email = v
        }
        "pending_email" => c.pending_email = v,
        "phone" => c.phone = v,
        "stage" => c.stage = Stage::stored(&v),
        "assigned" => c.assigned = v,
        "tax" => p.tax = v,
        "address" => p.address = v,
        "zip" => p.zip = v,
        "city" => p.city = v,
        "region" => p.region = v,
        "country" => p.country = v,
        "site" => p.site = v,
        "person" => p.person = v,
        "phone2" => p.phone2 = v,
        "source" => p.source = v,
        "notes" => p.notes = v,
        "since" => p.since = v,
        "ext" => p.ext = v,
        "tags" => p.tags = values::tags(value),
        _ => {}
    }
}
pub fn product_get(p: &sales::Product, key: &str) -> String {
    match key {
        "name" => p.name.clone(),
        "unit" => p.unit.to_string(),
        "rate" => p.rate.to_string(),
        "active" => u8::from(p.active).to_string(),
        "reference" => p.reference.clone(),
        "detail" => p.detail.clone(),
        "category" => p.category.clone(),
        "ext" => p.ext.clone(),
        _ => String::new(),
    }
}
pub fn product_set(p: &mut sales::Product, key: &str, value: &str) {
    match key {
        "name" => p.name = value.into(),
        "unit" => p.unit = value.parse().unwrap_or(p.unit),
        "rate" => p.rate = value.parse().unwrap_or(p.rate),
        "active" => p.active = value == "1",
        "reference" => p.reference = value.into(),
        "detail" => p.detail = value.into(),
        "category" => p.category = value.into(),
        "ext" => p.ext = value.into(),
        _ => {}
    }
}
pub fn deal_get(d: &Deal, key: &str) -> String {
    match key {
        "name" => d.name.clone(),
        "amount" => d.amount.to_string(),
        "status" => d.status.to_string(),
        "prob" => d.prob.to_string(),
        "close" => d.close.clone(),
        "notes" => d.notes.clone(),
        "owner" => d.owner.clone(),
        "ext" => d.ext.clone(),
        _ => String::new(),
    }
}
pub fn deal_set(d: &mut Deal, key: &str, value: &str) {
    // Sin importe o sin probabilidad es tenerlos a cero.
    match key {
        "name" => d.name = value.into(),
        "amount" => d.amount = value.parse().unwrap_or(0),
        "status" => d.status = DealStatus::stored(value),
        "prob" => d.prob = value.parse().unwrap_or(0),
        "close" => d.close = value.into(),
        "notes" => d.notes = value.into(),
        "owner" => d.owner = value.into(),
        "ext" => d.ext = value.into(),
        _ => {}
    }
}
pub fn past_get(p: &Past, key: &str) -> String {
    match key {
        "number" => p.number.clone(),
        "series" => p.series.clone(),
        "client" => p.client.to_string(),
        "name" => p.name.clone(),
        "tax" => p.tax.clone(),
        "date" => p.date.clone(),
        "due" => p.due.clone(),
        "detail_known" => u8::from(p.detail).to_string(),
        "base" => p.base.to_string(),
        "vat" => p.vat.to_string(),
        "withheld" => p.withheld.to_string(),
        "total" => p.total.to_string(),
        "state" => p.state.to_string(),
        "paid" => p.paid.to_string(),
        "notes" => p.notes.clone(),
        "ext" => p.ext.clone(),
        _ => String::new(),
    }
}
pub fn past_set(p: &mut Past, key: &str, value: &str) {
    let n = || value.parse::<i64>().unwrap_or(0);
    match key {
        "number" => p.number = value.into(),
        "series" => p.series = value.into(),
        "client" => p.client = value.parse().unwrap_or(0),
        "name" => p.name = value.into(),
        "tax" => p.tax = value.into(),
        "date" => p.date = value.into(),
        "due" => p.due = value.into(),
        "detail_known" => p.detail = value == "1",
        "base" => p.base = n(),
        "vat" => p.vat = n(),
        "withheld" => p.withheld = n(),
        "total" => p.total = n(),
        "state" => p.state = PastState::stored(value),
        "paid" => p.paid = n(),
        "notes" => p.notes = value.into(),
        "ext" => p.ext = value.into(),
        _ => {}
    }
}
/// Ficha nueva a partir de valores ya validados.
pub fn contact_from(id: u64, values: &[(String, String)]) -> Contact {
    let mut c = Contact {
        id,
        stage: Stage::Lead,
        ..Default::default()
    };
    for (k, v) in values {
        if !v.is_empty() {
            contact_set(&mut c, k, v)
        }
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    fn igual<T: Serialize + serde::de::DeserializeOwned>(guardado: &str) -> T {
        let leido: T = serde_json::from_str(guardado).unwrap();
        assert_eq!(json(&leido).unwrap(), guardado);
        leido
    }
    #[test]
    fn lo_guardado_se_lee_y_se_escribe_igual() {
        let lote = |estado: &str| {
            format!(
                r#"{{"id":3,"kind":"clientes","file":"a.csv","by":"ana","at":"","ms":1,"rows":2,"created":1,"updated":0,"duplicates":0,"errors":0,"ignored":0,"state":"{estado}","undone_at":"","undone_by":"","digest":"ab"}}"#
            )
        };
        for (texto, estado) in [
            ("Completada", BatchState::Done),
            ("Deshecha", BatchState::Undone),
            ("Deshecha en parte", BatchState::PartlyUndone),
            ("", BatchState::default()),
            ("En pausa", BatchState::stored("En pausa")),
        ] {
            assert_eq!(igual::<Batch>(&lote(texto)).state, estado);
        }
        // La huella de una factura histórica sale de su texto guardado.
        let factura = Past {
            total: 12100,
            paid: 12100,
            state: PastState::Paid,
            ..Default::default()
        };
        let texto = json(&factura).unwrap();
        assert!(texto.contains(r#""state":"Cobrada""#), "{texto}");
        assert!(igual::<Past>(&texto) == factura);
        // El desglose se enseña si está marcado o si constan la base y el IVA y dan el total.
        for (detail, base, vat, withheld, total, hay) in [
            (true, 1000, 0, 0, 1000, true),
            (true, 1000, 210, 0, 500, true),
            (false, 1000, 210, 0, 1210, true),
            (false, 1000, 210, 150, 1062, true),
            (false, 1000, 210, 150, 1063, false),
            (false, 1000, 0, 0, 1000, false),
            (false, 0, 210, 0, 210, false),
            (false, 0, 0, 0, 0, false),
        ] {
            let p = Past {
                detail,
                base,
                vat,
                withheld,
                total,
                ..Default::default()
            };
            assert_eq!(
                p.broken_down(),
                hay,
                "{detail} {base} {vat} {withheld} {total}"
            );
        }
        for (letra, tipo) in ["c", "p", "d", "k", "f"].into_iter().zip(Entry::ALL) {
            let apunte =
                format!(r#"{{"t":"{letra}","id":"7","sub":0,"hash":"","row":2,"label":"X"}}"#);
            assert_eq!(igual::<Made>(&apunte).t, *tipo);
        }
    }
}
