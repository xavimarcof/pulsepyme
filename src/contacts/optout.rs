//! A quién no hay que escribir: quien ha pedido la baja y quien ha contestado que no le interesa.
//!
//! Se apunta por correo y no en la ficha: vale también si la ficha se crea después o se hace otra.
use super::*;
use crate::states::{choices, states};
use std::collections::BTreeMap;

choices! {
    /// Lo que quiere quien escribe, según quien ha leído su correo.
    pub(crate) enum Intent {
        Interested = "interesado",
        Declined = "negativo",
        OptOut = "baja",
    }
}
states! {
    enum Reason {
        Declined = "No interesado",
        /// Ha pedido no recibir más correos. No se cambia nunca.
        OptOut = "Baja",
    }
}
#[derive(Serialize, Deserialize)]
struct Entry {
    /// Cuándo lo escribió, en segundos desde 1970.
    date: i64,
    reason: Reason,
}
#[derive(Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct OptOuts(BTreeMap<String, Entry>);
impl OptOuts {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub fn has(&self, email: &str) -> bool {
        self.0.contains_key(email)
    }
    /// Olvida a quien se borra, salvo que pidiera la baja: para respetarla hay que recordarla.
    pub(crate) fn forget(&mut self, email: &str) {
        if self
            .0
            .get(email)
            .is_some_and(|k| k.reason != Reason::OptOut)
        {
            self.0.remove(email);
        }
    }
    /// Apunta lo último que ha contestado. Dice si cambia algo.
    fn note(&mut self, email: &str, date: i64, intent: Intent) -> bool {
        let known = self.0.get(email);
        if known.is_some_and(|k| k.reason == Reason::OptOut) {
            return false;
        }
        // Los correos no siempre se leen por orden: el más reciente manda, salvo que pida la baja.
        let late = known.is_some_and(|k| k.date > date);
        let reason = match intent {
            Intent::OptOut => Reason::OptOut,
            Intent::Declined if !late => Reason::Declined,
            Intent::Interested if !late => return self.0.remove(email).is_some(),
            _ => return false,
        };
        self.0.insert(email.into(), Entry { date, reason });
        true
    }
}
/// Apunta lo que ha contestado un correo, en la misma escritura en que se guarda su revisión.
pub(crate) fn record(
    db: &Database,
    tx: &redb::WriteTransaction,
    email: &str,
    date: i64,
    intent: Intent,
) -> Res<()> {
    let mut s = dashboard::read(db)?;
    if s.optouts.note(email, date, intent) {
        dashboard::put(tx, &s)?
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn la_baja_es_para_siempre_y_un_no_dura_hasta_que_cambia_de_idea() {
        let mut list = OptOuts::default();
        let who = "ana@taller.example";
        assert!(!list.note(who, 10, Intent::Interested) && !list.has(who));
        assert!(list.note(who, 10, Intent::Declined) && list.has(who));
        // Un correo anterior que se lee después no cuenta.
        assert!(!list.note(who, 5, Intent::Interested) && list.has(who));
        assert!(list.note(who, 20, Intent::Interested) && !list.has(who));
        assert!(list.note(who, 30, Intent::Declined));
        // La baja vale aunque sea más antigua, y ya no se quita.
        assert!(list.note(who, 15, Intent::OptOut));
        for intent in [Intent::Interested, Intent::Declined, Intent::Unknown] {
            assert!(!list.note(who, 99, intent) && list.has(who));
        }
        // Al borrar el contacto, la baja se recuerda; un «no me interesa», no.
        list.forget(who);
        assert!(list.has(who));
        assert!(list.note("luis@taller.example", 1, Intent::Declined));
        list.forget("luis@taller.example");
        assert!(!list.has("luis@taller.example"));
        assert!(!list.note("otro@taller.example", 1, Intent::Unknown));
        assert!(!list.has("otro@taller.example"));
    }
}
