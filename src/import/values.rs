//! Normalización y validación de valores importados. Reglas deterministas, sin servicios externos.
use crate::states::choices;
use chrono::{Datelike, NaiveDate};

choices! {
    /// Tipo de una celda. El lector escribe su letra delante del valor.
    pub enum CellKind {
        Text = "s",
        /// Texto recortado por exceder la longitud máxima.
        Cut = "t",
        Number = "n",
        Date = "d",
        Bool = "b",
        /// Error de Excel, como `#N/D`.
        Error = "e",
    }
}
impl CellKind {
    /// Celda de este tipo tal como la escribe el lector.
    pub fn cell(self, v: impl std::fmt::Display) -> String {
        format!("{self}{v}")
    }
}
/// Celda tal como la entrega el lector.
#[derive(Clone, Copy)]
pub struct Cell<'a> {
    pub kind: CellKind,
    pub v: &'a str,
}
impl<'a> Cell<'a> {
    pub fn raw(s: &'a str) -> Self {
        let Some(first) = s.chars().next() else {
            return Self::text("");
        };
        let (kind, v) = s.split_at(first.len_utf8());
        Self {
            kind: CellKind::parse(kind),
            v,
        }
    }
    pub fn text(v: &'a str) -> Self {
        Self {
            kind: CellKind::Text,
            v,
        }
    }
    pub fn is_empty(&self) -> bool {
        self.v.trim().is_empty() && self.kind != CellKind::Error
    }
    /// Valor legible para mostrarlo en pantalla.
    pub fn show(&self) -> String {
        match self.kind {
            CellKind::Error => "#ERROR".into(),
            CellKind::Bool => if self.v == "1" { "Sí" } else { "No" }.into(),
            CellKind::Date => self.v.replace('T', " "),
            CellKind::Number => self.v.replace('.', ","),
            CellKind::Text | CellKind::Cut | CellKind::Unknown => self.v.trim().to_owned(),
        }
    }
    /// Texto sin ambigüedad de formato: los números enteros conservan sus cifras.
    pub fn plain(&self) -> String {
        match self.kind {
            CellKind::Error => String::new(),
            CellKind::Date => self.v.split('T').next().unwrap_or_default().to_owned(),
            _ => self.v.trim().to_owned(),
        }
    }
}

/// Minúsculas, sin acentos ni puntuación, espacios simples. Para comparar encabezados y nombres.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut gap = false;
    for c in s.chars().flat_map(char::to_lowercase) {
        let c = match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            'ç' => 'c',
            'º' | 'ª' | '°' => ' ',
            c => c,
        };
        if c.is_alphanumeric() || c == '%' {
            if gap && !out.is_empty() {
                out.push(' ')
            }
            gap = false;
            out.push(c)
        } else {
            gap = true
        }
    }
    out
}
/// Nombre de empresa plegado y sin forma jurídica, para detectar posibles duplicados.
pub fn company_key(s: &str) -> String {
    let mut f = fold(s);
    for tail in [
        " s l u", " slu", " s l l", " sll", " s l", " sl", " s a u", " sau", " s a", " sa",
        " s c p", " scp", " s c", " sc", " c b", " cb", " s coop", " scoop",
    ] {
        if let Some(rest) = f.strip_suffix(tail) {
            f = rest.to_owned();
            break;
        }
    }
    f
}

pub fn email(v: &str) -> Result<String, &'static str> {
    let mut v = v.trim();
    if let (Some(a), Some(b)) = (v.find('<'), v.rfind('>')) {
        if a < b {
            v = &v[a + 1..b]
        }
    }
    let v = v
        .trim()
        .trim_start_matches("mailto:")
        .trim_end_matches(['.', ',', ';'])
        .to_lowercase();
    const BAD: &str = "no parece un correo electrónico válido";
    let Some((local, domain)) = v.split_once('@') else {
        return Err(BAD);
    };
    if v.chars().count() > 254
        || local.is_empty()
        || local.len() > 64
        || domain.contains('@')
        || local.starts_with('.')
        || local.ends_with('.')
        || local.contains("..")
        || !local
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._%+-'&=~!#$*/?^`{|}".contains(c))
    {
        return Err(BAD);
    }
    let labels: Vec<&str> = domain.split('.').collect();
    if labels.len() < 2
        || labels.iter().any(|l| {
            l.is_empty()
                || l.chars().count() > 63
                || l.starts_with('-')
                || l.ends_with('-')
                || !l.chars().all(|c| c.is_alphanumeric() || c == '-')
        })
        || labels
            .last()
            .is_some_and(|t| t.chars().count() < 2 || t.chars().all(|c| c.is_ascii_digit()))
    {
        return Err(BAD);
    }
    Ok(v)
}

