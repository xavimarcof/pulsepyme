//! Leer las etiquetas que escribe el propio CRM: para rellenar otra vez un formulario y para quitar los
//! que no se pueden enviar. No sirve para HTML ajeno: ese lo limpia `mail/clean.rs`.
use std::ops::Range;

/// Una etiqueta de apertura de las que escribe el propio CRM.
pub struct Tag<'a> {
    pub name: &'a str,
    /// Dónde empieza y dónde acaba, contando los signos.
    pub from: usize,
    pub to: usize,
    pub attrs: Vec<(&'a str, String, Range<usize>)>,
}
impl Tag<'_> {
    pub fn attr(&self, key: &str) -> Option<&str> {
        self.attrs.iter().find(|a| a.0 == key).map(|a| a.1.as_str())
    }
    pub fn has(&self, key: &str) -> bool {
        self.attr(key).is_some()
    }
}
pub fn plain(v: &str) -> String {
    v.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&amp;", "&")
}
/// La etiqueta que empieza en `from`, con sus atributos.
pub fn tag(html: &str, from: usize) -> Option<Tag<'_>> {
    let bytes = html.as_bytes();
    let word = |i: usize| {
        let end = |b: &u8| b.is_ascii_whitespace() || matches!(b, b'=' | b'>');
        bytes[i..]
            .iter()
            .position(end)
            .map_or(bytes.len(), |n| i + n)
    };
    let mut i = word(from + 1);
    let mut out = Tag {
        name: &html[from + 1..i],
        from,
        to: 0,
        attrs: vec![],
    };
    loop {
        let start = i;
        while bytes.get(i)?.is_ascii_whitespace() {
            i += 1
        }
        if bytes[i] == b'>' {
            out.to = i + 1;
            return Some(out);
        }
        let end = word(i);
        // Un signo igual suelto no lo escribe ninguna pantalla: mejor no seguir que adivinar.
        if end == i {
            return None;
        }
        let key = &html[i..end];
        i = end;
        let mut value = String::new();
        if bytes.get(i) == Some(&b'=') {
            i += 1;
            let quote = *bytes.get(i)?;
            if matches!(quote, b'\'' | b'"') {
                let end = i + 1 + html[i + 1..].find(quote as char)?;
                value = plain(&html[i + 1..end]);
                i = end + 1
            } else {
                let rest = &bytes[i..];
                let end = |b: &u8| b.is_ascii_whitespace() || *b == b'>';
                let end = i + rest.iter().position(end)?;
                value = plain(&html[i..end]);
                i = end
            }
        }
        out.attrs.push((key, value, start..i))
    }
}
/// Una pantalla para quien no puede hacer algo de lo que ofrece: en vez de cada formulario, lo que dice; los
/// enlaces que llevan a hacerlo y los desplegables que se quedan vacíos no salen. `keep` dice si se conserva
/// una dirección; su primer valor, si es la de un envío.
pub fn look_only(html: &str, keep: impl Fn(bool, &str) -> bool) -> String {
    let mut out = String::with_capacity(html.len());
    let mut at = 0;
    let mut next = 0;
    while let Some(n) = html[next..].find('<') {
        let from = next + n;
        next = from + 1;
        let end = match &html[from..] {
            t if t.starts_with("<form ") => "</form>",
            t if t.starts_with("<a ") => "</a>",
            t if t.starts_with("<script") => "</script>",
            _ => continue,
        };
        let Some(t) = tag(html, from) else { continue };
        let target = match t.name {
            "form" if t.attr("method") == Some("post") => t.attr("action").map(|a| (true, a)),
            "a" => t.attr("href").map(|h| (false, h)),
            _ => None,
        };
        let close = html[t.to..]
            .find(end)
            .map_or(html.len(), |n| t.to + n + end.len());
        match target {
            Some((post, url)) if !keep(post, url) => {
                out += &html[at..from];
                if post {
                    out += &super::again::shown(&html[from..close])
                }
                at = close;
                next = close
            }
            _ if t.name == "script" => next = close,
            _ => {}
        }
    }
    out += &html[at..];
    while let Some(end) = out.find("</summary></details>") {
        let Some(start) = out[..end].rfind("<details") else {
            break;
        };
        out.replace_range(start..end + "</summary></details>".len(), "")
    }
    // Una tarjeta en la que ya no queda nada tampoco sale.
    while let Some(end) = out.find("></article>") {
        let bare = out[..end]
            .rfind('<')
            .filter(|n| out[*n..].starts_with("<article"));
        let Some(start) = bare else { break };
        out.replace_range(start..end + "></article>".len(), "")
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn quien_solo_mira_ve_los_datos_y_ningun_boton() {
        let html = "<h2>Ficha</h2><p>Dato</p><details open><summary>Editar</summary><form method=post action='/crm/guardar'><input name=a><button>Guardar</button></form></details>\
            <article class=card><details><summary>Nuevo</summary><form method=post action=/crm/guardar><button>Crear</button></form></details></article>\
            <details><summary>Más</summary><details><summary>Quitar</summary><form class=x method=post action=/crm/guardar><button>Quitar</button></form></details></details>\
            <details><summary>Historia</summary><p>Uno</p></details><form action='/crm/contactos' role=search><input name=q></form>\
            <form method=post action='/crm/apariencia'><button>Claro</button></form><a class=btn href='/crm?new=1'>Nuevo</a><a href='/crm/f/1'>Ver</a>";
        let keep = |post: bool, url: &str| {
            if post {
                url == "/crm/apariencia"
            } else {
                url != "/crm?new=1"
            }
        };
        assert_eq!(
            look_only(html, keep),
            "<h2>Ficha</h2><p>Dato</p><details><summary>Historia</summary><p>Uno</p></details>\
             <form action='/crm/contactos' role=search><input name=q></form>\
             <form method=post action='/crm/apariencia'><button>Claro</button></form><a href='/crm/f/1'>Ver</a>"
        );
        assert_eq!(look_only("", keep), "");
        assert_eq!(look_only("a < b <", keep), "a < b <");
    }
}
