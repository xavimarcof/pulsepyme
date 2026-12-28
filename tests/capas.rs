//! Las capas del programa, comprobadas sobre sus propios archivos.
//!
//! Cada módulo separa tres cosas:
//!
//! · **datos** — leer y guardar en la base. Va en `store.rs` (o en la carpeta `store/`).
//! · **lógica** — qué se puede hacer y qué ocurre al hacerlo. No sabe de HTML ni de HTTP.
//! · **pantallas** — lo que se recibe y lo que se pinta. Va en `pages.rs` (o en `pages/`).
//!
//! La dependencia va en un solo sentido: las pantallas usan la lógica y los datos, y no al revés.
//!
//! Un módulo pequeño puede ser un solo archivo mientras no mezcle datos y pantallas.
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Lo que es pantalla por naturaleza: el marco y las piezas comunes, las páginas de las fichas, la
/// entrada desde la red, la puerta del CRM y el reparto de rutas.
const SON_PANTALLA: &[&str] = &[
    "brand.rs",
    "door.rs",
    "door/",
    "guard.rs",
    "main.rs",
    "server.rs",
    "ui.rs",
    "ui/",
    "web.rs",
    "web/",
];
/// Los mismos archivos, por el nombre con el que se usarían desde otro.
const MARCO: &[&str] = &["brand", "guard", "server", "ui", "web"];
/// Lo único del marco que puede usar quien no pinta: escapar un texto y escribir un importe o una
/// fecha. Convierten un dato en texto, sin etiquetas ni códigos HTTP, y la lógica redacta con ellas
/// lo que se guarda, se avisa, se exporta o va en un PDF («Entrega · 3 ene», «Cobro · … · 120,00 €»).
/// Tienen que ser las mismas de las páginas: si hubiera otras, el mismo importe se escribiría, o se
/// ocultaría, de dos maneras. Se permiten por su nombre, y no `web` o `ui` enteros, para que no entre
/// nada más detrás: lo que decida algo va en la lógica, y lo que pinte una etiqueta, en `pages`.
const FORMATO: &[&str] = &[
    "ui::date",
    "web::amount",
    "web::esc",
    "web::money",
    "web::urlencode",
];
/// Los que reparten sus propias rutas: nombran cada manejador al apuntarlo, y nada más.
const REPARTEN_RUTAS: &[&str] = &["import.rs", "mail.rs", "mcp.rs", "people.rs"];
/// Lógica que trata con etiquetas sin pintar nada: limpia el HTML de los correos ajenos.
const LEEN_HTML: &[&str] = &["mail/clean.rs"];

const BASE: &[&str] = &[
    "begin_read(",
    "begin_write(",
    "open_table(",
    "delete_table(",
];
const HTTP: &[&str] = &[
    "StatusCode",
    "&HeaderMap",
    ": HeaderMap",
    "Redirect::",
    "Html(",
    ": Form<",
    ": Query<",
    ": Path<",
    "IntoResponse",
    "into_response(",
];
const ETIQUETAS: &[&str] = &[
    "<div", "<form", "<p>", "<p ", "<h1", "<h2", "<h3", "<article", "<section", "<table", "<tr",
    "<td", "<label", "<input", "<button", "<a ", "<span", "<details", "<small", "<ul", "<li",
    "<option", "<select",
];
/// Piezas comunes que devuelven etiquetas: usarlas también es pintar, aunque se escriban en `ui.rs`.
const PIEZAS: &[&str] = &[
    "ui::badge(",
    "ui::stage(",
    "ui::quote(",
    "ui::payment(",
    "ui::header(",
    "ui::back(",
    "ui::choices(",
    "ui::empty(",
    "ui::finder(",
    "ui::icon(",
];
/// Lee las fichas de todos sin mirar los permisos de nadie: es para la lógica.
const SIN_PERMISOS: &[&str] = &["stored_contacts(", "holding(", "cards_near("];