/// Teléfono limpio para guardar. Conserva el prefijo internacional y los ceros iniciales.
pub fn phone(c: Cell) -> Result<String, &'static str> {
    let v = c.v.trim();
    if c.kind == CellKind::Number && v.contains('.') {
        return Err("no es un número de teléfono");
    }
    let lower = v.to_lowercase();
    let (main, ext) = match lower.find("ext").or_else(|| lower.find(" x")) {
        Some(i) if lower.len() == v.len() && v.is_char_boundary(i) => (&v[..i], v[i..].trim()),
        _ => (v, ""),
    };
    let main = main.trim().trim_start_matches("tel:").trim();
    if main
        .chars()
        .any(|c| !(c.is_ascii_digit() || " +()-./".contains(c) || c == '\u{a0}'))
        || main.chars().skip(1).any(|c| c == '+')
    {
        return Err("contiene caracteres que no son de un teléfono");
    }
    let digits = main.chars().filter(char::is_ascii_digit).count();
    if digits < 6 {
        return Err("es demasiado corto para ser un teléfono");
    }
    if digits > 15 {
        return Err("es demasiado largo para ser un teléfono");
    }
    let mut out = String::new();
    for ch in main.chars() {
        let ch = if ch == '\u{a0}' { ' ' } else { ch };
        if ch == ' ' && out.ends_with(' ') {
            continue;
        }
        out.push(ch)
    }
    if !ext.is_empty() {
        out.push(' ');
        out.push_str(ext)
    }
    Ok(out)
}
fn phone_digits(v: &str) -> String {
    v.chars().filter(char::is_ascii_digit).collect()
}
/// Cifras significativas para comparar teléfonos: sin prefijo de España ni separadores.
pub fn phone_key(v: &str) -> String {
    let lower = v.to_lowercase();
    let main = lower.split("ext").next().unwrap_or_default();
    let mut d = phone_digits(main);
    if let Some(rest) = d.strip_prefix("00") {
        d = rest.to_owned()
    }
    if d.len() == 11 && d.starts_with("34") {
        d = d[2..].to_owned()
    }
    if d.len() < 6 { String::new() } else { d }
}

/// ¿Es España este país? Sin país, también.
pub fn spain(country: &str) -> bool {
    matches!(
        fold(country).as_str(),
        "" | "espana" | "spain" | "es" | "espanya" | "esp" | "reino de espana"
    )
}
/// Con qué empieza el NIF-IVA de cada país que no es España.
const VAT: [&str; 32] = [
    "AT", "BE", "BG", "CH", "CY", "CZ", "DE", "DK", "EE", "EL", "FI", "FR", "GB", "GR", "HR", "HU",
    "IE", "IT", "LT", "LU", "LV", "MT", "NL", "NO", "PL", "PT", "RO", "SE", "SI", "SK", "SM", "XI",
];
/// ¿Es de España una dirección? Lo dice su país. Si falta, sí, salvo que un teléfono lleve el prefijo de otro o
/// el NIF-IVA sea de otro, y nada lo contradiga.
pub fn local(country: &str, phones: [&str; 2], tax: &str) -> bool {
    if !country.is_empty() {
        return spain(country);
    }
    let prefix = |v: &str| {
        let v = v.trim_start_matches([' ', '(']);
        let code = v.strip_prefix('+').or_else(|| v.strip_prefix("00"))?;
        Some(phone_digits(code).starts_with("34"))
    };
    let id = tax_id(tax, true).ok();
    let id = id.and_then(|id| match id.get(..2)? {
        code if VAT.contains(&code) => Some(false),
        code => (!code.bytes().all(|b| b.is_ascii_alphabetic())).then_some(true),
    });
    let signs = [prefix(phones[0]), prefix(phones[1]), id];
    let mut signs = signs.into_iter().flatten().peekable();
    signs.peek().is_none() || signs.any(|here| here)
}
/// Provincias cuyo código postal empieza por cero, con su comunidad y sus poblaciones mayores. La primera es la 01.
const ZERO: [&str; 9] = [
    "alava|araba|araba alava|alava araba|pais vasco|euskadi|vitoria|vitoria gasteiz|gasteiz|llodio|amurrio",
    "albacete|castilla la mancha|hellin|villarrobledo|almansa|la roda|caudete",
    "alicante|alacant|alicante alacant|alacant alicante|comunidad valenciana|comunitat valenciana|elche|elx|torrevieja|orihuela|benidorm|alcoy|alcoi|elda|petrer|san vicente del raspeig|sant vicent del raspeig|denia|villena|santa pola|villajoyosa|la vila joiosa|javea|xabia|calpe|calp|altea|crevillente|novelda|ibi|campello|el campello|mutxamel|aspe|pilar de la horadada|guardamar del segura|rojales|almoradi|callosa de segura|orihuela costa|moraira|teulada|benissa|alfaz del pi|l alfas del pi|san fulgencio|san miguel de salinas|la nucia",
    "almeria|andalucia|roquetas de mar|el ejido|nijar|adra|vicar|huercal overa|huercal de almeria|mojacar|vera|cuevas del almanzora|garrucha|aguadulce|berja|carboneras|albox",
    "avila|castilla y leon|arevalo|arenas de san pedro|el tiemblo|candeleda",
    "badajoz|extremadura|merida|don benito|almendralejo|villanueva de la serena|zafra|montijo|olivenza|jerez de los caballeros|villafranca de los barros|azuaga",
    "baleares|islas baleares|illes balears|balears|mallorca|menorca|ibiza|eivissa|formentera|palma|palma de mallorca|calvia|manacor|inca|llucmajor|marratxi|mahon|mao|ciutadella|ciutadella de menorca|santa eulalia del rio|santa eularia des riu|san antonio abad|sant antoni de portmany|alcudia|pollensa|pollenca|felanitx|andratx|santanyi|soller",
    "barcelona|cataluna|catalunya|hospitalet de llobregat|l hospitalet de llobregat|l hospitalet|badalona|terrassa|tarrasa|sabadell|mataro|santa coloma de gramenet|cornella|cornella de llobregat|sant cugat|sant cugat del valles|sant boi de llobregat|rubi|manresa|vilanova i la geltru|viladecans|castelldefels|el prat de llobregat|granollers|cerdanyola del valles|mollet del valles|esplugues de llobregat|gava|sant feliu de llobregat|igualada|vic|vilafranca del penedes|sitges|ripollet|sant adria de besos|montcada i reixac|sant joan despi|barbera del valles|premia de mar|martorell|pineda de mar|molins de rei|calella|malgrat de mar|berga|cardedeu|sant just desvern",
    "burgos|castilla y leon|miranda de ebro|aranda de duero|briviesca|medina de pomar",
];
/// ¿Es este código postal, que empieza por cero, el de la provincia o la población que se dice? Vale también
/// «Alicante/Alacant», «Torrevieja (Alicante)» o «Provincia de Burgos».
pub fn zip_fits(zip: &str, region: &str, city: &str) -> bool {
    let province = zip.get(1..2).and_then(|d| d.parse::<usize>().ok());
    let known = province.and_then(|d| ZERO.get(d.checked_sub(1)?));
    let Some(known) = known.filter(|_| zip.starts_with('0')) else {
        return false;
    };
    let is = |v: &str| {
        let v = fold(v);
        let v = v.strip_prefix("provincia de ").unwrap_or(&v);
        known.split('|').any(|name| name == v)
    };
    let said = |v: &str| is(v) || v.split(['/', '(', ')', ',', '-']).any(is);
    said(region) || said(city)
}
const DNI: &[u8] = b"TRWAGMYFPDXBNJZSQVHLCKE";
fn dni_letter(n: u32) -> char {
    DNI[(n % 23) as usize] as char
}
fn cif_control(digits: &str) -> u32 {
    let d: Vec<u32> = digits.bytes().map(|b| u32::from(b - b'0')).collect();
    let even: u32 = [1, 3, 5].iter().map(|i| d[*i]).sum();
    let odd: u32 = [0, 2, 4, 6]
        .iter()
        .map(|i| {
            let x = d[*i] * 2;
            x / 10 + x % 10
        })
        .sum();
    (10 - (even + odd) % 10) % 10
}
/// Identificación fiscal normalizada. Valida NIF, NIE y CIF españoles; acepta identificadores
/// extranjeros cuando el país no es España o llevan prefijo de otro país.
pub fn tax_id(v: &str, spain: bool) -> Result<String, &'static str> {
    let mut id: String = v
        .chars()
        .filter(|c| !c.is_whitespace() && !".-/_".contains(*c))
        .flat_map(char::to_uppercase)
        .collect();
    if id.is_empty() {
        return Err("está vacío");
    }
    if id.len() == 11 && id.starts_with("ES") {
        id = id[2..].to_owned()
    }
    if !id.chars().all(|c| c.is_ascii_alphanumeric()) || id.len() > 20 {
        return Err("contiene caracteres no válidos para una identificación fiscal");
    }
    let b = id.as_bytes();
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit());
    let last = b[b.len() - 1] as char;
    // DNI: hasta ocho cifras y letra. Excel suele comerse los ceros iniciales.
    if b.len() <= 9 && b.len() >= 2 && digits(&id[..id.len() - 1]) && last.is_ascii_alphabetic() {
        let n: u32 = id[..id.len() - 1].parse().map_err(|_| "no es válido")?;
        return if dni_letter(n) == last {
            Ok(format!("{n:08}{last}"))
        } else {
            Err("la letra no corresponde al número del DNI")
        };
    }
    if b.len() == 9 && matches!(b[0], b'X' | b'Y' | b'Z') && digits(&id[1..8]) {
        let n: u32 = format!("{}{}", b[0] - b'X', &id[1..8])
            .parse()
            .map_err(|_| "no es válido")?;
        return if dni_letter(n) == last {
            Ok(id)
        } else {
            Err("la letra no corresponde al número del NIE")
        };
    }
    if b.len() == 9 && b"ABCDEFGHJNPQRSUVWKLM".contains(&b[0]) && digits(&id[1..8]) {
        let c = cif_control(&id[1..8]);
        let letter = b"JABCDEFGHI"[c as usize] as char;
        let digit = char::from_digit(c, 10).unwrap_or('0');
        let special = matches!(b[0], b'K' | b'L' | b'M')
            && id[1..8].parse().ok().map(dni_letter) == Some(last);
        return if last == letter || last == digit || special {
            Ok(id)
        } else {
            Err("el dígito de control del CIF no es correcto")
        };
    }
    let foreign_prefix = b.len() >= 4
        && b[0].is_ascii_alphabetic()
        && b[1].is_ascii_alphabetic()
        && &id[..2] != "ES"
        && id[2..].bytes().any(|c| c.is_ascii_digit());
    if !spain || foreign_prefix {
        return if b.len() >= 4 {
            Ok(id)
        } else {
            Err("es demasiado corto")
        };
    }
    Err("no tiene el formato de un NIF, NIE o CIF español")
}

