//! Cómo se busca en todo el CRM. Cada buscador reúne los textos que la persona ve y pregunta aquí si
//! casan con lo que ha escrito; ninguno compara por su cuenta.
//!
//! · Ni las mayúsculas, ni las tildes, ni la ñ o la ç cuentan (`fold`).
//! · Tienen que estar todas las palabras, en cualquier orden y en cualquiera de los textos.
//! · Un teléfono o un NIF se encuentran se escriban como se escriban, enteros o por un trozo de cuatro
//!   cifras o más. Con tres, el prefijo de una provincia o el principio de un móvil sacarían media lista.
//! · En un texto corrido (un correo, una nota) solo se saltan los separadores desde siete cifras, las de
//!   un NIF: con menos, casaría cualquier fecha o importe. Un número más corto se busca tal cual.
//!
//! Aquí no se mira ningún permiso: quien pregunta no debe pasar un dato que la persona no pueda ver.

/// Cifras que hacen falta para buscar un teléfono o un NIF por un trozo.
const PIECE: usize = 4;
/// Cifras que hacen falta para encontrar, dentro de un texto, un número escrito con otros separadores.
const WHOLE: usize = 7;
/// Palabras de una búsqueda que se tienen en cuenta. Caben en los bits de `Query::fits`.
const WORDS: usize = 24;
/// En cuántos trozos se puede escribir un número: «+34 612 34 56 78» son cinco.
const SPLIT: usize = 6;
/// Las cifras de un teléfono de aquí, sin su prefijo.
const LINE: usize = 9;

/// Con qué se compara una letra que no es de las veintiséis; `None`, con ella misma.
fn plain(c: char) -> Option<&'static str> {
    Some(match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' | 'ā' | 'ă' | 'ą' | 'ª' => "a",
        'é' | 'è' | 'ë' | 'ê' | 'ē' | 'ĕ' | 'ė' | 'ę' | 'ě' | 'ẽ' => "e",
        'í' | 'ì' | 'ï' | 'î' | 'ĩ' | 'ī' | 'ĭ' | 'į' | 'ı' => "i",
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'ø' | 'ō' | 'ŏ' | 'ő' | 'º' => "o",
        'ú' | 'ù' | 'ü' | 'û' | 'ũ' | 'ū' | 'ŭ' | 'ů' | 'ű' | 'ų' => "u",
        'ñ' | 'ń' | 'ņ' | 'ň' | 'ŋ' => "n",
        'ç' | 'ć' | 'ĉ' | 'ċ' | 'č' => "c",
        'ď' | 'đ' | 'ð' => "d",
        'ĝ' | 'ğ' | 'ġ' | 'ģ' => "g",
        'ĥ' | 'ħ' => "h",
        'ĵ' => "j",
        'ķ' => "k",
        'ĺ' | 'ļ' | 'ľ' | 'ŀ' | 'ł' => "l",
        'ŕ' | 'ŗ' | 'ř' => "r",
        'ś' | 'ŝ' | 'ş' | 'š' | 'ș' => "s",
        'ţ' | 'ť' | 'ŧ' | 'ț' => "t",
        'ŵ' => "w",
        'ý' | 'ÿ' | 'ŷ' | 'ỹ' => "y",
        'ź' | 'ż' | 'ž' => "z",
        'æ' => "ae",
        'œ' => "oe",
        'ß' => "ss",
        'þ' => "th",
        // Los apóstrofos: «L’Hospitalet» y «L´Hospitalet» son «L'Hospitalet».
        '´' | '‘' | '’' | 'ʼ' | '′' => "'",
        '‐'..='―' | '−' => "-",
        '\u{a0}' | '\u{2000}'..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}' => " ",
        // Tildes sueltas, detrás de su letra: así las guardan algunos programas y los Mac.
        '\u{300}'..='\u{36f}'
        | '\u{1ab0}'..='\u{1aff}'
        | '\u{1dc0}'..='\u{1dff}'
        | '\u{20d0}'..='\u{20ff}'
        | '\u{fe20}'..='\u{fe2f}' => "",
        // Marcas que no se ven.
        '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{feff}' => {
            ""
        }
        _ => return None,
    })
}
/// Minúsculas y sin acentos, para comparar texto escrito por personas. Conserva los signos.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase());
            continue;
        }
        // El punto volado de «col·legi».
        if c == '·' && out.ends_with('l') && matches!(chars.peek(), Some('l' | 'L')) {
            continue;
        }
        for low in c.to_lowercase() {
            match plain(low) {
                Some(text) => out.push_str(text),
                None => out.push(low),
            }
        }
    }
    out
}
/// Las cifras de un teléfono, sin lo que las separa ni el prefijo de España.
fn phone(s: &str) -> String {
    let digits: String = s.chars().filter(char::is_ascii_digit).collect();
    let plus = s.find('+') < s.find(|c: char| c.is_ascii_digit()) && s.contains('+');
    let abroad = match digits.strip_prefix("00") {
        Some(rest) if !plus => Some(rest),
        _ => plus.then_some(digits.as_str()),
    };
    match abroad {
        Some(all) => all.strip_prefix("34").unwrap_or(all).to_owned(),
        // «34 612 345 678», sin el signo.
        None if digits.len() == 11 => digits.strip_prefix("34").unwrap_or(&digits).to_owned(),
        None => digits,
    }
}
/// Las letras y cifras de un NIF, sin separadores ni el «ES» del NIF intracomunitario.
fn code(s: &str) -> String {
    let all: String = fold(s)
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .collect();
    all.strip_prefix("es").unwrap_or(&all).to_owned()
}
/// Los teléfonos de una ficha, preparados para `Query::picks`. En un mismo campo puede haber varios
/// («612 345 678 / 933 123 456»).
pub fn phones(fields: &[&str]) -> String {
    let count = |s: &str| s.bytes().filter(u8::is_ascii_digit).count();
    let mut out: Vec<String> = vec![];
    for field in fields {
        let parts: Vec<&str> = field
            .split(['/', ',', ';', '|'])
            .filter(|p| count(p) > 0)
            .collect();
        // «93/312 34 56» es uno solo.
        if parts.iter().all(|p| count(p) >= WHOLE) {
            out.extend(parts.into_iter().map(phone))
        } else {
            out.push(phone(field))
        }
    }
    out.join(" ")
}
/// Los NIF de una ficha, preparados para `Query::picks`.
pub fn codes(fields: &[&str]) -> String {
    let list: Vec<String> = fields.iter().map(|f| code(f)).collect();
    list.join(" ").trim().to_owned()
}

