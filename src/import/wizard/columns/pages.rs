//! La tabla de columnas del paso 4 y lo que hace su formulario.
use super::*;
use crate::import::wizard::pages::{after_change, frame, gone, letter, option};
use web::esc;

choices! {
    /// Botones del formulario.
    enum ColumnsOp {
        /// Dar por buena la asociación y comprobar los datos.
        Next = "seguir",
        /// Volver a la propuesta automática.
        Auto = "auto",
        /// Aplicar una configuración guardada.
        Preset = "preset",
    }
}

pub async fn columns_page(State(db): State<Db>, Path(id): Path<String>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    let presets = import::presets(&db);
    with(&id, |d| {
        let rows: String = (0..d.headers.len()).map(|i| column(d, i)).collect();
        let doubtful = (0..d.headers.len()).filter(|i| doubtful(d, *i)).count();
        let review = if doubtful > 0 {
            format!(
                "<label class=wide><input type=checkbox name=visto value=1 required>He revisado {} «Revisar» y la asociación es correcta.</label>",
                if doubtful == 1 {
                    "la columna marcada".to_owned()
                } else {
                    format!("las {doubtful} columnas marcadas")
                }
            )
        } else {
            String::new()
        };
        let body = format!(
            "{}<form method=post action='{BASE}/i/{}/columnas' class=mapform><div class='tblwrap wide'><table class=map><thead><tr><th>Columna del archivo</th><th>Valores de ejemplo</th><th>Campo del CRM</th><th>Confianza</th></tr></thead><tbody>{rows}</tbody></table></div><p class='fine wide'>Los campos con * son imprescindibles. Las columnas que no asocies no se importan; nada de lo que ya hay en el CRM cambia por ello.</p>{review}<label>Guardar esta configuración como<input name=guardar maxlength=60 placeholder='Opcional · p. ej. Exportación de mi programa'></label>{}<div class=acts><button class=primary name=op value={}>Comprobar los datos {}</button><button name=op value={} formnovalidate>{}Volver a la propuesta automática</button></div></form>",
            missing(d),
            d.id,
            saved(d.kind, &presets),
            ColumnsOp::Next,
            ui::icon("arrow-right"),
            ColumnsOp::Auto,
            ui::icon("refresh-cw"),
        );
        frame(
            d,
            4,
            "Asocia las columnas",
            "Indica a qué campo del CRM corresponde cada columna de tu archivo.",
            &body,
        )
        .into_response()
    })
    .unwrap_or_else(gone)
}
/// Una columna del archivo: ejemplos, campo al que va y confianza de la propuesta.
fn column(d: &Draft, i: usize) -> String {
    let h = &d.headers[i];
    let guess = d.guesses.get(i).and_then(|g| g.key);
    let current = d.mapping.get(i).copied().flatten();
    let badge = if current.is_none() {
        ui::badge("", "No se importa")
    } else if doubtful(d, i) {
        ui::badge("warn", "Revisar")
    } else if current == guess {
        ui::badge("ok", "Coincidencia alta")
    } else {
        ui::badge("info", "Elegido por ti")
    };
    let samples: Vec<String> = d
        .samples
        .get(i)
        .into_iter()
        .flatten()
        .take(3)
        .map(|s| esc(&s.chars().take(40).collect::<String>()))
        .collect();
    let mut select = option("", "— No importar —", current.is_none());
    for f in fields::fields(d.kind) {
        select += &option(
            f.key,
            &format!("{}{}", f.label, if f.required { " *" } else { "" }),
            current == Some(f.key),
        )
    }
    format!(
        "<tr><td><b>{}</b><small>Columna {}</small></td><td data-l='Ejemplos'><span class=samples>{}</span></td><td><select name=c{i} aria-label='Campo para la columna {}'>{select}</select></td><td data-l='Confianza'>{badge}</td></tr>",
        if h.is_empty() {
            "<i>Sin título</i>".to_owned()
        } else {
            esc(h)
        },
        letter(i),
        if samples.is_empty() {
            "<i>vacía</i>".to_owned()
        } else {
            samples.join("<br>")
        },
        esc(h),
    )
}
/// Aviso de los campos imprescindibles que faltan por asociar.
fn missing(d: &Draft) -> String {
    let mapped: Vec<&str> = d.mapping.iter().flatten().copied().collect();
    let missing = fields::missing(d.kind, &mapped);
    if missing.is_empty() {
        return note(
            "ok",
            "<p>Están asociados todos los campos imprescindibles.</p>",
        );
    }
    note(
        "bad",
        &format!(
            "<p>Falta asociar {}: <b>{}</b>. Elige la columna de tu archivo que contiene ese dato.</p>",
            if missing.len() == 1 {
                "un campo imprescindible"
            } else {
                "campos imprescindibles"
            },
            missing.join(", ")
        ),
    )
}
/// Configuraciones guardadas de este tipo de datos.
fn saved(kind: Kind, presets: &[Preset]) -> String {
    let mine: String = presets
        .iter()
        .filter(|p| p.kind() == Some(kind))
        .map(|p| option(&p.name, &p.name, false))
        .collect();
    if mine.is_empty() {
        return mine;
    }
    format!(
        "<label>Usar una configuración guardada<select name=preset><option value=''>— Elegir —</option>{mine}</select></label><button name=op value={}>Aplicar</button>",
        ColumnsOp::Preset
    )
}

pub async fn columns_save(
    State(db): State<Db>,
    Path(id): Path<String>,
    Form(f): Form<Fields>,
) -> Response {
    if !team::can(perms::M::Datos, perms::A::Importar) {
        return forbidden();
    }
    let here = format!("{BASE}/i/{id}/columnas");
    let presets = import::presets(&db);
    let outcome = with(&id, |d| match ColumnsOp::parse(val(&f, "op")) {
        ColumnsOp::Auto => {
            d.mapping = proposal(&d.guesses);
            Err(None)
        }
        ColumnsOp::Preset => Err(pick_preset(d, val(&f, "preset"), &presets)),
        ColumnsOp::Next | ColumnsOp::Unknown => {
            associate(d, &f).map_err(|message| Some((false, message)))
        }
    });
    match outcome {
        None => gone(),
        // Se queda en la misma página, con un aviso si hay algo que decir.
        Some(Err(notice)) => {
            if notice.is_some() {
                with(&id, |d| d.notice = notice);
            }
            Redirect::to(&here).into_response()
        }
        Some(Ok(preset)) => {
            if preset.is_some_and(|p| records::keep_preset(&db, &p).is_err()) {
                with(&id, |d| {
                    d.notice = Some((false, "No se ha podido guardar la configuración de columnas, pero puedes continuar con la importación.".into()))
                });
            }
            after_change(&db, &id, &format!("{BASE}/i/{id}/revisar")).await
        }
    }
}
