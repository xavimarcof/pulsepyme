//! Datos ampliados de la ficha: los fiscales y comerciales que trae una importación o se escriben a
//! mano. Aquí, lo que se admite en cada campo.
use super::values;
use crate::*;

mod pages;
pub use pages::ficha;

/// Datos ampliados de la ficha recibidos del formulario. Conserva lo que el formulario no edita.
pub fn profile(a: &Action, old: &Profile) -> Res<Profile> {
    let short = |v: &str, max: usize, what: &str| -> Res<String> {
        let v = v.split_whitespace().collect::<Vec<_>>().join(" ");
        if v.chars().count() > max {
            return Err(format!(
                "{what}: el texto es demasiado largo (máximo {max} caracteres)."
            ));
        }
        Ok(v)
    };
    // Como al importar: sin país se entiende que es español.
    let es = values::spain(&a.country);
    let hint = if es {
        ". Si no es español, indica también el país."
    } else {
        ""
    };
    let tax = match a.tax.trim() {
        "" => String::new(),
        v => values::tax_id(v, es).map_err(|e| format!("NIF/CIF: {e}{hint}"))?,
    };
    let site = match a.site.trim() {
        "" => String::new(),
        v => values::url(v).map_err(|e| format!("Web: {e}"))?,
    };
    let phone2 = match a.phone2.trim() {
        "" => String::new(),
        v => {
            values::phone(values::Cell::text(v)).map_err(|e| format!("Teléfono secundario: {e}"))?
        }
    };
    let notes = a.notes.trim().replace("\r\n", "\n");
    if notes.chars().count() > 4000 {
        return Err("Observaciones: el texto es demasiado largo (máximo 4000 caracteres).".into());
    }
    if let Some(t) = values::tags_lost(&a.tags).first() {
        return Err(format!(
            "Etiquetas: caben {} de {} letras como mucho, y sobra «{}».",
            values::TAGS,
            values::TAG,
            t.chars().take(60).collect::<String>()
        ));
    }
    Ok(Profile {
        tax,
        address: short(&a.address, 200, "Dirección")?,
        zip: short(&a.zip, 12, "Código postal")?,
        city: short(&a.city, 80, "Ciudad")?,
        region: short(&a.region, 80, "Provincia")?,
        country: short(&a.country, 60, "País")?,
        site,
        person: short(&a.person, 120, "Persona de contacto")?,
        phone2,
        source: short(&a.source, 80, "Origen")?,
        tags: values::tags(&a.tags),
        notes,
        since: old.since.clone(),
        ext: old.ext.clone(),
    })
}
