//! Los seguimientos de una ficha: llamadas, reuniones y tareas, con su hora, su aviso y su estado.
use super::*;
use crate::states::states;
use chrono::{Duration, Local, NaiveTime, TimeZone, Timelike};
use perms::{A, M};
use sha2::{Digest, Sha256};

mod pages;
pub(crate) use pages::{actions, fields};

states! {
    /// Tipo de actividad.
    pub(crate) enum Kind {
        /// Creada sin elegir tipo: cuenta como seguimiento.
        Unset = "",
        FollowUp = "Seguimiento",
        Call = "Llamada",
        Meeting = "Reunión",
    }
}
states! {
    /// Cuándo se avisa de una actividad.
    pub(crate) enum Alert {
        /// A su hora o, si no la tiene, a las 09:00.
        Auto = "auto",
        Min15 = "15",
        Min30 = "30",
        Hour = "60",
        /// El día anterior a las 09:00.
        DayBefore = "anterior",
        Off = "ninguno",
    }
}
impl Alert {
    /// Minutos de antelación.
    fn minutes(self) -> i64 {
        self.text().parse().unwrap_or(0)
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Schedule {
    kind: Kind,
    time: String,
    minutes: u16,
    place: String,
    alert: Alert,
}
impl Default for Schedule {
    fn default() -> Self {
        Self {
            kind: Kind::Unset,
            time: String::new(),
            minutes: 0,
            place: String::new(),
            alert: Alert::Auto,
        }
    }
}
impl Schedule {
    pub(crate) fn parse(a: &Action, date: NaiveDate) -> Res<Self> {
        let kind = match Kind::parse(&a.tipo) {
            Some(Kind::Unset) => Kind::FollowUp,
            Some(kind) => kind,
            None => return Err("Tipo de actividad incorrecto".into()),
        };
        let minutes = if a.hora.is_empty() {
            if kind != Kind::FollowUp || !a.duracion.is_empty() {
                return Err(
                    "Indica la hora de la llamada o reunión. La duración requiere una hora.".into(),
                );
            }
            0
        } else {
            let time = NaiveTime::parse_from_str(&a.hora, "%H:%M")
                .map_err(|_| "Hora no válida: escríbela como 09:30")?;
            if a.hora != time.format("%H:%M").to_string() {
                return Err("Hora no válida: escríbela como 09:30".into());
            }
            if Local
                .from_local_datetime(&date.and_time(time))
                .single()
                .is_none()
            {
                return Err("Elige otra hora por el cambio horario".into());
            }
            if a.duracion.is_empty() {
                30
            } else {
                a.duracion
                    .parse::<u16>()
                    .ok()
                    .filter(|v| (1..=1440).contains(v))
                    .ok_or("Duración entre 1 y 1440 minutos")?
            }
        };
        if a.lugar.chars().count() > 200 || a.lugar.chars().any(char::is_control) {
            return Err("Revisa la ubicación".into());
        }
        let alert = match Alert::parse(&a.aviso) {
            None if a.aviso.is_empty() => Alert::Auto,
            Some(alert) if alert.minutes() == 0 || minutes > 0 => alert,
            _ => return Err("Los avisos por minutos necesitan una hora".into()),
        };
        Ok(Self {
            kind,
            time: a.hora.clone(),
            minutes,
            place: a.lugar.trim().into(),
            alert,
        })
    }
    fn kind(&self) -> Kind {
        match self.kind {
            Kind::Unset => Kind::FollowUp,
            kind => kind,
        }
    }
    fn alert_label(&self) -> &'static str {
        match self.alert {
            Alert::Off => "Sin aviso",
            Alert::DayBefore => "Día anterior a las 09:00",
            Alert::Min15 => "15 min antes",
            Alert::Min30 => "30 min antes",
            Alert::Hour => "1 h antes",
            Alert::Auto | Alert::Other(_) if self.time.is_empty() => "Ese día a las 09:00",
            Alert::Auto | Alert::Other(_) => "Al inicio",
        }
    }
}
pub(crate) struct Slot<'a> {
    pub kind: Kind,
    pub time: Option<NaiveTime>,
    pub minutes: u16,
    pub place: &'a str,
}
impl Task {
    pub(crate) fn pending(&self) -> bool {
        !self.done && !self.cancelled
    }
    /// Qué es y cuándo toca, para un calendario.
    pub(crate) fn slot(&self) -> Slot<'_> {
        let s = &self.schedule;
        Slot {
            kind: s.kind(),
            time: NaiveTime::parse_from_str(&s.time, "%H:%M").ok(),
            minutes: s.minutes,
            place: &s.place,
        }
    }
    /// Lo que habría que mandar para dejarla como está: quien llama cambia solo lo suyo.
    pub(crate) fn again(&self) -> Action {
        let s = &self.schedule;
        Action {
            reference: self.uid.clone(),
            date: self.date.clone(),
            tipo: s.kind().to_string(),
            hora: s.time.clone(),
            duracion: if s.minutes == 0 {
                String::new()
            } else {
                s.minutes.to_string()
            },
            lugar: s.place.clone(),
            aviso: s.alert.to_string(),
            ..Default::default()
        }
    }
    pub(crate) fn when(&self) -> String {
        let s = &self.schedule;
        let mut v = vec![s.kind().to_string(), ui::date(&self.date)];
        if s.minutes > 0 {
            v.push(format!("{} · {} min", s.time, s.minutes))
        }
        if !s.place.is_empty() {
            v.push(s.place.clone())
        }
        v.join(" · ")
    }
    pub(crate) fn reminder(&self) -> Option<chrono::DateTime<Local>> {
        let s = &self.schedule;
        if !self.pending() || s.alert == Alert::Off {
            return None;
        }
        let date = self.date.parse::<NaiveDate>().ok()?;
        let local = if s.alert == Alert::DayBefore {
            date.pred_opt()?.and_hms_opt(9, 0, 0)?
        } else if s.time.is_empty() {
            date.and_hms_opt(9, 0, 0)?
        } else {
            date.and_time(NaiveTime::parse_from_str(&s.time, "%H:%M").ok()?)
        };
        Local
            .from_local_datetime(&local)
            .single()?
            .checked_sub_signed(Duration::minutes(s.alert.minutes()))
    }
    /// Cuándo se avisa en el móvil. Nada, si ya no está pendiente o se pidió sin aviso.
    pub(crate) fn bell(&self) -> Option<Bell> {
        Some(Bell {
            from: self.reminder()?.timestamp(),
            day: self.date.parse().ok()?,
            key: Sha256::digest(self.push_key()).into(),
        })
    }
    /// Reprogramarla o cambiarle el aviso es otro aviso.
    fn push_key(&self) -> String {
        format!(
            "{}-{}-{}-{}",
            self.uid, self.date, self.schedule.time, self.schedule.alert
        )
    }
    pub(crate) fn details(&self) -> serde_json::Value {
        let s = &self.schedule;
        serde_json::json!({"revision":self.revision,"tipo":s.kind(),"hora":(!s.time.is_empty()).then_some(&s.time),"duracion_minutos":(s.minutes>0).then_some(s.minutes),"ubicacion":s.place,"zona_horaria":dates::zone(),"aviso":s.alert_label(),"aviso_programado":self.reminder().map(|d|d.to_rfc3339()),"cancelado":self.cancelled,"completado":self.done,"estado":if self.cancelled{"Cancelado"}else if self.done{"Completado"}else{"Pendiente"}})
    }
    pub(crate) fn order(&self) -> (&str, &str) {
        (&self.date, &self.schedule.time)
    }
}
/// Una cita de todo el día no puede ser una llamada ni avisar unos minutos antes: pasa a ser un seguimiento
/// que avisa por la mañana.
pub(crate) fn fit(a: &mut Action) {
    if a.hora.is_empty() {
        a.duracion.clear();
        a.tipo = Kind::FollowUp.to_string();
        if Alert::parse(&a.aviso).is_some_and(|alert| alert.minutes() > 0) {
            a.aviso.clear()
        }
    }
}
/// El aviso de un seguimiento pendiente en el móvil, preparado para mirarlo a menudo.
pub(crate) struct Bell {
    from: i64,
    day: NaiveDate,
    key: sha2::digest::Output<Sha256>,
}
impl Bell {
    /// Lo que hay que avisar ahora, si hay algo: a su hora y hasta que acaba el día, el seguimiento; desde
    /// las nueve de la mañana siguiente y durante una semana, que se ha pasado sin hacerlo.
    pub(crate) fn due(&self, now: chrono::DateTime<Local>) -> Option<String> {
        let late = (now.date_naive() - self.day).num_days();
        match late {
            ..=0 => (now.timestamp() >= self.from).then(|| format!("{:x}", self.key)),
            1 if now.hour() < 9 => None,
            1..=7 => Some(format!("vencido-{:x}", self.key)),
            _ => None,
        }
    }
}
/// Seguimientos pendientes ordenados por fecha, sin fichas archivadas.
pub(crate) fn open_tasks(cs: &[Contact]) -> Vec<(&Contact, usize, &Task)> {
    let mut tasks: Vec<_> = cs
        .iter()
        .filter(|c| c.stage != Stage::Archived && team::on(M::Seguimientos, A::Ver, c))
        .flat_map(|c| {
            c.tasks
                .iter()
                .enumerate()
                .filter(|(_, t)| t.pending())
                .map(move |(i, t)| (c, i, t))
        })
        .collect();
    tasks.sort_by(|a, b| a.2.order().cmp(&b.2.order()));
    tasks
}
#[cfg(test)]
mod tests {
    use super::*;
    use team::{Principal, USER};

