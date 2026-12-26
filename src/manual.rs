//! El manual del CRM, para leerlo en «Ayuda» y para que el asistente sepa explicar cómo se usa. Es el mismo
//! texto que se entrega en PDF: los capítulos de `manual/`, dentro del programa.
//!
//! Cada apartado lleva debajo de su título un comentario con lo que hace falta para encontrarlo:
//! la pantalla donde se hace, el permiso que pide y las palabras con las que se suele preguntar.
//! La búsqueda es la misma para todos y no consulta a ningún modelo.
//!
//! El que además dice `pantallas` es la ayuda de esas pantallas: su primer párrafo sale arriba, en el nivel
//! sencillo, con sus `preguntas` preparadas.
use super::*;
use perms::{A, M};
use std::{collections::HashMap, sync::LazyLock};

mod pages;
pub use pages::{close, help, index, instead, section as read_section};

const CHAPTERS: [&str; 15] = [
    include_str!("../manual/01-primeros-pasos.md"),
    include_str!("../manual/02-recorrido.md"),
    include_str!("../manual/03-inicio-agenda.md"),
    include_str!("../manual/04-contactos.md"),
    include_str!("../manual/05-presupuestos-contratos.md"),
    include_str!("../manual/06-proyectos.md"),
    include_str!("../manual/07-facturacion.md"),
    include_str!("../manual/08-correo.md"),
    include_str!("../manual/09-ia.md"),
    include_str!("../manual/10-importar-exportar.md"),
    include_str!("../manual/11-equipo.md"),
    include_str!("../manual/12-ajustes.md"),
    include_str!("../manual/13-perfiles.md"),
    include_str!("../manual/14-problemas.md"),
    include_str!("../manual/15-glosario.md"),
];
/// Lo que se adjunta a una pregunta, como mucho.
const SECTIONS: usize = 5;
const SPACE: usize = 9_000;

struct Section {
    chapter: &'static str,
    title: &'static str,
    /// Su dirección dentro de la ayuda.
    slug: String,
    /// Las pantallas que explica, y lo que se suele preguntar en ellas.
    screens: Vec<&'static str>,
    questions: Vec<&'static str>,
    /// Pantalla donde se hace.
    path: Option<&'static str>,
    /// Permisos que valen para hacerlo, si ver la pantalla no basta.
    needs: Vec<(M, A)>,
    /// Sin el comentario ni las imágenes.
    text: String,
    title_roots: Vec<String>,
    /// Maneras de preguntarlo, cada una por sus raíces.
    asked: Vec<Vec<String>>,
    text_roots: Vec<String>,
}
struct Manual {
    sections: Vec<Section>,
    /// En cuántos apartados sale cada raíz.
    spread: HashMap<String, usize>,
}
static MANUAL: LazyLock<Manual> = LazyLock::new(read);