#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Numbers {
    /// Sin decidir: se interpreta como español y se avisa si hay valores ambiguos.
    #[default]
    Auto,
    /// 1.234,56
    Spanish,
    /// 1,234.56
    English,
}
impl Numbers {
    /// Valor con el que se elige en los formularios.
    pub const fn slug(self) -> &'static str {
        match self {
            Numbers::Auto => "",
            Numbers::Spanish => "es",
            Numbers::English => "en",
        }
    }
    pub fn parse(slug: &str) -> Self {
        [Numbers::Spanish, Numbers::English]
            .into_iter()
            .find(|n| n.slug() == slug)
            .unwrap_or_default()
    }
}
#[derive(Clone, Copy, PartialEq, Debug, Default, serde::Serialize, serde::Deserialize)]
pub enum Dates {
    #[default]
    Auto,
    DayFirst,
    MonthFirst,
}
impl Dates {
    /// Valor con el que se elige en los formularios.
    pub const fn slug(self) -> &'static str {
        match self {
            Dates::Auto => "",
            Dates::DayFirst => "dma",
            Dates::MonthFirst => "mda",
        }
    }
    pub fn parse(slug: &str) -> Self {
        [Dates::DayFirst, Dates::MonthFirst]
            .into_iter()
            .find(|d| d.slug() == slug)
            .unwrap_or_default()
    }
}

