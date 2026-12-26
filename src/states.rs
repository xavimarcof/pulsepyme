//! Estados y operaciones: conjuntos cerrados de valores que se guardan y viajan como texto.
//!
//! Un estado escrito a mano («Aceptdo») compila y falla callado; un valor de estos tipos, no: el
//! compilador comprueba el nombre y avisa si un `match` se deja alguno. En la base de datos, en
//! las copias y en los formularios es siempre el mismo texto.
use serde::{Deserialize, Deserializer};
use std::collections::HashSet;
use std::sync::{LazyLock, Mutex};

/// Valores que se guardan. Uno que esta versión no conozca, porque lo escribió una posterior, se
/// conserva tal cual en `Other`: nunca se pierde ni impide leer el resto.
macro_rules! states {
    ($(#[$doc:meta])* $vis:vis enum $name:ident { $($(#[$note:meta])* $v:ident = $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        $vis enum $name {
            $($(#[$note])* $v,)+
            Other($crate::states::Kept),
        }
        #[allow(dead_code)]
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$v),+];
            pub const TEXTS: [&'static str; Self::ALL.len()] = [$($text),+];
            /// El texto que se guarda y se enseña.
            pub const fn text(self) -> &'static str {
                match self {
                    $($name::$v => $text,)+
                    $name::Other(t) => t.text(),
                }
            }
            /// Lo que llega de un formulario o de un archivo: solo vale un valor conocido.
            pub fn parse(text: &str) -> Option<Self> {
                Self::ALL.iter().copied().find(|v| v.text() == text)
            }
            /// Lo que ya estaba guardado: siempre vale.
            pub fn stored(text: &str) -> Self {
                Self::parse(text).unwrap_or_else(|| $name::Other($crate::states::keep(text)))
            }
        }
        impl Default for $name {
            fn default() -> Self {
                Self::stored("")
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(self.text())
            }
        }
        impl serde::Serialize for $name {
            fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(self.text())
            }
        }
        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                $crate::states::read(d, Self::stored)
            }
        }
    };
}
/// Lo que se puede pedir en un formulario o a una herramienta. Lo que no está en la lista es
/// `Unknown`, y no se guarda en ningún sitio.
macro_rules! choices {
    ($(#[$doc:meta])* $vis:vis enum $name:ident { $($(#[$note:meta])* $v:ident = $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
        $vis enum $name {
            $($(#[$note])* $v,)+
            #[default]
            Unknown,
        }
        #[allow(dead_code)]
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$v),+];
            pub const TEXTS: [&'static str; Self::ALL.len()] = [$($text),+];
            pub const fn text(self) -> &'static str {
                match self {
                    $($name::$v => $text,)+
                    $name::Unknown => "",
                }
            }
            pub fn parse(text: &str) -> Self {
                Self::ALL
                    .iter()
                    .copied()
                    .find(|v| v.text() == text)
                    .unwrap_or_default()
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.pad(self.text())
            }
        }
        impl<'de> serde::Deserialize<'de> for $name {
            fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                $crate::states::read(d, Self::parse)
            }
        }
    };
}
#[allow(unused_imports)]
pub(crate) use {choices, states};

/// Textos desconocidos que ya se han visto. Solo llegan aquí valores guardados, que son pocos y
/// se repiten: cada uno ocupa memoria una vez.
static KEPT: LazyLock<Mutex<HashSet<&'static str>>> = LazyLock::new(Default::default);
/// Un texto guardado que esta versión no conoce. Solo se obtiene leyéndolo con `stored`: así
/// nadie escribe `Other("Cliente")`, que no sería igual que `Client`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Kept(&'static str);
impl Kept {
    pub const fn text(self) -> &'static str {
        self.0
    }
}
pub fn keep(text: &str) -> Kept {
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    Kept(match kept.get(text) {
        Some(known) => known,
        None => {
            let text: &'static str = Box::leak(text.into());
            kept.insert(text);
            text
        }
    })
}
/// Lee un texto y lo convierte, venga prestado o en propiedad.
pub fn read<'de, D: Deserializer<'de>, T>(d: D, make: fn(&str) -> T) -> Result<T, D::Error> {
    Ok(make(&std::borrow::Cow::<str>::deserialize(d)?))
}

// ── Lo que comparten las fichas, los presupuestos y los cobros ──

