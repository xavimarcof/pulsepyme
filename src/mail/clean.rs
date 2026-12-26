//! Todo correo es contenido externo y potencialmente hostil. Aquí se prepara para
//! mostrarlo: extracto limpio para el listado, texto para buscar, HTML saneado para el
//! marco aislado de lectura y texto plano con enlaces.
//!
//! El original no se modifica nunca: estas funciones solo producen vistas.
use super::store::{Att, fold};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn entity(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        return char::from_u32(code).filter(|c| *c != '\0');
    }
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" => '\'',
        "nbsp" | "ensp" | "emsp" | "thinsp" => ' ',
        "aacute" => 'á',
        "eacute" => 'é',
        "iacute" => 'í',
        "oacute" => 'ó',
        "uacute" => 'ú',
        "Aacute" => 'Á',
        "Eacute" => 'É',
        "Iacute" => 'Í',
        "Oacute" => 'Ó',
        "Uacute" => 'Ú',
        "ntilde" => 'ñ',
        "Ntilde" => 'Ñ',
        "uuml" => 'ü',
        "Uuml" => 'Ü',
        "ccedil" => 'ç',
        "Ccedil" => 'Ç',
        "agrave" => 'à',
        "egrave" => 'è',
        "ograve" => 'ò',
        "iquest" => '¿',
        "iexcl" => '¡',
        "euro" => '€',
        "copy" => '©',
        "reg" => '®',
        "trade" => '™',
        "laquo" => '«',
        "raquo" => '»',
        "ndash" => '–',
        "mdash" => '—',
        "hellip" => '…',
        "lsquo" | "rsquo" => '\'',
        "ldquo" | "rdquo" => '"',
        "bull" | "middot" => '·',
        "deg" => '°',
        "ordm" => 'º',
        "ordf" => 'ª',
        "zwnj" | "zwj" | "shy" => '\u{200c}',
        _ => return None,
    })
}
fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[1..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '#'))
            .map(|e| e + 1)
            .unwrap_or(rest.len());
        match entity(&rest[1..end]) {
            Some(c) if end > 1 => {
                out.push(c);
                rest = &rest[end..];
                rest = rest.strip_prefix(';').unwrap_or(rest);
            }
            _ => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}
