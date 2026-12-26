//! Paso 4: a qué campo del CRM va cada columna. Aquí, las reglas de la asociación.
use super::*;

mod pages;
pub use pages::{columns_page, columns_save};

/// La columna sigue con el campo propuesto, pero la propuesta no era segura.
fn doubtful(d: &Draft, i: usize) -> bool {
    let current = d.mapping.get(i).copied().flatten();
    d.guesses
        .get(i)
        .is_some_and(|g| current.is_some() && g.key == current && g.confidence < 90)
}
/// Una configuración guardada encaja si el archivo trae todas sus columnas.
pub(super) fn fits(p: &Preset, headers: &[String]) -> bool {
    let keys: HashSet<String> = headers.iter().map(|h| fields::header_key(h)).collect();
    !p.map.is_empty() && p.map.iter().all(|(h, _)| keys.contains(h))
}
pub(super) fn use_preset(d: &mut Draft, p: &Preset) {
    let kind = d.kind;
    d.mapping = d
        .headers
        .iter()
        .map(|h| {
            let key = fields::header_key(h);
            p.map
                .iter()
                .find(|m| m.0 == key)
                .and_then(|m| fields::field(kind, &m.1))
                .map(|f| f.key)
        })
        .collect();
}
/// Aplica una configuración guardada. Devuelve el aviso que se enseña.
fn pick_preset(d: &mut Draft, name: &str, presets: &[Preset]) -> Option<(bool, String)> {
    let Some(p) = presets
        .iter()
        .find(|p| p.kind() == Some(d.kind) && p.name == name)
    else {
        return Some((
            false,
            "Elige una configuración guardada de la lista.".into(),
        ));
    };
    use_preset(d, p);
    Some((
        true,
        format!(
            "Configuración «{}» aplicada. Comprueba las columnas antes de continuar.",
            p.name
        ),
    ))
}
/// Asocia las columnas como dice el formulario. Devuelve la configuración que hay que guardar,
/// si se ha pedido, o por qué no se puede seguir.
fn associate(d: &mut Draft, f: &Fields) -> Result<Option<Preset>, String> {
    let kind = d.kind;
    d.mapping = (0..d.headers.len())
        .map(|i| fields::field(kind, val(f, &format!("c{i}"))).map(|f| f.key))
        .collect();
    let mut seen: HashSet<&str> = HashSet::new();
    for key in d.mapping.iter().flatten() {
        if !seen.insert(key) {
            return Err(format!(
                "Dos columnas apuntan al campo «{}». Deja solo una y pon la otra en «No importar».",
                fields::field(kind, key).map_or("", |f| f.label)
            ));
        }
    }
    let mapped: Vec<&str> = d.mapping.iter().flatten().copied().collect();
    let missing = fields::missing(kind, &mapped);
    if !missing.is_empty() {
        return Err(format!("Falta asociar: {}.", missing.join(", ")));
    }
    if (0..d.headers.len()).any(|i| doubtful(d, i)) && !on(f, "visto") {
        return Err("Marca la casilla para confirmar que has revisado las columnas señaladas con «Revisar».".into());
    }
    let name = val(f, "guardar")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if name.chars().count() > 60 {
        return Err(
            "El nombre de la configuración es demasiado largo (máximo 60 caracteres).".into(),
        );
    }
    d.mapped = true;
    d.fixes.clear();
    d.excluded.clear();
    d.decisions.clear();
    Ok((!name.is_empty() && kind_may(kind)).then(|| Preset {
        kind: kind.slug().into(),
        name,
        map: d
            .headers
            .iter()
            .zip(&d.mapping)
            .filter_map(|(h, m)| Some((fields::header_key(h), (*m)?.to_owned())))
            .filter(|(h, _)| !h.is_empty())
            .collect(),
        saved: chrono::Local::now().to_rfc3339(),
        by: team::actor(),
    }))
}
