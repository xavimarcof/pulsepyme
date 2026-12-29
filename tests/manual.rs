//! El manual nombra los botones, las pantallas y los avisos entre «», tal como se leen en el CRM, y
//! el asistente los repite. Si uno se cambia de nombre en el programa, esta prueba dice dónde corregirlo.
use std::{
    fs,
    path::{Path, PathBuf},
};

/// Ejemplos de lo que se puede escribir o decir, y no nombres de la pantalla.
const EJEMPLOS: &[&str] = &[
    "Hazme un Excel con los clientes de Marta",
    "Prepara una tarea para llamar a Lucía mañana",
    "Suspende a Laura y reasigna sus clientes a Carlos",
    "Transferencia, primer 50 %",
];

fn archivos(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            archivos(&p, out)
        } else if p.extension().is_some_and(|x| x == "rs" || x == "js") && !p.ends_with("manual.rs")
        {
            out.push(p)
        }
    }
}
/// El código, con las cadenas partidas en varias líneas otra vez juntas.
fn programa(src: &Path) -> String {
    let mut list = vec![];
    archivos(src, &mut list);
    let mut code = String::new();
    for p in list {
        let mut joined = false;
        for line in fs::read_to_string(p).unwrap().lines() {
            let line = if joined { line.trim_start() } else { line };
            joined = line.ends_with('\\');
            code += line.strip_suffix('\\').unwrap_or(line);
            if !joined {
                code.push('\n')
            }
        }
    }
    code
}
#[test]
fn lo_que_nombra_el_manual_existe() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let code = programa(&root.join("src"));
    let mut faltan = vec![];
    let mut total = 0;
    for e in fs::read_dir(root.join("manual")).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_none_or(|x| x != "md") {
            continue;
        }
        let text = fs::read_to_string(&p).unwrap();
        for line in text.lines().filter(|l| !l.starts_with("<!--")) {
            for part in line.split('«').skip(1) {
                let name = part.split('»').next().unwrap();
                // «Revisar respuesta a P-…»: lo que va detrás del guion cambia en cada caso.
                let fixed = name
                    .split("P-…")
                    .next()
                    .unwrap()
                    .trim_end_matches('…')
                    .trim();
                total += 1;
                if !name.starts_with('¿') && !EJEMPLOS.contains(&name) && !code.contains(fixed) {
                    faltan.push(format!("{}: «{name}»", p.file_name().unwrap().display()))
                }
            }
        }
    }
    assert!(total > 150, "solo {total} nombres");
    assert!(
        faltan.is_empty(),
        "no están en el programa:\n{}",
        faltan.join("\n")
    );
}
