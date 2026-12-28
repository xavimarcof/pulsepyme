//! El tablón: cómo está cada pieza y cuándo se hizo por última vez cada trabajo. Lo escribe el arranque y lo
//! leen el CRM (Ajustes → Centro de control) y la orden `pulsepyme estado`.
use super::settings::Settings;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, path::PathBuf, sync::Mutex};

#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Debug)]
pub(crate) struct Row {
    pub name: String,
    /// ¿Va bien?
    pub fine: bool,
    /// Qué le pasa o qué ha hecho, en una frase.
    #[serde(default)]
    pub note: String,
    /// Los trabajos: cuándo se hizo por última vez y cuándo toca.
    #[serde(default)]
    pub last: i64,
    #[serde(default)]
    pub next: i64,
    /// No le pasa nada: le falta algo que solo hace falta para conectar buzones.
    #[serde(default)]
    pub lacks: bool,
}
/// La fila que solo está cuando el núcleo no deja aislar los archivos. No es una avería: es algo que saber.
pub(crate) const OPEN: &str = "nucleo";
#[derive(Default, Serialize, Deserialize)]
struct Sheet {
    at: i64,
    rows: BTreeMap<String, Row>,
}
pub(super) struct Board {
    path: PathBuf,
    rows: Mutex<BTreeMap<String, Row>>,
}
impl Board {
    pub fn new(s: &Settings) -> Self {
        Self {
            path: s.run.join("estado.json"),
            rows: Mutex::default(),
        }
    }
    pub fn set(&self, key: &str, row: Row) {
        if let Ok(mut rows) = self.rows.lock() {
            if rows.get(key) == Some(&row) {
                return;
            }
            rows.insert(key.into(), row);
        }
        self.write()
    }
    /// También sirve de latido: si deja de cambiar, el CRM avisa de que no sabe cómo va lo demás.
    pub fn write(&self) {
        let Ok(rows) = self.rows.lock() else { return };
        let sheet = Sheet {
            at: Utc::now().timestamp(),
            rows: rows.clone(),
        };
        if let Ok(raw) = serde_json::to_vec(&sheet) {
            let _ = super::write_private(&self.path, &raw);
        }
    }
}
/// ¿Falta en el equipo lo que necesita el correo?
pub(crate) fn lacking() -> bool {
    board().is_some_and(|rows| rows.values().any(|r| r.lacks))
}
/// Lo que dice el tablón, si es reciente.
pub(crate) fn board() -> Option<BTreeMap<String, Row>> {
    let path = PathBuf::from(std::env::var_os("CRM_RUN")?).join("estado.json");
    let sheet: Sheet = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (Utc::now().timestamp() - sheet.at < 360).then_some(sheet.rows)
}
