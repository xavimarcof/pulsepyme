//! El paso de la inteligencia artificial. Es lo único de la primera vez que sabe cómo se conecta: `block` pinta
//! el paso y `done` dice si ya está. Para poner otra cosa en su lugar basta con cambiar estas dos funciones.
use super::*;

/// Dónde se conecta un proveedor.
pub const DOOR: &str = "/crm/ajustes/ia";

/// ¿Hay alguna inteligencia artificial conectada?
pub fn done() -> bool {
    !crate::ia::connected().is_empty()
}
/// Las opciones para conectarla, dentro del formulario del paso.
pub(super) fn block() -> String {
    let list = crate::ia::connected();
    if !list.is_empty() {
        let names: Vec<_> = list.iter().map(|(_, name)| esc(name)).collect();
        return ready(&format!("Conectada: <b>{}</b>.", names.join(", ")));
    }
    let known = crate::ia::CATALOG.iter().take(6);
    let cards: String = known
        .map(|p| {
            format!(
                "<button name=ir value=salir class=doorway>{}<b>{}</b></button>",
                brand::logo(&p.logo, 28),
                esc(&p.nombre)
            )
        })
        .collect();
    format!(
        "<div class='wide doors'>{cards}</div><small class=wide>Hace falta una clave del proveedor que elijas. En la pantalla siguiente te decimos cómo conseguirla, paso a paso. El gasto lo pones tú: sin un límite puesto, no se hace ninguna petición de pago.</small>"
    )
}