fn archivos(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            archivos(&p, out)
        } else if p.extension().is_some_and(|x| x == "rs") && !p.ends_with("tests.rs") {
            out.push(p)
        }
    }
}
/// Los archivos del programa, con su ruta desde `src` y sin comentarios ni pruebas.
fn fuentes() -> Vec<(String, String)> {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut list = vec![];
    archivos(&src, &mut list);
    list.iter()
        .map(|p| {
            let text = fs::read_to_string(p).unwrap();
            let code = text.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
            let code: String = code
                .lines()
                .filter(|l| !l.trim_start().starts_with("//"))
                .flat_map(|l| [l, "\n"])
                .collect();
            let name = p.strip_prefix(&src).unwrap().to_str().unwrap().to_owned();
            (name, code)
        })
        .collect()
}
fn usa(code: &str, marks: &[&str]) -> bool {
    marks.iter().any(|m| code.contains(m))
}
fn pinta(code: &str) -> bool {
    usa(code, ETIQUETAS) || usa(code, PIEZAS)
}
fn es(name: &str, layer: &str) -> bool {
    name.ends_with(&format!("{layer}.rs")) || name.contains(&format!("{layer}/"))
}
/// Las veces que se nombra `module::`: el código que va delante y el que va detrás.
fn nombra<'a>(code: &'a str, module: &str) -> Vec<(&'a str, &'a str)> {
    let mark = format!("{module}::");
    code.match_indices(&mark)
        .map(|(i, _)| (&code[..i], &code[i + mark.len()..]))
        .filter(|(before, _)| !before.ends_with(|c: char| c.is_alphanumeric() || c == '_'))
        .collect()
}
/// Lo que se toma de un módulo: un nombre, o varios entre llaves.
fn tomados(after: &str) -> Vec<&str> {
    let list = match after.strip_prefix('{') {
        Some(group) => group.split('}').next().unwrap(),
        None => after.split(',').next().unwrap(),
    };
    list.split(',')
        .map(|n| {
            let n = n.trim_start();
            if n.starts_with('*') {
                return "*";
            }
            let end = n.find(|c: char| !c.is_alphanumeric() && c != '_');
            &n[..end.unwrap_or(n.len())]
        })
        .filter(|n| !n.is_empty())
        .collect()
}
/// ¿Se nombra `pages` solo para reexportarlo o para apuntar una ruta?
fn reparte(name: &str, before: &str) -> bool {
    let line = before.lines().next_back().unwrap_or("").trim_start();
    line.starts_with("pub") && line.ends_with("use ")
        || REPARTEN_RUTAS.contains(&name)
            && ["get(", "post(", "from_fn("]
                .iter()
                .any(|r| before.trim_end().ends_with(r))
}
fn es_pantalla(name: &str) -> bool {
    es(name, "pages") || SON_PANTALLA.iter().any(|p| name.starts_with(p))
}
#[test]
fn quien_lee_la_base_no_pinta_ni_contesta() {
    let mixed: Vec<_> = fuentes()
        .into_iter()
        .filter(|(_, c)| usa(c, BASE) && (usa(c, HTTP) || pinta(c)))
        .map(|(n, _)| n)
        .collect();
    assert!(mixed.is_empty(), "mezclan datos y pantallas: {mixed:?}");
}
#[test]
fn cada_archivo_de_capa_se_queda_en_la_suya() {
    for (name, code) in fuentes() {
        if es(&name, "store") {
            assert!(
                !usa(&code, HTTP) && !pinta(&code),
                "{name}: es de datos y pinta o contesta"
            );
        }
        if es(&name, "pages") {
            assert!(
                !usa(&code, BASE),
                "{name}: es de pantallas y abre la base de datos"
            );
        }
    }
}
#[test]
fn la_logica_y_los_datos_no_dependen_de_las_pantallas() {
    let mut malos = vec![];
    for (name, code) in fuentes() {
        if es_pantalla(&name) {
            continue;
        }
        for module in MARCO {
            // Con otro nombre se escaparía de lo que viene después.
            if code.contains(&format!("use {module} as ")) {
                malos.push(format!("{name}: {module} con otro nombre"))
            }
            for (_, after) in nombra(&code, module) {
                malos.extend(
                    tomados(after)
                        .into_iter()
                        .map(|item| format!("{module}::{item}"))
                        .filter(|path| !FORMATO.contains(&path.as_str()))
                        .map(|path| format!("{name}: {path}")),
                );
            }
        }
        for (before, after) in nombra(&code, "pages") {
            if !reparte(&name, before) {
                malos.push(format!("{name}: pages::{}", tomados(after).join(", ")))
            }
        }
    }
    assert!(malos.is_empty(), "dependen de una pantalla: {malos:?}");
}
#[test]
fn las_pantallas_viven_en_pages() {
    let fuera: Vec<_> = fuentes()
        .into_iter()
        .filter(|(n, c)| {
            !es_pantalla(n) && !LEEN_HTML.contains(&n.as_str()) && (usa(c, HTTP) || pinta(c))
        })
        .map(|(n, _)| n)
        .collect();
    assert!(fuera.is_empty(), "son pantallas fuera de pages: {fuera:?}");
}
#[test]
fn ninguna_pantalla_lee_las_fichas_sin_permisos() {
    let leen: Vec<_> = fuentes()
        .into_iter()
        .filter(|(n, c)| es_pantalla(n) && usa(c, SIN_PERMISOS))
        .map(|(n, _)| n)
        .collect();
    assert!(
        leen.is_empty(),
        "son pantallas y leen las fichas de todos sin mirar permisos: {leen:?}"
    );
}
/// Un correo ajeno se abre con `mail::mime`, que tiene tope: `mailparse::parse_mail` se llama a sí mismo por
/// cada parte dentro de otra, y un solo correo podía tumbar el programa en cada arranque.
#[test]
fn nadie_abre_un_correo_ajeno_sin_tope() {
    let abren: Vec<_> = fuentes()
        .into_iter()
        .filter(|(_, c)| c.contains("parse_mail"))
        .map(|(n, _)| n)
        .collect();
    assert!(abren.is_empty(), "abren correos sin tope: {abren:?}");
}
/// «Hoy» y «este mes» son los de la empresa, `chrono::Local::now()`: de medianoche a la una, o a las dos en
/// verano, en UTC todavía es ayer. Un instante sí puede guardarse en UTC, si lleva su hora.
#[test]
fn el_dia_no_sale_de_la_hora_utc() {
    let mal: Vec<_> = fuentes()
        .into_iter()
        .flat_map(|(name, code)| {
            code.match_indices("Utc::now()")
                .map(|(i, _)| code[i + 10..].trim_start().to_owned())
                .filter(|rest| {
                    [
                        ".date_naive()",
                        ".month",
                        ".year",
                        ".day",
                        ".format(\"%F\")",
                    ]
                    .iter()
                    .any(|day| rest.starts_with(day))
                        || rest.starts_with(".format(")
                            && !rest.split(')').next().unwrap().contains("%H")
                })
                .map(|rest| format!("{name}: {}", rest.lines().next().unwrap()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(mal.is_empty(), "toman el día de la hora UTC: {mal:?}");
}
#[test]
fn se_reconoce_lo_que_se_toma_de_un_modulo() {
    assert_eq!(tomados("esc;"), ["esc"]);
    assert_eq!(tomados("{esc, find};"), ["esc", "find"]);
    assert_eq!(tomados("*;"), ["*"]);
    assert_eq!(tomados("{*};"), ["*"]);
    assert_eq!(nombra("let x = web::page(1); myweb::y()", "web").len(), 1);
}
