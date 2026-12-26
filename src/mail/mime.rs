//! Un correo ajeno, tal como llegó: sus cabeceras y sus partes, con tope de todo.
//!
//! Lo escribe un desconocido. `mailparse::parse_mail` abre sin límite las partes que hay dentro de otras:
//! unos miles, que caben en 100 KB, desbordan la pila y tumban el programa. Aquí no se usa, ni en ningún otro
//! sitio (`tests/capas.rs` lo comprueba); de esa biblioteca solo se toma lo que no se llama a sí mismo.
use mailparse::{ParsedContentType, body::Body, parse_content_type, parse_header};
use std::borrow::Cow;

/// Lo que se lee, como mucho, de una parte y de un bloque de cabeceras.
pub const PART: usize = 256 * 1024;
/// Partes que se abren, y cuántas unas dentro de otras.
const PARTS: usize = 60;
const DEPTH: u8 = 6;
/// Líneas de un bloque de cabeceras y letras de una; de las que hay que interpretar, muchas menos: la
/// biblioteca les da varias vueltas.
const LINES: usize = 2000;
const VALUE: usize = 8000;
const SHORT: usize = 2000;

pub type Fields = Vec<(String, String)>;

/// Las cabeceras de un mensaje y sus hojas, en su orden. Lo que pase de los topes no se abre.
pub fn open(raw: &[u8]) -> (Fields, Vec<Leaf<'_>>) {
    let mut stack = vec![(raw, 0)];
    let (mut top, mut out) = (None, vec![]);
    for _ in 0..PARTS * DEPTH as usize {
        let Some((part, depth)) = stack.pop() else {
            break;
        };
        let (head, body) = split(part);
        let head = fields(&legible(head));
        let kind = short(first(&head, "content-type").unwrap_or("text/plain"));
        let kind = parse_content_type(&kind);
        if !kind.mimetype.starts_with("multipart/") {
            let coding = first(&head, "content-transfer-encoding").unwrap_or_default();
            out.push(Leaf {
                mime: kind.mimetype,
                charset: kind.charset,
                coding: short(coding).to_ascii_lowercase(),
                body: &body[..body.len().min(PART)],
            })
        } else if let Some(edge) = kind.params.get("boundary").filter(|_| depth < DEPTH) {
            let kids = pieces(body, edge).into_iter().rev();
            stack.extend(kids.map(|k| (k, depth + 1)));
        }
        top.get_or_insert(head);
        if out.len() + stack.len() > PARTS {
            break;
        }
    }
    (top.unwrap_or_default(), out)
}
/// Las cabeceras de un mensaje, sin mirar lo demás.
pub fn head(raw: &[u8]) -> Fields {
    fields(&legible(split(raw).0))
}
/// Una parte sin partes dentro.
pub struct Leaf<'a> {
    pub mime: String,
    charset: String,
    coding: String,
    body: &'a [u8],
}
impl Leaf<'_> {
    /// Su texto, descodificado. De uno cortado o roto, lo que se entienda.
    pub fn content(&self) -> String {
        let data = match self.coding.as_str() {
            "base64" => Cow::Owned(whole(self.body)),
            _ => Cow::Borrowed(self.body),
        };
        let kind = ParsedContentType {
            mimetype: "text/plain".into(),
            charset: self.charset.clone(),
            params: Default::default(),
        };
        let text = match Body::new(&data, &kind, &Some(self.coding.clone())) {
            Body::Base64(b) | Body::QuotedPrintable(b) => b.get_decoded_as_string(),
            Body::SevenBit(b) | Body::EightBit(b) => b.get_as_string(),
            Body::Binary(b) => b.get_as_string(),
        };
        text.unwrap_or_default()
    }
}
/// Base64 completo: sin nada ajeno, hasta el primer relleno y con el suyo.
fn whole(data: &[u8]) -> Vec<u8> {
    let ours = |c: &u8| c.is_ascii_alphanumeric() || b"+/".contains(c);
    let data = data.iter().copied().take_while(|c| *c != b'=');
    let mut out: Vec<u8> = data.filter(ours).collect();
    // Un signo suelto al final no llega a ser una letra.
    out.truncate(out.len() - (out.len() % 4 == 1) as usize);
    out.resize(out.len().next_multiple_of(4), b'=');
    out
}
/// Líneas «Nombre: valor», con las que continúan unidas a la suya.
pub fn fields(block: &str) -> Fields {
    let mut out: Fields = vec![];
    for line in block.lines().take(LINES) {
        if line.starts_with([' ', '\t']) {
            if let Some((_, v)) = out.last_mut().filter(|(_, v)| v.len() < VALUE) {
                v.push(' ');
                v.extend(line.trim().chars().take(VALUE));
            }
        } else if let Some((k, v)) = line.split_once(':') {
            let v = v.trim().chars().take(VALUE).collect();
            out.push((k.trim().to_ascii_lowercase(), v));
        }
    }
    out
}
pub fn first<'a>(f: &'a Fields, key: &str) -> Option<&'a str> {
    f.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}
/// Una cabecera como se enseña, con las palabras codificadas («=?utf-8?q?…?=») ya en claro.
pub fn shown(f: &Fields, key: &str) -> Option<String> {
    let line = format!("X: {}", short(first(f, key)?));
    parse_header(line.as_bytes())
        .ok()
        .map(|(h, _)| h.get_value())
}
/// Lo que se interpreta de una cabecera.
pub fn short(v: &str) -> String {
    v.trim().chars().take(SHORT).collect()
}
/// Unas cabeceras como texto. Las hay sin codificar, en el juego de letras de quien las escribió.
fn legible(raw: &[u8]) -> Cow<'_, str> {
    match std::str::from_utf8(raw) {
        Ok(s) => s.into(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(raw).0,
    }
}
/// Cabeceras y cuerpo de un mensaje o de una de sus partes.
fn split(raw: &[u8]) -> (&[u8], &[u8]) {
    let mut at = 0;
    for line in raw.split_inclusive(|b| *b == b'\n') {
        let next = at + line.len();
        if matches!(line, b"\n" | b"\r\n") {
            return (&raw[..at.min(PART)], &raw[next..]);
        }
        at = next;
    }
    (&raw[..raw.len().min(PART)], &[])
}
/// Lo que hay entre los separadores de un `multipart`.
fn pieces<'a>(body: &'a [u8], edge: &str) -> Vec<&'a [u8]> {
    let edge = format!("--{edge}");
    let (mut out, mut open, mut at) = (vec![], None, 0);
    for line in body.split_inclusive(|b| *b == b'\n') {
        let next = at + line.len();
        if let Some(rest) = line.strip_prefix(edge.as_bytes()) {
            let rest = rest.trim_ascii_end();
            if rest.is_empty() || rest == b"--" {
                if let Some(from) = open.take() {
                    out.push(&body[from..at])
                }
                if !rest.is_empty() || out.len() >= PARTS {
                    return out;
                }
                open = Some(next);
            }
        }
        at = next;
    }
    if let Some(from) = open {
        out.push(&body[from..])
    }
    out
}
