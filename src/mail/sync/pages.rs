//! «Sincronizar ahora» y cómo se cuenta el estado de la sincronización en la bandeja y en los
//! ajustes.
use super::*;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Ask {
    c: u64,
    volver: String,
}
/// «Sincronizar ahora», desde la bandeja o desde los ajustes.
pub async fn manual(State(db): State<Db>, headers: HeaderMap, Form(f): Form<Ask>) -> Response {
    let me = me(&db);
    let targets = targets(&me, f.c);
    if targets.is_empty() || team::preview() {
        return StatusCode::FORBIDDEN.into_response();
    }
    let Asked { fresh, more, error } = attend(&db, targets).await;
    let json = headers
        .get("accept")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.contains("application/json"));
    if json {
        return axum::Json(
            serde_json::json!({"ok": error.is_empty(), "nuevos": fresh, "quedan": more, "error": error}),
        )
        .into_response();
    }
    let back = if f.volver.starts_with("/crm/") && !f.volver.contains("//") {
        f.volver
    } else {
        "/crm/buzon".into()
    };
    // La bandeja de salida no enseña el estado de las cuentas: si ha fallado, se dice arriba.
    let back = match back.strip_prefix("/crm/buzon/salida") {
        Some(_) if !error.is_empty() => {
            let error: String = error.bytes().map(|b| format!("%{b:02X}")).collect();
            format!("/crm/buzon/salida?aviso={error}")
        }
        _ => back,
    };
    Redirect::to(&back).into_response()
}
/// Junto a un correo que ha salido de un buzón que no se mira solo: lo que eso supone y, a quien puede, el botón
/// para mirarlo. Nada si ya hace días, o si se ha mirado pasado un rato.
pub fn unwatched(me: &Me, a: &Account, sent: i64, back: &str) -> String {
    /// Lo que suele tardar en volver un correo a una dirección que no existe.
    const SOON: i64 = 600;
    if !by_hand(a) || sent < now() - 3 * 86_400 || a.sync.last_ok >= sent + SOON {
        return String::new();
    }
    let kind = if a.sync.paused {
        "tiene la sincronización en pausa"
    } else {
        "se sincroniza a mano"
    };
    let text = if a.sync.last_ok > sent {
        format!(
            "Al sincronizar no había rebotado, pero el aviso puede tardar unos minutos. Este buzón {kind}: vuelve a mirarlo dentro de un rato."
        )
    } else {
        format!("Este buzón {kind}: si el correo rebota, no lo sabrás hasta que sincronices.")
    };
    let may =
        !team::preview() && ui::may_post("/crm/buzon/sincronizar") && !targets(me, a.id).is_empty();
    let button = if may {
        format!(
            "<form method=post action='/crm/buzon/sincronizar' data-sync-now><input type=hidden name=c value={}><input type=hidden name=volver value='{}'><button class=sm data-busy='Sincronizando…'>{}Sincronizar ahora</button></form>",
            a.id,
            web::esc(back),
            ui::icon("refresh-cw")
        )
    } else {
        String::new()
    };
    format!(
        "<div class='mnote mhand'><p>{}{text}</p>{button}</div>",
        ui::icon("info")
    )
}
/// «1.250 de 3.400» solo si el proveedor garantiza el total; si no, lo que hay.
pub fn counted(a: &Account) -> String {
    let s = &a.sync;
    if s.exact && s.target > 0 && !s.ready {
        format!("{} de {}", thousands(s.done), thousands(s.target))
    } else {
        thousands(if s.ready {
            s.total
        } else {
            s.total.max(s.done)
        })
    }
}
pub fn thousands(n: u64) -> String {
    let t = n.to_string();
    let mut out = String::new();
    for (i, c) in t.chars().enumerate() {
        if i > 0 && (t.len() - i) % 3 == 0 {
            out.push('.')
        }
        out.push(c)
    }
    out
}
/// Porcentaje de la primera lectura, únicamente con un total fiable.
pub fn percent(a: &Account) -> Option<u64> {
    let s = &a.sync;
    (!s.ready && s.exact && s.target > 0).then(|| (s.done * 100 / s.target).min(99))
}
/// Texto del estado de sincronización de una cuenta, para la bandeja y los ajustes.
pub fn status(a: &Account) -> (&'static str, String) {
    let s = &a.sync;
    if a.state == AccountState::Wiping {
        return (
            "info",
            "Eliminando del CRM los mensajes descargados…".into(),
        );
    }
    if !a.active() {
        return ("mute", "Desconectada".into());
    }
    if a.state == AccountState::Reconnect {
        return ("bad", "Hay que volver a conectar la cuenta".into());
    }
    if busy(a.id) {
        return ("info", "Sincronizando…".into());
    }
    if s.paused {
        return ("mute", "Sincronización en pausa".into());
    }
    if s.quota_until > 0 {
        let detail = if allowed(a) {
            format!(
                "Se reanudará automáticamente a partir de {}.",
                when(s.next.max(s.quota_until))
            )
        } else if s.quota_until > now() {
            format!(
                "Pulsa «Sincronizar ahora» a partir de {}.",
                when(s.quota_until)
            )
        } else {
            "Pulsa «Sincronizar ahora» para continuar.".into()
        };
        return (
            "warn",
            format!(
                "{} ha limitado la descarga. El progreso está guardado. {detail}",
                provider::label(a.mark())
            ),
        );
    }
    if !s.error.is_empty() {
        return (
            "warn",
            format!(
                "{} Próximo intento: {}.",
                s.error,
                if s.next > 0 {
                    when(s.next)
                } else {
                    "manual".into()
                }
            ),
        );
    }

    if s.last_ok == 0 {
        return ("mute", "Aún sin sincronizar".into());
    }
    if !s.ready && !s.cursor.is_empty() {
        // Primera lectura larga, hecha por tramos: se dice que falta, no que ha terminado.
        return (
            "info",
            format!(
                "Primera lectura a medias: {} mensajes descargados. {}",
                counted(a),
                if allowed(a) {
                    "Continúa sola."
                } else {
                    "Pulsa «Sincronizar» para continuar."
                }
            ),
        );
    }
    let next = if s.every == 0 {
        "manual".to_string()
    } else if !a.sync.auto {
        "frecuencia guardada, sin activar".to_string()
    } else {
        format!("próxima {}", when(s.next))
    };
    (
        "ok",
        format!(
            "Última: {} · {} · {next}",
            when(s.last_ok),
            count(s.fresh as usize, "nuevo")
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn percentages_need_a_reliable_total() {
        let mut a = Account::default();
        (a.sync.done, a.sync.target) = (1250, 3400);
        assert_eq!(percent(&a), None);
        a.sync.exact = true;
        assert_eq!(percent(&a), Some(36));
        assert_eq!(counted(&a), "1.250 de 3.400");
        assert_eq!(thousands(1234567), "1.234.567");
        assert_eq!(thousands(12), "12");
    }
}
