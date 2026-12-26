//! Clasificación del correo entrante: reglas locales de la empresa y sugerencias por
//! palabras clave. Una sugerencia nunca crea nada en el CRM; solo propone una categoría
//! que una persona confirma o corrige. La IA es opcional y va aparte (`ai`).
use super::store::{Account, Body, Cat, Msg, fold};
use super::*;
use crate::states::{choices, states};

mod ai;
mod pages;
use ai::{AiOp, Ask, NoProposal, TONES, propose};
pub use ai::{ai_block, ai_current, ai_open, ai_stopped};
pub use pages::{ai_panel, assist, page, save};

states! {
    /// Qué mira una regla.
    pub enum Field {
        Sender = "remitente",
        Domain = "dominio",
        Recipient = "destinatario",
        Subject = "asunto",
        /// El asunto o el texto.
        Text = "texto",
    }
}
impl Field {
    fn label(self) -> &'static str {
        match self {
            Field::Sender => "El remitente contiene",
            Field::Domain => "El dominio del remitente es",
            Field::Recipient => "El destinatario contiene",
            Field::Subject => "El asunto contiene",
            Field::Text | Field::Other(_) => "El asunto o el texto contienen",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
pub struct Rule {
    pub id: u64,
    pub name: String,
    pub on: bool,
    /// Cuenta a la que se aplica; 0 = todas.
    pub account: u64,
    pub field: Field,
    pub value: String,
    /// Categoría que asigna, si asigna alguna.
    pub cat: Cat,
    /// Etiqueta que añade, o vacía.
    pub label: String,
    /// Regla autorizada: la categoría queda confirmada sin revisión.
    pub sure: bool,
    pub by: String,
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Set {
    pub rules: Vec<Rule>,
    /// Sugerencias automáticas por palabras clave.
    pub auto: bool,
    pub next: u64,
}
impl Default for Set {
    fn default() -> Self {
        Set {
            rules: vec![],
            auto: true,
            next: 1,
        }
    }
}
pub struct Hit {
    pub cat: Cat,
    pub sure: bool,
    pub labels: Vec<String>,
}
/// Remitentes que nunca son una persona esperando respuesta.
pub(super) fn robot(address: &str) -> bool {
    let local = address.split('@').next().unwrap_or_default();
    [
        "no-reply",
        "noreply",
        "no_reply",
        "donotreply",
        "do-not-reply",
        "notificaciones",
        "notifications",
        "notification",
        "mailer-daemon",
        "postmaster",
        "alerts",
        "alertas",
        "avisos",
        "bounce",
        "bounces",
    ]
    .iter()
    .any(|k| {
        local == *k || local.starts_with(&format!("{k}+")) || local.starts_with(&format!("{k}-"))
    })
}
fn bulk(m: &Msg, text: &str, html: &str) -> Option<Cat> {
    let local = m.from.a.split('@').next().unwrap_or_default();
    let list = [
        "newsletter",
        "boletin",
        "news",
        "novedades",
        "marketing",
        "promo",
        "promociones",
        "ofertas",
        "comunicacion",
    ]
    .iter()
    .any(|k| local.contains(k));
    let h = if html.len() > 200_000 {
        // Las marcas de baja van al final: basta mirar la cola.
        let mut at = html.len() - 60_000;
        while !html.is_char_boundary(at) {
            at += 1;
        }
        fold(&html[at..])
    } else {
        fold(html)
    };
    let marks = [
        "darse de baja",
        "darte de baja",
        "cancelar la suscripcion",
        "cancelar suscripcion",
        "unsubscribe",
        "dejar de recibir",
        "ver en el navegador",
        "ver este correo en",
        "gestionar preferencias",
        "preferencias de correo",
    ]
    .iter()
    .filter(|k| h.contains(**k) || text.contains(**k))
    .count();
    if !(list && marks > 0 || marks >= 2 || (marks > 0 && robot(&m.from.a))) {
        return None;
    }
    let s = fold(&m.subject);
    let promo = [
        "% ",
        "dto",
        "descuento",
        "oferta",
        "rebajas",
        "black friday",
        "cupon",
        "promocion",
        "solo hoy",
        "ultimas horas",
        "gratis",
    ]
    .iter()
    .any(|k| s.contains(k));
    Some(if promo { Cat::Promo } else { Cat::Newsletter })
}
const KEYS: [(Cat, &[&str]); 9] = [
    (
        Cat::Accepted,
        &[
            "aceptamos el presupuesto",
            "acepto el presupuesto",
            "presupuesto aceptado",
            "aceptamos la propuesta",
            "acepto la propuesta",
            "adelante con el presupuesto",
            "damos el visto bueno",
            "nos quedamos con la propuesta",
            "podeis empezar",
        ],
    ),
    (
        Cat::Rejected,
        &[
            "rechazamos el presupuesto",
            "no vamos a aceptar",
            "hemos decidido no seguir",
            "descartamos la propuesta",
            "descartamos el presupuesto",
            "no seguiremos adelante",
            "nos hemos decidido por otra",
            "presupuesto rechazado",
        ],
    ),
    (
        Cat::Quote,
        &[
            "solicitud de presupuesto",
            "solicitar presupuesto",
            "solicito presupuesto",
            "pedir presupuesto",
            "pediros presupuesto",
            "un presupuesto para",
            "enviarme un presupuesto",
            "enviarnos un presupuesto",
            "pasarme presupuesto",
            "pasarnos presupuesto",
            "cuanto costaria",
            "cuanto cuesta",
            "que precio tendria",
            "necesitamos presupuesto",
            "necesito presupuesto",
        ],
    ),
    (
        Cat::Invoice,
        &[
            "adjunto factura",
            "adjuntamos factura",
            "adjunta la factura",
            "le remitimos la factura",
            "factura n",
            "su factura",
            "tu factura",
            "factura correspondiente",
            "factura disponible",
        ],
    ),
    (
        Cat::Payment,
        &[
            "transferencia realizada",
            "hemos realizado la transferencia",
            "hemos hecho la transferencia",
            "justificante de pago",
            "justificante de la transferencia",
            "pago realizado",
            "hemos abonado",
            "recibo de pago",
            "comprobante de pago",
        ],
    ),
    (
        Cat::Issue,
        &[
            "no funciona",
            "no carga",
            "ha dejado de funcionar",
            "da error",
            "nos da un error",
            "incidencia",
            "esta caida",
            "se ha caido",
            "no podemos acceder",
        ],
    ),
    (
        Cat::Meeting,
        &[
            "convocatoria de reunion",
            "invitacion:",
            "videollamada",
            "nos reunimos",
            "agendar una reunion",
            "concertar una reunion",
            "quedamos el",
            "te va bien el",
            "os va bien el",
        ],
    ),
    (
        Cat::Urgent,
        &[
            "urgente",
            "lo antes posible",
            "cuanto antes",
            "con urgencia",
            "inmediatamente",
        ],
    ),
    (
        Cat::Lead,
        &[
            "me gustaria recibir informacion",
            "quisiera informacion",
            "estoy interesad",
            "estamos interesad",
            "he visto vuestra web",
            "he visto su web",
            "me han recomendado",
            "nos han recomendado",
        ],
    ),
];
impl Set {
    pub fn load() -> Set {
        store()
            .meta("reglas")
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }
    fn save(&self) -> Res<()> {
        store().set_meta("reglas", &serde_json::to_string(self).map_err(err)?)
    }
    pub fn classify(&self, account: &Account, m: &Msg, b: &Body) -> Option<Hit> {
        let subject = fold(&m.subject);
        let text = fold(&b.text.chars().take(6000).collect::<String>());
        let text = if text.trim().is_empty() {
            fold(&m.snippet)
        } else {
            text
        };
        let mut labels = vec![];
        for r in self.rules.iter().filter(|r| r.on) {
            if r.account != 0 && r.account != account.id {
                continue;
            }
            let v = fold(r.value.trim());
            if v.is_empty() {
                continue;
            }
            let hit = match r.field {
                Field::Sender => fold(&format!("{} {}", m.from.n, m.from.a)).contains(&v),
                Field::Domain => m.from.a.rsplit('@').next() == Some(v.trim_start_matches('@')),
                Field::Recipient => m.to.iter().chain(&m.cc).any(|a| a.a.contains(&v)),
                Field::Subject => subject.contains(&v),
                Field::Text | Field::Other(_) => subject.contains(&v) || text.contains(&v),
            };
            if !hit {
                continue;
            }
            if !r.label.is_empty() && !labels.contains(&r.label) {
                labels.push(r.label.clone())
            }
            if !r.cat.unset() {
                return Some(Hit {
                    cat: r.cat,
                    sure: r.sure,
                    labels,
                });
            }
        }
        let suggest = |cat: Cat| {
            Some(Hit {
                cat,
                sure: false,
                labels: labels.clone(),
            })
        };
        if !self.auto {
            return if labels.is_empty() {
                None
            } else {
                suggest(Cat::Unset)
            };
        }
        if m.folder == store::SPAM {
            return suggest(Cat::Spam);
        }
        // Lo masivo y lo automático se descarta antes de buscar intención comercial.
        if let Some(kind) = bulk(m, &text, &b.html) {
            return suggest(kind);
        }
        if robot(&m.from.a) {
            return suggest(Cat::Notice);
        }
        let hay = format!("{subject}\n{text}");
        for (cat, keys) in KEYS {
            if keys.iter().any(|k| hay.contains(k)) {
                return suggest(cat);
            }
        }
        if labels.is_empty() {
            None
        } else {
            suggest(Cat::Unset)
        }
    }
}

choices! {
    /// Cambios en las reglas de la empresa.
    pub enum RuleOp {
        Create = "crear",
        Pause = "pausar",
        Resume = "activar",
        Delete = "borrar",
        /// Sugerencias automáticas por palabras clave.
        AutoOn = "auto_si",
        AutoOff = "auto_no",
    }
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Form1 {
    op: RuleOp,
    id: u64,
    name: String,
    account: u64,
    field: String,
    value: String,
    cat: String,
    label: String,
    sure: String,
}
/// Cambia las reglas de la empresa. Quien llama ya ha comprobado el permiso.
fn change(db: &Database, f: &Form1) -> Result<(), Refusal> {
    let mut set = Set::load();
    let mut note = String::new();
    match f.op {
        RuleOp::Create => {
            let name: String = f.name.trim().chars().take(80).collect();
            let value: String = f.value.trim().chars().take(120).collect();
            let field = Field::parse(&f.field).ok_or(Refusal::Invalid)?;
            let cat = Cat::parse(&f.cat).ok_or(Refusal::Invalid)?;
            if name.is_empty()
                || value.is_empty()
                || (cat.unset() && f.label.trim().is_empty())
                || set.rules.len() >= 200
            {
                return Err(Refusal::Invalid);
            }
            let id = set.next.max(1);
            set.next = id + 1;
            note = format!("Regla «{name}» creada");
            set.rules.push(Rule {
                id,
                name,
                on: true,
                account: f.account,
                field,
                value,
                cat,
                label: f.label.trim().chars().take(30).collect(),
                sure: f.sure == "1",
                by: team::login(),
            });
        }
        RuleOp::Pause | RuleOp::Resume => {
            if let Some(r) = set.rules.iter_mut().find(|r| r.id == f.id) {
                r.on = f.op == RuleOp::Resume;
                note = format!(
                    "Regla «{}» {}",
                    r.name,
                    if r.on { "activada" } else { "en pausa" }
                );
            }
        }
        RuleOp::Delete => {
            if let Some(i) = set.rules.iter().position(|r| r.id == f.id) {
                note = format!("Regla «{}» eliminada", set.rules.remove(i).name);
            }
        }
        RuleOp::AutoOn | RuleOp::AutoOff => {
            set.auto = f.op == RuleOp::AutoOn;
            note = format!(
                "Sugerencias automáticas {}",
                if set.auto {
                    "activadas"
                } else {
                    "desactivadas"
                }
            );
        }
        RuleOp::Unknown => return Err(Refusal::Invalid),
    }
    set.save().map_err(|_| Refusal::Broken)?;
    if !note.is_empty() {
        org::record(
            db,
            &team::login(),
            org::Origin::Interface,
            org::Draft::new(org::Action::MailRules, note),
        );
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boletin_largo_con_acentos_no_rompe() {
        // Más de 200.000 bytes de letras de dos bytes: con uno de los dos finales el corte
        // de la cola cae en mitad de una letra.
        for end in ["", "."] {
            let html = format!(
                "{}<a href='#'>Darse de baja</a> · Ver en el navegador{end}",
                "ñ".repeat(120_000)
            );
            assert!(end.is_empty() == html.is_char_boundary(html.len() - 60_000));
            let m = Msg {
                from: store::Addr {
                    n: String::new(),
                    a: "boletin@tienda.example".into(),
                },
                ..Default::default()
            };
            assert_eq!(bulk(&m, "", &html), Some(Cat::Newsletter));
        }
    }
}
