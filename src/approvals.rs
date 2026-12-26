//! Las propuestas que deja la IA al leer un correo comercial: datos, seguimiento y respuesta. Nada se
//! aplica sin que una persona lo confirme.
use super::*;
use crate::states::states;
use serde_json::Value;

mod pages;
pub use pages::{cards, center};

states! {
    /// Prisa que corre una propuesta, según quien leyó el correo.
    enum Priority {
        High = "Alta",
        Medium = "Media",
        Low = "Baja",
    }
}
impl Priority {
    /// Puesto en la lista de propuestas por revisar.
    fn rank(self) -> u8 {
        match self {
            Priority::High => 0,
            Priority::Medium | Priority::Other(_) => 1,
            Priority::Low => 2,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Proposal {
    /// El mensaje del que sale.
    number: u64,
    email: String,
    received: String,
    summary: String,
    priority: Priority,
    missing: String,
    name: String,
    company: String,
    phone: String,
    task: String,
    subject: String,
    reply: String,
}
impl Proposal {
    fn visible(&self, c: &Contact) -> bool {
        c.stage != Stage::Archived && !c.email.is_empty() && c.email == self.email
    }
    fn has_data(&self) -> bool {
        !self.name.is_empty() || !self.phone.is_empty() || !self.company.is_empty()
    }
    fn pending(&self) -> bool {
        !self.reply.is_empty() || !self.task.is_empty() || self.has_data()
    }
    /// Fecha que se propone para el seguimiento: hoy si corre prisa, mañana si no, y nunca en fin
    /// de semana.
    fn due(&self) -> NaiveDate {
        let mut due = chrono::Local::now().date_naive();
        if self.priority != Priority::High {
            due += chrono::Duration::days(1)
        }
        use chrono::Datelike;
        while due.weekday().number_from_monday() > 5 {
            due += chrono::Duration::days(1)
        }
        due
    }
}
/// Añade a la ficha lo que propone la IA (`fields`) al leer el mensaje `number`. De su texto (`source`) solo se
/// copian los datos que están escritos en él tal cual.
pub fn prepare(
    c: &mut Contact,
    number: u64,
    received: String,
    summary: &str,
    fields: &Value,
    source: &str,
) {
    let field = |k: &str, n: usize| -> String {
        fields[k]
            .as_str()
            .unwrap_or_default()
            .trim()
            .chars()
            .filter(|ch| !ch.is_control() || *ch == '\n')
            .take(n)
            .collect()
    };
    let literal = |k, n| {
        let v = field(k, n);
        if source.contains(&v) && !v.contains('\n') {
            v
        } else {
            String::new()
        }
    };
    let priority = match fields["prioridad"].as_str() {
        Some("alta") => Priority::High,
        Some("baja") => Priority::Low,
        _ => Priority::Medium,
    };
    let mut task = field("seguimiento", 220);
    if task.is_empty() {
        task = "Revisar la consulta y valorar la respuesta".into()
    }
    let mut subject = field("asunto", 75).replace('\n', " ");
    if subject.is_empty() {
        subject = "Tu consulta".into()
    }
    let p = Proposal {
        number,
        email: c.email.clone(),
        received,
        summary: summary.into(),
        priority,
        missing: field("faltan", 350),
        name: if c.name == c.email.chars().take(120).collect::<String>() {
            literal("nombre", 100)
        } else {
            String::new()
        },
        company: if c.company.is_empty() {
            literal("empresa", 100)
        } else {
            String::new()
        },
        phone: if c.phone.is_empty() {
            literal("telefono", 30)
        } else {
            String::new()
        },
        task,
        subject,
        reply: field("respuesta", 2500),
    };
    c.proposals.retain(|x| x.number != number);
    c.proposals.push(p);
}
/// ¿Puede la persona resolver las propuestas de esta ficha? Aceptarlas la cambia: el permiso, que no tiene
/// alcance, llega hasta donde llega a editar fichas.
pub fn may(c: &Contact) -> bool {
    team::can(perms::M::Revision, perms::A::Aprobar) && team::touches(c)
}
pub fn change(c: &mut Contact, a: &Action) -> Res<String> {
    if team::agent() || team::actor().is_empty() {
        return Err("Solo usuarios de la web".into());
    }
    let i = c
        .proposals
        .iter()
        .position(|p| p.number == a.index as u64 && p.visible(c))
        .ok_or("La propuesta ya no está disponible")?;
    let p = &mut c.proposals[i];
    let event = match a.op {
        Op::AiDiscard => {
            c.proposals.remove(i);
            return Ok("Propuesta de la IA descartada".into());
        }
        Op::AiData if p.has_data() => {
            let temp = c.email.chars().take(120).collect::<String>();
            for (suggested, target, value, max, placeholder) in [
                (&mut p.name, &mut c.name, &a.name, 160, temp.as_str()),
                (&mut p.company, &mut c.company, &a.company, 160, ""),
                (&mut p.phone, &mut c.phone, &a.phone, 60, ""),
            ] {
                if suggested.is_empty() {
                    continue;
                }
                let value = value.trim();
                if value.len() > max || value.chars().any(char::is_control) {
                    return Err("Revisa los datos propuestos".into());
                }
                if !value.is_empty() {
                    if target.as_str() != placeholder {
                        return Err("Los datos han cambiado. Vacía el campo para conservar el valor actual.".into());
                    }
                    *target = value.into()
                }
                suggested.clear();
            }
            "Datos de contacto confirmados de la propuesta de la IA".into()
        }
        Op::AiTask if !p.task.is_empty() && !a.text.trim().is_empty() => {
            let date = NaiveDate::parse_from_str(&a.date, "%Y-%m-%d")
                .map_err(|_| "Fecha inválida")?
                .to_string();
            let text = a.text.trim().to_owned();
            if c.tasks
                .iter()
                .any(|t| t.pending() && t.text == text && t.date == date)
            {
                return Err("Ya hay un seguimiento idéntico para esa fecha".into());
            }
            c.tasks.push(Task {
                uid: Task::new_uid()?,
                revision: 0,
                cancelled: false,
                schedule: activities::Schedule::default(),
                date: date.clone(),
                text: text.clone(),
                done: false,
                quote: None,
            });
            p.task.clear();
            format!("Seguimiento confirmado · {date} · {text}")
        }
        _ => return Err("Propuesta ya tramitada".into()),
    };
    c.proposals.retain(Proposal::pending);
    Ok(event)
}
/// El asunto y el texto que propone contestar, si la persona puede darles salida y siguen pendientes.
pub fn letter(c: &Contact, number: u64) -> Option<(String, String)> {
    let mut all = c.proposals.iter().filter(|p| may(c) && p.visible(c));
    let p = all.find(|p| p.number == number && !p.reply.is_empty())?;
    Some((p.subject.clone(), p.reply.clone()))
}
/// Da por contestada la propuesta. Falso si ya no está pendiente.
pub fn claim_reply(c: &mut Contact, number: u64) -> bool {
    let Some(i) = c
        .proposals
        .iter()
        .position(|p| p.number == number && p.visible(c) && !p.reply.is_empty())
    else {
        return false;
    };
    c.proposals[i].reply.clear();
    c.proposals.retain(Proposal::pending);
    true
}
pub fn count(c: &Contact) -> usize {
    c.proposals.iter().filter(|p| p.visible(c)).count()
}
