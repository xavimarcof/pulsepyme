//! La orden que llega desde la lista o desde un mensaje abierto, y lo que se contesta: el aviso con
//! su «Deshacer».
use super::super::pages::{Prefs, safe_back};
use super::*;

/// Aviso tras una acción, con el botón de deshacer si procede (también sin JavaScript).
pub fn toast(login: &str, text: &str, back: &str) -> String {
    let undo = if pending(login) {
        format!(
            "<form method=post action='/crm/buzon/accion'><input type=hidden name=volver value='{}'><button name=op value={}>Deshacer</button></form>",
            web::esc(back),
            MailOp::Undo
        )
    } else {
        String::new()
    };
    format!(
        "<div class='mtoast show' role=status><span>{}</span>{undo}</div>",
        web::esc(text)
    )
}
fn phrase(op: MailOp, n: usize, local: bool) -> String {
    let one = n == 1;
    let what = match op {
        MailOp::Read => {
            if one {
                "marcado como leído"
            } else {
                "marcados como leídos"
            }
        }
        MailOp::Unread => {
            if one {
                "marcado como no leído"
            } else {
                "marcados como no leídos"
            }
        }
        MailOp::Star => {
            if one {
                "destacado"
            } else {
                "destacados"
            }
        }
        MailOp::Unstar => {
            if one {
                "quitado de destacados"
            } else {
                "quitados de destacados"
            }
        }
        MailOp::Archive => {
            if one {
                "archivado"
            } else {
                "archivados"
            }
        }
        MailOp::Trash => {
            if one {
                "enviado a la papelera"
            } else {
                "enviados a la papelera"
            }
        }
        MailOp::Spam => {
            if one {
                "marcado como spam"
            } else {
                "marcados como spam"
            }
        }
        MailOp::Restore => {
            if one {
                "recuperado"
            } else {
                "recuperados"
            }
        }
        MailOp::Category => {
            if one {
                "clasificado"
            } else {
                "clasificados"
            }
        }
        MailOp::Label => {
            if one {
                "etiquetado"
            } else {
                "etiquetados"
            }
        }
        MailOp::Unlabel => "sin la etiqueta",
        MailOp::Assign => {
            if one {
                "asignado"
            } else {
                "asignados"
            }
        }
        MailOp::Folder | MailOp::Undo | MailOp::Unknown => "actualizado",
    };
    format!(
        "{} {what}{}",
        crate::import::wizard::plural(n, "mensaje", "mensajes"),
        if local {
            " (solo en el CRM: el proveedor no admite este cambio)"
        } else {
            ""
        }
    )
}
/// Formulario de acciones: desde la lista (selección múltiple) o desde el mensaje abierto.
pub async fn run(
    State(db): State<Db>,
    headers: HeaderMap,
    Form(pairs): Form<Vec<(String, String)>>,
) -> Response {
    let f = org::Fields(pairs);
    let me = me(&db);
    if me.login.is_empty() || team::preview() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let json = headers
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("application/json"));
    let mut op = MailOp::parse(f.get("op"));
    let mut arg = String::new();
    let mut list: Vec<u64> = f.list("ids").iter().flat_map(|v| ids(v)).collect();
    let mut stay = false;
    // La estrella de cada fila y el botón de quitar etiqueta van con su propio valor.
    if let Some((id, on)) = f.get("estrella").split_once(':') {
        list = ids(id);
        op = if on == "1" {
            MailOp::Star
        } else {
            MailOp::Unstar
        };
        stay = true;
    } else if !f.get("quitar").is_empty() {
        op = MailOp::Unlabel;
        arg = f.get("quitar").to_owned();
    }
    match op {
        MailOp::Category => arg = f.get("cat").to_owned(),
        MailOp::Label => arg = f.get("etiqueta").to_owned(),
        MailOp::Assign => arg = f.get("persona").to_owned(),
        _ => {}
    }
    let leaves = op.moves() || matches!(op, MailOp::Unread | MailOp::Folder);
    let back = safe_back(f.get(if leaves && !stay {
        "volver"
    } else if f.has("aqui") {
        "aqui"
    } else {
        "volver"
    }));
    let (n, text, local) = if op == MailOp::Undo {
        let n = undo(&me).await;
        (
            n,
            if n == 0 {
                "No hay nada que deshacer".to_owned()
            } else {
                "Acción deshecha".to_owned()
            },
            false,
        )
    } else if op == MailOp::Folder {
        // Solo los mensajes indicados: la conversación puede estar repartida a propósito.
        match to_folder(&me, &list, f.get("carpeta")).await {
            Ok(0) => (0, "No se ha movido nada".to_owned(), false),
            Ok(1) => (1, "Mensaje movido de carpeta".to_owned(), false),
            Ok(n) => (n, format!("{n} mensajes movidos de carpeta"), false),
            Err(t) => (0, t, false),
        }
    } else if op.need().is_none() {
        return StatusCode::BAD_REQUEST.into_response();
    } else if list.is_empty() {
        (0, "Selecciona al menos un mensaje".to_owned(), false)
    } else {
        let whole = Prefs::read(&headers).threads && !stay;
        let (n, local) = carry_out(&db, &me, list, op, &arg, whole).await;
        (
            n,
            if n == 0 {
                "No se ha cambiado nada: no tienes permiso o ya estaba así".to_owned()
            } else {
                phrase(op, n, local)
            },
            local,
        )
    };
    if json {
        return axum::Json(serde_json::json!({
            "ok": n > 0,
            "n": n,
            "texto": text,
            "deshacer": pending(&me.login) && op != MailOp::Undo,
            "local": local,
            "v": store().version(),
        }))
        .into_response();
    }
    let quiet = matches!(op, MailOp::Read | MailOp::Star | MailOp::Unstar) && n > 0 && !local;
    let url = if quiet {
        back
    } else {
        format!(
            "{back}{}aviso={}",
            if back.contains('?') { '&' } else { '?' },
            text.bytes()
                .map(|b| if b.is_ascii_alphanumeric() {
                    (b as char).to_string()
                } else {
                    format!("%{b:02X}")
                })
                .collect::<String>()
        )
    };
    Redirect::to(&url).into_response()
}