states! {
    /// Fase comercial de una ficha.
    pub enum Stage {
        Lead = "Lead",
        Deal = "Oportunidad",
        Client = "Cliente",
        Archived = "Archivado",
    }
}
states! {
    /// Estado de un presupuesto. De borrador se envía, y de enviado se acepta o se rechaza.
    pub enum QuoteStatus {
        Draft = "Borrador",
        Sent = "Enviado",
        Accepted = "Aceptado",
        Rejected = "Rechazado",
    }
}
states! {
    /// Estado de una oportunidad.
    pub enum DealStatus {
        Open = "Abierta",
        Won = "Ganada",
        Lost = "Perdida",
    }
}
states! {
    /// Estado de cobro de una factura.
    pub enum Payment {
        /// Registrada sin saber si se ha cobrado.
        Unverified = "Sin verificar",
        Pending = "Pendiente",
        Paid = "Cobrada",
        /// No se guarda: la factura tiene un abono total.
        Credited = "Rectificada",
    }
}

choices! {
    /// Lo que se puede hacer con una ficha, con lo que contiene o con el catálogo.
    pub enum Op {
        Create = "alta",
        Edit = "editar",
        Profile = "perfil",
        /// Aprobar o descartar un cambio de correo pendiente.
        ReviewEmail = "revisar_email",
        Note = "nota",
        /// Pegar un correo recibido en el historial.
        Mail = "correo",
        Assign = "asignar",
        Share = "compartir",
        Stage = "fase",
        Task = "tarea",
        Done = "hecho",
        Reschedule = "reprogramar",
        Cancel = "cancelar_actividad",
        Deal = "oportunidad",
        DealStatus = "estado_oportunidad",
        /// Lo que propone la IA al leer un correo.
        AiData = "datos_ia",
        AiTask = "tarea_ia",
        AiDiscard = "descartar_ia",
        Quote = "presupuesto",
        Line = "linea",
        Unline = "quitar",
        Terms = "condiciones",
        QuoteStatus = "estado",
        Contract = "contrato",
        Sign = "firmar",
        Product = "producto",
        Activate = "activar",
    }
}

impl Stage {
    /// Fase a la que pasa la ficha al darle una oportunidad en ese estado, si cambia.
    pub fn after(self, deal: DealStatus) -> Option<Stage> {
        match (deal, self) {
            (DealStatus::Open, Stage::Lead) => Some(Stage::Deal),
            (DealStatus::Won, Stage::Lead | Stage::Deal) => Some(Stage::Client),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn se_guarda_el_texto_que_se_ve() {
        let json = serde_json::to_string(&(Stage::Deal, QuoteStatus::Accepted, Payment::Paid));
        assert_eq!(json.unwrap(), r#"["Oportunidad","Aceptado","Cobrada"]"#);
        let read: Stage = serde_json::from_str("\"Cliente\"").unwrap();
        assert_eq!(read, Stage::Client);
        assert_eq!(format!("Fase · {}", Stage::Lead), "Fase · Lead");
    }
    #[test]
    fn un_valor_guardado_desconocido_no_se_pierde() {
        let read: Stage = serde_json::from_str("\"Prescriptor\"").unwrap();
        assert_eq!(read, Stage::Other(Kept("Prescriptor")));
        assert_eq!(serde_json::to_string(&read).unwrap(), "\"Prescriptor\"");
        assert_eq!(Stage::stored("Prescriptor"), read);
        assert_eq!(Stage::default().text(), "");
    }
    #[test]
    fn de_fuera_solo_entran_los_valores_conocidos() {
        assert_eq!(QuoteStatus::parse("Enviado"), Some(QuoteStatus::Sent));
        for raro in ["", "enviado", "Enviado ", "Aceptdo"] {
            assert_eq!(QuoteStatus::parse(raro), None, "{raro}");
        }
        assert_eq!(
            Stage::TEXTS,
            ["Lead", "Oportunidad", "Cliente", "Archivado"]
        );
        assert_eq!(Op::parse("cancelar_actividad"), Op::Cancel);
        for raro in ["", "Alta", "borrar"] {
            assert_eq!(Op::parse(raro), Op::Unknown, "{raro}");
        }
        assert_eq!(Op::default(), Op::Unknown);
    }
}
