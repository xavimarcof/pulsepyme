//! Paso 4 del asistente: comprobar la conexión y contar qué falla, si algo falla.
use super::*;

const CHECKS: [(&str, &str); 10] = [
    ("in_dns", "El servidor de entrada existe"),
    ("in_connect", "Acepta la conexión"),
    ("in_tls", "Conexión cifrada y certificado válido"),
    ("in_auth", "Usuario y contraseña de entrada"),
    ("in_folders", "Lectura de carpetas"),
    ("in_receive", "Puede recibir correo"),
    ("out_dns", "El servidor de salida existe"),
    ("out_connect", "Acepta la conexión"),
    ("out_tls", "Conexión cifrada y certificado válido"),
    ("out_auth", "Usuario y contraseña de salida"),
];
fn why(key: &str, code: &str) -> &'static str {
    match (key, code) {
        (_, "" | "ok") => "",
        ("in_auth" | "out_auth", "auth") => {
            "El proveedor rechaza el usuario o la contraseña. Comprueba si pide una contraseña de aplicación o activar antes este acceso."
        }
        (_, "limit") => "El proveedor pide esperar antes de volver a intentarlo.",
        _ => match provider::explain_why(code) {
            "" => provider::explain(code),
            t => t,
        },
    }
}
/// Resultado de cada comprobación, con icono y explicación.
pub fn checks(list: &[Value]) -> String {
    // En POP3 no hay carpetas que leer: no es que falte por comprobar.
    let pop3 = state_of(list, "in_folders") == "skip" && state_of(list, "in_receive") == "ok";
    let row = |v: &Value| {
        let key = v["key"].as_str().unwrap_or_default();
        let Some((_, label)) = CHECKS.iter().find(|c| c.0 == key) else {
            return String::new();
        };
        let (tone, icon, word) = match v["state"].as_str().unwrap_or("skip") {
            "ok" => ("ok", "circle-check", "Correcto"),
            "warn" => ("warn", "triangle-alert", "Con avisos"),
            "fail" => ("danger", "circle-x", "Falla"),
            _ if pop3 && key == "in_folders" => ("mute", "ellipsis", "No se aplica"),
            _ => ("mute", "ellipsis", "Sin comprobar"),
        };
        let text = why(key, v["why"].as_str().unwrap_or_default());
        format!(
            "<li class='{tone}'>{}<span><b>{label}</b>{}</span><small>{word}</small></li>",
            ui::icon(icon),
            if text.is_empty() || tone == "mute" {
                String::new()
            } else {
                format!("<small>{text}</small>")
            }
        )
    };
    let side = |p: &str| -> String {
        list.iter()
            .filter(|v| v["key"].as_str().is_some_and(|k| k.starts_with(p)))
            .map(row)
            .collect()
    };
    let (inn, out) = (side("in_"), side("out_"));
    format!(
        "<div class=wchecks><section><h3>{}Recibir</h3><ul>{inn}</ul></section>{}</div>",
        ui::icon("inbox"),
        if out.is_empty() {
            String::new()
        } else {
            format!(
                "<section><h3>{}Enviar</h3><ul>{out}</ul></section>",
                ui::icon("send")
            )
        }
    )
}
pub(super) fn state_of(list: &[Value], key: &str) -> String {
    list.iter()
        .find(|v| v["key"] == key)
        .and_then(|v| v["state"].as_str())
        .unwrap_or_default()
        .to_owned()
}
pub(super) fn conn(v: &Value) -> String {
    let side = |s: &Value| {
        format!(
            "{} · puerto {} · {}",
            esc(s["host"].as_str().unwrap_or_default()),
            s["port"],
            if s["tls"] == "starttls" {
                "STARTTLS"
            } else {
                "TLS"
            }
        )
    };
    format!(
        "<dl class=kv><dt>Dirección<dd>{}<dt>Entrada<dd>{} · {}<dt>Salida<dd>{}<dt>Acceso<dd>{}</dl>",
        esc(v["address"].as_str().unwrap_or_default()),
        if v["in"]["proto"] == "pop3" {
            "POP3"
        } else {
            "IMAP"
        },
        side(&v["in"]),
        if v["out"].is_null() {
            "No se envía desde esta cuenta".into()
        } else {
            side(&v["out"])
        },
        if v["auth"] == "oauth" {
            "Autorización del proveedor (OAuth)"
        } else {
            "Contraseña guardada cifrada"
        }
    )
}
pub(super) fn test_page(draft: &str, v: &Value, notice: &str) -> Html<String> {
    let list = v["checks"].as_array().cloned().unwrap_or_default();
    let tested = !list.is_empty();
    let passed = state_of(&list, "in_auth") == "ok"
        && !list.iter().any(|c| {
            c["state"] == "fail" && c["key"].as_str().is_some_and(|k| k.starts_with("in_"))
        });
    let sends = v["out"].is_null() || state_of(&list, "out_auth") == "ok";
    let mark = v["brand"].as_str().unwrap_or("imap");
    let logo = catalog::mail(mark).map_or("imap", |p| p.logo.as_str());
    let verdict = if !tested {
        String::new()
    } else if passed && sends {
        format!(
            "<p class='mnote ok' role=status>{}Todo correcto. Ya puedes continuar.</p>",
            ui::icon("circle-check")
        )
    } else if passed {
        format!(
            "<p class='mnote warn' role=status>{}Se puede recibir correo, pero no enviar. Puedes corregirlo ahora o continuar y arreglarlo después.</p>",
            ui::icon("triangle-alert")
        )
    } else {
        format!(
            "<p class='mnote warn' role=alert>{}Todavía no se puede leer el buzón. Revisa lo que aparece marcado y vuelve a probar.</p>",
            ui::icon("circle-alert")
        )
    };
    let d = esc(draft);
    let body = format!(
        "<article class=card><div class=wwho>{}<b>{}</b></div>{}{}{verdict}\
         <div class=wacts><a class=btn href='{URL}?paso=3&a={d}'>Cambiar los datos</a>{FORM}<input type=hidden name=op value={}><input type=hidden name=a value='{d}'><button class='{}' data-busy='Comprobando… puede tardar hasta 45 segundos'>{}{}</button></form>{}</div>\
         <p class=mhint>Durante la comprobación no se envía ni se modifica ningún correo.</p></article>{}",
        brand::logo(logo, 28),
        esc(v["address"].as_str().unwrap_or_default()),
        conn(v),
        if tested { checks(&list) } else { String::new() },
        WizardOp::Test,
        if tested { "" } else { "primary" },
        ui::icon("refresh-cw"),
        if tested {
            "Volver a probar"
        } else {
            "Probar conexión"
        },
        if passed {
            format!("<a class='btn primary' href='{URL}?paso=5&a={d}'>Continuar</a>")
        } else {
            String::new()
        },
        if passed && sends && !v["out"].is_null() {
            format!(
                "<details class='card wtest'><summary>Enviar un mensaje de prueba (opcional)</summary>{FORM}<input type=hidden name=op value={}><input type=hidden name=a value='{d}'><p class=mhint>Envía un único correo real con un texto fijo. Solo se manda si escribes el destinatario y lo confirmas.</p><label>Enviar la prueba a<input type=email name=para required maxlength=254 autocapitalize=none></label><label class=wide><input type=checkbox name=confirmar value=si required> Confirmo que quiero enviar este mensaje de prueba</label><button data-busy='Enviando…'>Enviar la prueba</button></form></details>",
                WizardOp::TestMessage
            )
        } else {
            String::new()
        }
    );
    wizard(
        4,
        "Comprueba la conexión",
        "Probamos cada paso por separado para saber exactamente qué falla, si algo falla.",
        notice,
        &body,
    )
}
