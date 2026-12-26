//! Reversión de una importación: vista previa y confirmación.
use super::*;

fn listing(title: &str, hint: &str, lines: &[records::Line], tone: &str) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut s = format!(
        "<article><h2>{title} {}</h2><p>{hint}</p>",
        ui::badge(tone, &thousands(lines.len()))
    );
    for l in lines.iter().take(60) {
        s += &format!(
            "<div class=row><div><b>{}</b><small>{}{}</small></div></div>",
            esc(&l.label),
            esc(&l.status),
            if l.notes.is_empty() {
                String::new()
            } else {
                format!(" · {}", esc(&l.notes.join(", ")))
            }
        )
    }
    if lines.len() > 60 {
        s += &format!("<p class=fine>…y {} más.</p>", thousands(lines.len() - 60))
    }
    s + "</article>"
}
/// La persona puede abrir la importación, pero no deshacerla.
fn closed(here: &str) -> Response {
    wizard::sorry(
        StatusCode::FORBIDDEN,
        "Sin permiso",
        "Para deshacer una importación, tu perfil tiene que poder importar ese tipo de datos.",
        here,
        "Volver a la importación",
    )
}
/// Vista previa de la reversión: qué se elimina, qué se restaura y qué se conserva.
pub async fn undo_page(State(db): State<Db>, Path(id): Path<u64>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Restaurar) {
        return wizard::forbidden();
    }
    let Some((b, _)) = load(&db, id) else {
        return missing();
    };
    let here = format!("{BASE}/lote/{id}");
    if !undoes(kind_of(&b)) {
        return closed(&here);
    }
    let mut plan = match apply::undo(&db, id, &team::actor(), false) {
        Ok(p) => p,
        Err(e) => {
            return wizard::sorry(
                StatusCode::CONFLICT,
                "No se puede deshacer",
                &esc(&e),
                &here,
                "Volver a la importación",
            );
        }
    };
    soften(&mut plan.kept);
    let nothing = plan.removed.is_empty() && plan.restored.is_empty();
    let mut s = format!(
        "{}{}",
        ui::back(&here, &format!("Importación n.º {id}")),
        ui::header(
            &format!("Importar · {}", kind_of(&b).label()),
            "Deshacer la importación",
            &format!(
                "{} · {}. Revisa qué va a pasar antes de confirmar.",
                esc(&b.file),
                ui::moment(&b.at)
            ),
            ""
        )
    );
    s += &format!(
        "<div class=stats><div>Se eliminarán<strong>{}</strong></div><div>Volverán a su valor anterior<strong>{}</strong></div><div{}>Se conservarán<strong>{}</strong></div></div>",
        thousands(plan.removed.len()),
        thousands(plan.restored.len()),
        if plan.kept.is_empty() {
            ""
        } else {
            " class=alert"
        },
        thousands(plan.kept.len())
    );
    s += &note(
        "info",
        "<p>Solo se toca lo que creó o cambió esta importación. No se restaura ninguna copia de seguridad ni se pierde el resto de tu trabajo. Lo que hayas modificado después o tenga operaciones asociadas se conserva.</p>",
    );
    s += &listing(
        "Se conservarán",
        "Estos registros no se tocan, por el motivo indicado.",
        &plan.kept,
        "warn",
    );
    s += &listing(
        "Se eliminarán",
        "Registros creados por esta importación que nadie ha modificado desde entonces.",
        &plan.removed,
        "danger",
    );
    s += &listing(
        "Volverán a su valor anterior",
        "Campos que cambió esta importación y siguen con el valor importado.",
        &plan.restored,
        "info",
    );
    s += &if nothing {
        format!(
            "<article>{}<div class=acts><a class=btn href='{here}'>Volver</a></div></article>",
            note(
                "warn",
                "<p>No hay nada que puedas deshacer: todos los registros de esta importación se conservan, por el motivo indicado.</p>"
            )
        )
    } else {
        format!(
            "<article><form method=post action='{here}/deshacer'><label class=wide><input type=checkbox name=confirmo value=1 required>Confirmo que quiero deshacer esta importación.</label><div class=acts><button class='primary'>{}Deshacer ahora</button><a class=btn href='{here}'>Cancelar</a></div></form></article>",
            ui::icon("undo-2")
        )
    };
    Html(page(&s)).into_response()
}
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Sure {
    confirmo: String,
}
pub async fn undo(State(db): State<Db>, Path(id): Path<u64>, Form(f): Form<Sure>) -> Response {
    if !team::can(perms::M::Datos, perms::A::Restaurar) {
        return wizard::forbidden();
    }
    let here = format!("{BASE}/lote/{id}");
    if f.confirmo.is_empty() {
        return Redirect::to(&format!("{here}/deshacer")).into_response();
    }
    // La que no puede abrir contesta lo mismo que si no existiera.
    let undone = match load(&db, id) {
        Some((b, _)) if !undoes(kind_of(&b)) => return closed(&here),
        Some(_) => apply::undo(&db, id, &team::actor(), true),
        None => Err(apply::MISSING.into()),
    };
    match undone {
        Ok(_) => Redirect::to(&format!("{here}?hecho=1")).into_response(),
        Err(e) => wizard::sorry(
            StatusCode::CONFLICT,
            "No se ha podido deshacer",
            &esc(&e),
            &here,
            "Volver a la importación",
        ),
    }
}
