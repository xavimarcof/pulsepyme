//! Las plantillas: los mensajes que Meta ha aprobado para empezar una conversación. Se escriben en su
//! administrador; aquí se traen, se rellenan y se mandan.
use super::*;

/// Dónde se guardan, en `STATE`.
const LIST: &str = "plantillas";
/// Cada cuánto se vuelven a pedir, en segundos.
const FRESH: i64 = 3600;
/// Lo que cabe en cada hueco.
const HOLE: usize = 600;

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Template {
    pub name: String,
    pub lang: String,
    /// De publicidad: no se manda a quien ha pedido la baja.
    pub promo: bool,
    pub head: String,
    pub body: String,
    pub foot: String,
    /// Los huecos llevan nombre, y no número.
    named: bool,
    /// Los huecos, por su orden: primero los de la cabecera.
    top: Vec<String>,
    mid: Vec<String>,
    /// Lleva algo que desde aquí no se puede rellenar.
    pub odd: bool,
}
impl Template {
    pub fn mark(&self) -> String {
        format!("{}:{}", self.name, self.lang)
    }
    /// Cómo se llama cada hueco en el formulario.
    pub fn holes(&self) -> Vec<String> {
        let label = |h: &String| match self.named {
            true => h.replace('_', " "),
            false => format!("Hueco {h}"),
        };
        let top = self.top.iter().map(|h| match self.top.len() {
            1 if !self.named => "Hueco del título".into(),
            _ => label(h),
        });
        top.chain(self.mid.iter().map(label)).collect()
    }
    /// El texto entero, tal como lo lee quien lo recibe.
    pub fn whole(&self) -> String {
        let parts = [&self.head, &self.body, &self.foot];
        let parts: Vec<&str> = (parts.iter())
            .filter(|p| !p.is_empty())
            .map(|p| p.as_str())
            .collect();
        parts.join("\n\n")
    }
    fn read(v: &Value) -> Option<Self> {
        let word = |v: &Value, k: &str| v[k].as_str().unwrap_or_default().to_owned();
        if word(v, "status") != "APPROVED" {
            return None;
        }
        let mut t = Template {
            name: word(v, "name"),
            lang: word(v, "language"),
            promo: word(v, "category") == "MARKETING",
            named: word(v, "parameter_format") == "NAMED",
            odd: word(v, "category") == "AUTHENTICATION",
            ..Default::default()
        };
        for c in v["components"].as_array().into_iter().flatten() {
            let text = word(c, "text");
            match word(c, "type").to_uppercase().as_str() {
                "HEADER" if word(c, "format").to_uppercase() == "TEXT" => {
                    t.top = holes(&text);
                    t.head = text
                }
                "BODY" => {
                    t.mid = holes(&text);
                    t.body = text
                }
                "FOOTER" => t.foot = text,
                "BUTTONS" => {
                    // Un botón con un hueco en su dirección, o que copia un código, pide un dato más.
                    let list = c["buttons"].as_array().cloned().unwrap_or_default();
                    t.odd |= list.iter().any(|b| {
                        !holes(&word(b, "url")).is_empty()
                            || !matches!(
                                word(b, "type").as_str(),
                                "QUICK_REPLY" | "URL" | "PHONE_NUMBER"
                            )
                    })
                }
                _ => t.odd = true,
            }
        }
        let good = |s: &str, more: &[u8]| {
            !s.is_empty()
                && s.len() <= 512
                && s.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || more.contains(&b))
        };
        (good(&t.name, b"_") && good(&t.lang, b"_") && !t.body.is_empty()).then_some(t)
    }
    fn fill(&self, text: &str, holes: &[String], with: &[String]) -> String {
        // De una pasada: lo que se escribe en un hueco no se vuelve a leer.
        let mut out = String::new();
        let mut rest = text;
        while let Some(i) = rest.find("{{") {
            let Some(j) = rest[i..].find("}}") else { break };
            let name = rest[i + 2..i + j].trim();
            out += &rest[..i];
            match holes.iter().position(|h| h == name) {
                Some(n) => out += with.get(n).map_or("", String::as_str),
                None => out += &rest[i..i + j + 2],
            }
            rest = &rest[i + j + 2..]
        }
        out + rest
    }
}
/// Los huecos de un texto, sin repetir: `{{1}}` o `{{nombre}}`.
fn holes(text: &str) -> Vec<String> {
    let mut list: Vec<String> = vec![];
    for part in text.split("{{").skip(1) {
        if let Some((name, _)) = part.split_once("}}") {
            let name = name.trim().to_owned();
            if !name.is_empty() && name.len() <= 60 && !list.contains(&name) {
                list.push(name)
            }
        }
    }
    // Meta los espera por número.
    if list.iter().all(|h| h.parse::<u32>().is_ok()) {
        list.sort_by_key(|h| h.parse::<u32>().unwrap_or_default())
    }
    list
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct Shelf {
    /// Cuándo se pidieron, aunque no contestara.
    tried: i64,
    pub at: i64,
    pub list: Vec<Template>,
    /// Por qué no se han podido traer.
    pub fault: String,
}
pub(super) fn shelf(db: &Database) -> Shelf {
    store::state(db, LIST).unwrap_or_default()
}
/// ¿Toca volver a pedirlas?
pub(super) fn old(db: &Database) -> bool {
    shelf(db).tried + FRESH < org::now()
}
/// Pide a Meta las que hay.
pub(super) async fn refresh(db: &Database) -> Res<()> {
    let keys = keys();
    let mut shelf = shelf(db);
    let mut list = vec![];
    let mut after = String::new();
    shelf.fault.clear();
    for _ in 0..10 {
        let mut path = format!(
            "{}/message_templates?fields=name,language,status,category,components,parameter_format&limit=100",
            keys.waba
        );
        if !after.is_empty() {
            path += &format!("&after={after}")
        }
        let order = Order {
            way: Way::Get,
            token: keys.token.clone(),
            path,
            ..Default::default()
        };
        let got = wire::call(&order, &[]).await;
        if !got.good() {
            shelf.fault = told(&got);
            break;
        }
        list.extend((got.body["data"].as_array().into_iter().flatten()).filter_map(Template::read));
        let next = &got.body["paging"];
        after = next["cursors"]["after"].as_str().unwrap_or_default().into();
        if next["next"].is_null() || after.is_empty() {
            break;
        }
    }
    shelf.tried = org::now();
    if shelf.fault.is_empty() {
        list.sort_by(|a, b| (&a.name, &a.lang).cmp(&(&b.name, &b.lang)));
        (shelf.at, shelf.list) = (shelf.tried, list)
    }
    store::change(db, |d| d.set(LIST, &shelf))
}
/// Rellena una. Da el texto que leerá la persona y lo que se le manda a Meta.
pub(super) fn fill(
    db: &Database,
    mark: &str,
    with: &[String],
    c: Option<&Contact>,
) -> Result<(String, Value), Halt> {
    let shelf = shelf(db);
    let Some(t) = shelf.list.iter().find(|t| t.mark() == mark && !t.odd) else {
        return no("", "Esa plantilla ya no está. Elige otra");
    };
    if t.promo && refuses(db, c)? {
        return no(
            "",
            "Ha pedido no recibir publicidad, y esta plantilla lo es. Elige otra",
        );
    }
    // Meta no admite saltos de línea en los huecos.
    let with: Vec<String> = with.iter().map(|w| tidy(w)).collect();
    if with.len() != t.top.len() + t.mid.len() || with.iter().any(String::is_empty) {
        return no("", "Rellena todos los huecos de la plantilla");
    }
    if with.iter().any(|w| w.chars().count() > HOLE) {
        return no("", "En cada hueco caben 600 letras");
    }
    let (top, mid) = with.split_at(t.top.len());
    let part = |kind: &str, holes: &[String], with: &[String]| {
        let list: Vec<Value> = (holes.iter().zip(with))
            .map(|(h, w)| match t.named {
                true => json!({"type": "text", "parameter_name": h, "text": w}),
                false => json!({"type": "text", "text": w}),
            })
            .collect();
        json!({"type": kind, "parameters": list})
    };
    let mut parts = vec![];
    if !top.is_empty() {
        parts.push(part("header", &t.top, top))
    }
    if !mid.is_empty() {
        parts.push(part("body", &t.mid, mid))
    }
    let mut body = json!({"name": t.name, "language": {"code": t.lang}});
    if !parts.is_empty() {
        body["components"] = parts.into()
    }
    let said = Template {
        head: t.fill(&t.head, &t.top, top),
        body: t.fill(&t.body, &t.mid, mid),
        ..t.clone()
    };
    Ok((said.whole(), body))
}
/// ¿Ha pedido que no se le mande publicidad?
pub(super) fn refuses(db: &Database, c: Option<&Contact>) -> Res<bool> {
    let email = c.map(|c| c.email.trim().to_ascii_lowercase());
    let email = email.filter(|e| !e.is_empty());
    let list = dashboard::read(db)?.optouts;
    Ok(email.is_some_and(|e| list.has(&e)))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn los_huecos_se_rellenan_una_vez_y_en_su_orden() {
        let v = json!({"name":"aviso","language":"es","status":"APPROVED","category":"UTILITY",
            "components":[{"type":"HEADER","format":"TEXT","text":"Hola {{1}}"},
                {"type":"BODY","text":"Lo {{2}} de {{1}} está listo, {{2}}."},{"type":"FOOTER","text":"Bar Sol"}]});
        let t = Template::read(&v).expect("plantilla");
        assert_eq!(t.holes(), ["Hueco del título", "Hueco 1", "Hueco 2"]);
        assert!(!t.odd && !t.promo);
        let with = ["{{2}}".to_owned(), "x".into()];
        assert_eq!(
            t.fill(&t.body, &t.mid, &with),
            "Lo x de {{2}} está listo, x."
        );
        assert_eq!(t.fill("sin cerrar {{1", &t.mid, &with), "sin cerrar {{1");
    }
    #[test]
    fn lo_que_no_se_puede_rellenar_se_dice_y_lo_no_aprobado_no_sale() {
        let of = |status: &str, more: Value| {
            Template::read(
                &json!({"name":"a","language":"es_ES","status":status,"category":"MARKETING",
                "components":[{"type":"BODY","text":"Hola"}, more]}),
            )
        };
        let buttons =
            |b: Value| of("APPROVED", json!({"type":"BUTTONS","buttons":[b]})).expect("sí");
        assert!(of("PENDING", Value::Null).is_none());
        assert!(
            of("APPROVED", json!({"type":"HEADER","format":"IMAGE"}))
                .expect("sí")
                .odd
        );
        assert!(!buttons(json!({"type":"URL","url":"https://a.example"})).odd);
        assert!(buttons(json!({"type":"URL","url":"https://a.example/{{1}}"})).odd);
        assert!(buttons(json!({"type":"COPY_CODE"})).odd);
        assert!(buttons(json!({"type":"QUICK_REPLY"})).promo);
    }
}