/// Texto legible de un HTML: sin etiquetas, estilos ni guiones, con saltos de línea en
/// los bloques. Solo se usa para extractos y búsquedas; siempre se escapa al mostrarlo.
pub fn html_text(html: &str) -> String {
    let mut out = String::with_capacity(html.len() / 3);
    let mut rest = html;
    let mut skip: Option<&str> = None;
    while let Some(i) = rest.find('<') {
        if skip.is_none() {
            out.push_str(&rest[..i]);
        }
        rest = &rest[i..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |e| &rest[e + 3..]);
            continue;
        }
        let Some(end) = rest.find('>') else {
            rest = "";
            break;
        };
        let tag = &rest[1..end];
        rest = &rest[end + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if let Some(s) = skip {
            if closing && name == s {
                skip = None
            }
            continue;
        }
        match name.as_str() {
            "style" | "script" | "head" | "title" | "svg" | "noscript" | "template" if !closing => {
                skip = Some(match name.as_str() {
                    "style" => "style",
                    "script" => "script",
                    "head" => "head",
                    "title" => "title",
                    "svg" => "svg",
                    "noscript" => "noscript",
                    _ => "template",
                })
            }
            "br" | "p" | "div" | "tr" | "li" | "h1" | "h2" | "h3" | "h4" | "h5" | "h6"
            | "table" | "blockquote" | "hr" | "section" | "article" | "ul" | "ol" => out.push('\n'),
            "td" | "th" => out.push(' '),
            _ => {}
        }
        // La cita de la respuesta anterior se marca para poder recortarla en el extracto.
        if !closing
            && (name == "blockquote"
                || (name == "div"
                    && (tag.contains("gmail_quote")
                        || tag.contains("yahoo_quoted")
                        || tag.contains("moz-cite-prefix")
                        || tag.contains("OutlookMessageHeader")
                        || tag.contains("divRplyFwdMsg"))))
        {
            out.push_str("\n\x02\n");
        }
    }
    if skip.is_none() {
        out.push_str(rest);
    }
    decode(&out)
}
/// Caracteres invisibles con los que las campañas rellenan el «preheader».
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{200b}'..='\u{200f}'
            | '\u{2060}'..='\u{2064}'
            | '\u{feff}'
            | '\u{00ad}'
            | '\u{034f}'
            | '\u{061c}'
            | '\u{180e}'
            | '\u{2800}'
            | '\u{3164}'
            | '\u{115f}'
            | '\u{1160}'
            | '\u{17b4}'
            | '\u{17b5}'
    )
}
fn quote_start(line: &str) -> bool {
    let l = fold(line.trim());
    line.starts_with('>')
        || line.contains('\x02')
        || (l.starts_with("el ") && (l.ends_with("escribio:") || l.contains(" escribio:")))
        || (l.starts_with("on ") && l.ends_with("wrote:"))
        || (l.starts_with("le ") && l.ends_with("a ecrit :"))
        || l.starts_with("-----original message")
        || l.starts_with("-----mensaje original")
        || l.starts_with("---------- forwarded message")
        || l.starts_with("---------- mensaje reenviado")
        || l.starts_with("________________________________")
        || (l.starts_with("de:") && l.contains('@'))
        || (l.starts_with("from:") && l.contains('@'))
        || l.starts_with("enviado el:")
        || l.starts_with("sent:")
}
fn signature_start(line: &str) -> bool {
    let l = fold(line.trim());
    line.trim_end_matches(['\r', '\n']) == "-- "
        || line.trim() == "--"
        || l.starts_with("enviado desde mi ")
        || l.starts_with("sent from my ")
        || l.starts_with("enviado desde outlook")
        || l.starts_with("obtener outlook para")
        || l.starts_with("get outlook for")
}
fn legal_start(line: &str) -> bool {
    let l = fold(line.trim());
    [
        "aviso legal",
        "aviso de confidencialidad",
        "confidencialidad:",
        "este mensaje y sus",
        "este mensaje y los",
        "este correo electronico y",
        "este correo y sus",
        "la informacion contenida en este",
        "antes de imprimir",
        "no imprimas este",
        "this email and any",
        "this message and any",
        "this e-mail and any",
        "confidentiality notice",
        "disclaimer",
        "en cumplimiento de",
        "de conformidad con",
        "de acuerdo con lo establecido",
        "informacion basica sobre proteccion de datos",
        "proteccion de datos:",
        "le informamos que sus datos",
        "sus datos personales",
        "si no desea recibir",
        "para darte de baja",
        "para darse de baja",
        "unsubscribe",
        "cancelar suscripcion",
        "darse de baja",
        "ver en el navegador",
        "view in browser",
        "ver este correo en",
        "view this email in",
        "si no ves correctamente",
        "no puedes ver este",
    ]
    .iter()
    .any(|p| l.starts_with(p))
}
fn is_url(word: &str) -> bool {
    let w = word.trim_start_matches(['(', '<', '[', '"', '\'']);
    let l = w.to_ascii_lowercase();
    l.starts_with("http://")
        || l.starts_with("https://")
        || l.starts_with("www.")
        || l.starts_with("mailto:")
        || l.starts_with("cid:")
}
/// Línea de contacto de una firma: «Tel. 600 000 000», «Móvil: …», un teléfono suelto.
fn contact_line(line: &str) -> bool {
    let l = fold(line.trim());
    let digits = l.chars().filter(char::is_ascii_digit).count();
    if digits < 6 {
        return false;
    }
    [
        "tel.", "tel:", "tel ", "tlf", "telf", "telefono", "movil", "phone", "mobile", "m. ",
        "t. ", "m: ", "t: ", "fax",
    ]
    .iter()
    .any(|p| l.starts_with(p))
        || (digits >= 9
            && l.chars().all(|c| {
                c.is_ascii_digit() || matches!(c, ' ' | '+' | '(' | ')' | '-' | '.' | '/')
            }))
}
/// Los proveedores dan a veces el extracto en una sola línea, con la cita y la firma a
/// continuación del texto. Devuelve la parte que la persona escribió.
fn inline_cut(line: &str) -> &str {
    // Plegado carácter a carácter para que las posiciones coincidan con las del original.
    let folded: String = line
        .chars()
        .map(|c| fold(c.encode_utf8(&mut [0; 4])).chars().next().unwrap_or(c))
        .collect();
    let chars: Vec<char> = folded.chars().collect();
    let find = |pat: &str, from: usize| -> Option<usize> {
        let p: Vec<char> = pat.chars().collect();
        (from..chars.len().saturating_sub(p.len()).saturating_add(1))
            .find(|i| chars[*i..].starts_with(&p))
    };
    let rfind = |pat: &str, before: usize| -> Option<usize> {
        let p: Vec<char> = pat.chars().collect();
        (0..before.min(chars.len()))
            .rev()
            .find(|i| chars[*i..].starts_with(&p))
    };
    let mut cut = chars.len();
    // «El lun, 3 feb 2025 a las 10:00, Ana <ana@…> escribió:» y equivalentes.
    for (end, start) in [
        ("escribio:", "el "),
        ("wrote:", "on "),
        ("a ecrit :", "le "),
    ] {
        if let Some(e) = find(end, 0) {
            let from = e.saturating_sub(200);
            let mut at = None;
            let mut i = e;
            while let Some(s) = rfind(start, i) {
                if s < from {
                    break;
                }
                if s == 0 || chars[s - 1].is_whitespace() {
                    at = Some(s);
                    // La más cercana que vaya seguida de día o número es la buena.
                    let next = chars.get(s + start.len()).copied().unwrap_or(' ');
                    let rest: String = chars[s + start.len()..e.min(s + start.len() + 3)]
                        .iter()
                        .collect();
                    if next.is_ascii_digit()
                        || [
                            "lun", "mar", "mie", "jue", "vie", "sab", "dom", "mon", "tue", "wed",
                            "thu", "fri", "sat", "sun",
                        ]
                        .contains(&rest.as_str())
                    {
                        break;
                    }
                }
                i = s;
            }
            cut = cut.min(at.unwrap_or(e));
        }
    }
    for pat in [
        "-----mensaje original",
        "-----original message",
        "----- mensaje original",
        "----- original message",
        "---------- forwarded message",
        "---------- mensaje reenviado",
        "________________",
        " enviado el:",
        " -- ",
        " > ",
        " >> ",
        "enviado desde mi ",
        "sent from my ",
        "enviado desde outlook",
        "obtener outlook para",
        "get outlook for",
        "aviso legal",
        "aviso de confidencialidad",
        "este mensaje y sus",
        "este mensaje y los",
        "este correo electronico y",
        "this email and any",
        "this message and any",
        "confidentiality notice",
        "para darse de baja",
        "para darte de baja",
        "darse de baja",
        "unsubscribe",
        "ver en el navegador",
        "view in browser",
        " tel. ",
        " tel: ",
        " tlf",
        " telf",
        " movil: ",
    ] {
        if let Some(i) = find(pat, 0) {
            // «De: … Enviado el:» empieza en el «De:».
            let i = if pat == " enviado el:" {
                rfind(" de:", i).filter(|d| i - d < 160).unwrap_or(i)
            } else {
                i
            };
            cut = cut.min(i);
        }
    }
    if cut >= chars.len() {
        return line;
    }
    let end = line.char_indices().nth(cut).map_or(line.len(), |x| x.0);
    line[..end].trim_end()
}
/// Extracto para el listado: una o dos líneas de lo que la persona escribió de verdad.
/// Quita enlaces, cadenas de seguimiento, citas, firmas, avisos legales y relleno.
pub fn snippet(subject: &str, text: &str, html: &str) -> String {
    let from_html;
    let source = if text.trim().chars().count() >= 12 || html.is_empty() {
        text
    } else {
        from_html = html_text(html);
        &from_html
    };
    let single = source.trim().lines().nth(1).is_none();
    let subject = fold(subject.trim());
    // Cada línea útil, y dónde empieza el párrafo en curso (para retirar una firma).
    let mut parts: Vec<String> = Vec::new();
    let mut para = 0;
    let mut size = 0;
    let mut last = String::new();
    for raw in source.lines().take(400) {
        let line: String = raw.chars().filter(|c| !invisible(*c)).collect();
        let line = line.replace('\u{a0}', " ");
        let line = if single {
            inline_cut(&line).to_owned()
        } else {
            line
        };
        if quote_start(&line) {
            if parts.is_empty() && line.starts_with('>') {
                continue;
            }
            break;
        }
        if signature_start(&line) || (legal_start(&line) && !parts.is_empty()) {
            break;
        }
        if legal_start(&line) {
            continue;
        }
        // Firma sin separador: nombre y cargo seguidos de una línea de contacto. Se retira
        // el bloque si es corto y queda texto antes.
        if !single && contact_line(&line) && !parts.is_empty() {
            if para > 0 && parts.len() - para <= 3 {
                parts.truncate(para);
            }
            break;
        }
        let mut words = Vec::new();
        for w in line.split_whitespace() {
            // Enlaces, imágenes incrustadas y cadenas sin espacios (seguimiento) fuera.
            if is_url(w)
                || w.chars().count() > 40
                || w.starts_with("[image:")
                || w.starts_with("[cid:")
            {
                continue;
            }
            if w.chars()
                .all(|c| matches!(c, '-' | '_' | '=' | '*' | '|' | '~' | '#' | '·' | '.'))
                && w.len() > 2
            {
                continue;
            }
            words.push(w);
        }
        if words.is_empty() {
            if line.trim().is_empty() {
                para = parts.len();
            }
            continue;
        }
        let clean = words.join(" ");
        let key = fold(&clean);
        // Sin repetir el asunto ni la línea anterior.
        if key == subject || key == last {
            continue;
        }
        last = key;
        size += clean.chars().count() + 1;
        parts.push(clean);
        if size >= 220 {
            break;
        }
    }
    let out = parts.join(" ");
    if out.chars().count() > 200 {
        let cut: String = out.chars().take(200).collect();
        let cut = cut
            .rsplit_once(' ')
            .map_or(cut.as_str(), |p| p.0)
            .to_owned();
        return format!("{}…", cut.trim_end_matches([',', ';', ':', '.']));
    }
    out
}
/// Tope del texto de búsqueda por mensaje. Vive en disco, no en memoria.
const SEARCH: usize = 32_000;
/// Texto normalizado para el buscador (asunto, personas y contenido), acotado.
pub fn search_text(subject: &str, people: &str, text: &str, html: &str) -> String {
    let from_html;
    let body = if text.trim().is_empty() && !html.is_empty() {
        from_html = html_text(html);
        &from_html
    } else {
        text
    };
    let mut out = fold(&format!("{subject}\n{people}\n"));
    let mut size = out.len();
    for w in body.split_whitespace() {
        if is_url(w) || w.len() > 60 {
            continue;
        }
        let w = fold(w);
        size += w.len() + 1;
        if size > SEARCH {
            break;
        }
        out.push_str(&w);
        out.push(' ');
    }
    out
}