    fn como<T>(login: &str, rol: &str, f: impl FnOnce() -> T) -> T {
        USER.sync_scope(Principal::role(login, rol), f)
    }
    fn seguimiento(date: &str, text: &str, done: bool) -> Task {
        serde_json::from_value(
            serde_json::json!({"uid": text, "date": date, "text": text, "done": done}),
        )
        .unwrap()
    }
    #[test]
    fn los_seguimientos_respetan_el_alcance_y_el_orden() {
        let ficha = |id, stage: &str, assigned: &str, tasks| Contact {
            id,
            stage: Stage::stored(stage),
            assigned: assigned.into(),
            tasks,
            ..Default::default()
        };
        let fichas = [
            ficha(
                1,
                "Lead",
                "carlos",
                vec![
                    seguimiento("2030-01-03", "b", false),
                    seguimiento("2030-01-01", "hecha", true),
                    seguimiento("2030-01-02", "a", false),
                ],
            ),
            ficha(
                2,
                "Cliente",
                "laura",
                vec![seguimiento("2030-01-01", "ajena", false)],
            ),
            ficha(
                3,
                "Archivado",
                "carlos",
                vec![seguimiento("2030-01-01", "archivada", false)],
            ),
        ];
        let textos = || -> Vec<_> {
            open_tasks(&fichas)
                .iter()
                .map(|(c, i, t)| (c.id, *i, t.text.as_str()))
                .collect()
        };
        como("ana", perms::OWNER, || {
            assert_eq!(textos(), [(2, 0, "ajena"), (1, 2, "a"), (1, 0, "b")]);
        });
        como("carlos", perms::SALES, || {
            assert_eq!(textos(), [(1, 2, "a"), (1, 0, "b")]);
        });
    }
}
