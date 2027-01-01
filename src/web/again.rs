//! Un formulario con algo mal puesto vuelve a la pantalla de la que salió, con lo escrito y el motivo
//! junto al campo. La puerta pide otra vez esa pantalla, con los permisos de siempre, y aquí se
//! rellena. No se toca ningún dato.
use super::{
    markup::{Tag, plain, tag},
    *,
};
use axum::{
    body::Body,
    extract::{FromRequest, Request},
};
use std::{collections::BTreeSet, ops::Range};

/// Trozos de la pantalla que cambian, con lo que va en su sitio.
type Cuts = Vec<(Range<usize>, String)>;

/// Por qué no se ha guardado un formulario. `field` es el campo del que se habla; vacío, todos.
#[derive(Clone, Debug, PartialEq)]
pub struct Wrong {
    pub field: String,
    pub text: String,
}
pub fn wrong(field: &str, text: &str) -> Wrong {
    Wrong {
        field: field.into(),
        text: text.trim().trim_end_matches('.').into(),
    }
}
impl IntoResponse for Wrong {
    /// La página suelta, para cuando no hay pantalla a la que volver. La puerta la cambia por esa pantalla
    /// si puede.
    fn into_response(self) -> Response {
        let what = match label(&self.field) {
            "" => String::new(),
            name => format!("<b>{name}</b>: "),
        };
        let page = ui::notice(
            "No se ha guardado",
            &format!("{what}{}.", esc(&self.text)),
            &ui::current().from,
            "Volver al formulario",
        );
        let mut r = (StatusCode::BAD_REQUEST, Html(page)).into_response();
        r.extensions_mut().insert(self);
        r
    }
}
/// Los campos que el servidor exige con forma de número: si llegan mal no se lee ni el formulario.
fn label(field: &str) -> &'static str {
    match field {
        "rate" => "IVA (%)",
        "qty" => "Unidades",
        "review_days" => "Revisar tras el envío (días)",
        "minutes" => "Minutos",
        "limit" => "Peticiones diarias",
        _ => "",
    }
}
/// Qué campo no se ha podido leer, a partir de lo que dice el servidor web, que no se enseña nunca.
pub fn unread(body: &str) -> Wrong {
    let field = body.split(": ").nth(1).unwrap_or_default();
    let known = field.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') && !field.contains(' ');
    if known && !field.is_empty() && body.contains("deserialize form") {
        wrong(field, "Falta un número o no se entiende")
    } else {
        wrong("", "Falta algún dato o no se entiende. Repasa los campos")
    }
}

// ── Lo que se envió ──

/// El formulario tal como llegó.
pub struct Sent {
    path: String,
    pairs: Vec<(String, String)>,
}
/// Lo más que se guarda de un formulario mientras se atiende. Es lo mismo que admite el servidor.
const MOST: usize = 2 * 1024 * 1024;
/// Campo con el que una pantalla rellenada dice de dónde salió: la dirección ya es la del formulario.
const HOME: &str = "_de";

