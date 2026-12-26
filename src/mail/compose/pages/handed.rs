//! Un correo que llega escrito de otra pantalla, como el que prepara el asistente: se retoca aquí y se abre en el
//! redactor, que es quien lo envía.
use super::*;

/// Formulario con el correo para esta ficha. Nada si la persona no puede escribirle.
pub fn handed(c: &Contact, subject: &str, text: &str) -> String {
    if !crate::mail::writes_to(c) {
        return String::new();
    }
    format!(
        "<form method=post action='/crm/buzon/borrador'><input type=hidden name=quien value='{}'><input type=hidden name=n value={}><input type=hidden name=ct value={}><input type=hidden name=para value='{}'><input type=hidden name=texto value=1><label class=wide>Asunto<input name=asunto maxlength=998 value='{}'></label><label class=wide>Mensaje<textarea name=html rows=6>\n{}</textarea></label><button name=op value={}>Revisar y enviar</button></form>",
        esc(&team::login()),
        fresh(),
        c.id,
        esc(&c.email),
        esc(subject),
        esc(text),
        ComposeOp::Save
    )
}
