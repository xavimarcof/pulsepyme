//! Logotipos de proveedores: un único registro y un único componente para todo el CRM.
//!
//! Los archivos son locales (`src/ui/logos`, procedencia en docs/logotipos.md) y se sirven desde
//! el propio CRM como imágenes: nunca se enlaza a servidores ajenos. Una clave desconocida
//! enseña un icono del sistema.
use super::*;

pub struct Logo {
    pub key: &'static str,
    pub mime: &'static str,
    pub light: &'static [u8],
    /// Versión para el tema oscuro, si la clara no se ve en él.
    pub dark: Option<&'static [u8]>,
}
/// Generado por `tests/logos/generar.py` a partir de `logos.json`.
const LOGOS: &[Logo] = include!("ui/logos.inc");

/// Varias claves pueden compartir marca.
fn alias(key: &str) -> &str {
    match key {
        "microsoft-oauth" => "microsoft",
        "otro" | "" => "imap",
        "codex" | "responses" | "chatgpt" => "openai",
        k => k,
    }
}
pub fn find(key: &str) -> Option<&'static Logo> {
    let key = alias(key);
    LOGOS.iter().find(|l| l.key == key)
}
/// Logotipo del proveedor como imagen decorativa: el nombre va siempre escrito al lado.
pub fn logo(key: &str, px: u16) -> String {
    let Some(l) = find(key) else {
        return format!(
            "<span class='logo neutral' style='--s:{px}px'>{}</span>",
            ui::icon("plug")
        );
    };
    let img = |dark: bool, class: &str| {
        format!(
            "<img{class} src='/crm/app/logo-{}{}' alt='' width={px} height={px} decoding=async>",
            l.key,
            if dark { "-oscuro" } else { "" }
        )
    };
    format!(
        "<span class=logo style='--s:{px}px'>{}</span>",
        if l.dark.is_some() {
            format!("{}{}", img(false, " class=day"), img(true, " class=night"))
        } else {
            img(false, "")
        }
    )
}
/// Logotipo seguido del nombre.
pub fn tag(key: &str, name: &str) -> String {
    format!(
        "<span class=brandtag>{}{}</span>",
        logo(key, 18),
        web::esc(name)
    )
}
/// `/crm/app/logo-<clave>[-oscuro]`
pub fn serve(name: &str) -> Option<Response> {
    let key = name.strip_prefix("logo-")?;
    let (l, bytes) = match key.strip_suffix("-oscuro").and_then(find) {
        Some(l) => (l, l.dark?),
        None => {
            let l = LOGOS.iter().find(|l| l.key == key)?;
            (l, l.light)
        }
    };
    // Abierto a solas, un SVG tampoco ejecuta nada: la CSP general no admite guiones aquí.
    Some(([("content-type", l.mime)], bytes).into_response())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn registro_completo_y_sin_nada_activo() {
        for key in "gmail google workspace google-calendar gemini microsoft outlook microsoft365 microsoft-calendar hostinger icloud yahoo zoho proton ionos ovh aruba gmx aol fastmail openai anthropic claude deepseek mistral xai grok openrouter qwen meta groq kimi moonshot zai zhipu minimax cohere perplexity huggingface together cerebras ollama lmstudio llamacpp whatsapp make n8n zapier mcp imap servidor"
            .split(' ')
        {
            assert!(find(key).is_some(), "falta {key}");
        }
        for l in LOGOS {
            for b in std::iter::once(l.light).chain(l.dark) {
                assert!(!b.is_empty() && b.len() <= 24_000, "{}", l.key);
                if l.mime == "image/svg+xml" {
                    let t = String::from_utf8_lossy(b).to_lowercase();
                    for bad in [
                        "<script",
                        "foreignobject",
                        "javascript:",
                        "onload",
                        "http://",
                        "<!entity",
                        "@import",
                    ] {
                        assert!(
                            !t.replace("http://www.w3.org/", "").contains(bad),
                            "{}: {bad}",
                            l.key
                        );
                    }
                }
            }
        }
    }
    #[test]
    fn desconocido_no_rompe() {
        assert!(logo("no-existe", 24).contains("neutral"));
        assert!(serve("logo-no-existe").is_none());
        assert!(serve("icon192.png").is_none());
    }
}