/// Nombre de máquina de una dirección web, en minúsculas.
///
/// Se lee como la leería un navegador: sin tabuladores ni saltos de línea, con la barra
/// invertida como separador de ruta y sin distinguir mayúsculas en el esquema.
pub fn host(url: &str) -> Option<String> {
    let url: String = url
        .trim()
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let low = url.to_ascii_lowercase();
    let skip = if low.starts_with("https://") {
        8
    } else if low.starts_with("http://") {
        7
    } else {
        return None;
    };
    let authority = url[skip..].split(['/', '?', '#', '\\']).next()?;
    let host = authority.rsplit('@').next()?;
    let host = if host.starts_with('[') {
        host.split(']').next()?.trim_start_matches('[')
    } else {
        host.split(':').next()?
    };
    (!host.is_empty()).then(|| host.trim_end_matches('.').to_lowercase())
}
/// Destinos que nunca se cargan ni se enlazan: la propia máquina, redes privadas y
/// nombres internos. Evita que un correo haga que el navegador llame a servicios internos.
pub fn internal(host: &str) -> bool {
    let h = host;
    // Lo que no es un nombre ASCII corriente puede acabar siendo otra máquina cuando el
    // navegador lo normaliza (cifras de otros alfabetos, codificación con %, espacios).
    if !h
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':'))
    {
        return true;
    }
    if h == "localhost"
        || h.ends_with(".localhost")
        || h.ends_with(".local")
        || h.ends_with(".internal")
        || h.ends_with(".lan")
        || h.ends_with(".home")
        || h.ends_with(".ts.net")
        || h.ends_with(".arpa")
        || !h.contains('.')
        || h.contains(':')
    {
        return true;
    }
    // Direcciones IP escritas como tales, en cualquiera de sus formas numéricas.
    h.split('.')
        .all(|p| !p.is_empty() && (p.chars().all(|c| c.is_ascii_digit()) || p.starts_with("0x")))
}
/// ¿Es la máquina del propio CRM? El mensaje se pinta dentro del CRM, así que una imagen que
/// apuntara a él viajaría con la sesión de quien lo lee. Nada de un correo se carga desde el
/// propio CRM, salvo las imágenes incrustadas que el saneado reescribe a su ruta.
fn own(h: &str) -> bool {
    static OWN: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    let me = OWN.get_or_init(|| {
        std::env::var("CRM_ORIGIN")
            .ok()
            .and_then(|o| host(&o))
            .map(|h| h.split(':').next().unwrap_or_default().to_owned())
            .unwrap_or_default()
    });
    !me.is_empty() && (h == me || h.split(':').next() == Some(me.as_str()))
}
/// ¿Se puede cargar sola una imagen de esta máquina cuando la persona pide verlas?
fn loadable(h: &str) -> bool {
    !internal(h) && !own(h)
}
/// Dos últimas etiquetas del nombre (aproximación al dominio registrable).
fn site(host: &str) -> String {
    let parts: Vec<&str> = host.split('.').collect();
    let n = parts.len();
    let take = if n >= 3 && parts[n - 1].len() == 2 && parts[n - 2].len() <= 3 {
        3
    } else {
        2
    };
    parts[n.saturating_sub(take)..].join(".")
}
/// ¿El texto de un enlace aparenta un sitio distinto del que abre?
fn misleading(text: &str, href: &str) -> bool {
    let Some(target) = host(href) else {
        return false;
    };
    if target.starts_with("xn--") || target.contains(".xn--") || href.contains('@') {
        return true;
    }
    let shown = text.trim().to_ascii_lowercase();
    let shown = shown.split_whitespace().find(|w| {
        w.contains('.') && !w.ends_with('.') && w.chars().any(|c| c.is_ascii_alphabetic())
    });
    let Some(word) = shown else {
        return false;
    };
    let word = word.trim_matches(|c: char| {
        !c.is_ascii_alphanumeric() && c != '/' && c != ':' && c != '.' && c != '-'
    });
    let claimed = host(word).or_else(|| host(&format!("https://{word}")));
    let Some(claimed) = claimed else {
        return false;
    };
    // Solo cuenta si lo mostrado parece de verdad un dominio (acaba en un sufijo de letras).
    let tld_ok = claimed
        .rsplit('.')
        .next()
        .is_some_and(|t| (2..=12).contains(&t.len()) && t.chars().all(|c| c.is_ascii_alphabetic()));
    tld_ok && site(&claimed) != site(&target)
}

