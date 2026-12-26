//! Búsquedas que cada persona guarda con un nombre.
use super::*;

/// Búsquedas guardadas de la persona: nombre y consulta.
pub(super) fn list(login: &str) -> Vec<(String, String)> {
    store()
        .meta(&format!("busquedas|{login}"))
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}
/// Guarda una búsqueda con su nombre o, si se indica `remove`, quita la que se llama así.
pub(super) fn save(login: &str, name: &str, query: &str, remove: &str) -> Result<(), Refusal> {
    let mut list = list(login);
    if !remove.is_empty() {
        list.retain(|(n, _)| *n != remove);
    } else {
        let name: String = name.trim().chars().take(40).collect();
        let query = query.trim();
        if name.is_empty()
            || query.is_empty()
            || query.len() > 500
            || !query
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"=&%-_.~,".contains(&b))
        {
            return Err(Refusal::Invalid);
        }
        list.retain(|(n, _)| *n != name);
        if list.len() >= 20 {
            return Err(Refusal::Invalid);
        }
        list.push((name, query.to_owned()));
    }
    store()
        .set_meta(
            &format!("busquedas|{}", login),
            &serde_json::to_string(&list).map_err(|_| Refusal::Broken)?,
        )
        .map_err(|_| Refusal::Broken)
}
