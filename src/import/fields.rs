//! Catálogo de campos importables y reconocimiento local de encabezados (español, catalán e inglés).
use super::records::PastState;
use super::values::fold;
use crate::{DealStatus, Stage};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum Kind {
    Clients,
    Products,
    Deals,
    Projects,
    Invoices,
}
impl Kind {
    pub const ALL: [Kind; 5] = [
        Kind::Clients,
        Kind::Products,
        Kind::Deals,
        Kind::Projects,
        Kind::Invoices,
    ];
    pub fn slug(self) -> &'static str {
        match self {
            Kind::Clients => "clientes",
            Kind::Products => "productos",
            Kind::Deals => "oportunidades",
            Kind::Projects => "proyectos",
            Kind::Invoices => "facturas",
        }
    }
    pub fn parse(slug: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.slug() == slug)
    }
    pub fn label(self) -> &'static str {
        match self {
            Kind::Clients => "Clientes y contactos",
            Kind::Products => "Productos y servicios",
            Kind::Deals => "Oportunidades",
            Kind::Projects => "Proyectos y tareas",
            Kind::Invoices => "Facturación histórica",
        }
    }
    /// Nombre de un registro, en singular y plural.
    pub fn noun(self) -> (&'static str, &'static str) {
        match self {
            Kind::Clients => ("contacto", "contactos"),
            Kind::Products => ("producto", "productos"),
            Kind::Deals => ("oportunidad", "oportunidades"),
            Kind::Projects => ("proyecto", "proyectos"),
            Kind::Invoices => ("factura", "facturas"),
        }
    }
    pub fn icon(self) -> &'static str {
        match self {
            Kind::Clients => "users",
            Kind::Products => "tag",
            Kind::Deals => "square-kanban",
            Kind::Projects => "folder-kanban",
            Kind::Invoices => "receipt-euro",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Kind::Clients => {
                "Personas y empresas con sus datos fiscales, de contacto y comerciales."
            }
            Kind::Products => "Tu catálogo: referencias, precios y tipos de IVA.",
            Kind::Deals => "Ventas en curso asociadas a un cliente, con importe y fecha prevista.",
            Kind::Projects => "Trabajos con sus fechas, tareas, horas y costes.",
            Kind::Invoices => "Facturas ya emitidas en otro programa, como registro de consulta.",
        }
    }
    /// Página del CRM donde se consultan los registros de este tipo.
    pub fn home(self) -> &'static str {
        match self {
            Kind::Clients => "/crm/contactos",
            Kind::Products => "/crm/catalogo",
            Kind::Deals => "/crm/tablero",
            Kind::Projects => "/crm/proyectos",
            Kind::Invoices => "/crm/historico",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ty {
    Text,
    Long,
    Email,
    Phone,
    Tax,
    Zip,
    Date,
    Money,
    Percent,
    Choice,
    Bool,
    Tags,
    Url,
    User,
    Hours,
    Id,
}
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub ty: Ty,
    pub required: bool,
    pub max: usize,
    pub help: &'static str,
    pub example: [&'static str; 2],
    /// Valores admitidos, para las listas desplegables de las plantillas.
    pub choices: &'static [&'static str],
    /// Sinónimos del encabezado. Con `~` delante, coincidencia secundaria.
    pub syn: &'static [&'static str],
}
impl Field {
    /// Dato con permiso propio de lectura: la información fiscal y los importes. También los porcentajes: el
    /// que no vale suele ser un importe en la columna que no es. Lo que no se importa de estos campos no se
    /// anota en las observaciones, que las ve más gente.
    pub fn guarded(&self) -> bool {
        matches!(self.ty, Ty::Tax | Ty::Zip | Ty::Money | Ty::Percent)
    }
}
const fn f(
    key: &'static str,
    label: &'static str,
    ty: Ty,
    max: usize,
    help: &'static str,
    example: [&'static str; 2],
    syn: &'static [&'static str],
) -> Field {
    Field {
        key,
        label,
        ty,
        required: false,
        max,
        help,
        example,
        choices: &[],
        syn,
    }
}
const fn req(mut field: Field) -> Field {
    field.required = true;
    field
}
const fn opts(mut field: Field, choices: &'static [&'static str]) -> Field {
    field.choices = choices;
    field
}

pub const STAGES: [&str; 4] = Stage::TEXTS;
pub const DEAL_STATES: [&str; 3] = DealStatus::TEXTS;
pub const PRIORITIES: [&str; 4] = ["Normal", "Baja", "Alta", "Urgente"];
pub const PAYMENT: [&str; 3] = PastState::TEXTS;
pub const YES_NO: [&str; 2] = ["Sí", "No"];

const OWNER: &[&str] = &[
    "responsable",
    "responsable comercial",
    "comercial",
    "owner",
    "vendedor",
    "agente",
    "account manager",
    "asignado",
    "asignado a",
    "assigned to",
    "gestor",
    "salesperson",
    "sales rep",
    "propietario",
    "contact owner",
    "deal owner",
    "project owner",
    "encargado",
];
const NOTES: &[&str] = &[
    "observaciones",
    "notas",
    "nota",
    "comentarios",
    "comentario",
    "notes",
    "comments",
    "remarks",
    "observacions",
    "anotaciones",
    "memo",
    "~descripcion",
    "~description",
    "~detalle",
];
const EXTERNAL: &[&str] = &[
    "id externo",
    "external id",
    "id",
    "~codigo",
    "identificador",
    "record id",
    "id origen",
    "id original",
];
const CLIENT: &[&str] = &[
    "cliente",
    "customer",
    "client",
    "nombre cliente",
    "nombre del cliente",
    "customer name",
    "client name",
    "~empresa",
    "~company",
    "~razon social",
    "~cuenta",
    "~account",
    "~contacto",
    "~organizacion",
    "~destinatario",
    "~receptor",
    "bill to",
];
const CLIENT_TAX: &[&str] = &[
    "nif del cliente",
    "nif cliente",
    "cif cliente",
    "cif del cliente",
    "nif",
    "cif",
    "nif cif",
    "cif nif",
    "vat",
    "vat number",
    "tax id",
    "tax number",
    "dni",
    "identificacion fiscal",
];
const CLIENT_MAIL: &[&str] = &[
    "correo del cliente",
    "email cliente",
    "correo cliente",
    "email",
    "e mail",
    "correo",
    "correo electronico",
    "mail",
];