fn strip_number(v: &str) -> (bool, String) {
    let mut s: String = v
        .chars()
        .filter(|c| !c.is_whitespace() && !"€$£'’\u{a0}\u{202f}".contains(*c))
        .collect();
    for unit in ["EUR", "eur", "Eur", "USD", "usd"] {
        s = s.replace(unit, "")
    }
    let mut negative = false;
    if s.starts_with('(') && s.ends_with(')') && s.len() > 2 {
        negative = true;
        s = s[1..s.len() - 1].to_owned()
    }
    if let Some(rest) = s.strip_prefix(['-', '−', '–']) {
        negative = !negative;
        s = rest.to_owned()
    } else if let Some(rest) = s.strip_suffix('-') {
        negative = !negative;
        s = rest.to_owned()
    } else if let Some(rest) = s.strip_prefix('+') {
        s = rest.to_owned()
    }
    (negative, s)
}
/// Pista inequívoca del formato numérico de un texto, si la hay.
pub fn number_hint(v: &str) -> Option<Numbers> {
    let (_, s) = strip_number(v);
    if s.is_empty()
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.' || b == b',')
    {
        return None;
    }
    let dots = s.matches('.').count();
    let commas = s.matches(',').count();
    match (dots, commas) {
        (0, 0) => None,
        (d, c) if d > 0 && c > 0 => Some(if s.rfind(',') > s.rfind('.') {
            Numbers::Spanish
        } else {
            Numbers::English
        }),
        (d, 0) if d > 1 => Some(Numbers::Spanish),
        (0, c) if c > 1 => Some(Numbers::English),
        (1, 0) | (0, 1) => {
            let (head, tail) = s.split_once(['.', ',']).unwrap_or((&s, ""));
            let ambiguous = tail.len() == 3 && head != "0" && head.len() <= 3 && !head.is_empty();
            if ambiguous {
                None
            } else if dots == 1 {
                Some(Numbers::English)
            } else {
                Some(Numbers::Spanish)
            }
        }
        _ => None,
    }
}
/// Devuelve signo, parte entera y decimales de un número escrito como texto.
fn split_number(v: &str, style: Numbers) -> Result<(bool, String, String), &'static str> {
    let (negative, s) = strip_number(v);
    const BAD: &str = "no es un número";
    if s.is_empty()
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.' || b == b',')
    {
        return Err(BAD);
    }
    let dots = s.matches('.').count();
    let commas = s.matches(',').count();
    let decimal = match (dots, commas) {
        (0, 0) => None,
        (d, c) if d > 0 && c > 0 => Some(if s.rfind(',') > s.rfind('.') {
            ','
        } else {
            '.'
        }),
        (d, 0) if d > 1 => None,
        (0, c) if c > 1 => None,
        _ => {
            let sep = if dots == 1 { '.' } else { ',' };
            let (head, tail) = s.split_once(sep).unwrap_or((&s, ""));
            let ambiguous = tail.len() == 3 && head != "0" && head.len() <= 3 && !head.is_empty();
            let thousands = match style {
                Numbers::English => sep == ',',
                _ => sep == '.',
            };
            if ambiguous && thousands {
                None
            } else {
                Some(sep)
            }
        }
    };
    let (int, frac) = match decimal {
        Some(sep) => {
            let i = s.rfind(sep).unwrap_or(s.len());
            (&s[..i], &s[i + 1..])
        }
        None => (s.as_str(), ""),
    };
    if frac.contains(['.', ',']) {
        return Err(BAD);
    }
    // Los separadores de miles deben agrupar de tres en tres.
    let groups: Vec<&str> = int.split(['.', ',']).collect();
    if groups.len() > 1
        && (groups[0].is_empty() || groups[0].len() > 3 || groups[1..].iter().any(|g| g.len() != 3))
    {
        return Err(BAD);
    }
    let int: String = groups.concat();
    if int.is_empty() && frac.is_empty() {
        return Err(BAD);
    }
    Ok((negative, int, frac.to_owned()))
}
/// Importe en céntimos. El segundo valor indica si hubo que redondear a dos decimales.
pub fn money(c: Cell, style: Numbers) -> Result<(i64, bool), &'static str> {
    if c.kind == CellKind::Error {
        return Err("contiene un error de Excel");
    }
    if matches!(c.kind, CellKind::Date | CellKind::Bool) {
        return Err("no es un importe");
    }
    let (negative, int, frac) = if c.kind == CellKind::Number {
        let (neg, rest) = match c.v.strip_prefix('-') {
            Some(r) => (true, r),
            None => (false, c.v),
        };
        let (i, f) = rest.split_once('.').unwrap_or((rest, ""));
        if !i.bytes().chain(f.bytes()).all(|b| b.is_ascii_digit()) {
            return Err("no es un importe");
        }
        (neg, i.to_owned(), f.to_owned())
    } else {
        split_number(c.v, style).map_err(|_| "no es un importe válido")?
    };
    let int = int.trim_start_matches('0');
    if int.len() > 9 {
        return Err("es un importe demasiado grande");
    }
    let whole: i64 = if int.is_empty() {
        0
    } else {
        int.parse().map_err(|_| "no es un importe válido")?
    };
    let mut digits = frac.bytes().map(|b| i64::from(b - b'0'));
    let mut cents = digits.next().unwrap_or(0) * 10 + digits.next().unwrap_or(0);
    let rest: Vec<i64> = digits.collect();
    let rounded = rest.iter().any(|d| *d != 0);
    // Redondeo comercial: medio céntimo hacia arriba, como el cálculo de impuestos del CRM.
    if rest.first().is_some_and(|d| *d >= 5) {
        cents += 1
    }
    let total = whole * 100 + cents;
    Ok((if negative { -total } else { total }, rounded))
}
/// Porcentaje entero entre 0 y 100. Acepta «21 %», «21» y la fracción «0,21».
pub fn percent(c: Cell) -> Result<i64, &'static str> {
    percent_of(c, false)
}
/// `parts`: toda la columna viene en tanto por uno, como la guarda Excel con formato de porcentaje. Entonces «1» es
/// el 100 %.
pub fn percent_of(c: Cell, parts: bool) -> Result<i64, &'static str> {
    if matches!(c.kind, CellKind::Error | CellKind::Date | CellKind::Bool) {
        return Err("no es un porcentaje");
    }
    let marked = c.v.contains('%');
    let text = c.v.replace('%', "");
    let text = text.trim().replace(',', ".");
    let value: f64 = text.parse().map_err(|_| "no es un porcentaje")?;
    let value = if !marked && value > 0.0 && (value < 1.0 || parts && value == 1.0) {
        value * 100.0
    } else {
        value
    };
    let whole = value.round();
    if (value - whole).abs() > 1e-6 {
        return Err("debe ser un porcentaje entero, sin decimales");
    }
    if !(0.0..=100.0).contains(&whole) {
        return Err("debe estar entre 0 y 100");
    }
    Ok(whole as i64)
}
/// Horas decimales («1,5», «1:30», «90 min») a minutos.
pub fn minutes(c: Cell, style: Numbers) -> Result<u32, &'static str> {
    const BAD: &str = "no es una duración en horas";
    let v = c.v.trim().to_lowercase();
    if c.kind != CellKind::Number {
        if let Some((h, m)) = v.split_once(':') {
            let h: u32 = h.trim().parse().map_err(|_| BAD)?;
            let m: u32 = m
                .trim()
                .split(':')
                .next()
                .unwrap_or("0")
                .parse()
                .map_err(|_| BAD)?;
            if m > 59 {
                return Err(BAD);
            }
            return h.checked_mul(60).and_then(|x| x.checked_add(m)).ok_or(BAD);
        }
        if let Some(m) = v.strip_suffix("min").or_else(|| v.strip_suffix("minutos")) {
            return m.trim().parse().map_err(|_| BAD);
        }
    }
    let cleaned = v
        .trim_end_matches("horas")
        .trim_end_matches("hora")
        .trim_end_matches('h')
        .trim()
        .to_owned();
    let cell = Cell {
        kind: c.kind,
        v: &cleaned,
    };
    // Reutiliza la lectura de importes: «horas × 100» con dos decimales.
    let (hundredths, _) = money(cell, style).map_err(|_| BAD)?;
    if !(0..=100_000_000).contains(&hundredths) {
        return Err(BAD);
    }
    Ok(((hundredths * 60 + 50) / 100) as u32)
}
pub fn boolean(c: Cell) -> Result<bool, &'static str> {
    match fold(c.v).as_str() {
        "1" | "si" | "s" | "yes" | "y" | "true" | "verdadero" | "x" | "activo" | "activa"
        | "actiu" | "cert" | "ok" | "hecha" | "hecho" | "completada" | "completado" | "done"
        | "feta" | "terminada" | "finalizada" | "completed" | "active" | "enabled" => Ok(true),
        "0" | "no" | "n" | "false" | "falso" | "inactivo" | "inactiva" | "inactiu" | "fals"
        | "pendiente" | "pending" | "inactive" | "disabled" | "baja" => Ok(false),
        _ => Err("debe ser «sí» o «no»"),
    }
}

