//! Los trabajos que usan la IA por su cuenta: la revisión del correo. Piden un texto y
//! contesta la lista de la empresa, como a los demás.
use super::*;

/// Un texto para el trabajo `source`, que es también el nombre con el que se apunta su consumo. Si se
/// hace con una función de la pantalla de proveedores, empieza por el que tenga elegido.
pub async fn generate(
    db: &Database,
    source: &'static str,
    function: Option<Use>,
    prompt: &str,
) -> Result<Value, String> {
    let own = function.and_then(|u| data().own(u));
    // La revisión lo vuelve a intentar sola.
    let mail = function == Some(Use::MailClass);
    let source = Source {
        name: source,
        waits: !mail,
        mail,
    };
    let reply = ask(db, source, own, prompt).await?;
    let name = name_of(&reply.provider);
    Ok(json!({
        "text": reply.text,
        "proveedor": reply.provider,
        "nombre": name,
    }))
}