fn read() -> Manual {
    let mut sections = vec![];
    for source in CHAPTERS {
        let mut parts = source.split("\n## ");
        let chapter = parts.next().unwrap_or("").trim_start_matches("# ").trim();
        sections.extend(parts.map(|part| section(chapter, part)));
    }
    let mut spread = HashMap::new();
    for s in &sections {
        let mut all: Vec<&String> = s
            .title_roots
            .iter()
            .chain(s.asked.iter().flatten())
            .chain(&s.text_roots)
            .collect();
        all.sort();
        all.dedup();
        for root in all {
            *spread.entry(root.clone()).or_default() += 1;
        }
    }
    Manual { sections, spread }
}
fn section(chapter: &'static str, part: &'static str) -> Section {
    let (title, rest) = part.split_once('\n').unwrap_or((part, ""));
    let (about, body) = match rest.strip_prefix("<!--").and_then(|r| r.split_once("-->")) {
        Some((about, body)) => (about, body),
        None => ("", rest),
    };
    let field = |name: &str| {
        about
            .split('|')
            .find_map(|f| f.trim().strip_prefix(name)?.strip_prefix(':'))
            .map(str::trim)
    };
    let split = |name: &str, by: char| -> Vec<&'static str> {
        let parts = field(name).unwrap_or("").split(by);
        parts.map(str::trim).filter(|p| !p.is_empty()).collect()
    };
    let text: Vec<&str> = body
        .trim()
        .lines()
        .filter(|l| !l.starts_with("![") && !l.starts_with("<!-- dibujo"))
        .collect();
    let text = text.join("\n").replace("\n\n\n", "\n\n");
    Section {
        chapter,
        title: title.trim(),
        slug: slug(title),
        screens: split("pantallas", ','),
        questions: split("preguntas", ';'),
        path: field("ruta"),
        needs: field("permiso")
            .into_iter()
            .flat_map(|p| p.split(" o "))
            .filter_map(|p| p.split_once('.'))
            .filter_map(|(m, a)| Some((M::parse(m)?, A::parse(a)?)))
            .collect(),
        title_roots: roots(title),
        asked: field("palabras")
            .unwrap_or("")
            .split(',')
            .map(roots)
            .filter(|r| !r.is_empty())
            .collect(),
        text_roots: roots(&text),
        text,
    }
}
/// Un título como parte de una dirección: «Mi cuenta y el aspecto» es `mi-cuenta-y-el-aspecto`.
fn slug(title: &str) -> String {
    let plain = people::fold(title);
    let words = plain.split(|c: char| !c.is_ascii_alphanumeric());
    let words: Vec<&str> = words.filter(|w| !w.is_empty()).collect();
    words.join("-")
}
/// Palabras que no dicen de qué se pregunta.
const EMPTY: &[&str] = &[
    "a", "al", "algo", "ante", "aqui", "asi", "aun", "cada", "como", "con", "cual", "cuales",
    "cuando", "de", "del", "desde", "donde", "dos", "e", "el", "ella", "ellos", "en", "entre",
    "era", "es", "esa", "ese", "eso", "esta", "estan", "estar", "este", "esto", "estoy", "fue",
    "ha", "hace", "hacer", "haces", "hacia", "hago", "han", "has", "hay", "he", "hola", "la",
    "las", "le", "les", "lo", "los", "mas", "me", "mi", "mis", "muy", "ni", "no", "nos", "o", "os",
    "otra", "otro", "para", "pero", "poder", "podria", "por", "porque", "pueda", "puede", "puedo",
    "que", "quiero", "saber", "se", "sea", "ser", "si", "sin", "sobre", "son", "soy", "su", "sus",
    "te", "tengo", "ti", "tiene", "todo", "tu", "tus", "un", "una", "uno", "unos", "va", "ver",
    "voy", "y", "ya", "yo",
];
/// Terminaciones que cambian la forma de una palabra y no de qué habla, de la más larga a la más corta.
const ENDINGS: &[&str] = &[
    "aciones", "amiento", "imiento", "uciones", "iciones", "adores", "adoras", "ucion", "icion",
    "acion", "ables", "adora", "arlos", "arlas", "ador", "arle", "arlo", "arla", "erlo", "irlo",
    "ando", "endo", "ados", "adas", "idos", "idas", "aron", "ado", "ada", "ido", "ida", "ar", "er",
    "ir", "an", "en", "es", "os", "as", "a", "e", "o", "s",
];
/// Otras maneras de llamar a lo mismo, y la que usa el manual.
const SAME: &[(&str, &str)] = &[
    ("email", "correo"),
    ("emails", "correo"),
    ("mail", "correo"),
    ("mails", "correo"),
    ("mensaje", "correo"),
    ("mensajes", "correo"),
    ("fichero", "archivo"),
    ("ficheros", "archivo"),
    ("documento", "archivo"),
    ("oferta", "presupuesto"),
    ("ofertas", "presupuesto"),
    ("companera", "persona"),
    ("companero", "persona"),
    ("companeros", "persona"),
    ("empleado", "persona"),
    ("empleada", "persona"),
    ("trabajador", "persona"),
    ("trabajadora", "persona"),
    ("telefono", "movil"),
    ("excell", "excel"),
];
/// La parte de la palabra que no cambia: «presupuestos» y «presupuesto», «programar» y «programo».
fn root(word: &str) -> String {
    let same = SAME.iter().find(|(w, _)| *w == word);
    let word = same.map_or(word, |(_, w)| *w);
    for end in ENDINGS {
        if let Some(stem) = word.strip_suffix(end)
            && stem.len() >= 4
        {
            // «Cambio» y «cambiar» se quedan en lo mismo.
            let short = stem.strip_suffix('i').filter(|s| s.len() >= 4);
            return short.unwrap_or(stem).to_owned();
        }
    }
    word.to_owned()
}
fn roots(text: &str) -> Vec<String> {
    let mut out: Vec<String> = people::fold(text)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty() && !EMPTY.contains(w))
        .map(root)
        .collect();
    out.sort();
    out.dedup();
    out
}
impl Manual {
    /// El apartado que explica una pantalla, y con qué nombre la llama. `*` vale por un trozo de la dirección.
    fn about(&self, url: &str) -> Option<(&'static str, &Section)> {
        let path = url.split(['?', '#']).next().unwrap_or(url);
        let fits = |screen: &str| {
            let (a, b) = (screen.split('/'), path.trim_end_matches('/').split('/'));
            a.clone().count() == b.clone().count() && a.zip(b).all(|(a, b)| a == "*" || a == b)
        };
        self.sections
            .iter()
            .find_map(|s| s.screens.iter().find(|p| fits(p)).map(|p| (*p, s)))
    }
    /// Una raíz dice más cuantos menos apartados la usan.
    fn weight(&self, root: &str) -> f64 {
        let used = self.spread.get(root).copied().unwrap_or(0);
        if used == 0 {
            return 0.0;
        }
        (1.0 + self.sections.len() as f64 / used as f64).ln()
    }
    fn score(&self, s: &Section, asked: &[String]) -> f64 {
        let single: f64 = asked
            .iter()
            .map(|r| {
                let place = if s.title_roots.contains(r) {
                    3.0
                } else if s.asked.iter().flatten().any(|a| a == r) {
                    2.0
                } else if s.text_roots.contains(r) {
                    0.6
                } else {
                    0.0
                };
                place * self.weight(r)
            })
            .sum();
        // Una manera de preguntarlo que aparece entera pesa más que sus palabras sueltas.
        let whole: f64 = s
            .asked
            .iter()
            .filter(|p| p.iter().all(|r| asked.contains(r)))
            .map(|p| p.iter().map(|r| self.weight(r)).sum::<f64>())
            .fold(0.0, f64::max);
        single + 1.5 * whole
    }
    /// Los apartados que responden a la pregunta, del más al menos parecido. La pregunta anterior
    /// ayuda a entender una que la continúa («¿y cómo lo mando?»).
    fn find(&self, question: &str, before: Option<&str>) -> Vec<&Section> {
        let now = roots(question);
        let past = before.map(roots).unwrap_or_default();
        let mut found: Vec<(f64, &Section)> = self
            .sections
            .iter()
            .map(|s| (self.score(s, &now) + 0.3 * self.score(s, &past), s))
            .collect();
        found.sort_by(|a, b| b.0.total_cmp(&a.0));
        let best = found.first().map_or(0.0, |f| f.0);
        found
            .into_iter()
            .take(SECTIONS)
            .filter(|(score, _)| *score >= 4.0 && *score >= best * 0.4)
            .map(|(_, s)| s)
            .collect()
    }
}
impl Section {
    /// Cómo empieza: para qué sirve y por dónde se empieza.
    fn opening(&self) -> &str {
        self.text.split("\n\n").next().unwrap_or("")
    }
    /// ¿Puede hacerlo quien pregunta?
    fn open(&self) -> bool {
        (self.needs.is_empty() || self.needs.iter().any(|(m, a)| team::can(*m, *a)))
            && self.path.is_none_or(|p| {
                let path = p.split('?').next().unwrap_or(p);
                match (perms::route(false, path), team::grant()) {
                    (Some((need, _)), Some(g)) => need.met(&g),
                    _ => false,
                }
            })
    }
}
/// Lo que el asistente necesita del manual para esta pregunta: el índice entero y los apartados
/// que parecen responderla, con lo que el perfil de quien pregunta no permite.
pub fn for_question(question: &str, before: Option<&str>) -> String {
    write(&MANUAL, MANUAL.find(question, before))
}
/// Lo mismo, con los apartados que se piden por su título.
pub fn named(titles: &[String]) -> String {
    let same = |s: &Section, t: &String| people::fold(s.title) == people::fold(t.trim());
    let found = MANUAL
        .sections
        .iter()
        .filter(|s| titles.iter().any(|t| same(s, t)));
    write(&MANUAL, found.take(SECTIONS).collect())
}
fn write(manual: &Manual, sections: Vec<&Section>) -> String {
    let mut out = String::from("Índice");
    let mut chapter = "";
    for s in &manual.sections {
        if s.chapter != chapter {
            chapter = s.chapter;
            out += &format!("\n{chapter}: {}", s.title);
        } else {
            out += &format!("; {}", s.title);
        }
    }
    let mut left = SPACE;
    for s in sections {
        if s.text.len() > left {
            continue;
        }
        left -= s.text.len();
        out += &format!(
            "\n\n## {}{}\n{}",
            s.title,
            if s.open() { "" } else { " [sin acceso]" },
            // Los botones, como los ve quien pregunta.
            nivel::say(&s.text)
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Si se quita una pantalla o un permiso, el manual tiene que decirlo.
    #[test]
    fn sections_name_real_screens_and_permissions() {
        for source in CHAPTERS {
            assert!(source.starts_with("# "), "capítulo sin título");
        }
        assert!(MANUAL.sections.len() > 60);
        for s in &MANUAL.sections {
            assert!(!s.text.is_empty() && !s.asked.is_empty(), "{}", s.title);
            assert!(s.text.len() < SPACE, "{} no cabe", s.title);
            assert!(!s.text.contains("<!--"), "{}", s.title);
            if let Some(p) = s.path {
                let path = p.split('?').next().unwrap();
                assert!(perms::route(false, path).is_some(), "{}: {p}", s.title);
            }
        }
        let about = |l: &&str| l.starts_with("<!--");
        for line in CHAPTERS.iter().flat_map(|c| c.lines()).filter(about) {
            if let Some(p) = line.split("permiso: ").nth(1) {
                for need in p.split(" | ").next().unwrap().split(" o ") {
                    let (m, a) = need.split_once('.').expect(line);
                    let m = M::parse(m).expect(line);
                    assert!(m.has(A::parse(a).expect(line)), "{line}");
                }
            }
        }
    }
    /// Preguntas como las que haría alguien nuevo, y el apartado que tiene que llegar al asistente.
    #[test]
    fn finds_the_section_that_answers() {
        let cases = include_str!("../manual/preguntas.txt");
        let mut missed = vec![];
        let mut total = 0;
        for line in cases
            .lines()
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
        {
            let (question, wanted) = line.split_once(" => ").expect(line);
            total += 1;
            assert!(
                MANUAL.sections.iter().any(|s| s.title == wanted),
                "no existe «{wanted}»"
            );
            let sent = for_question(question, None);
            let titles: Vec<&str> = sent.lines().filter(|l| l.starts_with("## ")).collect();
            if !titles
                .iter()
                .any(|t| t[3..].trim_end_matches(" [sin acceso]") == wanted)
            {
                missed.push(format!("{question} => {wanted}\n    {titles:?}"));
            }
        }
        assert!(
            missed.is_empty(),
            "{} de {total}\n{}",
            missed.len(),
            missed.join("\n")
        );
    }
    /// La ayuda de cada pantalla sale del manual: hay una para cada apartado del menú, cabe arriba sin estorbar,
    /// se entiende sin conocer la jerga y sus preguntas tienen respuesta.
    #[test]
    fn every_main_screen_has_its_help() {
        let screens = [
            "/crm",
            "/crm/contactos",
            "/crm/f/12",
            "/crm/agenda",
            "/crm/documentos",
            "/crm/buzon",
            "/crm/chat",
            "/crm/tablero",
            "/crm/proyectos",
            "/crm/cobros?q=puig",
            "/crm/contratos",
            "/crm/catalogo",
            "/crm/informe",
            "/crm/revisar",
            "/crm/datos",
        ];
        for url in screens {
            let (_, s) = MANUAL.about(url).expect(url);
            let opening = nivel::plain(s.opening());
            assert!(opening.len() < 260, "{url}: {opening}");
            assert!(opening.ends_with('.') && !opening.contains('\n'), "{url}");
            for word in ["lead", "pipeline", "MCP", "API", "embudo"] {
                let asked = nivel::plain(&s.questions.join(" "));
                assert!(
                    !opening.contains(word) && !asked.contains(word),
                    "{url}: {word}"
                );
            }
            for q in &s.questions {
                for q in [(*q).to_owned(), nivel::plain(q)] {
                    assert!(!MANUAL.find(&q, None).is_empty(), "{url}: {q}");
                }
            }
        }
        assert!(MANUAL.about("/crm/f/12/otra").is_none() && MANUAL.about("/crm/nada").is_none());
    }
    #[test]
    fn sections_have_their_own_address() {
        let all: std::collections::BTreeSet<&str> =
            MANUAL.sections.iter().map(|s| s.slug.as_str()).collect();
        assert_eq!(all.len(), MANUAL.sections.len());
        // La nombra el aviso de las instalaciones de prueba.
        assert!(all.contains("pasar-de-la-prueba-a-internet"));
    }
    #[test]
    fn chapters_become_pages() {
        let page = pages::html(
            "Un **dato** <b>\n\n- uno\n- dos\n\n1. abre\n2. cierra\n\n> Aviso.\n\n| A | B |\n|---|---|\n| x | y |",
        );
        assert_eq!(
            page,
            "<p>Un <b>dato</b> &lt;b&gt;</p><ul><li>uno<li>dos</ul><ol><li>abre<li>cierra</ol><p class=note>Aviso.</p><table class=cards><thead><tr><th>A<th>B<tbody><tr><td>x<td data-l='B'>y</table>"
        );
        for s in &MANUAL.sections {
            let page = pages::html(&s.text);
            for left in ["**", "\n|", "](", "<p>- ", "<p>1. "] {
                assert!(!page.contains(left), "{}: {left}", s.title);
            }
        }
    }
    /// Lo que se pide del índice llega aunque cambien las mayúsculas o las tildes, y lo demás no.
    #[test]
    fn sections_can_be_asked_for_by_title() {
        let ask = |t: &[&str]| named(&t.iter().map(|t| t.to_string()).collect::<Vec<_>>());
        let one = ask(&["exportar", "Un apartado que no existe"]);
        assert_eq!(one.matches("\n## ").count(), 1);
        assert!(one.contains("\n## Exportar"));
        let all: Vec<&str> = MANUAL.sections.iter().map(|s| s.title).collect();
        assert!(ask(&all).matches("\n## ").count() <= SECTIONS);
    }
    #[test]
    fn follow_ups_keep_the_subject_and_small_talk_brings_nothing() {
        let titles = |q: &str, before: Option<&str>| -> Vec<&str> {
            MANUAL.find(q, before).iter().map(|s| s.title).collect()
        };
        assert!(titles("hola, buenos días", None).is_empty());
        assert!(
            titles("¿y cómo lo mando?", Some("¿Cómo hago un presupuesto?"))
                .contains(&"Enviar un presupuesto al cliente")
        );
    }
}