/// Lo que separa las cifras de un número dentro de un texto.
fn gap(b: u8) -> bool {
    matches!(b, b' ' | b'.' | b'-' | b'/' | b'(' | b')')
}
/// ¿Aparece el número en el texto, con hasta tres separadores seguidos entre sus cifras?
fn spaced(text: &str, number: &str) -> bool {
    let (text, number) = (text.as_bytes(), number.as_bytes());
    let Some((first, rest)) = number.split_first() else {
        return false;
    };
    (0..text.len()).filter(|i| text[*i] == *first).any(|i| {
        let mut at = i + 1;
        rest.iter().all(|want| {
            let skip = text[at..].iter().take(3).take_while(|b| gap(**b)).count();
            at += skip + 1;
            text.get(at - 1) == Some(want)
        })
    })
}
/// ¿Aparece como palabra entera?
fn alone(text: &str, word: &str) -> bool {
    let letter = |c: Option<char>| c.is_some_and(char::is_alphanumeric);
    text.match_indices(word).any(|(i, _)| {
        !letter(text[..i].chars().next_back()) && !letter(text[i + word.len()..].chars().next())
    })
}

/// Un número escrito en la búsqueda, como teléfono y como NIF. Vacío, si no puede serlo.
struct Number {
    phone: String,
    code: String,
    /// Lo que se busca en los textos sin contar separadores.
    whole: String,
}
impl Number {
    fn of(s: &str) -> Option<Number> {
        let digits = s.bytes().filter(u8::is_ascii_digit).count();
        let letters = s.chars().filter(|c| c.is_alphabetic()).count();
        if digits < PIECE || letters > 3 {
            return None;
        }
        let long = |s: String, min: usize| {
            let digits = s.bytes().filter(u8::is_ascii_digit).count();
            if digits >= min { s } else { String::new() }
        };
        let phone = match letters {
            0 => long(phone(s), PIECE),
            _ => String::new(),
        };
        let code = code(s);
        Some(Number {
            whole: long(if phone.is_empty() { &code } else { &phone }.clone(), WHOLE),
            phone,
            code,
        })
    }
    /// ¿Es un teléfono de aquí, con todas sus cifras?
    fn entire(&self) -> bool {
        self.phone.len() == LINE && matches!(self.phone.as_bytes()[0], b'6'..=b'9')
    }
    fn found(&self, texts: &[&str], phones: &str, codes: &str) -> bool {
        !self.phone.is_empty() && phones.contains(&self.phone)
            || codes.contains(&self.code)
            || !self.whole.is_empty() && texts.iter().any(|t| spaced(t, &self.whole))
    }
}
struct Word {
    text: String,
    /// La otra forma de escribir unas siglas: «s.l» si se ha puesto «sl», y al revés.
    other: String,
    number: Option<Number>,
    /// Es un trozo de un teléfono entero: por su cuenta no dice nada.
    part: bool,
}
impl Word {
    /// ¿Son solo cifras, con sus separadores?
    fn numeral(&self) -> bool {
        self.text.contains(|c: char| c.is_ascii_digit()) && !self.text.contains(char::is_alphabetic)
    }
    fn of(text: &str) -> Word {
        let letters = |s: &str| s.chars().all(char::is_alphabetic);
        let dotted = text.contains('.') && text.split('.').all(|l| l.len() == 1 && letters(l));
        let other = if dotted {
            text.replace('.', "")
        } else if (2..=4).contains(&text.len()) && letters(text) {
            let list: Vec<String> = text.chars().map(String::from).collect();
            list.join(".")
        } else {
            String::new()
        };
        Word {
            text: text.to_owned(),
            other,
            number: Number::of(text),
            part: false,
        }
    }
    fn found(&self, texts: &[&str], phones: &str, codes: &str) -> bool {
        if self.part {
            return false;
        }
        texts.iter().any(|t| t.contains(&self.text))
            || !self.other.is_empty() && texts.iter().any(|t| alone(t, &self.other))
            || (self.number.as_ref()).is_some_and(|n| n.found(texts, phones, codes))
    }
}
/// Un número escrito en varios trozos seguidos: las palabras de `from` a `to`, sin contar esta.
struct Join {
    from: usize,
    to: usize,
    number: Number,
}
/// Lo que alguien ha escrito en un buscador. Vacía, no quita nada.
#[derive(Default)]
pub struct Query {
    words: Vec<Word>,
    joins: Vec<Join>,
}
impl Query {
    pub fn new(text: &str) -> Query {
        let text = fold(text);
        let clean = |w: &str| {
            // Los dos puntos se quedan: «re:» no es «re».
            let w = w.trim_matches(|c| ",;\"'«»“”()[]{}<>¿?¡!…".contains(c));
            w.trim_end_matches('.').to_owned()
        };
        let mut words: Vec<String> = text
            .split_whitespace()
            .map(clean)
            // Un signo suelto no es una palabra: «Talleres - García», «Pérez & Hijos».
            .filter(|w| w.contains(char::is_alphanumeric))
            .take(WORDS)
            .collect();
        if words.is_empty() && !text.trim().is_empty() {
            words.push(text.trim().to_owned())
        }
        // Trozos que pueden ser de un mismo número, con la letra del NIF aparte.
        let piece = |w: &String| {
            let letters = w.chars().filter(|c| c.is_alphabetic()).count();
            let digit = w.contains(|c: char| c.is_ascii_digit());
            digit && letters <= 3 || w.chars().count() == 1 || w == "es"
        };
        let mut joins = vec![];
        for from in 0..words.len() {
            for to in from + 2..=words.len().min(from + SPLIT) {
                if !words[from..to].iter().all(piece) {
                    break;
                }
                if let Some(number) = Number::of(&words[from..to].join(" ")) {
                    joins.push(Join { from, to, number })
                }
            }
        }
        let mut words: Vec<Word> = words.iter().map(|w| Word::of(w)).collect();
        // «612 34 56 78» es ese teléfono, y no «612 34» por un lado y un 56 y un 78 por otro.
        let mut from = 0;
        for run in words.chunk_by_mut(|a, b| a.numeral() && b.numeral()) {
            let to = from + run.len();
            let entire = joins.iter().find(|j| (j.from, j.to) == (from, to));
            if run[0].numeral() && entire.is_some_and(|j| j.number.entire()) {
                run.iter_mut().for_each(|w| w.part = true);
                joins.retain(|j| (j.from, j.to) == (from, to) || j.to <= from || j.from >= to);
            }
            from = to
        }
        Query { words, joins }
    }
    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }
    /// ¿Están todas las palabras? `texts` ya van plegados; `phones` y `codes`, preparados con las
    /// funciones de su nombre. Lo que la persona no pueda ver se deja vacío.
    pub fn picks(&self, texts: &[&str], phones: &str, codes: &str) -> bool {
        // Hasta qué palabras se puede llegar encontrándolas todas: un bit por posición.
        let mut fits: u32 = 1;
        for (i, word) in self.words.iter().enumerate() {
            if fits >> i & 1 == 0 {
                continue;
            }
            if word.found(texts, phones, codes) {
                fits |= 1 << (i + 1)
            }
            for j in self.joins.iter().filter(|j| j.from == i) {
                if fits >> j.to & 1 == 0 && j.number.found(texts, phones, codes) {
                    fits |= 1 << j.to
                }
            }
        }
        fits >> self.words.len() & 1 == 1
    }
    /// Lo mismo con unos textos sin preparar.
    pub fn finds(&self, texts: &[&str]) -> bool {
        self.finds_with(texts, &[], &[])
    }
    /// Lo mismo con unos textos, unos teléfonos y unos NIF sin preparar.
    pub fn finds_with(&self, texts: &[&str], tels: &[&str], ids: &[&str]) -> bool {
        if self.is_empty() {
            return true;
        }
        let texts: Vec<String> = texts.iter().map(|t| fold(t)).collect();
        let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
        self.picks(&texts, &phones(tels), &codes(ids))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn finds(q: &str, texts: &[&str]) -> bool {
        Query::new(q).finds(texts)
    }
    fn tel(q: &str, stored: &str) -> bool {
        Query::new(q).finds_with(&["Ana"], &[stored], &[])
    }
    fn nif(q: &str, stored: &str) -> bool {
        Query::new(q).finds_with(&["Ana"], &[], &[stored])
    }

    #[test]
    fn ni_tildes_ni_mayusculas() {
        for (written, plain) in [
            ("García", "garcia"),
            ("MUÑOZ", "munoz"),
            ("Güell Pagès", "guell pages"),
            ("Forçà d'Òdena", "forca d'odena"),
            ("Conceição São João", "conceicao sao joao"),
            ("Bœuf à l’Étoile", "boeuf a l'etoile"),
            ("Straße Øre Åse Łódź", "strasse ore ase lodz"),
            ("Ștefan Țepeș", "stefan tepes"),
            ("Col·legi Paral·lel", "collegi parallel"),
            ("Co\u{140}legi", "collegi"),
            ("Mª Ángeles 2º", "ma angeles 2o"),
            // Descompuestas: la letra y su tilde por separado.
            ("Garci\u{301}a Mun\u{303}oz", "garcia munoz"),
            ("Barc\u{327}a", "barca"),
            ("Te\u{ad}le\u{200b}fono\u{a0}1\u{2013}2", "telefono 1-2"),
            ("ÍÑIGO", "inigo"),
            ("İstanbul", "istanbul"),
            ("Ярослав 中文 €", "ярослав 中文 €"),
        ] {
            assert_eq!(fold(written), plain);
            // Lo plegado se queda como está.
            assert_eq!(fold(plain), plain);
        }
        // Un punto volado que no va entre dos eles es un separador.
        assert_eq!(fold("Ana · López"), "ana · lopez");
    }
    #[test]
    fn todas_las_palabras_en_cualquier_orden() {
        let card = ["Talleres García, S.L.", "ana.lopez@garcia.example"];
        for q in [
            "garcia talleres",
            "TALLERES GARCÍA",
            "  garcía   ana ",
            "tall garc",
            "talleres garcia sl",
            "talleres garcia s.l.",
            "«García», talleres",
            "talleres - garcia",
            "lopez@garcia",
            "garcia.example",
            "",
            "   ",
        ] {
            assert!(finds(q, &card), "{q}");
        }
        for q in ["garcia motor", "talleres lopes", "&", "sa"] {
            assert!(!finds(q, &card), "{q}");
        }
        assert!(finds("s.l.", &["Talleres García SL"]));
        // Unas siglas no salen de medio de otra palabra ni de un correo.
        assert!(!finds("s.l.", &["Isla Grande"]));
        assert!(!finds("ana", &["Juan", "juan.a@demo.example"]));
        assert!(finds("perez & hijos", &["Pérez y Hijos"]));
        assert!(finds("re: presupuesto", &["RE: Presupuesto"]));
        assert!(!finds("re: presupuesto", &["Presupuesto"]));
    }
    #[test]
    fn telefonos_en_cualquier_formato() {
        let forms = [
            "612345678",
            "612 345 678",
            "612 34 56 78",
            "612.34.56.78",
            "612-345-678",
            "(612) 345678",
            "+34612345678",
            "+34 612 34 56 78",
            "(+34) 612 345 678",
            "0034 612 345 678",
            "0034612345678",
            "34 612 345 678",
        ];
        for stored in forms {
            for q in forms {
                assert!(tel(q, stored), "{q} en {stored}");
            }
            for q in [
                "345678",
                "5678",
                "56 78",
                "612 34",
                "+34 6123",
                "ana 612345678",
            ] {
                assert!(tel(q, stored), "{q} en {stored}");
            }
            for q in ["612", "34", "+34", "678", "612345679", "612345678 28013"] {
                assert!(!tel(q, stored), "{q} en {stored}");
            }
        }
        // Otros países, varios en el mismo campo y el prefijo con barra.
        assert!(tel("0033 1 23 45 67 89", "+33 123 456 789"));
        for q in ["612345678", "933 12 34 56"] {
            assert!(tel(q, "612 345 678 / +34 933 123 456"), "{q}");
        }
        assert!(!tel("6789 3312", "612 345 678 / 933 123 456"));
        assert!(tel("933123456", "93/312 34 56"));
        // Un teléfono entero no se da por encontrado a trozos.
        let near = |q: &str| Query::new(q).finds_with(&["Local 56, 78"], &["612 349 999"], &[]);
        for q in ["612 34 56 78", "+34 612 34 56 78", "local 612 34 56 78"] {
            assert!(!near(q), "{q}");
        }
        assert!(near("612 34 local 56") && near("local 612 34 99 99"));
    }
    #[test]
    fn nif_con_y_sin_separadores() {
        for stored in ["B12345678", "b-12345678", "B 12.345.678", "ESB12345678"] {
            for q in [
                "B12345678",
                "B-12345678",
                "b 12.345.678",
                "ES B12345678",
                "345678",
                "12345678",
            ] {
                assert!(nif(q, stored), "{q} en {stored}");
            }
            for q in ["B1", "123", "A12345678", "B12345679"] {
                assert!(!nif(q, stored), "{q} en {stored}");
            }
        }
        for q in ["12345678Z", "12345678-z", "12.345.678 Z", "00012345678Z"] {
            assert_eq!(nif(q, "12345678-Z"), !q.starts_with("000"), "{q}");
        }
    }
    #[test]
    fn numeros_dentro_de_un_texto() {
        let text = [
            "Llámame al +34 612 34 56 78 antes del 12.03.2026, factura 2026-0012, NIF B-12.345.678",
        ];
        for q in [
            "612345678",
            "+34612345678",
            "612 345 678",
            "b12345678",
            "2026-0012",
            "llamame 612345678 factura",
            "2026",
            "0012",
        ] {
            assert!(finds(q, &text), "{q}");
        }
        // Menos de siete cifras se buscan tal cual: «3456» no es «34 56».
        for q in ["3456", "120320", "612345679"] {
            assert!(!finds(q, &text), "{q}");
        }
        // Lo que está en campos distintos no forma un número.
        assert!(!finds("612345678", &["612", "345678"]));
        assert!(!finds("612345678", &["612\u{1}345678"]));
    }
    #[test]
    fn una_busqueda_desmedida_no_falla() {
        let many = "9 ".repeat(500);
        assert!(finds(&many, &["999"]));
        assert!(!finds(&many, &["Ana"]));
        assert!(!finds(&"ñ".repeat(3000), &["Ana"]));
        assert!(!finds("...", &["Ana"]));
        assert!(finds("...", &["Ana..."]));
    }
}
