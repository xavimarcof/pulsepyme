//! Qué es de verdad un archivo y si conviene fiarse de él: por su contenido, no por su nombre.
use super::*;

pub struct Kind {
    /// Tipo real, deducido del contenido.
    pub mime: &'static str,
    /// Se puede enseñar dentro del navegador sin riesgo.
    pub view: bool,
    /// Es una imagen que puede ir dentro del cuerpo del mensaje.
    pub image: bool,
    /// Motivo de cuarentena; vacío si no hay.
    pub risk: &'static str,
}
const BLOCKED: [&str; 38] = [
    "exe", "scr", "bat", "cmd", "com", "pif", "js", "jse", "vbs", "vbe", "wsf", "wsh", "ps1",
    "msi", "jar", "lnk", "hta", "html", "htm", "xhtml", "svg", "docm", "xlsm", "pptm", "dotm",
    "xlam", "iso", "img", "dll", "apk", "app", "sh", "reg", "cpl", "msc", "url", "chm", "ace",
];
/// Extensión del archivo tal como quedará al descargarlo: se mira el nombre ya saneado,
/// de modo que un punto final o un carácter invisible no esconden un «.bat».
pub fn ext(name: &str) -> String {
    let name: String = name
        .chars()
        .filter(|c| {
            !c.is_control()
                && !c.is_whitespace()
                && !matches!(*c as u32, 0x00AD | 0x034F | 0x061C | 0x115F | 0x1160 | 0x17B4 | 0x17B5 | 0x180B..=0x180F | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x206F | 0x3164 | 0xFE00..=0xFE0F | 0xFEFF | 0xFFA0)
        })
        .collect();
    name.trim_end_matches('.')
        .rsplit_once('.')
        .map(|(_, e)| e.trim().to_ascii_lowercase())
        .filter(|e| e.len() <= 8 && e.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or_default()
}
/// Aviso por el nombre, antes de descargar nada.
pub fn name_risk(name: &str) -> &'static str {
    if BLOCKED.contains(&ext(name).as_str()) {
        "Tipo de archivo bloqueado: puede ejecutar código."
    } else {
        ""
    }
}
/// Nombre seguro para descargar: sin rutas, sin caracteres de control ni de cambio de dirección.
pub fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    let mut out: String = base
        .chars()
        .filter(|c| {
            !c.is_control()
                && !matches!(*c as u32, 0x200B..=0x200F | 0x202A..=0x202E | 0x2066..=0x2069 | 0xFEFF)
                && !matches!(c, '"' | '<' | '>' | ':' | '|' | '?' | '*' | '\\' | '/')
        })
        .collect();
    out = out.trim().trim_matches('.').trim().to_owned();
    if out.chars().count() > 120 {
        let e = ext(&out);
        let stem: String = out.chars().take(110).collect();
        out = if e.is_empty() {
            stem
        } else {
            format!("{stem}.{e}")
        };
    }
    if out.is_empty() {
        "adjunto".into()
    } else {
        out
    }
}
fn zip_kind(data: &[u8]) -> (&'static str, &'static str) {
    let Ok(mut z) = zip::ZipArchive::new(std::io::Cursor::new(data)) else {
        return ("application/zip", "Archivo comprimido ilegible o dañado.");
    };
    let (mut total, mut word, mut sheet, mut slides, mut macros, mut nested) =
        (0u64, false, false, false, false, false);
    let n = z.len();
    if n > 5000 {
        return (
            "application/zip",
            "Archivo comprimido con demasiados elementos.",
        );
    }
    for i in 0..n {
        let Ok(f) = z.by_index_raw(i) else {
            return ("application/zip", "Archivo comprimido ilegible o dañado.");
        };
        total = total.saturating_add(f.size());
        let Ok(name) = f.name().map(|n| n.to_ascii_lowercase()) else {
            return (
                "application/zip",
                "Archivo comprimido con nombres ilegibles.",
            );
        };
        word |= name.starts_with("word/");
        sheet |= name.starts_with("xl/");
        slides |= name.starts_with("ppt/");
        macros |= name.ends_with("vbaproject.bin");
        nested |= name.ends_with(".zip") || BLOCKED.contains(&ext(&name).as_str());
    }
    // Una bomba de compresión declara mucho más de lo que ocupa.
    if total > 300 * 1_048_576
        || (total > 20 * 1_048_576 && total / (data.len() as u64).max(1) > 100)
    {
        return (
            "application/zip",
            "Archivo comprimido con una expansión desproporcionada (posible bomba de compresión).",
        );
    }
    if macros {
        return (
            "application/zip",
            "Documento con macros: puede ejecutar código.",
        );
    }
    if word {
        return (
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
            "",
        );
    }
    if sheet {
        return (
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
            "",
        );
    }
    if slides {
        return (
            "application/vnd.openxmlformats-officedocument.presentationml.presentation",
            "",
        );
    }
    if nested {
        return (
            "application/zip",
            "Archivo comprimido que contiene ejecutables u otros comprimidos.",
        );
    }
    ("application/zip", "")
}
/// Tipo real y riesgos de un archivo, por su contenido. El nombre solo sirve para contrastar.
pub fn inspect(name: &str, data: &[u8]) -> Kind {
    let e = ext(name);
    let head = &data[..data.len().min(1024)];
    let lower = String::from_utf8_lossy(head).to_ascii_lowercase();
    let (mime, mut risk): (&'static str, &'static str) = if data.starts_with(b"%PDF-") {
        ("application/pdf", "")
    } else if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("image/png", "")
    } else if data.starts_with(&[0xFF, 0xD8, 0xFF]) {
        ("image/jpeg", "")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        ("image/gif", "")
    } else if data.len() > 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        ("image/webp", "")
    } else if data.starts_with(b"PK\x03\x04") || data.starts_with(b"PK\x05\x06") {
        zip_kind(data)
    } else if data.starts_with(b"MZ")
        || data.starts_with(b"\x7fELF")
        || data.starts_with(&[0xCF, 0xFA, 0xED, 0xFE])
        || data.starts_with(&[0xCA, 0xFE, 0xBA, 0xBE])
    {
        (
            "application/octet-stream",
            "El contenido es un programa ejecutable.",
        )
    } else if data.starts_with(b"#!") {
        ("text/plain", "El contenido es un guion ejecutable.")
    } else if data.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        (
            "application/octet-stream",
            "Documento de Office antiguo: puede contener macros.",
        )
    } else if data.starts_with(&[0x1F, 0x8B])
        || data.starts_with(b"Rar!")
        || data.starts_with(b"7z\xBC\xAF")
    {
        (
            "application/octet-stream",
            "Archivo comprimido que el CRM no puede inspeccionar.",
        )
    } else if lower.contains("<script")
        || lower.contains("<html")
        || lower.contains("<!doctype html")
        || lower.contains("<svg")
        || lower.contains("<iframe")
    {
        (
            "text/plain",
            "El contenido es una página web o código activo.",
        )
    } else if std::str::from_utf8(data).is_ok() && !data.contains(&0) {
        ("text/plain", "")
    } else if !data.contains(&0) && !data.is_empty() {
        // Texto en otra codificación (ISO-8859-1, Windows-1252).
        ("text/plain", "")
    } else {
        ("application/octet-stream", "")
    };
    if risk.is_empty() {
        risk = name_risk(name);
    }
    // El nombre promete un tipo y el contenido es otro.
    let promised = match e.as_str() {
        "pdf" => Some("application/pdf"),
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "docx" => Some("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
        "xlsx" => Some("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
        "zip" => Some("application/zip"),
        _ => None,
    };
    if risk.is_empty() && promised.is_some_and(|p| p != mime) {
        risk = "El contenido no corresponde al tipo que indica el nombre.";
    }
    let mime = if mime == "text/plain" && e == "csv" {
        "text/csv"
    } else {
        mime
    };
    let image = risk.is_empty()
        && matches!(
            mime,
            "image/png" | "image/jpeg" | "image/gif" | "image/webp"
        );
    Kind {
        mime,
        view: risk.is_empty()
            && (image || matches!(mime, "application/pdf" | "text/plain" | "text/csv")),
        image,
        risk,
    }
}
/// Antivirus opcional (clamd por socket Unix, `CRM_MAIL_CLAMD`). `None` = sin analizar.
/// Un archivo solo consta como analizado si un antivirus real ha respondido.
pub async fn scan(data: &[u8]) -> Option<bool> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let path = env::var_os("CRM_MAIL_CLAMD")?;
    let run = async {
        let mut s = tokio::net::UnixStream::connect(path).await.ok()?;
        s.write_all(b"zINSTREAM\0").await.ok()?;
        for chunk in data.chunks(1 << 16) {
            s.write_all(&(chunk.len() as u32).to_be_bytes())
                .await
                .ok()?;
            s.write_all(chunk).await.ok()?;
        }
        s.write_all(&0u32.to_be_bytes()).await.ok()?;
        let mut out = String::new();
        s.take(4096).read_to_string(&mut out).await.ok()?;
        let out = out.trim_end_matches('\0').trim();
        if out.ends_with("OK") {
            Some(true)
        } else if out.ends_with("FOUND") {
            Some(false)
        } else {
            None
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(30), run)
        .await
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nombres_seguros() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\Windows\\cmd.exe"), "cmd.exe");
        assert_eq!(safe_name("fac\u{202e}fdp.exe"), "facfdp.exe");
        assert_eq!(safe_name("a\r\nb\0.pdf"), "ab.pdf");
        assert_eq!(safe_name("  ..  "), "adjunto");
        let long = safe_name(&format!("{}.pdf", "a".repeat(300)));
        assert!(long.chars().count() <= 120 && long.ends_with(".pdf"));
        // La extensión que cuenta es la del nombre con el que se descargará.
        for hidden in [
            "actualizar.bat.",
            "macro.vbs\u{200b}",
            "abrir.hta\u{202e}",
            "instalar.cmd..",
            "nota.js ",
            "x.EXE\u{feff}.",
        ] {
            assert!(!name_risk(hidden).is_empty(), "{hidden:?}");
        }
        assert!(name_risk("informe final.pdf").is_empty());
        assert_eq!(ext("informe final.v2.PDF"), "pdf");
    }
    #[test]
    fn contenido_real_frente_al_nombre() {
        assert!(inspect("factura.pdf", b"%PDF-1.4 ...").view);
        assert_eq!(
            inspect("factura.pdf", b"MZ\x90\0").risk,
            "El contenido es un programa ejecutable."
        );
        assert!(!inspect("factura.pdf.exe", b"%PDF-1.4").risk.is_empty());
        assert!(
            !inspect("foto.png", b"<html><script>alert(1)</script>")
                .risk
                .is_empty()
        );
        assert!(!inspect("doc.html", b"hola").risk.is_empty());
        assert!(!inspect("nota.pdf", b"solo texto").risk.is_empty());
        assert!(inspect("datos.csv", b"a;b\n1;2\n").view);
        assert_eq!(inspect("datos.csv", b"a;b\n1;2\n").mime, "text/csv");
        assert!(inspect("foto.jpg", &[0xFF, 0xD8, 0xFF, 0xE0]).image);
        assert!(!inspect("x.svg", b"<svg onload=alert(1)>").risk.is_empty());
    }
    #[test]
    fn comprimidos() {
        use std::io::Write;
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated);
            z.start_file("ceros.bin", o).unwrap();
            let block = vec![0u8; 1 << 20];
            for _ in 0..64 {
                z.write_all(&block).unwrap();
            }
            z.finish().unwrap();
        }
        let bomb = buf.into_inner();
        assert!(bomb.len() < 1 << 20);
        assert!(inspect("fotos.zip", &bomb).risk.contains("expansión"));
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut buf);
            let o = zip::write::SimpleFileOptions::default();
            z.start_file("[Content_Types].xml", o).unwrap();
            z.write_all(b"<Types/>").unwrap();
            z.start_file("word/document.xml", o).unwrap();
            z.write_all(b"<w:document/>").unwrap();
            z.finish().unwrap();
        }
        let docx = buf.into_inner();
        let k = inspect("contrato.docx", &docx);
        assert!(k.risk.is_empty() && !k.view && k.mime.ends_with("wordprocessingml.document"));
        assert!(!inspect("contrato.docx", b"PK\x03\x04roto").risk.is_empty());
    }
}