static CLIENTS: [Field; 22] = [
    req(f(
        "nombre",
        "Nombre",
        Ty::Text,
        160,
        "Nombre de la persona o de la empresa. Si hay apellidos en otra columna se unen.",
        ["Marta", "Jordi"],
        &[
            "nombre",
            "name",
            "first name",
            "nom",
            "nombre completo",
            "full name",
            "nombre y apellidos",
            "nom i cognoms",
            "cliente",
            "customer",
            "client",
            "nombre cliente",
            "nombre del cliente",
            "customer name",
            "client name",
            "titular",
            "~contacto",
            "~contact",
            "given name",
        ],
    )),
    f(
        "apellidos",
        "Apellidos",
        Ty::Text,
        120,
        "Opcional. Se añade detrás del nombre.",
        ["Soler Vidal", "Puig"],
        &[
            "apellidos",
            "apellido",
            "surname",
            "last name",
            "cognoms",
            "cognom",
            "primer apellido",
            "family name",
            "~segundo apellido",
        ],
    ),
    f(
        "empresa",
        "Empresa",
        Ty::Text,
        160,
        "Razón social o nombre comercial.",
        ["Clínica Ejemplo S.L.", "Talleres Ejemplo"],
        &[
            "empresa",
            "company",
            "razon social",
            "organizacion",
            "organization",
            "organisation",
            "compania",
            "sociedad",
            "nombre comercial",
            "nombre fiscal",
            "business",
            "negocio",
            "entidad",
            "companyia",
            "rao social",
            "company name",
            "~account",
            "~cuenta",
            "~cliente",
        ],
    ),
    f(
        "nif",
        "NIF/CIF",
        Ty::Tax,
        20,
        "NIF, NIE o CIF. Se comprueba la letra de control.",
        ["B12345674", "12345678Z"],
        &[
            "nif cif",
            "cif",
            "nif",
            "dni",
            "nie",
            "vat",
            "tax id",
            "vat number",
            "vat id",
            "cif nif",
            "identificacion fiscal",
            "numero identificacion fiscal",
            "numero de identificacion fiscal",
            "id fiscal",
            "documento",
            "num fiscal",
            "tax number",
            "n i f",
            "c i f",
            "c i f n i f",
            "nif dni",
            "dni nif",
            "dni nie",
        ],
    ),
    f(
        "email",
        "Correo electrónico",
        Ty::Email,
        254,
        "Una dirección por contacto.",
        [
            "marta@clinica-ejemplo.example",
            "jordi@talleres-ejemplo.example",
        ],
        &[
            "correo electronico",
            "email",
            "e mail",
            "mail",
            "correo",
            "correu",
            "correu electronic",
            "direccion de correo",
            "email address",
            "e mail address",
            "correo e",
            "adreca electronica",
        ],
    ),
    f(
        "telefono",
        "Teléfono",
        Ty::Phone,
        60,
        "Con o sin prefijo. Se conservan los ceros iniciales.",
        ["600 111 222", "+34 931 234 567"],
        &[
            "telefono",
            "tel",
            "telf",
            "tlf",
            "tfno",
            "phone",
            "telephone",
            "movil",
            "mobile",
            "cell",
            "telefon",
            "mobil",
            "telefono movil",
            "numero de telefono",
            "phone number",
            "celular",
            "whatsapp",
            "telefono 1",
            "telefono principal",
            "mobile phone",
            "~telefono fijo",
            "~fijo",
        ],
    ),
    f(
        "telefono2",
        "Teléfono 2",
        Ty::Phone,
        60,
        "Segundo teléfono, si lo hay.",
        ["", "931 234 568"],
        &[
            "telefono 2",
            "telefono secundario",
            "otro telefono",
            "telefono fijo",
            "fijo",
            "phone 2",
            "telefono alternativo",
            "segundo telefono",
            "work phone",
            "telefon 2",
            "~movil",
            "~mobile",
            "~telefono movil",
            "~telefono",
            "~tel",
            "~phone",
        ],
    ),
    f(
        "direccion",
        "Dirección",
        Ty::Text,
        200,
        "Calle, número y piso.",
        ["Calle Mayor 1, 2.º B", "Polígono Norte, nave 4"],
        &[
            "direccion",
            "domicilio",
            "address",
            "calle",
            "street",
            "adreca",
            "direccion fiscal",
            "direccion postal",
            "address line 1",
            "via",
            "dir",
            "street address",
            "domicilio fiscal",
        ],
    ),
    f(
        "cp",
        "Código postal",
        Ty::Zip,
        12,
        "Se conservan los ceros iniciales (08001).",
        ["28001", "08201"],
        &[
            "codigo postal",
            "cp",
            "c p",
            "cod postal",
            "postal code",
            "zip",
            "zip code",
            "postcode",
            "codi postal",
            "c postal",
            "~postal",
        ],
    ),
    f(
        "ciudad",
        "Ciudad",
        Ty::Text,
        80,
        "",
        ["Madrid", "Sabadell"],
        &[
            "ciudad",
            "poblacion",
            "localidad",
            "municipio",
            "city",
            "town",
            "ciutat",
            "poblacio",
            "localitat",
            "municipi",
        ],
    ),
    f(
        "provincia",
        "Provincia",
        Ty::Text,
        80,
        "",
        ["Madrid", "Barcelona"],
        &[
            "provincia",
            "province",
            "state",
            "region",
            "county",
            "state province",
            "~comunidad",
        ],
    ),
    f(
        "pais",
        "País",
        Ty::Text,
        60,
        "Si se deja vacío se entiende España.",
        ["España", "España"],
        &["pais", "country", "nacion", "country region"],
    ),
    f(
        "web",
        "Página web",
        Ty::Url,
        200,
        "",
        ["https://clinica-ejemplo.example", ""],
        &[
            "pagina web",
            "web",
            "sitio web",
            "website",
            "url",
            "site",
            "lloc web",
            "www",
            "web site",
            "pagina",
            "~dominio",
        ],
    ),
    f(
        "persona",
        "Persona de contacto",
        Ty::Text,
        160,
        "Interlocutor habitual, si la ficha es de una empresa.",
        ["", "Jordi Puig"],
        &[
            "persona de contacto",
            "contacto",
            "contact",
            "contact person",
            "contact name",
            "persona contacte",
            "persona de contacte",
            "atencion",
            "att",
            "interlocutor",
            "representante",
            "a la atencion de",
        ],
    ),
    opts(
        f(
            "estado",
            "Estado comercial",
            Ty::Choice,
            40,
            "Lead, Oportunidad, Cliente o Archivado. Vacío: Lead.",
            ["Cliente", "Lead"],
            &[
                "estado comercial",
                "estado",
                "fase",
                "etapa",
                "status",
                "stage",
                "estat",
                "lifecycle stage",
                "situacion",
                "tipo de contacto",
                "~tipo",
            ],
        ),
        &STAGES,
    ),
    f(
        "origen",
        "Origen",
        Ty::Text,
        80,
        "Cómo llegó el contacto: web, recomendación, feria…",
        ["Recomendación", "Web"],
        &[
            "origen",
            "origen del contacto",
            "fuente",
            "source",
            "lead source",
            "procedencia",
            "canal",
            "origen lead",
            "captacion",
            "como nos conocio",
            "origen contacto",
        ],
    ),
    f(
        "etiquetas",
        "Etiquetas",
        Ty::Tags,
        400,
        "Separadas por comas.",
        ["Clínicas, Madrid", ""],
        &[
            "etiquetas",
            "etiqueta",
            "tags",
            "tag",
            "labels",
            "categorias",
            "categoria",
            "segmento",
            "grupo",
            "etiquetes",
            "~tipo",
        ],
    ),
    f(
        "observaciones",
        "Observaciones",
        Ty::Long,
        4000,
        "Notas libres.",
        ["Prefiere que le llamen por la tarde.", ""],
        NOTES,
    ),
    f(
        "alta",
        "Fecha de alta",
        Ty::Date,
        10,
        "Formato 20/12/2026 o 2026-12-20.",
        ["15/03/2024", "02/11/2025"],
        &[
            "fecha de alta",
            "alta",
            "fecha alta",
            "fecha de creacion",
            "creado",
            "created",
            "created at",
            "date added",
            "fecha registro",
            "fecha de registro",
            "data alta",
            "data d alta",
            "cliente desde",
            "since",
            "create date",
            "~fecha",
            "~date",
        ],
    ),
    f(
        "responsable",
        "Responsable",
        Ty::User,
        120,
        "Cuenta del comercial asignado. Vacío: propietario.",
        ["", ""],
        OWNER,
    ),
    f(
        "id_externo",
        "ID externo",
        Ty::Id,
        80,
        "Identificador en tu programa anterior. Evita duplicados al volver a importar.",
        ["C-0001", "C-0002"],
        &[
            "id externo",
            "external id",
            "id",
            "codigo",
            "codigo cliente",
            "codigo de cliente",
            "cod cliente",
            "customer id",
            "client id",
            "numero cliente",
            "n cliente",
            "num cliente",
            "record id",
            "codi client",
            "identificador",
            "numero de cliente",
            "id cliente",
            "nro cliente",
            "~cta cliente",
            "~referencia",
            "~ref",
        ],
    ),
    f(
        "id_crm",
        "ID PulsePyme",
        Ty::Id,
        20,
        "No lo rellenes: lo añade la exportación del CRM para reconocer cada ficha.",
        ["", ""],
        &["id pulsepyme", "id crm", "id del crm"],
    ),
];
static PRODUCTS: [Field; 9] = [
    f(
        "referencia",
        "Referencia",
        Ty::Id,
        60,
        "Código interno o SKU. Se conservan los ceros iniciales.",
        ["WEB-001", "MNT-012"],
        &[
            "referencia",
            "ref",
            "sku",
            "codigo",
            "code",
            "cod",
            "codigo producto",
            "codigo de producto",
            "codigo articulo",
            "item code",
            "product code",
            "part number",
            "referencia interna",
            "codi",
        ],
    ),
    req(f(
        "nombre",
        "Nombre",
        Ty::Text,
        160,
        "Concepto que aparecerá en los presupuestos.",
        ["Página web corporativa", "Mantenimiento mensual"],
        &[
            "nombre",
            "name",
            "producto",
            "servicio",
            "concepto",
            "articulo",
            "product",
            "service",
            "item",
            "titulo",
            "title",
            "nom",
            "denominacion",
            "product name",
            "producto servicio",
            "nombre del producto",
            "~descripcion",
        ],
    )),
    f(
        "descripcion",
        "Descripción",
        Ty::Long,
        1000,
        "",
        ["Diseño y desarrollo de hasta 8 páginas.", ""],
        &[
            "descripcion",
            "description",
            "detalle",
            "detalles",
            "descripcio",
            "descripcion larga",
            "~notas",
            "~observaciones",
        ],
    ),
    f(
        "categoria",
        "Categoría",
        Ty::Text,
        60,
        "",
        ["Desarrollo web", "Mantenimiento"],
        &[
            "categoria",
            "category",
            "familia",
            "family",
            "grupo",
            "group",
            "seccion",
            "linea",
            "~tipo",
        ],
    ),
    req(f(
        "precio",
        "Precio unitario",
        Ty::Money,
        14,
        "Sin IVA. Admite 1.234,56 y 1,234.56.",
        ["1.200,00", "60,00"],
        &[
            "precio unitario",
            "precio",
            "pvp",
            "price",
            "unit price",
            "importe",
            "importe unitario",
            "tarifa",
            "precio venta",
            "precio de venta",
            "precio sin iva",
            "preu",
            "preu unitari",
            "amount",
            "~base",
            "~rate",
            "precio unidad",
        ],
    )),
    f(
        "iva",
        "IVA %",
        Ty::Percent,
        6,
        "Tipo de IVA entero. Vacío: el tipo por defecto elegido al importar.",
        ["21", "21"],
        &[
            "iva %",
            "iva",
            "% iva",
            "tipo iva",
            "tipo de iva",
            "vat",
            "vat %",
            "vat rate",
            "tax",
            "tax rate",
            "impuesto",
            "porcentaje iva",
            "igic",
            "iva percent",
        ],
    ),
    opts(
        f(
            "activo",
            "Activo",
            Ty::Bool,
            10,
            "Sí o No. Vacío: Sí.",
            ["Sí", "Sí"],
            &[
                "activo",
                "active",
                "estado",
                "status",
                "habilitado",
                "enabled",
                "disponible",
                "actiu",
                "visible",
                "en venta",
            ],
        ),
        &YES_NO,
    ),
    f(
        "id_externo",
        "ID externo",
        Ty::Id,
        80,
        "Identificador en tu programa anterior.",
        ["", ""],
        EXTERNAL,
    ),
    f(
        "id_crm",
        "ID PulsePyme",
        Ty::Id,
        20,
        "No lo rellenes: lo añade la exportación del CRM.",
        ["", ""],
        &["id pulsepyme", "id crm", "id del crm"],
    ),
];
static DEALS: [Field; 12] = [
    req(f(
        "cliente",
        "Cliente",
        Ty::Text,
        160,
        "Nombre o empresa tal como figura en el CRM.",
        ["Clínica Ejemplo S.L.", "Talleres Ejemplo"],
        CLIENT,
    )),
    f(
        "cliente_nif",
        "NIF del cliente",
        Ty::Tax,
        20,
        "Opcional. Ayuda a localizar la ficha sin dudas.",
        ["B12345674", ""],
        CLIENT_TAX,
    ),
    f(
        "cliente_email",
        "Correo del cliente",
        Ty::Email,
        254,
        "Opcional. Ayuda a localizar la ficha sin dudas.",
        ["", "jordi@talleres-ejemplo.example"],
        CLIENT_MAIL,
    ),
    req(f(
        "nombre",
        "Oportunidad",
        Ty::Text,
        140,
        "Título breve de la venta.",
        ["Rediseño de la web", "Tienda online"],
        &[
            "oportunidad",
            "nombre de oportunidad",
            "nombre oportunidad",
            "nombre de la oportunidad",
            "nombre",
            "titulo",
            "title",
            "deal",
            "deal name",
            "opportunity",
            "opportunity name",
            "asunto",
            "concepto",
            "negocio",
            "oportunitat",
            "~proyecto",
            "~descripcion",
        ],
    )),
    f(
        "importe",
        "Importe estimado",
        Ty::Money,
        14,
        "Sin IVA.",
        ["3.500,00", "2.400,00"],
        &[
            "importe estimado",
            "importe",
            "valor",
            "amount",
            "value",
            "deal value",
            "importe previsto",
            "estimacion",
            "import",
            "expected revenue",
            "ingresos previstos",
            "~total",
            "~presupuesto",
            "valor estimado",
        ],
    ),
    opts(
        f(
            "estado",
            "Estado",
            Ty::Choice,
            40,
            "Abierta, Ganada o Perdida. Vacío: Abierta.",
            ["Abierta", "Abierta"],
            &[
                "estado",
                "fase",
                "etapa",
                "status",
                "stage",
                "situacion",
                "deal stage",
                "estat",
                "resultado",
            ],
        ),
        &DEAL_STATES,
    ),
    f(
        "probabilidad",
        "Probabilidad %",
        Ty::Percent,
        6,
        "De 0 a 100.",
        ["60", "30"],
        &[
            "probabilidad %",
            "probabilidad",
            "probability",
            "prob",
            "% probabilidad",
            "probabilitat",
            "win probability",
            "%",
            "probabilidad de cierre",
        ],
    ),
    f(
        "cierre",
        "Fecha prevista de cierre",
        Ty::Date,
        10,
        "",
        ["31/01/2027", "15/02/2027"],
        &[
            "fecha prevista de cierre",
            "cierre",
            "fecha cierre",
            "fecha de cierre",
            "close date",
            "expected close date",
            "cierre previsto",
            "fecha prevista",
            "data tancament",
            "closing date",
            "~fecha",
            "~date",
        ],
    ),
    f(
        "responsable",
        "Responsable",
        Ty::User,
        120,
        "Cuenta del comercial. Vacío: el responsable de la ficha.",
        ["", ""],
        OWNER,
    ),
    f(
        "observaciones",
        "Observaciones",
        Ty::Long,
        2000,
        "",
        ["Decide en enero.", ""],
        NOTES,
    ),
    f(
        "id_externo",
        "ID externo",
        Ty::Id,
        80,
        "Identificador en tu programa anterior.",
        ["OP-101", "OP-102"],
        &[
            "id externo",
            "external id",
            "id",
            "deal id",
            "opportunity id",
            "~codigo",
            "identificador",
        ],
    ),
    f(
        "id_crm",
        "ID PulsePyme",
        Ty::Id,
        24,
        "No lo rellenes: lo añade la exportación del CRM.",
        ["", ""],
        &["id pulsepyme", "id crm", "id del crm"],
    ),
];
static PROJECTS: [Field; 18] = [
    req(f(
        "proyecto",
        "Proyecto",
        Ty::Text,
        140,
        "Si un proyecto ocupa varias filas (una por tarea), repite el mismo nombre.",
        ["Web corporativa", "Web corporativa"],
        &[
            "proyecto",
            "nombre del proyecto",
            "nombre proyecto",
            "nombre",
            "project",
            "project name",
            "titulo",
            "title",
            "projecte",
            "trabajo",
            "obra",
            "encargo",
            "nom del projecte",
        ],
    )),
    f(
        "cliente",
        "Cliente",
        Ty::Text,
        160,
        "Vacío: proyecto interno.",
        ["Clínica Ejemplo S.L.", "Clínica Ejemplo S.L."],
        CLIENT,
    ),
    f(
        "cliente_nif",
        "NIF del cliente",
        Ty::Tax,
        20,
        "Opcional.",
        ["", ""],
        CLIENT_TAX,
    ),
    f(
        "descripcion",
        "Descripción",
        Ty::Long,
        3000,
        "",
        ["Diseño y desarrollo de la nueva web.", ""],
        &[
            "descripcion",
            "description",
            "detalle",
            "alcance",
            "resumen",
            "brief",
            "descripcio",
            "~notas",
            "~observaciones",
        ],
    ),
    f(
        "estado",
        "Estado",
        Ty::Choice,
        28,
        "Nombre de una columna del tablero: Pendiente, En curso, Revisión o Hecho.",
        ["En curso", ""],
        &[
            "estado",
            "status",
            "fase",
            "columna",
            "etapa",
            "stage",
            "situacion",
            "estat",
        ],
    ),
    opts(
        f(
            "prioridad",
            "Prioridad",
            Ty::Choice,
            10,
            "Normal, Baja, Alta o Urgente.",
            ["Alta", ""],
            &["prioridad", "priority", "urgencia", "prioritat"],
        ),
        &PRIORITIES,
    ),
    f(
        "inicio",
        "Fecha de inicio",
        Ty::Date,
        10,
        "",
        ["01/12/2026", ""],
        &[
            "fecha de inicio",
            "inicio",
            "fecha inicio",
            "start",
            "start date",
            "comienzo",
            "data inici",
            "desde",
            "fecha de comienzo",
        ],
    ),
    f(
        "vencimiento",
        "Fecha de vencimiento",
        Ty::Date,
        10,
        "Fecha de entrega.",
        ["31/01/2027", ""],
        &[
            "fecha de vencimiento",
            "vencimiento",
            "entrega",
            "fecha de entrega",
            "fecha entrega",
            "due",
            "due date",
            "deadline",
            "fin",
            "fecha fin",
            "fecha limite",
            "plazo",
            "data venciment",
            "data entrega",
            "hasta",
            "end date",
            "fecha de fin",
        ],
    ),
    f(
        "responsable",
        "Responsable",
        Ty::User,
        120,
        "Solo para proyectos internos. Vacío: propietario.",
        ["", ""],
        OWNER,
    ),
    f(
        "etiqueta",
        "Etiqueta",
        Ty::Text,
        32,
        "",
        ["Diseño web", ""],
        &["etiqueta", "tag", "categoria", "area", "~tipo", "etiquetas"],
    ),
    f(
        "tareas",
        "Tareas",
        Ty::Long,
        4000,
        "Varias tareas en una celda, separadas por punto y coma.",
        ["", ""],
        &[
            "tareas",
            "tasks",
            "lista de tareas",
            "subtareas",
            "checklist",
            "tasques",
            "pendientes",
        ],
    ),
    f(
        "tarea",
        "Tarea",
        Ty::Text,
        160,
        "Una tarea por fila.",
        ["Arquitectura y contenidos", "Diseño de la página de inicio"],
        &[
            "tarea",
            "task",
            "task name",
            "nombre de la tarea",
            "actividad",
            "tasca",
        ],
    ),
    opts(
        f(
            "tarea_hecha",
            "Tarea completada",
            Ty::Bool,
            10,
            "Sí o No. Vacío: No.",
            ["Sí", "No"],
            &[
                "tarea completada",
                "hecha",
                "completada",
                "done",
                "completed",
                "terminada",
                "finalizada",
                "estado tarea",
                "estado de la tarea",
                "feta",
            ],
        ),
        &YES_NO,
    ),
    f(
        "horas",
        "Horas",
        Ty::Hours,
        12,
        "Horas dedicadas (1,5 o 1:30). Se suman las de todas las filas del proyecto.",
        ["6", "4,5"],
        &[
            "horas",
            "hours",
            "tiempo",
            "horas dedicadas",
            "horas trabajadas",
            "time spent",
            "hores",
            "h",
            "duracion",
        ],
    ),
    f(
        "coste_hora",
        "Coste por hora",
        Ty::Money,
        14,
        "Coste interno de cada hora.",
        ["35,00", ""],
        &[
            "coste por hora",
            "coste hora",
            "precio hora",
            "tarifa hora",
            "hourly rate",
            "cost per hour",
            "cost hora",
            "coste h",
            "tarifa de coste",
        ],
    ),
    f(
        "presupuesto",
        "Presupuesto",
        Ty::Money,
        14,
        "Importe neto presupuestado, sin IVA.",
        ["3.500,00", ""],
        &[
            "presupuesto",
            "coste",
            "costes",
            "importe",
            "budget",
            "presupuesto neto",
            "cost",
            "coste total",
            "importe presupuestado",
            "pressupost",
        ],
    ),
    f(
        "id_externo",
        "ID externo",
        Ty::Id,
        80,
        "Identificador en tu programa anterior.",
        ["PR-7", "PR-7"],
        &[
            "id externo",
            "external id",
            "id",
            "project id",
            "~codigo",
            "identificador",
        ],
    ),
    opts(
        f(
            "archivado",
            "Archivado",
            Ty::Bool,
            10,
            "Sí o No. Vacío: No.",
            ["", ""],
            &["archivado", "archived", "arxivat"],
        ),
        &YES_NO,
    ),
];
static INVOICES: [Field; 18] = [
    req(f(
        "numero",
        "Número de factura",
        Ty::Id,
        40,
        "Tal como figura en la factura emitida.",
        ["2024-0012", "2024-0013"],
        &[
            "numero de factura",
            "numero",
            "n factura",
            "num factura",
            "no factura",
            "factura",
            "invoice number",
            "invoice no",
            "invoice",
            "numero factura",
            "n",
            "num",
            "number",
            "document number",
            "numero documento",
            "n de factura",
            "~referencia",
            "~ref",
        ],
    )),
    f(
        "serie",
        "Serie",
        Ty::Id,
        20,
        "Opcional.",
        ["A", "A"],
        &["serie", "series", "serie factura", "prefix", "prefijo"],
    ),
    req(f(
        "cliente",
        "Cliente",
        Ty::Text,
        160,
        "Nombre o razón social del destinatario.",
        ["Clínica Ejemplo S.L.", "Talleres Ejemplo"],
        &[
            "cliente",
            "customer",
            "client",
            "razon social",
            "nombre",
            "nombre cliente",
            "nombre del cliente",
            "empresa",
            "destinatario",
            "receptor",
            "bill to",
            "company",
            "customer name",
        ],
    )),
    f(
        "cliente_nif",
        "NIF del cliente",
        Ty::Tax,
        20,
        "",
        ["B12345674", ""],
        CLIENT_TAX,
    ),
    req(f(
        "emision",
        "Fecha de emisión",
        Ty::Date,
        10,
        "",
        ["15/03/2024", "02/04/2024"],
        &[
            "fecha de emision",
            "fecha emision",
            "fecha",
            "fecha factura",
            "fecha de factura",
            "emision",
            "date",
            "invoice date",
            "issue date",
            "data",
            "data emissio",
            "fecha de expedicion",
            "expedicion",
        ],
    )),
    f(
        "vencimiento",
        "Fecha de vencimiento",
        Ty::Date,
        10,
        "",
        ["14/04/2024", "02/05/2024"],
        &[
            "fecha de vencimiento",
            "vencimiento",
            "due date",
            "due",
            "fecha vencimiento",
            "vto",
            "venciment",
            "fecha de pago prevista",
        ],
    ),
    f(
        "base",
        "Base imponible",
        Ty::Money,
        14,
        "",
        ["1.000,00", "500,00"],
        &[
            "base imponible",
            "base",
            "importe base",
            "subtotal",
            "neto",
            "net",
            "net amount",
            "taxable base",
            "base imposable",
            "importe sin iva",
            "importe neto",
        ],
    ),
    f(
        "iva",
        "IVA",
        Ty::Money,
        14,
        "Cuota de IVA en euros.",
        ["210,00", "105,00"],
        &[
            "iva",
            "cuota iva",
            "importe iva",
            "vat",
            "vat amount",
            "tax",
            "tax amount",
            "impuestos",
            "cuota",
            "total iva",
            "cuota de iva",
        ],
    ),
    f(
        "iva_pct",
        "IVA %",
        Ty::Percent,
        6,
        "Solo si no tienes la cuota en euros.",
        ["", ""],
        &[
            "iva %",
            "% iva",
            "tipo iva",
            "vat rate",
            "tax rate",
            "tipo de iva",
            "porcentaje iva",
            "vat %",
        ],
    ),
    f(
        "irpf",
        "Retención IRPF",
        Ty::Money,
        14,
        "Importe retenido en euros.",
        ["150,00", ""],
        &[
            "retencion irpf",
            "irpf",
            "retencion",
            "importe irpf",
            "withholding",
            "retencio",
            "cuota irpf",
            "importe retencion",
            "retenciones",
        ],
    ),
    f(
        "irpf_pct",
        "IRPF %",
        Ty::Percent,
        6,
        "Solo si no tienes el importe retenido.",
        ["", ""],
        &[
            "irpf %",
            "% irpf",
            "tipo irpf",
            "% retencion",
            "tipo retencion",
            "tipo de retencion",
        ],
    ),
    req(f(
        "total",
        "Total",
        Ty::Money,
        14,
        "Total de la factura: base + IVA − IRPF.",
        ["1.060,00", "605,00"],
        &[
            "total",
            "importe total",
            "total factura",
            "importe",
            "amount",
            "total amount",
            "grand total",
            "total a pagar",
            "importe factura",
            "total con iva",
            "liquido",
        ],
    )),
    opts(
        f(
            "estado",
            "Estado de cobro",
            Ty::Choice,
            20,
            "Cobrada, Pendiente o Anulada.",
            ["Cobrada", "Pendiente"],
            &[
                "estado de cobro",
                "estado",
                "status",
                "situacion",
                "cobrada",
                "pagada",
                "payment status",
                "estat",
                "estado pago",
                "estado de pago",
                "pagado",
            ],
        ),
        &PAYMENT,
    ),
    f(
        "cobrado",
        "Importe cobrado",
        Ty::Money,
        14,
        "",
        ["1.060,00", "200,00"],
        &[
            "importe cobrado",
            "cobrado",
            "importe pagado",
            "paid",
            "amount paid",
            "cobrat",
            "total cobrado",
            "~pagado",
        ],
    ),
    f(
        "saldo",
        "Saldo pendiente",
        Ty::Money,
        14,
        "Si se deja vacío se calcula: total − cobrado.",
        ["0,00", "405,00"],
        &[
            "saldo pendiente",
            "saldo",
            "pendiente",
            "pendiente de cobro",
            "importe pendiente",
            "balance",
            "balance due",
            "amount due",
            "outstanding",
            "pendent",
            "resto",
        ],
    ),
    f(
        "observaciones",
        "Observaciones",
        Ty::Long,
        1000,
        "",
        ["", "Pago aplazado"],
        &[
            "observaciones",
            "notas",
            "concepto",
            "descripcion",
            "notes",
            "description",
            "comentarios",
            "detalle",
        ],
    ),
    f(
        "id_externo",
        "ID externo",
        Ty::Id,
        80,
        "",
        ["", ""],
        EXTERNAL,
    ),
    f(
        "id_crm",
        "ID PulsePyme",
        Ty::Id,
        24,
        "No lo rellenes: lo añade la exportación del CRM.",
        ["", ""],
        &["id pulsepyme", "id crm", "id del crm"],
    ),
];