const MONTHS: [(&str, u32); 41] = [
    ("ene", 1),
    ("gen", 1),
    ("jan", 1),
    ("feb", 2),
    ("mar", 3),
    ("abr", 4),
    ("apr", 4),
    ("may", 5),
    ("mai", 5),
    ("jun", 6),
    ("jul", 7),
    ("ago", 8),
    ("aug", 8),
    ("sep", 9),
    ("set", 9),
    ("oct", 10),
    ("nov", 11),
    ("dic", 12),
    ("des", 12),
    ("dec", 12),
    ("enero", 1),
    ("febrero", 2),
    ("marzo", 3),
    ("abril", 4),
    ("mayo", 5),
    ("junio", 6),
    ("julio", 7),
    ("agosto", 8),
    ("septiembre", 9),
    ("setiembre", 9),
    ("octubre", 10),
    ("noviembre", 11),
    ("diciembre", 12),
    ("gener", 1),
    ("febrer", 2),
    ("marc", 3),
    ("maig", 5),
    ("juny", 6),
    ("juliol", 7),
    ("agost", 8),
    ("desembre", 12),
];
fn month(word: &str) -> Option<u32> {
    let w = fold(word);
    MONTHS
        .iter()
        .find(|(name, _)| *name == w)
        .or_else(|| {
            // Nombres completos en inglés y catalán restantes: basta el prefijo de tres letras.
            (w.len() > 3)
                .then(|| MONTHS[..20].iter().find(|(name, _)| w.starts_with(name)))
                .flatten()
        })
        .map(|m| m.1)
}
fn year(y: i32, digits: usize) -> i32 {
    if digits > 2 {
        return y;
    }
    let pivot = chrono::Local::now().year() % 100 + 10;
    if y <= pivot { 2000 + y } else { 1900 + y }
}
fn numeric_parts(v: &str) -> Option<(Vec<(i32, usize)>, bool)> {
    let day = v.split(['T', ' ']).next()?;
    let parts: Vec<&str> = day.split(['/', '-', '.']).collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let iso = parts[0].len() == 4;
    Some((
        parts
            .iter()
            .map(|p| (p.parse().unwrap_or(0), p.len()))
            .collect(),
        iso,
    ))
}
/// Pista inequívoca del orden día/mes de una fecha escrita como texto, si la hay.
pub fn date_hint(v: &str) -> Option<Dates> {
    let (p, iso) = numeric_parts(v.trim())?;
    if iso {
        return None;
    }
    match (p[0].0, p[1].0) {
        (a, b) if a > 12 && b <= 12 => Some(Dates::DayFirst),
        (a, b) if b > 12 && a <= 12 => Some(Dates::MonthFirst),
        _ => None,
    }
}
/// Verdadero si la fecha cambia de significado según el orden día/mes.
pub fn date_ambiguous(v: &str) -> bool {
    matches!(numeric_parts(v.trim()), Some((p, false)) if p[0].0 <= 12 && p[1].0 <= 12 && p[0].0 != p[1].0)
}
/// Fecha en formato ISO.
pub fn date(c: Cell, order: Dates) -> Result<String, &'static str> {
    const BAD: &str = "no es una fecha válida";
    let check = |y: i32, m: u32, d: u32| {
        NaiveDate::from_ymd_opt(y, m, d)
            .filter(|d| (1900..=2100).contains(&d.year()))
            .map(|d| d.to_string())
            .ok_or(BAD)
    };
    match c.kind {
        CellKind::Error => return Err("contiene un error de Excel"),
        CellKind::Bool => return Err(BAD),
        CellKind::Date => {
            let day = c.v.split('T').next().unwrap_or_default();
            return NaiveDate::parse_from_str(day, "%Y-%m-%d")
                .map(|d| d.to_string())
                .map_err(|_| BAD);
        }
        CellKind::Number => {
            // Fecha de Excel sin formato: días desde el 30/12/1899.
            let serial: i64 =
                c.v.split('.')
                    .next()
                    .unwrap_or_default()
                    .parse()
                    .map_err(|_| BAD)?;
            if !(367..=73050).contains(&serial) {
                return Err(BAD);
            }
            return NaiveDate::from_ymd_opt(1899, 12, 30)
                .and_then(|d| d.checked_add_days(chrono::Days::new(serial as u64)))
                .map(|d| d.to_string())
                .ok_or(BAD);
        }
        _ => {}
    }
    let v = c.v.trim();
    if let Some((p, iso)) = numeric_parts(v) {
        if iso {
            return check(p[0].0, p[1].0 as u32, p[2].0 as u32);
        }
        let y = year(p[2].0, p[2].1);
        let (a, b) = (p[0].0 as u32, p[1].0 as u32);
        let month_first = match order {
            Dates::MonthFirst => true,
            Dates::DayFirst => false,
            Dates::Auto => b > 12 && a <= 12,
        };
        return if month_first {
            check(y, a, b)
        } else {
            check(y, b, a)
        };
    }
    // Fechas con el mes escrito: «20 de diciembre de 2026», «20-dic-26», «Dec 20, 2026».
    let words: Vec<String> = v
        .split(|ch: char| !ch.is_alphanumeric())
        .filter(|w| !w.is_empty() && !matches!(fold(w).as_str(), "de" | "del" | "d" | "of" | "the"))
        .map(str::to_owned)
        .collect();
    if words.len() >= 3 {
        let num = |w: &str| {
            w.trim_end_matches(|ch: char| ch.is_alphabetic())
                .parse::<i32>()
                .ok()
        };
        let (d, m, y) = if let Some(m) = month(&words[1]) {
            (
                num(&words[0]),
                Some(m),
                num(&words[2]).map(|y| (y, words[2].len())),
            )
        } else if let Some(m) = month(&words[0]) {
            (
                num(&words[1]),
                Some(m),
                num(&words[2]).map(|y| (y, words[2].len())),
            )
        } else {
            (None, None, None)
        };
        if let (Some(d), Some(m), Some((y, digits))) = (d, m, y) {
            return check(year(y, digits), m, d as u32);
        }
    }
    Err(BAD)
}