/// ¿Es un formulario corriente? Los envíos con archivos no se guardan.
fn fits(headers: &HeaderMap) -> bool {
    let of = |k: &str| headers.get(k).and_then(|v| v.to_str().ok());
    let size = of("content-length").and_then(|n| n.parse::<usize>().ok());
    size.is_some_and(|n| n <= MOST)
        && of("content-type").is_some_and(|t| t.starts_with("application/x-www-form-urlencoded"))
}
/// Aparta una copia de lo escrito antes de atenderlo.
pub async fn keep(path: &str, req: Request) -> (Request, Option<Sent>) {
    if !fits(req.headers()) {
        return (req, None);
    }
    let (head, body) = req.into_parts();
    let Ok(bytes) = axum::body::to_bytes(body, MOST).await else {
        return (Request::from_parts(head, Body::empty()), None);
    };
    let copy = Request::from_parts(head.clone(), Body::from(bytes.clone()));
    let sent = Form::from_request(copy, &())
        .await
        .ok()
        .map(|Form(pairs)| Sent {
            path: path.to_owned(),
            pairs,
        });
    (Request::from_parts(head, Body::from(bytes)), sent)
}
impl Sent {
    #[cfg(test)]
    pub fn of(path: &str, pairs: &[(&str, &str)]) -> Sent {
        Sent {
            path: path.into(),
            pairs: (pairs.iter())
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }
    /// Su huella: adónde iba y todo lo escrito.
    pub fn print(&self) -> [u8; 32] {
        use sha2::{Digest, Sha256};
        let mut h = Sha256::new();
        let words = self.pairs.iter().flat_map(|(k, v)| [k, v]);
        for w in std::iter::once(&self.path).chain(words) {
            h.update(w.len().to_le_bytes());
            h.update(w)
        }
        h.finalize().into()
    }
    fn get(&self, key: &str) -> &str {
        let pair = self.pairs.iter().find(|p| p.0 == key);
        pair.map_or("", |p| p.1.as_str())
    }
    /// La pantalla de la que salió: la que dice el formulario, la que dice el navegador o, si no lo dice
    /// nadie, la que le toca.
    pub fn home(&self, referer: &str) -> String {
        for said in [self.get(HOME), referer] {
            let path = said.split('?').next().unwrap_or(said);
            if !said.is_empty() && perms::route(false, path).is_some() {
                return ui::safe(said).to_owned();
            }
        }
        let (id, index) = (self.get("id"), self.get("index"));
        let number = |v: &str| v.parse::<u64>().is_ok_and(|n| n > 0);
        match (self.path.as_str(), Op::parse(self.get("op"))) {
            ("/crm/guardar", Op::Product | Op::Activate) => "/crm/catalogo".into(),
            ("/crm/guardar", Op::Create) => "/crm?new=1".into(),
            ("/crm/guardar", Op::Line | Op::Unline | Op::Terms | Op::Contract | Op::Sign)
                if number(id) && index.parse::<usize>().is_ok() =>
            {
                format!("/crm/p/{id}/{index}")
            }
            ("/crm/guardar", _) if number(id) => format!("/crm/f/{id}"),
            ("/crm/mando", _) => match self.get("op") {
                "goal" => "/crm/ajustes/objetivo".into(),
                "pause" | "resume" => "/crm/ajustes/automatizaciones".into(),
                _ => "/crm".into(),
            },
            (path, _) if perms::route(false, path).is_some() => path.to_owned(),
            _ => "/crm".into(),
        }
    }
}

// ── La pantalla, por dentro ──

/// Un campo de un formulario: lo que admite y dónde está escrito.
struct Control<'a> {
    tag: Tag<'a>,
    /// El texto de un cuadro grande.
    inside: Range<usize>,
    /// Las opciones de una lista, con el valor de cada una.
    options: Vec<(Tag<'a>, String)>,
    /// Dónde va lo que hay que corregir: debajo del campo o, en una casilla, detrás de su texto.
    after: usize,
    /// Su rótulo.
    label: String,
    /// Los desplegables del propio formulario que lo envuelven.
    folds: Vec<Tag<'a>>,
}
impl Control<'_> {
    fn name(&self) -> &str {
        self.tag.attr("name").unwrap_or_default()
    }
    fn kind(&self) -> &str {
        match self.tag.name {
            "input" => self.tag.attr("type").unwrap_or("text"),
            name => name,
        }
    }
    fn ticks(&self) -> bool {
        matches!(self.kind(), "checkbox" | "radio")
    }
    /// ¿Se escribe o se elige algo en él?
    fn open(&self) -> bool {
        !matches!(self.kind(), "hidden" | "button" | "file" | "password")
    }
    /// Qué le pasa a lo escrito, según lo que el propio campo pide.
    fn fault(&self, value: Option<&str>) -> Option<String> {
        let t = &self.tag;
        let need = t.has("required");
        let value = value.map(str::trim);
        if self.ticks() {
            let lost = need && value.is_none() && self.kind() == "checkbox";
            return lost.then(|| "Marca esta casilla para seguir".into());
        }
        let v = value?;
        if v.is_empty() {
            return need.then(|| match self.kind() {
                "select" => "Elige una opción".into(),
                "date" => "Falta la fecha".into(),
                "time" => "Falta la hora".into(),
                _ => "Falta este dato".into(),
            });
        }
        let limit = |key: &str| t.attr(key).and_then(|n| n.parse::<i64>().ok());
        let letters = crate::contacts::letters(v) as i64;
        if limit("maxlength").is_some_and(|n| letters > n) {
            let n = limit("maxlength").unwrap_or_default();
            return Some(format!(
                "Es demasiado largo: caben {n} letras y hay {letters}"
            ));
        }
        if limit("minlength").is_some_and(|n| letters < n) {
            return Some("Es demasiado corto".into());
        }
        if t.attr("inputmode") == Some("decimal") {
            return cents(v).err();
        }
        match self.kind() {
            "number" => {
                let (min, max) = (limit("min"), limit("max"));
                let n = v.parse::<i64>().ok();
                if n.is_some_and(|n| min.is_none_or(|m| n >= m) && max.is_none_or(|m| n <= m)) {
                    return None;
                }
                Some(match (min, max) {
                    (Some(a), Some(b)) => format!("Escribe un número entre {a} y {b}"),
                    _ => "Escribe un número entero".into(),
                })
            }
            "date" => {
                if v.parse::<NaiveDate>().is_err() {
                    return Some("Esa fecha no existe".into());
                }
                let past = t.attr("min").filter(|m| !m.is_empty() && v < *m);
                let next = t.attr("max").filter(|m| !m.is_empty() && v > *m);
                match (past, next) {
                    (Some(m), _) => Some(format!("Tiene que ser el {} o después", ui::date(m))),
                    (_, Some(m)) => Some(format!("Tiene que ser el {} o antes", ui::date(m))),
                    _ => None,
                }
            }
            "email" if !v.contains('@') => Some("Falta la @: escribe la dirección entera".into()),
            "url" if !v.starts_with("https://") => {
                Some("Escribe el enlace entero, empezando por https://".into())
            }
            _ => None,
        }
    }
}
struct FormAt<'a> {
    tag: Tag<'a>,
    /// Los desplegables que lo envuelven.
    folds: Vec<Tag<'a>>,
    controls: Vec<Control<'a>>,
    buttons: Vec<Tag<'a>>,
}
/// Los formularios de una pantalla que se envían a `path`. Vacío, todos.
fn forms<'a>(html: &'a str, path: &str) -> Vec<FormAt<'a>> {
    let mut out: Vec<FormAt> = vec![];
    let (mut folds, mut now): (Vec<usize>, Option<FormAt>) = (vec![], None);
    let mut label: Option<usize> = None;
    // Cuántos desplegables había abiertos al empezar el formulario.
    let mut outer = 0;
    let mut i = 0;
    while let Some(n) = html[i..].find('<') {
        let at = i + n;
        let rest = &html[at..];
        i = at + 1;
        if rest.starts_with("</details>") {
            folds.pop();
        } else if rest.starts_with("</form>") {
            out.extend(now.take())
        } else if rest.starts_with("</label>") {
            if let (Some(first), Some(f)) = (label.take(), now.as_mut()) {
                for c in f.controls.iter_mut().filter(|c| c.tag.from > first) {
                    if c.ticks() {
                        c.after = at + "</label>".len();
                        c.label = words(&html[c.tag.to..at])
                    } else {
                        c.label = words(&html[first..c.tag.from])
                    }
                }
            }
        } else if rest.as_bytes().get(1).is_some_and(u8::is_ascii_alphabetic) {
            let Some(t) = tag(html, at) else { continue };
            i = t.to;
            let skip = |end: &str| html[t.to..].find(end).map_or(html.len(), |n| t.to + n);
            match t.name {
                "script" => i = skip("</script>"),
                "style" => i = skip("</style>"),
                "details" => folds.push(at),
                "label" => label = Some(at),
                "form"
                    if t.attr("method") == Some("post")
                        && (path.is_empty() || t.attr("action") == Some(path)) =>
                {
                    outer = folds.len();
                    now = Some(FormAt {
                        folds: folds.iter().filter_map(|d| tag(html, *d)).collect(),
                        tag: t,
                        controls: vec![],
                        buttons: vec![],
                    })
                }
                "button" => {
                    if let Some(f) = &mut now {
                        f.buttons.push(t)
                    }
                }
                "input" | "select" | "textarea" => {
                    let end = match t.name {
                        "select" => skip("</select>"),
                        "textarea" => skip("</textarea>"),
                        _ => t.to,
                    };
                    let mut options = vec![];
                    if t.name == "select" {
                        let mut j = t.to;
                        while let Some(n) = html[j..end].find("<option") {
                            let Some(o) = tag(html, j + n) else { break };
                            j = o.to;
                            let text = html[j..].split('<').next().unwrap_or_default();
                            let value = o.attr("value").map_or(plain(text.trim()), str::to_owned);
                            options.push((o, value))
                        }
                    }
                    i = end;
                    let close = html[end..].find('>').filter(|_| end > t.to);
                    if let Some(f) = now.as_mut().filter(|_| t.has("name")) {
                        f.controls.push(Control {
                            inside: t.to..end,
                            after: close.map_or(end, |n| end + n + 1),
                            options,
                            label: t.attr("aria-label").unwrap_or_default().to_owned(),
                            folds: folds[outer.min(folds.len())..]
                                .iter()
                                .filter_map(|d| tag(html, *d))
                                .collect(),
                            tag: t,
                        })
                    }
                }
                _ => {}
            }
        }
    }
    out
}
/// El texto de un trozo de pantalla, sin etiquetas.
fn words(html: &str) -> String {
    let text = |part: &str| part.split_once('>').map_or("", |p| p.1).to_owned();
    let parts = html.split('<').enumerate();
    let text: String = parts
        .map(|(i, p)| if i == 0 { p.to_owned() } else { text(p) })
        .collect();
    plain(text.trim())
}
/// Lo que dice un formulario, para quien no lo puede enviar: cada rótulo con su valor. Nada si es para dar
/// de alta algo, que se nota porque lo obligatorio está en blanco.
pub fn shown(html: &str) -> String {
    let all = forms(html, "");
    let Some(form) = all.first() else {
        return String::new();
    };
    let mut rows = String::new();
    for c in form.controls.iter().filter(|c| c.open()) {
        let value = match c.kind() {
            "checkbox" | "radio" if c.tag.has("checked") => "Sí".into(),
            "checkbox" | "radio" => continue,
            "textarea" => plain(html[c.inside.clone()].trim()),
            "select" => (c.options.iter())
                .find(|(o, _)| o.has("selected"))
                .or(c.options.first())
                .filter(|(_, own)| !matches!(own.as_str(), "" | "0"))
                .map_or(String::new(), |(o, _)| {
                    plain(html[o.to..].split('<').next().unwrap_or_default())
                }),
            "date" => c.tag.attr("value").map_or(String::new(), ui::date),
            _ => c.tag.attr("value").unwrap_or_default().to_owned(),
        };
        if value.is_empty() && c.tag.has("required") {
            return String::new();
        }
        if !value.is_empty() && !c.label.is_empty() {
            rows += &format!("<dt>{}<dd>{}", esc(&c.label), esc(&value))
        }
    }
    if rows.is_empty() {
        return rows;
    }
    format!("<dl class=kv>{rows}</dl>")
}
/// Campos que dicen de qué registro es un formulario y qué hace: si no coinciden, es otro.
const WHICH: [&str; 7] = ["op", "id", "index", "key", "product", "reference", "tipo"];
impl FormAt<'_> {
    /// Cuánto se parece a lo que se envió. Nada, si es de otro registro o hace otra cosa.
    fn likeness(&self, sent: &Sent) -> Option<i64> {
        let mut score = 0;
        for c in self.controls.iter().filter(|c| c.kind() == "hidden") {
            let (name, value) = (c.name(), c.tag.attr("value").unwrap_or_default());
            let asked = sent.pairs.iter().any(|p| p.0 == name);
            if asked && WHICH.contains(&name) && value != sent.get(name) {
                return None;
            }
        }
        let named = |name: &str| self.controls.iter().any(|c| c.name() == name);
        let press = |k: &str, v: &str| {
            let hit = |b: &&Tag| b.attr("name") == Some(k) && b.attr("value") == Some(v);
            self.buttons.iter().any(|b| hit(&b))
        };
        for (k, v) in sent.pairs.iter().filter(|p| p.0 != HOME) {
            match named(k) || press(k, v) {
                true => score += 1,
                false if k == "op" => return None,
                false => score -= 1,
            }
        }
        let asked = |c: &&Control| c.open() && !c.ticks();
        let extra = self.controls.iter().filter(asked);
        let extra = extra.filter(|c| !sent.pairs.iter().any(|p| p.0 == c.name()));
        Some(score - extra.count() as i64)
    }
}