pub fn fields(kind: Kind) -> &'static [Field] {
    match kind {
        Kind::Clients => &CLIENTS,
        Kind::Products => &PRODUCTS,
        Kind::Deals => &DEALS,
        Kind::Projects => &PROJECTS,
        Kind::Invoices => &INVOICES,
    }
}
pub fn field(kind: Kind, key: &str) -> Option<&'static Field> {
    fields(kind).iter().find(|f| f.key == key)
}
/// Campos imprescindibles que faltan por asociar. Algunos admiten alternativas.
pub fn missing(kind: Kind, mapped: &[&str]) -> Vec<&'static str> {
    let has = |k: &str| mapped.contains(&k);
    let mut out = vec![];
    match kind {
        Kind::Clients => {
            if !(has("nombre") || has("empresa") || has("persona")) {
                out.push("Nombre o Empresa")
            }
        }
        Kind::Products => {
            if !has("nombre") {
                out.push("Nombre")
            }
            if !has("precio") {
                out.push("Precio unitario")
            }
        }
        Kind::Deals => {
            if !(has("cliente") || has("cliente_nif") || has("cliente_email")) {
                out.push("Cliente")
            }
            if !has("nombre") {
                out.push("Oportunidad")
            }
        }
        Kind::Projects => {
            if !has("proyecto") {
                out.push("Proyecto")
            }
        }
        Kind::Invoices => {
            if !has("numero") {
                out.push("Número de factura")
            }
            if !(has("cliente") || has("cliente_nif")) {
                out.push("Cliente")
            }
            if !has("emision") {
                out.push("Fecha de emisión")
            }
            if !(has("total") || has("base")) {
                out.push("Total")
            }
        }
    }
    out
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Guess {
    pub key: Option<&'static str>,
    /// 0–100. A partir de 90 se da por buena; entre 60 y 89 requiere revisión.
    pub confidence: u8,
}
/// Distancia de edición en la que intercambiar dos letras vecinas cuenta como un solo cambio.
pub(super) fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i
    }
    for j in 0..=b.len() {
        d[0][j] = j
    }
    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1)
            }
        }
    }
    d[a.len()][b.len()]
}
const STOP: [&str; 12] = [
    "de", "del", "la", "el", "los", "las", "d", "of", "the", "en", "y", "i",
];
fn tokens(s: &str) -> Vec<&str> {
    s.split(' ')
        .filter(|t| !t.is_empty() && !STOP.contains(t))
        .collect()
}
/// Encabezado plegado, sin aclaraciones entre paréntesis ni marcas de obligatorio.
pub fn header_key(header: &str) -> String {
    let mut plain = String::new();
    let mut depth = 0;
    for c in header.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            '*' => {}
            c if depth == 0 => plain.push(c),
            _ => {}
        }
    }
    let key = fold(&plain);
    // «IVA (%)» debe seguir distinguiéndose de «IVA».
    if key.is_empty() || (header.contains('%') && !key.contains('%')) {
        let whole = fold(&header.replace(['(', ')', '[', ']', '*'], " "));
        if !whole.is_empty() {
            return whole;
        }
    }
    key
}
fn score(header: &str, field: &Field) -> u8 {
    let mut best = 0u8;
    if header == fold(field.label) {
        return 100;
    }
    let head = tokens(header);
    for raw in field.syn {
        let (syn, top) = match raw.strip_prefix('~') {
            Some(s) => (s, 85u8),
            None => (*raw, 100u8),
        };
        let s = if header == syn {
            top
        } else {
            let st = tokens(syn);
            if st.is_empty() || head.is_empty() {
                0
            } else if st == head {
                top.saturating_sub(8)
            } else if st.iter().all(|t| head.contains(t)) && st.iter().any(|t| t.len() >= 3) {
                // El encabezado añade palabras al sinónimo: «teléfono de contacto».
                let extra = (head.len() - st.len()) as u8;
                top.saturating_sub(22 + 5 * extra).max(60)
            } else if head.iter().all(|t| st.contains(t)) && head.iter().any(|t| t.len() >= 4) {
                // El encabezado abrevia el sinónimo: «postal» por «código postal».
                65
            } else {
                // La distancia de edición solo interesa entre textos de longitud parecida.
                let (a, b) = (header.chars().count(), syn.chars().count());
                let len = a.min(b);
                let d = if len >= 5 && a.abs_diff(b) <= 2 {
                    distance(header, syn)
                } else {
                    usize::MAX
                };
                // En «NIF del cliente», dos letras de una palabra corta no son una errata: «cod cliente» no es
                // «cif cliente».
                let words = || head.iter().zip(&st);
                let typo = || {
                    field.key != "cliente_nif"
                        || words().all(|(a, b)| a.len() > 4 || distance(a, b) < 2)
                };
                if (len >= 5 && d == 1) || (len >= 9 && d == 2 && typo()) {
                    70
                } else {
                    0
                }
            }
        };
        best = best.max(s)
    }
    best
}
/// Afinado con los valores de ejemplo: evita asociaciones que los datos contradicen.
fn evidence(field: &Field, samples: &[&str]) -> i16 {
    let filled: Vec<&&str> = samples.iter().filter(|s| !s.trim().is_empty()).collect();
    if filled.is_empty() {
        return 0;
    }
    let share = |test: &dyn Fn(&str) -> bool| {
        filled.iter().filter(|s| test(s)).count() * 100 / filled.len()
    };
    let mails = share(&|s| s.contains('@') && s.contains('.'));
    let numeric = share(&|s| {
        s.chars().any(|c| c.is_ascii_digit())
            && s.chars()
                .all(|c| c.is_ascii_digit() || " .,-+€%()/".contains(c))
    });
    match field.ty {
        Ty::Email if mails >= 60 => 10,
        Ty::Email => -40,
        _ if mails >= 60 => -40,
        Ty::Money | Ty::Percent | Ty::Hours if numeric >= 60 => 5,
        Ty::Money | Ty::Percent | Ty::Hours => -30,
        Ty::Text | Ty::Long | Ty::Tags | Ty::User if numeric >= 90 => -15,
        _ => 0,
    }
}
/// Propone un campo para cada columna a partir del encabezado y de valores de ejemplo.
pub fn guess(kind: Kind, headers: &[String], samples: &[Vec<String>]) -> Vec<Guess> {
    let list = fields(kind);
    // «Código cliente» es el de la ficha: no identifica la factura ni la oportunidad.
    let client = list.iter().find(|f| f.key == "cliente");
    let cites = |key: &str| client.is_some_and(|f| score(key, f) > 0);
    let mut candidates: Vec<(u8, usize, usize)> = vec![];
    let mut ties = vec![false; headers.len()];
    for (col, header) in headers.iter().enumerate() {
        let key = header_key(header);
        let values: Vec<&str> = samples
            .get(col)
            .map(|v| v.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let mut scored: Vec<(u8, usize)> = list
            .iter()
            .enumerate()
            .filter(|(_, field)| field.key != "id_externo" || !cites(&key))
            .filter_map(|(i, field)| {
                let base = score(&key, field);
                if base == 0 {
                    // Sin encabezado reconocible, solo el correo se deduce de los datos.
                    return (field.ty == Ty::Email && evidence(field, &values) > 0)
                        .then_some((62, i));
                }
                let adjusted = (i16::from(base) + evidence(field, &values)).clamp(0, 100) as u8;
                Some((adjusted, i))
            })
            .collect();
        scored.sort_by_key(|s| std::cmp::Reverse(s.0));
        if scored.len() > 1 && scored[0].0 == scored[1].0 {
            ties[col] = true
        }
        // «IVA» puede ser cuota o porcentaje: los valores lo aclaran.
        if kind == Kind::Invoices
            && scored
                .first()
                .is_some_and(|s| matches!(list[s.1].key, "iva" | "irpf"))
        {
            let pct = !values.is_empty()
                && values.iter().filter(|v| !v.is_empty()).all(|v| {
                    v.contains('%')
                        || matches!(v.trim(), "0" | "4" | "5" | "7" | "10" | "15" | "19" | "21")
                });
            if pct {
                let wanted = if list[scored[0].1].key == "iva" {
                    "iva_pct"
                } else {
                    "irpf_pct"
                };
                if let Some(i) = list.iter().position(|f| f.key == wanted) {
                    let top = scored[0].0.min(88);
                    scored.retain(|s| s.1 != i);
                    scored[0] = (top, i)
                }
            }
        }
        for (s, i) in scored {
            candidates.push((s, col, i))
        }
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut out = vec![Guess::default(); headers.len()];
    let mut taken = vec![false; list.len()];
    for (s, col, i) in candidates {
        if s < 60 || out[col].key.is_some() || taken[i] {
            continue;
        }
        taken[i] = true;
        out[col] = Guess {
            key: Some(list[i].key),
            // Un empate entre dos campos nunca se da por bueno sin revisión.
            confidence: if ties[col] { s.min(80) } else { s },
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn map(kind: Kind, headers: &[&str]) -> Vec<(Option<&'static str>, u8)> {
        let h: Vec<String> = headers.iter().map(|s| s.to_string()).collect();
        guess(kind, &h, &[])
            .into_iter()
            .map(|g| (g.key, g.confidence))
            .collect()
    }
    fn keys(kind: Kind, headers: &[&str]) -> Vec<&'static str> {
        map(kind, headers)
            .into_iter()
            .map(|g| g.0.unwrap_or("-"))
            .collect()
    }
    #[test]
    fn recognises_spanish_catalan_and_english_headers() {
        assert_eq!(
            keys(
                Kind::Clients,
                &[
                    "Nombre",
                    "E-mail",
                    "Teléfono",
                    "Empresa",
                    "CIF",
                    "C.P.",
                    "Población"
                ]
            ),
            [
                "nombre", "email", "telefono", "empresa", "nif", "cp", "ciudad"
            ]
        );
        assert_eq!(
            keys(
                Kind::Clients,
                &[
                    "Customer",
                    "Email Address",
                    "Mobile",
                    "Company",
                    "VAT",
                    "Zip Code",
                    "City",
                    "Country"
                ]
            ),
            [
                "nombre", "email", "telefono", "empresa", "nif", "cp", "ciudad", "pais"
            ]
        );
        assert_eq!(
            keys(
                Kind::Clients,
                &[
                    "Nom",
                    "Cognoms",
                    "Correu electrònic",
                    "Telèfon",
                    "Raó social",
                    "Adreça",
                    "Codi postal",
                    "Població"
                ]
            ),
            [
                "nombre",
                "apellidos",
                "email",
                "telefono",
                "empresa",
                "direccion",
                "cp",
                "ciudad"
            ]
        );
        assert_eq!(
            keys(
                Kind::Clients,
                &[
                    "  CORREO  ELECTRÓNICO ",
                    "TEL.",
                    "Razón Social",
                    "tax id",
                    "Name"
                ]
            ),
            ["email", "telefono", "empresa", "nif", "nombre"]
        );
        assert_eq!(
            keys(
                Kind::Products,
                &["SKU", "Producto", "Price", "% IVA", "Familia"]
            ),
            ["referencia", "nombre", "precio", "iva", "categoria"]
        );
        assert_eq!(
            keys(Kind::Products, &["Importe unitario", "Concepto"]),
            ["precio", "nombre"]
        );
    }
    #[test]
    fn template_labels_map_back_with_full_confidence() {
        for kind in Kind::ALL {
            let labels: Vec<&str> = fields(kind).iter().map(|f| f.label).collect();
            let got = map(kind, &labels);
            for (field, (key, confidence)) in fields(kind).iter().zip(got) {
                assert_eq!(key, Some(field.key), "{kind:?} {}", field.label);
                assert!(confidence >= 90, "{kind:?} {} {confidence}", field.label);
            }
        }
    }
    #[test]
    fn doubtful_headers_need_review_and_unknown_ones_stay_unmapped() {
        let got = map(
            Kind::Clients,
            &[
                "Teléfono de contacto",
                "Color favorito",
                "Emial",
                "Notas internas",
            ],
        );
        assert_eq!(got[0].0, Some("telefono"));
        assert!((60..90).contains(&got[0].1));
        assert_eq!(got[1], (None, 0));
        assert_eq!(got[2].0, Some("email"));
        assert!((60..90).contains(&got[2].1));
        assert_eq!(got[3].0, Some("observaciones"));
        assert!((60..90).contains(&got[3].1));
        // Dos columnas no pueden ocupar el mismo campo.
        let two = keys(Kind::Clients, &["Teléfono", "Móvil"]);
        assert_eq!(two, ["telefono", "telefono2"]);
        let both = keys(Kind::Clients, &["Nombre", "Cliente"]);
        assert_eq!(both, ["nombre", "empresa"]);
    }
    #[test]
    fn the_code_of_the_client_does_not_identify_the_record() {
        let codes = [
            "Código cliente",
            "Cód. cliente",
            "CÓDIGO DEL CLIENTE",
            "Codigo de cliente",
            "Identificador del cliente",
            "Código empresa",
            "Customer ID",
        ];
        for code in codes {
            for name in ["Oportunidad", "Número", "Proyecto"] {
                let kind = match name {
                    "Oportunidad" => Kind::Deals,
                    "Número" => Kind::Invoices,
                    _ => Kind::Projects,
                };
                let headers = [name, "Cliente", code].map(str::to_owned);
                let samples = vec![vec![], vec![], vec!["00012".into(), "00013".into()]];
                let got = guess(kind, &headers, &samples);
                assert_eq!(got[1].key, Some("cliente"));
                assert_eq!(got[2].key, None, "{kind:?} {code}");
            }
        }
        // El de la ficha sí identifica al cliente, y el propio, a la factura.
        assert_eq!(
            keys(Kind::Clients, &["Nombre", "Código cliente"]),
            ["nombre", "id_externo"]
        );
        for own in [
            "Código",
            "ID",
            "ID externo",
            "Identificador",
            "Código factura",
        ] {
            assert_eq!(
                keys(Kind::Invoices, &["Número", "Cliente", own]),
                ["numero", "cliente", "id_externo"]
            );
        }
    }
    #[test]
    fn the_code_of_the_client_identifies_its_card() {
        let codes = [
            "Código cliente",
            "Cód. cliente",
            "ID cliente",
            "Id. cliente",
            "ID del cliente",
            "Nº cliente",
            "Nro. cliente",
            "Num. cliente",
            "Cta. cliente",
        ];
        for code in codes {
            for values in [["C-0012", "C-0013"], ["0012", "0013"]] {
                for others in [&["Nombre", "Empresa"][..], &["Empresa"], &[]] {
                    let mut headers = vec![code.to_owned()];
                    headers.extend(others.iter().map(|h| h.to_string()));
                    let got = guess(Kind::Clients, &headers, &[values.map(str::to_owned).into()]);
                    assert_eq!(got[0].key, Some("id_externo"), "{code} {others:?}");
                }
            }
        }
        // Una errata de dos letras vale en los demás campos.
        for (kind, header, field) in [
            (Kind::Invoices, "Cód. externo", "id_externo"),
            (Kind::Invoices, "Ser factura", "serie"),
            (Kind::Deals, "Cod. externo", "id_externo"),
            (Kind::Projects, "Nº externo", "id_externo"),
            (Kind::Products, "Nº externo", "id_externo"),
            (Kind::Clients, "Cod. fiscal", "nif"),
            (Kind::Deals, "Tax number", "cliente_nif"),
        ] {
            assert_eq!(keys(kind, &["Número", header])[1], field, "{header}");
        }
    }
    #[test]
    fn sample_values_settle_ambiguous_columns() {
        let h = vec!["Contacto".to_string(), "Dato".to_string()];
        let samples = vec![
            vec!["Marta".to_string(), "Jordi".to_string()],
            vec!["marta@x.example".to_string(), "jordi@y.example".to_string()],
        ];
        let got = guess(Kind::Clients, &h, &samples);
        assert_eq!(got[1].key, Some("email"));
        assert!(got[1].confidence < 90);
        let h = vec![
            "Número".to_string(),
            "Cliente".to_string(),
            "Fecha".to_string(),
            "Base".to_string(),
            "IVA".to_string(),
            "Total".to_string(),
        ];
        let samples = vec![
            vec![],
            vec![],
            vec![],
            vec![],
            vec!["21".to_string(), "10".to_string()],
            vec![],
        ];
        let got = guess(Kind::Invoices, &h, &samples);
        assert_eq!(got[4].key, Some("iva_pct"));
        let samples = vec![
            vec![],
            vec![],
            vec![],
            vec![],
            vec!["210,00".to_string(), "52,50".to_string()],
            vec![],
        ];
        let got = guess(Kind::Invoices, &h, &samples);
        assert_eq!(got[4].key, Some("iva"));
        assert_eq!(got[0].key, Some("numero"));
        assert_eq!(got[2].key, Some("emision"));
    }
    #[test]
    fn required_fields_accept_alternatives() {
        assert!(missing(Kind::Clients, &["empresa", "email"]).is_empty());
        assert_eq!(missing(Kind::Clients, &["email"]), ["Nombre o Empresa"]);
        assert_eq!(missing(Kind::Products, &["nombre"]), ["Precio unitario"]);
        assert_eq!(
            missing(Kind::Invoices, &["numero", "cliente", "emision"]),
            ["Total"]
        );
    }
}