/// Cuántas etiquetas caben y con cuántas letras.
pub const TAGS: usize = 20;
pub const TAG: usize = 40;
/// Lo que `tags` no guarda de lo escrito: las que sobran y las demasiado largas.
pub fn tags_lost(v: &str) -> Vec<String> {
    let all = split_tags(v);
    let over = |(i, t): &(usize, &str)| *i >= TAGS || t.chars().count() > TAG;
    (all.into_iter().enumerate())
        .filter(over)
        .map(|(_, t)| t.to_owned())
        .collect()
}
fn split_tags(v: &str) -> Vec<&str> {
    let mut out: Vec<&str> = vec![];
    for t in v.split([',', ';', '|', '\n']) {
        let t = t.trim();
        if !t.is_empty() && !out.iter().any(|o| fold(o) == fold(t)) {
            out.push(t)
        }
    }
    out
}
/// Etiquetas separadas por coma, punto y coma, barra vertical o salto de línea.
pub fn tags(v: &str) -> Vec<String> {
    (split_tags(v).into_iter().take(TAGS))
        .map(|t| t.chars().take(TAG).collect())
        .collect()
}
pub fn url(v: &str) -> Result<String, &'static str> {
    let v = v.trim();
    let full = if v.starts_with("http://") || v.starts_with("https://") {
        v.to_owned()
    } else {
        format!("https://{v}")
    };
    let host = full
        .split("://")
        .nth(1)
        .unwrap_or_default()
        .split('/')
        .next()
        .unwrap_or_default();
    if full.chars().count() > 200
        || full
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || "<>\"'".contains(c))
        || !host.contains('.')
        || host.starts_with('.')
        || host.ends_with('.')
        || host.contains('@')
    {
        return Err("no parece una dirección web válida");
    }
    Ok(full)
}
/// Un texto que una hoja de cálculo podría interpretar como fórmula.
pub fn formula_like(v: &str) -> bool {
    let v = v.trim_start();
    v.starts_with('=')
        || (v.starts_with(['@', '+', '-']) && v.contains('(') && v.chars().any(char::is_alphabetic))
        || v.starts_with(['\t', '\r'])
}
/// El importe sin el símbolo, para las frases que ya lo llevan: «1.234,56».
pub fn euros(cents: i64) -> String {
    crate::web::amount(cents).replace(" €", "")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(v: &str) -> Cell<'_> {
        Cell::text(v)
    }
    fn n(v: &str) -> Cell<'_> {
        Cell {
            kind: CellKind::Number,
            v,
        }
    }
    #[test]
    fn headers_and_names_fold_accents_case_and_spaces() {
        assert_eq!(fold("  Correo   Electrónico "), "correo electronico");
        assert_eq!(fold("Nº Factura"), "n factura");
        assert_eq!(fold("C.I.F./N.I.F."), "c i f n i f");
        assert_eq!(fold("Adreça"), "adreca");
        assert_eq!(company_key("Talleres Puig, S.L."), "talleres puig");
        assert_eq!(company_key("TALLERES PUIG SL"), "talleres puig");
    }
    #[test]
    fn emails_are_normalised_and_checked() {
        assert_eq!(
            email(" Marta@Clinica.Example ").unwrap(),
            "marta@clinica.example"
        );
        assert_eq!(email("Marta <marta@x.es>").unwrap(), "marta@x.es");
        assert_eq!(
            email("mailto:a.b+c@sub.dominio.cat").unwrap(),
            "a.b+c@sub.dominio.cat"
        );
        for bad in [
            "marta",
            "marta@",
            "@x.es",
            "marta@x",
            "ma rta@x.es",
            "marta@@x.es",
            "marta@x..es",
            "a@-x.es",
            "a@x.1",
        ] {
            assert!(email(bad).is_err(), "{bad}");
        }
    }
    #[test]
    fn phones_keep_zeros_and_prefix_and_compare_without_them() {
        assert_eq!(phone(s("+34 600 111 222")).unwrap(), "+34 600 111 222");
        assert_eq!(phone(s("0034600111222")).unwrap(), "0034600111222");
        assert_eq!(
            phone(s("(93) 123-45-67 ext. 12")).unwrap(),
            "(93) 123-45-67 ext. 12"
        );
        assert_eq!(phone(n("600111222")).unwrap(), "600111222");
        assert!(phone(s("12345")).is_err());
        assert!(phone(s("llamar tarde")).is_err());
        assert!(phone(s("1234567890123456")).is_err());
        assert_eq!(phone_key("+34 600 111 222"), "600111222");
        assert_eq!(phone_key("0034 600-111-222"), "600111222");
        assert_eq!(phone_key("600.111.222 ext 4"), "600111222");
        assert_eq!(phone_key("+44 20 7946 0958"), "442079460958");
    }
    #[test]
    fn a_missing_country_is_guessed_from_the_phone_and_the_tax_id() {
        for (country, phones, tax, here) in [
            ("", ["", ""], "", true),
            ("Bélgica", ["+34 600 111 222", ""], "B12345674", false),
            ("España", ["+32 2 555 12 34", ""], "BE0123456789", true),
            ("", ["+32 2 555 12 34", ""], "", false),
            ("", ["(+32) 2 555 12 34", ""], "", false),
            ("", ["", "0032 2 555 12 34"], "", false),
            ("", ["", ""], "BE0123456789", false),
            ("", ["", ""], "NL123456789B01", false),
            // Sin prefijo no se sabe, y lo que parece español pesa más.
            ("", ["32 2 555 12 34", ""], "", true),
            ("", ["+34 600 111 222", "+32 2 555 12 34"], "", true),
            ("", ["+34 600 111 222", ""], "BE0123456789", true),
            ("", ["+32 2 555 12 34", ""], "12345678Z", true),
            // «DNI» no es un país.
            ("", ["", ""], "DNI12345678Z", true),
        ] {
            assert_eq!(
                local(country, phones, tax),
                here,
                "{country} {phones:?} {tax}"
            );
        }
    }
    #[test]
    fn spanish_tax_ids_are_validated() {
        assert_eq!(tax_id("12345678Z", true).unwrap(), "12345678Z");
        assert_eq!(tax_id("12.345.678-z", true).unwrap(), "12345678Z");
        assert_eq!(tax_id("ES12345678Z", true).unwrap(), "12345678Z");
        // Cero inicial perdido en Excel.
        assert_eq!(tax_id("1234567L", true).unwrap(), "01234567L");
        assert!(tax_id("12345678A", true).is_err());
        assert_eq!(tax_id("X1234567L", true).unwrap(), "X1234567L");
        assert!(tax_id("X1234567A", true).is_err());
        assert_eq!(tax_id("B12345674", true).unwrap(), "B12345674");
        assert_eq!(tax_id("A58818501", true).unwrap(), "A58818501");
        assert_eq!(tax_id("Q2826000H", true).unwrap(), "Q2826000H");
        assert!(tax_id("B12345678", true).is_err());
        assert!(tax_id("HOLA", true).is_err());
        assert_eq!(tax_id("FR12345678901", true).unwrap(), "FR12345678901");
        assert_eq!(tax_id("123456789", false).unwrap(), "123456789");
    }
    #[test]
    fn amounts_accept_spanish_and_international_formats() {
        for (text, style, cents) in [
            ("1.234,56 €", Numbers::Auto, 123456),
            ("1,234.56", Numbers::Auto, 123456),
            ("1234,56", Numbers::Auto, 123456),
            ("1234.56", Numbers::Auto, 123456),
            ("€ 1 234,5", Numbers::Auto, 123450),
            ("1.234", Numbers::Spanish, 123400),
            ("1.234", Numbers::Auto, 123400),
            ("1.234", Numbers::English, 123),
            ("1,234", Numbers::English, 123400),
            ("1,234", Numbers::Spanish, 123),
            ("0,125", Numbers::Spanish, 13),
            ("(150,00)", Numbers::Auto, -15000),
            ("-12,5", Numbers::Auto, -1250),
            ("1.234.567,89", Numbers::Auto, 123456789),
            ("12", Numbers::Auto, 1200),
            ("1.000 EUR", Numbers::Auto, 100000),
        ] {
            assert_eq!(money(s(text), style).unwrap().0, cents, "{text}");
        }
        assert_eq!(money(n("1234.5"), Numbers::Auto).unwrap(), (123450, false));
        assert_eq!(money(n("19.995"), Numbers::Auto).unwrap(), (2000, true));
        assert_eq!(money(n("-3"), Numbers::Auto).unwrap(), (-300, false));
        for bad in ["doce", "12,34,56", "1.23.456", "", "12 euros y pico"] {
            assert!(money(s(bad), Numbers::Auto).is_err(), "{bad}");
        }
        assert_eq!(number_hint("1.234,56"), Some(Numbers::Spanish));
        assert_eq!(number_hint("1,234.56"), Some(Numbers::English));
        assert_eq!(number_hint("12,5"), Some(Numbers::Spanish));
        assert_eq!(number_hint("12.5"), Some(Numbers::English));
        assert_eq!(number_hint("1.234"), None);
        assert_eq!(number_hint("1234"), None);
        assert_eq!(euros(123456789), "1.234.567,89");
        assert_eq!(euros(-5), "−0,05");
    }
    #[test]
    fn percentages_and_hours() {
        assert_eq!(percent(s("21 %")).unwrap(), 21);
        assert_eq!(percent(s("21%")).unwrap(), 21);
        assert_eq!(percent(s("21")).unwrap(), 21);
        assert_eq!(percent(n("0.21")).unwrap(), 21);
        assert_eq!(percent(s("0,1")).unwrap(), 10);
        assert_eq!(percent(s("0")).unwrap(), 0);
        assert!(percent(s("10,5")).is_err());
        assert!(percent(s("120")).is_err());
        assert!(percent(s("veintiuno")).is_err());
        assert_eq!(minutes(s("1,5"), Numbers::Auto).unwrap(), 90);
        assert_eq!(minutes(s("1:30"), Numbers::Auto).unwrap(), 90);
        assert_eq!(minutes(s("90 min"), Numbers::Auto).unwrap(), 90);
        assert_eq!(minutes(n("2.25"), Numbers::Auto).unwrap(), 135);
        assert_eq!(minutes(s("12 h"), Numbers::Auto).unwrap(), 720);
    }
    #[test]
    fn dates_in_common_formats() {
        for (text, order, iso) in [
            ("20/12/2026", Dates::Auto, "2026-12-20"),
            ("2026-12-20", Dates::Auto, "2026-12-20"),
            ("20-12-26", Dates::Auto, "2026-12-20"),
            ("20.12.2026", Dates::Auto, "2026-12-20"),
            ("12/20/2026", Dates::Auto, "2026-12-20"),
            ("03/04/2026", Dates::Auto, "2026-04-03"),
            ("03/04/2026", Dates::DayFirst, "2026-04-03"),
            ("03/04/2026", Dates::MonthFirst, "2026-03-04"),
            ("2026/12/20 10:30", Dates::Auto, "2026-12-20"),
            ("20 de diciembre de 2026", Dates::Auto, "2026-12-20"),
            ("20-dic-2026", Dates::Auto, "2026-12-20"),
            ("Dec 20, 2026", Dates::Auto, "2026-12-20"),
            ("20 desembre 2026", Dates::Auto, "2026-12-20"),
            ("1 March 1999", Dates::Auto, "1999-03-01"),
        ] {
            assert_eq!(date(s(text), order).unwrap(), iso, "{text}");
        }
        assert_eq!(
            date(
                Cell {
                    kind: CellKind::Date,
                    v: "2026-12-20T00:00:00"
                },
                Dates::Auto
            )
            .unwrap(),
            "2026-12-20"
        );
        assert_eq!(date(n("46376"), Dates::Auto).unwrap(), "2026-12-20");
        for bad in ["31/02/2026", "ayer", "20/12", "32/13/2026", "20/12/3026"] {
            assert!(date(s(bad), Dates::Auto).is_err(), "{bad}");
        }
        assert!(date(s("20/12/2026"), Dates::MonthFirst).is_err());
        assert_eq!(date_hint("20/12/2026"), Some(Dates::DayFirst));
        assert_eq!(date_hint("12/20/2026"), Some(Dates::MonthFirst));
        assert_eq!(date_hint("03/04/2026"), None);
        assert!(date_ambiguous("03/04/2026"));
        assert!(!date_ambiguous("04/04/2026"));
        assert!(!date_ambiguous("2026-04-03"));
    }
    #[test]
    fn lists_urls_booleans_and_formula_detection() {
        assert_eq!(tags("VIP; madrid , vip|Web"), ["VIP", "madrid", "Web"]);
        assert_eq!(
            url("ejemplo.example/tienda").unwrap(),
            "https://ejemplo.example/tienda"
        );
        assert!(url("no es web").is_err());
        assert_eq!(boolean(s("Sí")), Ok(true));
        assert_eq!(boolean(s("NO")), Ok(false));
        assert!(boolean(s("quizá")).is_err());
        assert!(formula_like("=HYPERLINK(\"http://x\")"));
        assert!(formula_like("@SUM(A1)"));
        assert!(formula_like("+cmd|' /C calc'!A0(1)"));
        assert!(!formula_like("+34 600 111 222"));
        assert!(!formula_like("-12,50"));
        assert!(!formula_like("@marta"));
    }
}