// ── La pantalla rellena ──

/// La misma pantalla, con lo que se escribió y lo que hay que corregir. `home` es su dirección.
pub fn refill(html: &str, home: &str, sent: &Sent, why: &Wrong) -> String {
    let forms = forms(html, &sent.path);
    let best = forms
        .iter()
        .filter_map(|f| f.likeness(sent).map(|n| (n, f)))
        .max_by_key(|(n, f)| (*n, std::cmp::Reverse(f.tag.from)));
    let mut cuts: Cuts = vec![];
    let note = |text: &str| {
        format!(
            "<div class='note bad wide' role=alert>{}<div><p><b>No se ha guardado.</b> {text}</p></div></div>",
            ui::icon("circle-alert")
        )
    };
    let Some((_, form)) = best.filter(|(_, f)| f.controls.iter().any(Control::open)) else {
        // Un botón suelto, o un formulario que ya no está: se dice arriba del todo.
        let at = tag_end(html, "<main");
        cuts.push((at..at, note(&format!("{}.", esc(&why.text)))));
        return apply(html, cuts);
    };
    let mut seen: std::collections::HashMap<&str, usize> = Default::default();
    let fields: Vec<(&Control, Option<&str>, Option<String>)> = (form.controls.iter())
        .filter(|c| c.open())
        .map(|c| {
            let mut mine = sent.pairs.iter().filter(|p| p.0 == c.name());
            let own = c.tag.attr("value").unwrap_or("on");
            let value = if c.ticks() {
                mine.find(|p| p.1 == own)
            } else {
                // Con varios campos del mismo nombre, cada uno recupera lo suyo.
                let n = seen.entry(c.name()).or_default();
                *n += 1;
                mine.nth(*n - 1)
            };
            let value = value.map(|p| p.1.as_str());
            let named = !why.field.is_empty() && why.field == c.name();
            let fault = c.fault(value).or_else(|| named.then(|| why.text.clone()));
            (c, value, fault)
        })
        .collect();
    let marked = fields.iter().filter(|f| f.2.is_some()).count();
    // Se abre lo que envuelve el formulario y, dentro, lo que esconda un dato escrito o por corregir.
    let own = |c: &Control| c.tag.attr("value").unwrap_or_default().to_owned();
    let inner = (fields.iter())
        .filter(|(c, value, fault)| {
            let typed = matches!(c.kind(), "text" | "number" | "date" | "textarea" | "email");
            fault.is_some() || typed && value.is_some_and(|v| !v.is_empty() && v != own(c))
        })
        .flat_map(|(c, ..)| &c.folds);
    let folds: BTreeSet<usize> = (form.folds.iter().chain(inner))
        .filter(|d| !d.has("open"))
        .map(|d| d.to - 1)
        .collect();
    cuts.extend(folds.into_iter().map(|at| (at..at, " open".to_owned())));
    // El navegador lleva hasta el primer campo que hay que mirar.
    let focus = fields.iter().position(|f| f.2.is_some()).unwrap_or(0);
    for (n, (c, value, fault)) in fields.iter().enumerate() {
        let mut extra = c.fill(*value, &mut cuts);
        if let Some(text) = fault {
            extra += &format!(" aria-invalid=true aria-describedby=mal-{n}");
            let text = esc(text);
            let text = format!("<small class='wide fielderr' id=mal-{n}>{text}.</small>");
            cuts.push((c.after..c.after, text))
        }
        if n == focus {
            extra += " autofocus"
        }
        cuts.push((c.tag.to - 1..c.tag.to - 1, extra))
    }
    let said = match marked {
        0 => esc(&why.text),
        1 => "Revisa el dato marcado".into(),
        _ => "Revisa los datos marcados".into(),
    };
    cuts.push((
        form.tag.to..form.tag.to,
        format!(
            "{}<input type=hidden name={HOME} value='{}'>",
            note(&format!("{said}. Lo que has escrito sigue aquí.")),
            esc(home)
        ),
    ));
    apply(html, cuts)
}
fn tag_end(html: &str, start: &str) -> usize {
    let at = html.find(start).unwrap_or(0);
    html[at..].find('>').map_or(0, |n| at + n + 1)
}
impl Control<'_> {
    /// Deja el campo como se envió. Devuelve lo que hay que añadir a su etiqueta.
    fn fill(&self, value: Option<&str>, cuts: &mut Cuts) -> String {
        let mut drop = |t: &Tag, key: &str| {
            if let Some(a) = t.attrs.iter().find(|a| a.0 == key) {
                cuts.push((a.2.clone(), String::new()))
            }
        };
        if self.ticks() {
            drop(&self.tag, "checked");
            return if value.is_some() { " checked" } else { "" }.into();
        }
        let Some(value) = value else {
            return String::new();
        };
        match self.kind() {
            "textarea" => cuts.push((self.inside.clone(), format!("\n{}", esc(value)))),
            "select" => {
                for (o, _) in &self.options {
                    drop(o, "selected");
                }
                for (o, _) in self.options.iter().filter(|(_, own)| own == value).take(1) {
                    cuts.push((o.to - 1..o.to - 1, " selected".into()))
                }
            }
            _ => {
                drop(&self.tag, "value");
                return format!(" value='{}'", esc(value));
            }
        }
        String::new()
    }
}
/// Aplica los cambios, que no se pisan, de delante atrás.
fn apply(html: &str, mut cuts: Cuts) -> String {
    cuts.sort_by_key(|c| (c.0.start, c.0.end));
    let mut out = String::with_capacity(html.len() + 2048);
    let mut at = 0;
    for (range, text) in cuts {
        if range.start < at {
            continue;
        }
        out += &html[at..range.start];
        out += &text;
        at = range.end
    }
    out + &html[at..]
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "<main id=contenido><details><summary>Nuevo</summary>\
        <form method=post action=/crm/guardar><input type=hidden name=id value=1><input type=hidden name=op value=presupuesto>\
        <label>Del catálogo<select name=product><option value=3>Web</option></select></label><label>Unidades<input name=qty type=number min=1 max=10000 value=1 required></label><button>Crear</button></form>\
        <form method=post action=/crm/guardar><input type=hidden name=id value=1><input type=hidden name=op value=presupuesto><input type=hidden name=rev value=8>\
        <label class=wide>Concepto<input name=text required></label><label>Unidades<input name=qty type=number min=1 max=10000 value=1 required></label>\
        <label>Precio<input name=price inputmode=decimal required></label><label>IVA<input type=number name=rate min=0 max=100 value=21 required></label>\
        <label>Fase<select name=stage><option selected>Lead</option><option >Cliente</option></select></label><textarea name=terms>antes</textarea>\
        <label><input type=checkbox name=ok value=si checked required> Conforme</label><button>Crear</button></form></details></main>";

    fn sent(extra: &[(&str, &str)]) -> Sent {
        let base = [("id", "1"), ("op", "presupuesto"), ("rev", "3")];
        let all = base.iter().chain(extra);
        Sent {
            path: "/crm/guardar".into(),
            pairs: all.map(|(k, v)| (k.to_string(), v.to_string())).collect(),
        }
    }
    const WRITTEN: [(&str, &str); 6] = [
        ("text", "Diseño <b> 'x'"),
        ("qty", "2"),
        ("price", "1.452,00 €"),
        ("stage", "Cliente"),
        ("terms", "\"después\""),
        ("ok", "si"),
    ];

    #[test]
    fn vuelve_lo_escrito_y_se_senala_el_campo() {
        let sent = sent(&[&WRITTEN[..], &[("rate", "")]].concat());
        let html = refill(PAGE, "/crm/f/1", &sent, &wrong("", "da igual"));
        let (first, second) = html.split_once("</form>").unwrap();
        // El otro formulario de la pantalla, que hace lo mismo con otros campos, no se toca.
        assert!(first.starts_with("<main id=contenido><details open>") && !first.contains("note"));
        assert!(second.contains("name=text required value='Diseño &lt;b&gt; &#39;x&#39;'"));
        assert!(second.contains("max=10000 required value='2'"));
        assert!(second.contains("value='1.452,00 €'"));
        assert!(second.contains("<option>Lead</option><option  selected>Cliente</option>"));
        assert!(second.contains("name=terms>\n&quot;después&quot;</textarea>"));
        assert!(second.contains("<input type=checkbox name=ok value=si required checked>"));
        // La revisión es la de ahora, no la que se envió.
        assert!(second.contains("name=rev value=8>"));
        assert_eq!(second.matches("fielderr").count(), 1);
        assert!(second.contains(
            "name=rate min=0 max=100 required value='' aria-invalid=true aria-describedby=mal-3 autofocus>\
             <small class='wide fielderr' id=mal-3>Falta este dato.</small></label>"
        ));
        assert!(second.contains("name=_de value='/crm/f/1'>"));
    }
    #[test]
    fn se_abre_mas_opciones_si_dentro_hay_algo() {
        let page = "<main id=contenido><form method=post action=/crm/guardar><input type=hidden name=op value=presupuesto><label>Nombre<input name=text required></label>\
            <details class=more><summary>Más opciones</summary><label>Lugar<input name=place maxlength=5></label></details><button>Crear</button></form></main>";
        let open = |place: &str| {
            let sent = sent(&[("text", ""), ("place", place)]);
            refill(page, "/crm", &sent, &wrong("", "No")).contains("<details class=more open>")
        };
        assert!(open("Casa") && open("Demasiado"));
        assert!(!open(""));
    }
    #[test]
    fn quien_no_puede_enviarlo_lee_lo_que_dice() {
        let form = "<form method=post action=/x><input type=hidden name=id value=1><label class=wide>Nombre<input name=a required value='Ana &amp; Eva'></label>\
            <label>Tipo<select name=b><option value=1>Uno</option><option value=2 selected>Dos</option></select></label><label>Equipo<select name=c><option value=0>Sin equipo</option></select></label>\
            <label>Entrega<input type=date name=d value=2019-05-02></label><label>Notas<textarea name=e>\nUna <b>nota</textarea></label><label>Vacío<input name=f></label>\
            <label><input type=checkbox name=g checked> Avisos</label><label><input type=checkbox name=h> Otros</label><button>Guardar</button></form>";
        assert_eq!(
            shown(form),
            "<dl class=kv><dt>Nombre<dd>Ana &amp; Eva<dt>Tipo<dd>Dos<dt>Entrega<dd>2 may 2019<dt>Notas<dd>Una &lt;b&gt;nota<dt>Avisos<dd>Sí</dl>"
        );
        assert_eq!(shown(&form.replace("Ana &amp; Eva", "")), "");
        assert_eq!(
            shown("<form method=post action=/x><button name=op value=y>Completar</button></form>"),
            ""
        );
    }
    #[test]
    fn el_motivo_del_servidor_va_al_campo_que_dice_o_arriba() {
        let ok = sent(&[&WRITTEN[..], &[("rate", "21")]].concat());
        let html = refill(PAGE, "/crm/f/1", &ok, &wrong("text", "Ya existe."));
        assert!(html.contains("aria-describedby=mal-0 autofocus><small class='wide fielderr' id=mal-0>Ya existe.</small>"));
        let html = refill(PAGE, "/crm/f/1", &ok, &wrong("", "Está <cerrado>"));
        assert!(html.contains("<b>No se ha guardado.</b> Está &lt;cerrado&gt;. Lo que has"));
        assert!(!html.contains("fielderr"));
        // Sin su formulario, el aviso va al principio de la pantalla y nada más cambia.
        let html = refill(
            "<main id=contenido><p>Hola</p></main>",
            "/crm",
            &ok,
            &wrong("", "No"),
        );
        assert!(html.starts_with("<main id=contenido><div class='note bad wide'"));
        assert!(html.ends_with("</div><p>Hola</p></main>"));
        // Lo mismo si el que hay es de otro registro.
        let other = PAGE.replace("name=id value=1", "name=id value=2");
        assert!(!refill(&other, "/crm", &ok, &wrong("", "No")).contains("1.452"));
    }
    #[test]
    fn cada_campo_dice_lo_que_le_falta() {
        let said = |field: &str, value: &str| {
            let html = format!("<form method=post action=/x>{field}</form>");
            forms(&html, "/x")[0].controls[0].fault(Some(value))
        };
        let number = "<input type=number name=a min=1 max=9 required>";
        assert_eq!(said(number, "5"), None);
        assert_eq!(said(number, "12").unwrap(), "Escribe un número entre 1 y 9");
        assert_eq!(
            said(number, "1,5").unwrap(),
            "Escribe un número entre 1 y 9"
        );
        let short = "<input name=a maxlength=3>";
        assert_eq!(said(short, "ñññ"), None);
        assert!(
            said(short, "ññññ")
                .unwrap()
                .contains("caben 3 letras y hay 4")
        );
        assert_eq!(said(short, ""), None);
        let day = "<input type=date name=a min='2019-05-02' max='2019-06-01'>";
        assert_eq!(said(day, "2019-05-02"), None);
        assert!(
            said(day, "2019-05-01")
                .unwrap()
                .contains("2 may 2019 o después")
        );
        assert!(
            said(day, "2019-06-02")
                .unwrap()
                .contains("1 jun 2019 o antes")
        );
        assert!(said(day, "2019-02-30").is_some());
        assert!(said("<input name=a inputmode=decimal>", "1.2.3").is_some());
        assert_eq!(said("<input name=a inputmode=decimal>", "1.200,30"), None);
        assert!(said("<select name=a required><option value=''>…</select>", "").is_some());
    }
    #[test]
    fn el_texto_del_servidor_web_no_sale() {
        let raw = "Failed to deserialize form body: rate: cannot parse integer from empty string";
        assert_eq!(
            unread(raw),
            wrong("rate", "Falta un número o no se entiende")
        );
        for raw in [
            "",
            "Failed to buffer the request body: length limit exceeded",
        ] {
            let why = unread(raw);
            assert!(
                why.field.is_empty() && !why.text.contains("body"),
                "{why:?}"
            );
        }
    }
    #[test]
    fn se_vuelve_a_donde_se_estaba() {
        let of = |path: &str, pairs: &[(&str, &str)], referer: &str| {
            Sent {
                path: path.into(),
                pairs: pairs
                    .iter()
                    .map(|(k, v)| (k.to_string(), v.to_string()))
                    .collect(),
            }
            .home(referer)
        };
        let nota = [("op", "nota"), ("id", "7")];
        assert_eq!(of("/crm/guardar", &nota, "/crm/f/7?x=1"), "/crm/f/7?x=1");
        assert_eq!(of("/crm/guardar", &nota, ""), "/crm/f/7");
        // Tras un primer intento la dirección es la del formulario, que no se puede abrir.
        assert_eq!(of("/crm/guardar", &nota, "/crm/guardar"), "/crm/f/7");
        let de = [("_de", "/crm/agenda"), ("op", "nota"), ("id", "7")];
        assert_eq!(of("/crm/guardar", &de, "/crm/guardar"), "/crm/agenda");
        for fuera in ["https://example.org/crm", "//example.org", "/crm/no-existe"] {
            let de = [("_de", fuera), ("op", "nota"), ("id", "7")];
            assert_eq!(of("/crm/guardar", &de, fuera), "/crm/f/7");
        }
        let linea = [("op", "linea"), ("id", "7"), ("index", "2")];
        assert_eq!(of("/crm/guardar", &linea, ""), "/crm/p/7/2");
        assert_eq!(of("/crm/cobros", &[], ""), "/crm/cobros");
        assert_eq!(
            of("/crm/mando", &[("op", "goal")], ""),
            "/crm/ajustes/objetivo"
        );
        assert_eq!(of("/crm/invitar/1/0", &[], ""), "/crm");
    }
}