pub struct Safe {
    /// Documento completo para el marco aislado.
    pub html: String,
    /// Imágenes externas que el mensaje quiere cargar.
    pub remote: usize,
    /// Enlaces cuyo texto no coincide con su destino.
    pub suspicious: usize,
}
const FRAME_CSS: &str = "html{background:#fff;color:#1b2333;font:15px/1.55 -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;overflow-wrap:anywhere;-webkit-text-size-adjust:100%}body{margin:0;padding:4px 2px 12px}img{max-width:100%;height:auto}table{max-width:100%}td,th{overflow-wrap:anywhere}tr:has(>:nth-child(4))>*{overflow-wrap:break-word}a{color:#0b614e}blockquote{margin:8px 0 8px 4px;padding-left:12px;border-left:3px solid #d0d5dd;color:#475467}pre{white-space:pre-wrap}details.mos-q{margin-top:12px}details.mos-q>summary{display:inline-block;cursor:pointer;list-style:none;font:600 12px/1 system-ui,sans-serif;color:#475467;background:#eef1f6;border-radius:999px;padding:7px 12px}details.mos-q>summary::-webkit-details-marker{display:none}details.mos-q[open]>summary{margin-bottom:10px}a.mos-warn{outline:2px dashed #b54708;outline-offset:2px;border-radius:2px}a.mos-warn::after{content:' ⚠ destino distinto';font:600 11px system-ui,sans-serif;color:#b54708}img.mos-off{display:none}img:not([src]){display:inline-block;box-sizing:border-box;width:auto!important;height:auto!important;max-width:100%;padding:5px 8px;border:1px dashed #cfd4dc;border-radius:6px;background:#f5f6f8;color:#667085;font:12px/1.4 system-ui,sans-serif;vertical-align:middle}img:not([src]):not([alt]),img:not([src])[alt=''],img:not([src])[width='1'],img:not([src])[height='1']{display:none}";
/// Etiquetas abiertas a la vez. El boletín más enrevesado no llega a la mitad.
const DEEP: usize = 500;
/// Las que se cierran solas: no pueden quedar unas dentro de otras.
const ALONE: [&str; 28] = [
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr", "p", "li", "dt", "dd", "tr", "td", "th", "tbody", "thead", "tfoot", "colgroup",
    "option", "html", "body",
];
/// ¿Tiene demasiadas etiquetas unas dentro de otras? Quien las lee después da una vuelta a todas las abiertas
/// por cada una: medio mega de «<div>» tenía parado el CRM casi tres minutos.
fn deep(html: &str) -> bool {
    let mut open: HashMap<String, usize> = HashMap::new();
    let mut total = 0;
    for tag in html.split('<').skip(1) {
        let (closes, tag) = match tag.strip_prefix('/') {
            Some(t) => (true, t),
            None => (false, tag),
        };
        let name = tag.chars().take(20);
        let name: String = name.take_while(char::is_ascii_alphanumeric).collect();
        let name = name.to_ascii_lowercase();
        // «1 <2» no es una etiqueta: empiezan por una letra.
        let letter = name.starts_with(|c: char| c.is_ascii_alphabetic());
        if !letter || ALONE.contains(&name.as_str()) {
            continue;
        }
        let n = open.entry(name).or_default();
        if !closes {
            *n += 1;
            total += 1;
        } else if *n > 0 {
            *n -= 1;
            total -= 1;
        }
        if total > DEEP {
            return true;
        }
    }
    false
}
/// Atributos en una sola etiqueta con los que un correo ya no es un correo.
const CROWD: usize = 500;
/// ¿Hay una etiqueta con una multitud de atributos? Quien la lee compara cada uno con todos los anteriores.
fn crowded(html: &str) -> bool {
    let b = html.as_bytes();
    let space = |c: u8| c.is_ascii_whitespace() || c == b'/';
    // Se mira desde cada «<», porque dentro de un estilo o de unas comillas también los hay. Si eso obliga a
    // dar muchas vueltas a lo mismo, tampoco es un correo.
    let mut left = b.len() * 20;
    for (at, _) in html.match_indices('<') {
        let mut i = at + 1;
        if !b.get(i).is_some_and(u8::is_ascii_alphabetic) {
            continue;
        }
        while i < b.len() && !space(b[i]) && b[i] != b'>' {
            i += 1;
        }
        let mut n = 0;
        loop {
            while i < b.len() && space(b[i]) {
                i += 1;
            }
            if i >= b.len() || b[i] == b'>' {
                break;
            }
            n += 1;
            if n > CROWD {
                return true;
            }
            i += 1;
            while i < b.len() && !space(b[i]) && !matches!(b[i], b'>' | b'=') {
                i += 1;
            }
            let mut v = i;
            while v < b.len() && b[v].is_ascii_whitespace() {
                v += 1;
            }
            if b.get(v) != Some(&b'=') {
                continue;
            }
            v += 1;
            while v < b.len() && b[v].is_ascii_whitespace() {
                v += 1;
            }
            i = match b.get(v) {
                Some(q @ (b'"' | b'\'')) => {
                    let end = b[v + 1..].iter().position(|c| c == q);
                    end.map_or(b.len(), |e| v + e + 2)
                }
                _ => {
                    let end = b[v.min(b.len())..]
                        .iter()
                        .position(|c| c.is_ascii_whitespace() || *c == b'>');
                    end.map_or(b.len(), |e| v + e)
                }
            };
        }
        let Some(rest) = left.checked_sub(i - at) else {
            return true;
        };
        left = rest;
    }
    false
}
/// HTML de un correo listo para el marco aislado. Sin guiones, formularios, marcos ni
/// objetos; los enlaces abren en otra pestaña sin referencia; las imágenes incrustadas
/// se sirven desde el CRM y las externas solo se cargan si `images` es verdadero (y aun
/// así es la política de contenido del marco la que las deja pasar). De uno con demasiadas etiquetas
/// unas dentro de otras, o con una llena de atributos, queda el texto.
pub fn safe_html(html: &str, msg: u64, atts: &[Att], images: bool) -> Safe {
    let html = if deep(html) || crowded(html) {
        let text = html_text(html);
        let lines = text.lines().map(str::trim);
        let lines: Vec<&str> = lines.filter(|l| !["", "\x02"].contains(l)).collect();
        Cow::Owned(format!("<pre>{}</pre>", esc(&lines.join("\n"))))
    } else {
        Cow::Borrowed(html)
    };
    let cids: HashMap<String, usize> = atts
        .iter()
        .enumerate()
        .filter(|(_, a)| !a.cid.is_empty())
        .map(|(i, a)| (a.cid.trim_matches(|c| c == '<' || c == '>').to_owned(), i))
        .collect();
    let remote = Arc::new(AtomicUsize::new(0));
    let counter = remote.clone();
    let mut b = ammonia::Builder::default();
    b.add_tags([
        "font", "tfoot", "center", "style", "u", "s", "big", "section", "main", "address", "label",
    ])
    .rm_tags(["map", "area"])
    .rm_clean_content_tags(["style"])
    .add_clean_content_tags([
        "title", "noscript", "template", "svg", "math", "object", "embed", "iframe", "frame",
        "frameset", "applet", "audio", "video", "canvas", "form", "select", "textarea", "button",
        "input", "dialog", "link", "meta", "base", "head",
    ])
    .add_generic_attributes([
        "style",
        "class",
        "id",
        "align",
        "valign",
        "bgcolor",
        "width",
        "height",
        "border",
        "cellpadding",
        "cellspacing",
        "color",
        "face",
        "size",
        "dir",
        "lang",
        "title",
        "role",
        "background",
        "nowrap",
    ])
    .add_tag_attributes("img", ["src", "alt", "width", "height", "align", "border"])
    .add_tag_attributes("a", ["href", "name"])
    .add_tag_attributes("td", ["colspan", "rowspan"])
    .add_tag_attributes("th", ["colspan", "rowspan"])
    .add_tag_attributes("blockquote", ["type"])
    .url_schemes(HashSet::from(["http", "https", "mailto", "cid", "data"]))
    .link_rel(Some("noopener noreferrer nofollow"))
    .set_tag_attribute_value("a", "target", "_blank")
    .strip_comments(true)
    .attribute_filter(move |element, attribute, value| {
        let v = value.trim();
        let low = v.to_ascii_lowercase();
        match (element, attribute) {
            ("img", "src") => {
                if let Some(cid) = low.strip_prefix("cid:") {
                    let key = &v[v.len() - cid.len()..];
                    return cids
                        .get(key)
                        .map(|i| Cow::Owned(format!("/crm/buzon/m/{msg}/i/{i}")));
                }
                if low.starts_with("data:image/png;base64,")
                    || low.starts_with("data:image/jpeg;base64,")
                    || low.starts_with("data:image/gif;base64,")
                    || low.starts_with("data:image/webp;base64,")
                {
                    return (v.len() <= 400_000).then_some(Cow::Borrowed(value));
                }
                match host(v) {
                    Some(h) if low.starts_with("https://") && loadable(&h) => {
                        counter.fetch_add(1, Ordering::Relaxed);
                        images.then_some(Cow::Borrowed(value))
                    }
                    // Sin cifrar, internas o con otro esquema: no se cargan nunca.
                    _ => None,
                }
            }
            (_, "background") => match host(v) {
                Some(h) if images && low.starts_with("https://") && loadable(&h) => {
                    Some(Cow::Borrowed(value))
                }
                _ => None,
            },
            ("a", "href") => {
                if low.starts_with("mailto:") {
                    return Some(Cow::Borrowed(value));
                }
                match host(v) {
                    Some(h) if !internal(&h) => Some(Cow::Borrowed(value)),
                    _ => None,
                }
            }
            // Un estilo nunca trae nada de fuera salvo imágenes https públicas, y solo
            // cuando la persona ha pedido verlas.
            (_, "style") => Some(Cow::Owned(css(v, images))),
            _ => Some(Cow::Borrowed(value)),
        }
    });
    let clean = style_blocks(&b.clean(&html).to_string(), images);
    let (clean, suspicious) = mark_links(&clean);
    let clean = fold_quote(&clean);
    Safe {
        html: format!(
            "<!doctype html><html lang=es><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><meta name=referrer content=no-referrer><meta name=color-scheme content='light only'><title>Mensaje</title><style>{FRAME_CSS}</style><body>{clean}</body></html>"
        ),
        remote: remote.load(Ordering::Relaxed),
        suspicious,
    }
}
/// Funciones de CSS que pueden cargar un recurso.
const LOADERS: [&str; 6] = [
    "url(",
    "image-set(",
    "image(",
    "cross-fade(",
    "element(",
    "src(",
];
/// Lo que en un estilo trae otro o ejecuta algo, y lo que se pone en su sitio.
const ACTIVE: [(&str, &str); 6] = [
    ("@import", "@x-none_"),
    ("expression(", "none("),
    ("-moz-binding", "x-none_"),
    ("behavior", "x-none_"),
    ("javascript:", "none:"),
    ("vbscript:", "none:"),
];
/// ¿Se puede cargar esta dirección de un `url(...)` cuando se piden las imágenes?
fn css_target_ok(arg: &str) -> bool {
    let v = arg.trim().trim_matches(['"', '\'']).trim();
    let low = v.to_ascii_lowercase();
    if ["png", "jpeg", "gif", "webp"]
        .iter()
        .any(|k| low.starts_with(&format!("data:image/{k};base64,")))
    {
        return v.len() <= 400_000 && !v.contains(['(', ')', '"', '\'']);
    }
    low.starts_with("https://")
        && !v.contains(['(', ')', '"', '\'', ' ', '<', '>'])
        && host(v).is_some_and(|h| loadable(&h))
}
/// Deshace las secuencias de escape de CSS (`\\72`, `\\l`) igual que el navegador, para que
/// el filtro vea lo mismo que él. El resultado no lleva barras invertidas, caracteres de
/// control ni `<` (que podría cerrar el bloque `<style>` donde se escribe).
fn css_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        let c = if c == '\\' {
            let mut hex = String::new();
            while hex.len() < 6 && it.peek().is_some_and(|h| h.is_ascii_hexdigit()) {
                hex.push(it.next().unwrap_or('0'));
            }
            if hex.is_empty() {
                match it.next() {
                    Some('\n') | None => continue,
                    Some(other) => other,
                }
            } else {
                // Un espacio tras el número forma parte del escape.
                if it.peek().is_some_and(|w| matches!(w, ' ' | '\t' | '\n')) {
                    it.next();
                }
                u32::from_str_radix(&hex, 16)
                    .ok()
                    .and_then(char::from_u32)
                    .unwrap_or('\u{fffd}')
            }
        } else {
            c
        };
        if c == '<' || c == '\\' || (c.is_control() && !matches!(c, '\n' | '\t')) {
            continue;
        }
        out.push(c);
    }
    out
}
/// Estilo de un correo sin nada que pueda cargar recursos o ejecutar: sin secuencias de
/// escape ni comentarios (que sirven para disfrazar `url(` o `@import`), sin `@import`, sin
/// expresiones y sin más direcciones que imágenes https públicas cuando `images` lo permite.
fn css(source: &str, images: bool) -> String {
    // 1. Comentarios y escapes fuera: lo que queda es lo que el navegador verá literalmente.
    let mut plain = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(i) = rest.find("/*") {
        plain.push_str(&rest[..i]);
        rest = rest[i + 2..]
            .find("*/")
            .map_or("", |j| &rest[i + 2 + j + 2..]);
    }
    plain.push_str(rest);
    let plain = css_unescape(&plain);
    // 2. Direcciones. De una pasada: volver a empezar en cada una tenía parado el CRM dos minutos con medio
    // mega de «url()».
    let low = plain.to_ascii_lowercase();
    let mut out = String::with_capacity(plain.len());
    let mut at = 0;
    for (i, _) in low.match_indices('(') {
        if i < at {
            continue;
        }
        let ends = |n: &&&str| low[at..=i].ends_with(**n);
        let Some(name) = LOADERS.iter().filter(ends).max_by_key(|n| n.len()) else {
            continue;
        };
        let from = i + 1 - name.len();
        let mut depth = 0;
        let mut end = plain.len();
        for (j, c) in plain[i..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i + j + 1;
                        break;
                    }
                }
                _ => {}
            }
        }
        out.push_str(&plain[at..from]);
        let arg = plain[i + 1..end].trim_end_matches(')');
        if images && *name == "url(" && css_target_ok(arg) {
            out.push_str(&plain[from..end]);
        } else {
            out.push_str("none");
        }
        at = end;
    }
    out.push_str(&plain[at..]);
    // 3. Reglas y propiedades activas, también de una pasada. Lo que se pone en su sitio no puede formar otra
    // con lo que venga detrás.
    let low = out.to_ascii_lowercase();
    let mut clean = String::with_capacity(out.len());
    let mut at = 0;
    for (i, _) in low.match_indices(['@', 'e', '-', 'b', 'j', 'v']) {
        if i < at {
            continue;
        }
        let Some((bad, good)) = ACTIVE.iter().find(|(bad, _)| low[i..].starts_with(bad)) else {
            continue;
        };
        clean.push_str(&out[at..i]);
        clean.push_str(good);
        at = i + bad.len();
        // Un `@import` se va entero, con su dirección, hasta el punto y coma.
        if *bad == "@import" {
            at = out[i..].find([';', '}', '{']).map_or(out.len(), |j| i + j);
        }
    }
    clean.push_str(&out[at..]);
    clean
}
/// Aplica `css` al contenido de los bloques `<style>`.
fn style_blocks(html: &str, images: bool) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(i) = rest.find("<style") {
        let Some(open) = rest[i..].find('>') else {
            break;
        };
        let start = i + open + 1;
        let Some(len) = rest[start..].find("</style") else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push_str(&css(&rest[start..start + len], images));
        rest = &rest[start + len..];
    }
    out.push_str(rest);
    out
}
/// Marca los enlaces cuyo texto aparenta un sitio distinto del que abren.
fn mark_links(html: &str) -> (String, usize) {
    let mut out = String::with_capacity(html.len() + 64);
    let mut rest = html;
    let mut n = 0;
    while let Some(i) = rest.find("<a ") {
        let Some(open) = rest[i..].find('>') else {
            break;
        };
        let tag = &rest[i..i + open + 1];
        let after = &rest[i + open + 1..];
        let Some(close) = after.find("</a>") else {
            break;
        };
        let href = tag
            .split_once("href=\"")
            .and_then(|p| p.1.split('"').next())
            .map(decode)
            .unwrap_or_default();
        let text = html_text(&after[..close]);
        out.push_str(&rest[..i]);
        if misleading(&text, &href) {
            n += 1;
            out.push_str(
                "<a class=\"mos-warn\" title=\"El texto del enlace no coincide con su destino\" ",
            );
            out.push_str(&tag[3..]);
        } else {
            out.push_str(tag);
        }
        out.push_str(&after[..close + 4]);
        rest = &after[close + 4..];
    }
    out.push_str(rest);
    (out, n)
}
/// Pliega la respuesta citada (el mensaje anterior) tras un botón.
fn fold_quote(html: &str) -> String {
    let marks = [
        "<div class=\"gmail_quote",
        "<blockquote class=\"gmail_quote",
        "<blockquote type=\"cite\"",
        "<div class=\"moz-cite-prefix",
        "<div class=\"yahoo_quoted",
        "<div id=\"divRplyFwdMsg",
        "<div id=\"appendonsend",
    ];
    let Some(at) = marks.iter().filter_map(|m| html.find(m)).min() else {
        return html.to_owned();
    };
    // Si casi todo el mensaje es la cita (un reenvío), no se esconde.
    if html_text(&html[..at]).trim().chars().count() < 2 {
        return html.to_owned();
    }
    format!(
        "{}<details class=\"mos-q\"><summary>Mostrar el mensaje anterior</summary>{}</details>",
        &html[..at],
        &html[at..]
    )
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}
/// Enlace acortado para leer: sitio y principio de la ruta.
fn short_url(url: &str) -> String {
    let h = host(url).unwrap_or_default();
    let path = url
        .split_once("://")
        .map(|p| p.1)
        .and_then(|r| r.find('/').map(|i| &r[i..]))
        .unwrap_or("");
    let path: String = path
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .chars()
        .take(24)
        .collect();
    if path.len() > 1 {
        format!("{h}{path}…")
    } else {
        h
    }
}
/// Texto plano como HTML del propio CRM: escapado, con enlaces acortados y la cita plegada.
pub fn plain_html(text: &str) -> String {
    let mut body = String::new();
    let mut quote = String::new();
    let mut quoting = false;
    let line_html = |line: &str| {
        let mut out = String::new();
        for (i, w) in line.split(' ').enumerate() {
            if i > 0 {
                out.push(' ');
            }
            let trimmed =
                w.trim_matches(|c| matches!(c, '<' | '>' | '(' | ')' | '[' | ']' | '"' | ','));
            let low = trimmed.to_ascii_lowercase();
            match host(trimmed) {
                Some(h)
                    if (low.starts_with("https://") || low.starts_with("http://"))
                        && !internal(&h) =>
                {
                    out.push_str(&format!(
                        "<a href=\"{}\" target=_blank rel=\"noopener noreferrer nofollow\" title=\"{}\">{}</a>",
                        esc(trimmed),
                        esc(&trimmed.chars().take(300).collect::<String>()),
                        esc(&short_url(trimmed))
                    ));
                }
                _ => out.push_str(&esc(w)),
            }
        }
        out
    };
    for line in text.lines() {
        if !quoting && quote_start(line) && !body.trim().is_empty() {
            quoting = true;
        }
        let target = if quoting { &mut quote } else { &mut body };
        target.push_str(&line_html(line));
        target.push('\n');
    }
    let mut out = format!("<div class=mtext>{}</div>", body.trim_end());
    if !quote.trim().is_empty() {
        out.push_str(&format!(
            "<details class=mquote><summary>Mostrar el mensaje anterior</summary><div class=mtext>{}</div></details>",
            quote.trim_end()
        ));
    }
    out
}
/// Lo que una persona escribe sin formato, como HTML de un correo: párrafos y saltos de línea.
pub fn typed_html(text: &str) -> String {
    let text = text.replace("\r\n", "\n");
    if text.trim().is_empty() {
        return String::new();
    }
    let paragraphs = text.trim_matches('\n').split("\n\n");
    paragraphs
        .map(|p| format!("<p>{}</p>", esc(p).replace('\n', "<br>")))
        .collect()
}
/// Lo contrario, si solo tiene eso. Con formato, nada: pasarlo a texto lo perdería.
pub fn typed_text(html: &str) -> Option<String> {
    let mut s = html.replace("<br />", "<br>");
    let blank = s.starts_with("<p><br></p>");
    for (tag, text) in [
        ("</p><p>", "\n\n"),
        ("</p><div>", "\n\n"),
        ("</div><p>", "\n\n"),
        ("</div><div>", "\n"),
        ("<br>", "\n"),
        ("<p>", ""),
        ("</p>", "\n"),
        ("<div>", ""),
        ("</div>", "\n"),
    ] {
        s = s.replace(tag, text)
    }
    // Al empezar, sitio para escribir encima de la firma.
    let head = if blank { "\n\n" } else { "" };
    (!s.contains('<')).then(|| format!("{head}{}", decode(&s).trim_matches('\n')))
}
/// Lo escrito y, tras un renglón en blanco, la firma.
pub fn signed(html: &str, signature: &str) -> String {
    compose_html(&format!("{html}<p><br></p>{signature}"))
}
/// Deja en el HTML que escribe una persona en el redactor solo formato básico.
pub fn compose_html(html: &str) -> String {
    let mut b = ammonia::Builder::empty();
    b.add_tags([
        "b",
        "strong",
        "i",
        "em",
        "u",
        "s",
        "p",
        "br",
        "div",
        "ul",
        "ol",
        "li",
        "a",
        "blockquote",
        "span",
        "h1",
        "h2",
        "h3",
        "pre",
        "hr",
    ])
    .add_tag_attributes("a", ["href"])
    .url_schemes(HashSet::from(["http", "https", "mailto"]))
    .link_rel(Some("noopener noreferrer"));
    b.clean(html).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn el_texto_va_y_vuelve_igual() {
        for t in [
            "Hola",
            "Hola.\nUna línea\n\nOtro párrafo\n\n\nY otro",
            "Escribe a <ana@x.es> & dime si 2 < 3",
        ] {
            let html = compose_html(&typed_html(t));
            assert_eq!(typed_text(&html).as_deref(), Some(t), "{html}");
        }
        assert_eq!(typed_html("a\r\nb"), "<p>a<br>b</p>");
        assert_eq!(typed_html(" \n"), "");
        assert_eq!(
            typed_text("<p><br></p><p>Ana</p>").as_deref(),
            Some("\n\nAna")
        );
        assert_eq!(typed_text("<p>Hola <b>Ana</b></p>"), None);
        assert_eq!(
            typed_text("<div>a</div><div>b</div>").as_deref(),
            Some("a\nb")
        );
    }
    #[test]
    fn extracto_sin_enlaces_ni_citas() {
        let text = "Hola, Nora:\n\nGracias por iniciar sesión. Revisa la configuración de tu cuenta en https://accounts.example.com/signin/v2/challenge?continue=AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA&x=1\nasdkjhASDKJHqwe8123lkjASDlkj123098asdlkjASD0981230asd\n\nEl lun, 14 dic 2026 a las 10:02, Marta <marta@example.org> escribió:\n> Texto anterior\n> más texto";
        let s = snippet("Revisa tu cuenta", text, "");
        assert_eq!(
            s,
            "Hola, Nora: Gracias por iniciar sesión. Revisa la configuración de tu cuenta en"
        );
        assert!(!s.contains("http") && !s.contains("anterior") && !s.contains("asdkjh"));
    }
    #[test]
    fn extracto_sin_firma_ni_aviso_legal() {
        let text = "Buenos días, estamos interesados en una web para la clínica.\n¿Podéis enviarnos un presupuesto?\n\n-- \nMarta García\nDirectora\nTel. 600 000 000\n\nAVISO LEGAL: Este mensaje y sus archivos adjuntos van dirigidos exclusivamente a su destinatario.";
        let s = snippet("Solicitud de presupuesto web", text, "");
        assert_eq!(
            s,
            "Buenos días, estamos interesados en una web para la clínica. ¿Podéis enviarnos un presupuesto?"
        );
    }
    #[test]
    fn extracto_sin_firma_aunque_no_lleve_separador() {
        let text = "Hola, os confirmo la reunión del jueves a las diez.\nLlevaré el contrato firmado.\n\nUn saludo,\nMarta García\nDirectora · Clínica Demo\nTel. 600 000 000 · marta@demo.example\nCalle de la Prueba 1, 28001 Madrid";
        let s = snippet("Reunión", text, "");
        assert_eq!(
            s,
            "Hola, os confirmo la reunión del jueves a las diez. Llevaré el contrato firmado."
        );
        // Un teléfono dentro del propio texto no corta nada por delante.
        let s = snippet("x", "Llámame cuando puedas.\nTel. 600 000 000", "");
        assert_eq!(s, "Llámame cuando puedas.");
    }
    #[test]
    fn extracto_de_una_linea_sin_cita_ni_firma() {
        for (line, want) in [
            (
                "Perfecto, lo vemos el martes. El lun, 14 dic 2026 a las 10:02, Marta <marta@example.org> escribió: > Texto anterior > más",
                "Perfecto, lo vemos el martes.",
            ),
            (
                "Sounds good. On Mon, Dec 14, 2026 at 10:02 AM Marta <marta@example.org> wrote: > Earlier text",
                "Sounds good.",
            ),
            (
                "Adjunto el presupuesto. -----Mensaje original----- De: ana@demo.example Enviado el: lunes",
                "Adjunto el presupuesto.",
            ),
            (
                "Te llamo mañana. Enviado desde mi iPhone",
                "Te llamo mañana.",
            ),
            (
                "Quedamos así. Ana García Directora general · Estudio Demo Tel. 600 000 101 · ana@demo.example AVISO LEGAL: Este mensaje",
                "Quedamos así. Ana García Directora general · Estudio Demo",
            ),
            (
                "El cliente escribió ayer y está conforme.",
                "El cliente escribió ayer y está conforme.",
            ),
        ] {
            assert_eq!(snippet("Asunto", line, ""), want, "{line}");
        }
    }
    #[test]
    fn extracto_desde_html_sin_codigo() {
        let html = "<html><head><style>.a{color:red}</style><title>Boletín</title></head><body><div style='display:none'>&zwnj;&nbsp;&zwnj;&nbsp;</div><table><tr><td><h1>Novedades de diciembre</h1><p>Hemos publicado tres art&iacute;culos nuevos &amp; un v&iacute;deo.</p><a href='https://t.example.com/c/eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0'>Leer más</a></td></tr></table><img src='https://t.example.com/o.gif' width=1 height=1></body></html>";
        let s = snippet("Boletín", "", html);
        assert_eq!(
            s,
            "Novedades de diciembre Hemos publicado tres artículos nuevos & un vídeo. Leer más"
        );
        assert!(!s.contains('<') && !s.contains("color"));
    }
    #[test]
    fn extracto_acotado_y_sin_repetir_asunto() {
        let long = "palabra ".repeat(200);
        let s = snippet("Asunto", &format!("Asunto\n{long}"), "");
        assert!(s.chars().count() <= 201 && s.ends_with('…') && !s.starts_with("Asunto"));
    }
    #[test]
    fn saneado_quita_lo_activo() {
        let html = "<p onclick=\"alert(1)\">Hola <b>mundo</b></p><script>alert(1)</script><iframe src='https://x.example'></iframe><form action='https://x.example'><input name=a></form><a href=\"javascript:alert(1)\">x</a><img src=x onerror=alert(1)><object data=x></object><link rel=stylesheet href='https://x.example/a.css'><meta http-equiv=refresh content='0;url=https://x.example'><svg><script>alert(2)</script></svg><math><mi xlink:href=\"data:x,<script>alert(3)</script>\"></mi></math><base href='https://x.example/'>";
        let s = safe_html(html, 7, &[], false);
        let body = s.html.split("<body>").nth(1).unwrap_or("");
        for bad in [
            "script",
            "onclick",
            "onerror",
            "<iframe",
            "<form",
            "<input",
            "javascript:",
            "<object",
            "<link",
            "http-equiv",
            "<svg",
            "<math",
            "<base",
            "alert(",
        ] {
            assert!(!body.contains(bad), "queda {bad}: {body}");
        }
        assert!(body.contains("<b>mundo</b>"));
    }
    /// Ningún correo tiene parado el CRM: dos megas de lo peor de cada cosa, en un momento.
    #[test]
    fn un_correo_hecho_para_atascar_no_atasca() {
        let full = |t: &str| t.repeat((2 << 20) / t.len());
        let styles = [
            "url()",
            "url(",
            "image-set(a)",
            "behavior ",
            "@import ",
            "@import;",
            "expression(",
            "/*",
            "\\75",
            "(",
        ];
        let mut mails: Vec<String> = styles
            .iter()
            .map(|t| format!("<style>{}</style>", full(t)))
            .collect();
        mails.push(format!("<p style=\"{}\">a</p>", full("url();")));
        mails.push(format!(
            "<a {}>b</a>",
            (0..200_000).map(|n| format!("a{n} ")).collect::<String>()
        ));
        mails.push(format!(
            "<a{}>b</a>",
            (0..200_000).map(|n| format!("/a{n}=1")).collect::<String>()
        ));
        mails.push(format!(
            "<style><a x=\"</style><b {}>c</b>",
            (0..200_000).map(|n| format!("a{n} ")).collect::<String>()
        ));
        mails.push(full("<a x=\""));
        for html in mails {
            let start = std::time::Instant::now();
            safe_html(&html, 1, &[], true);
            let took = start.elapsed().as_secs_f32();
            assert!(
                took < 5.0,
                "{took} s con «{}…»",
                html.chars().take(40).collect::<String>()
            );
        }
        let news = "<table width=\"600\" style='color: red; margin: 0 auto'><tr><td class=a>1 < 2</td></tr></table>".repeat(3000);
        assert!(
            !crowded(&news)
                && !crowded("<p>")
                && !crowded("<a x=")
                && !crowded("<a x=\"")
                && !crowded("<")
        );
    }
    #[test]
    fn lo_activo_de_un_estilo_no_se_vuelve_a_formar() {
        for (given, wanted) in [
            ("a{background:URL( x )}b{c:d}", "a{background:none}b{c:d}"),
            (
                "a{b:-webkit-image-set(url(x) 1x);c:d}",
                "a{b:-webkit-none;c:d}",
            ),
            ("@im@import x;port y;p{}", "@im@x-none_;port y;p{}"),
            ("@import url(x){p{}}", "@x-none_{p{}}"),
            ("a{behaviorbehavior:1}", "a{x-none_x-none_:1}"),
            ("a{behexpression(avior:1}", "a{behnone(avior:1}"),
            ("a{b:url(x", "a{b:none"),
        ] {
            assert_eq!(css(given, false), wanted);
        }
        assert_eq!(
            css("a{b:url(https://x.example/a.png)}", true),
            "a{b:url(https://x.example/a.png)}"
        );
    }
    #[test]
    fn miles_de_etiquetas_unas_dentro_de_otras_no_lo_paran() {
        let start = std::time::Instant::now();
        for t in [
            "<div>",
            "<DIV/>",
            "<b><div></i>",
            "<span a=1></p>",
            "<table><tr><td>",
            "<x>",
        ] {
            let html = format!("Hola<br>{}adiós", t.repeat((512 << 10) / t.len()));
            let s = safe_html(&html, 1, &[], false).html;
            assert!(
                s.contains("Hola") && s.contains("adiós") && s.len() < 100_000,
                "{t}"
            );
        }
        assert!(start.elapsed().as_secs() < 10, "{:?}", start.elapsed());
        // Lo corriente sigue igual, aunque deje cosas sin cerrar o sea muy largo.
        let table = "<table><tr><td>".repeat(60) + "x" + &"</td></tr></table>".repeat(60);
        let long = "<p>uno<br><img src=x><li><b>dos</b>".repeat(5000);
        assert!(!deep(&table) && !deep(&long) && !deep(&"1 < 2 </b> <".repeat(5000)));
        assert!(
            safe_html(&table, 1, &[], false)
                .html
                .matches("<table>")
                .count()
                == 60
        );
    }
    #[test]
    fn saneado_bloquea_imagenes_externas_e_internas() {
        let atts = [Att {
            cid: "logo@x".into(),
            ..Default::default()
        }];
        let html = "<img src='cid:logo@x'><img src='https://cdn.example.com/a.png'><img src='http://cdn.example.com/b.png'><img src='https://127.0.0.1/x.png'><img src='https://router.local/x.png'><img src='https://host.tail1234.ts.net/x.png'><img src='//cdn.example.com/c.png'><img src='file:///etc/passwd'><table><tr><td background='https://cdn.example.com/bg.png' style='background:url(https://cdn.example.com/t.gif)'>x</td></tr></table>";
        let off = safe_html(html, 7, &atts, false);
        assert!(off.html.contains("/crm/buzon/m/7/i/0"));
        assert_eq!(off.remote, 1);
        for bad in [
            "cdn.example.com",
            "127.0.0.1",
            "router.local",
            "ts.net",
            "file:",
            "url(",
        ] {
            assert!(
                !off.html.split("<body>").nth(1).unwrap_or("").contains(bad),
                "{bad}"
            );
        }
        let on = safe_html(html, 7, &atts, true);
        let body = on.html.split("<body>").nth(1).unwrap_or("").to_owned();
        assert!(body.contains("https://cdn.example.com/a.png") && body.contains("bg.png"));
        for bad in ["http://cdn", "127.0.0.1", "router.local", "ts.net", "file:"] {
            assert!(!body.contains(bad), "{bad}");
        }
    }
    #[test]
    fn estilos_sin_cargas_ni_disfraces() {
        let html = "<style>@import url(https://a.example.com/x.css);@\\69mport 'https://b.example.com/y.css';.a{background:u\\72l(/crm/buzon?v=todos)}.b{background:\\75\\72\\6c(https://c.example.com/z.png)}.c{background:image-set('https://d.example.com/1.png' 1x) , url(https://127.0.0.1/p.png)}.d{background:ur/**/l(https://e.example.com/q.png)}.e{width:expression(alert(1));behavior:url(x.htc)}</style><div style=\"background:url(https://cdn.example.com/ok.png)\">a</div><div style='background:url(/crm/ajustes?c=1)'>b</div><div style='background:URL( \"https://10.0.0.5/i.png\" )'>c</div><div style='background:url(javascript:alert(1))'>d</div><div style='background:url(http://cdn.example.com/h.png)'>e</div><div style='background:url(//cdn.example.com/s.png)'>f</div>";
        for images in [false, true] {
            let s = safe_html(html, 1, &[], images);
            let body = s.html.split("<body>").nth(1).unwrap_or("").to_owned();
            let low = body.to_ascii_lowercase();
            for bad in [
                "@import",
                "\\",
                "/crm/",
                "127.0.0.1",
                "10.0.0.5",
                "javascript:",
                "expression(",
                "image-set(",
                "http://",
                "url(//",
                "a.example.com",
                "b.example.com",
                "d.example.com",
                "x.htc",
            ] {
                assert!(
                    !low.contains(bad),
                    "imágenes={images}: queda «{bad}» en {body}"
                );
            }
            assert_eq!(
                body.contains("url(https://cdn.example.com/ok.png)"),
                images,
                "{body}"
            );
            // Un escape o un comentario no cambian la regla: descifrada, una imagen https
            // pública se trata como cualquier otra.
            assert_eq!(low.contains("c.example.com"), images, "{body}");
            assert_eq!(low.contains("e.example.com"), images, "{body}");
            if !images {
                assert!(!low.contains("url("), "{body}");
            }
        }
    }
    #[test]
    fn direcciones_como_las_lee_el_navegador() {
        assert_eq!(
            host("https://localhost\\@imagenes.publico.example/c.png").as_deref(),
            Some("localhost")
        );
        assert_eq!(
            host("HtTpS://Ejemplo.COM:8443/a").as_deref(),
            Some("ejemplo.com")
        );
        assert_eq!(
            host("https://ejem\tplo.com/a").as_deref(),
            Some("ejemplo.com")
        );
        assert_eq!(host("/crm/buzon"), None);
        for h in [
            "①②⑦.0.0.1",
            "127.0.0.1",
            "0x7f.0.0.1",
            "2130706433",
            "%6c%6f%63alhost",
            "localhost",
            "servidor",
            "equipo.tail1234.ts.net",
            "::1",
        ] {
            assert!(internal(h), "{h}");
        }
        assert!(!internal("cdn.example.com"));
        let html = "<a href='https://localhost\\@imagenes.publico.example/x'>uno</a><a href='https://①②⑦.0.0.1/y'>dos</a><img src='https://①②⑦.0.0.1/z.png'><img src='https://localhost\\@cdn.example.com/w.png'>";
        let s = safe_html(html, 1, &[], true);
        let body = s.html.split("<body>").nth(1).unwrap_or("").to_owned();
        assert!(!body.contains("href=") && !body.contains("src="), "{body}");
    }
    #[test]
    fn enlaces_enganosos_se_marcan() {
        let html = "<a href='https://evil.example.net/login'>https://www.mibanco.es/acceso</a> <a href='https://www.mibanco.es/a'>www.mibanco.es</a> <a href='https://tienda.example.com'>Ver pedido</a> <a href='https://10.0.0.1/x'>router</a> <a href='https://xn--pypal-4ve.com'>PayPal</a>";
        let s = safe_html(html, 1, &[], false);
        assert_eq!(s.suspicious, 2);
        assert!(s.html.contains("mos-warn"));
        assert!(!s.html.contains("10.0.0.1"));
        assert!(
            s.html.contains("rel=\"noopener noreferrer nofollow\"")
                && s.html.contains("target=\"_blank\"")
        );
    }
    #[test]
    fn la_cita_se_pliega() {
        let html = "<div>De acuerdo, gracias.</div><div class=\"gmail_quote\"><div>El lun escribió:</div><blockquote>Texto anterior</blockquote></div>";
        let s = safe_html(html, 1, &[], false);
        assert!(s.html.contains("<details class=\"mos-q\"><summary>Mostrar el mensaje anterior</summary><div class=\"gmail_quote"));
    }
    #[test]
    fn texto_plano_escapado_con_enlaces_cortos() {
        let h = plain_html(
            "Hola <b>tú</b>\nMira https://tienda.example.com/pedidos/123456789012345678901234567890?utm=AAAA y dime.\n\n> cita\n> otra",
        );
        assert!(h.contains("&lt;b&gt;tú&lt;/b&gt;"));
        assert!(h.contains(">tienda.example.com/pedidos/123456789012345…</a>"));
        assert!(h.contains("<details class=mquote>"));
        assert!(!plain_html("ve a https://192.168.1.1/admin").contains("<a "));
    }
    #[test]
    fn redactor_solo_formato_basico() {
        let h = compose_html(
            "<p style='color:red' onclick='x()'>Hola <b>negrita</b> <img src=x> <a href='https://a.example'>a</a><script>1</script></p>",
        );
        assert_eq!(
            h,
            "<p>Hola <b>negrita</b>  <a href=\"https://a.example\" rel=\"noopener noreferrer\">a</a></p>"
        );
    }
}
