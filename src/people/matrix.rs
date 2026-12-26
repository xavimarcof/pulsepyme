//! Matriz de permisos: lo que se lee de los formularios de un rol o de unos ajustes
//! personales y su resumen en lenguaje llano. Se pinta en `pages::grid`.
use super::*;
use crate::states::choices;
use perms::{ALL, GROUPS, MODULES, NONE, OWN};

pub(super) fn modules(group: &str) -> impl Iterator<Item = &'static M> {
    MODULES.iter().filter(move |m| m.info().group == group)
}
/// Lo que dice un selector de alcance de la matriz.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Reach {
    /// En blanco: «Como el rol».
    Role,
    /// «Según la acción»: cada una conserva el alcance que tenía. Se manda como 0.
    Each,
    Level(u8),
}
impl Reach {
    fn parse(text: &str) -> Self {
        match text.parse() {
            Ok(NONE) => Reach::Each,
            Ok(n) => Reach::Level(u8::min(n, ALL)),
            Err(_) => Reach::Role,
        }
    }
    pub fn level(self) -> Option<u8> {
        match self {
            Reach::Level(n) => Some(n),
            _ => None,
        }
    }
    /// El de varias acciones a la vez: el que comparten, o cada una el suyo.
    fn common(levels: &[u8]) -> Option<Self> {
        let first = *levels.first()?;
        Some(if levels.iter().all(|n| *n == first) {
            Reach::Level(first)
        } else {
            Reach::Each
        })
    }
}
/// Los selectores de alcance de un módulo.
pub(super) const SELECTORS: [&str; 3] = ["Ve", "Actúa sobre", "Ve importes de"];
/// El selector del que depende una acción.
fn selector(a: A) -> usize {
    match a {
        A::Ver => 0,
        A::Importes => 2,
        _ => 1,
    }
}
/// Las acciones que lleva «Actúa sobre».
fn acting(m: M) -> impl Iterator<Item = A> {
    let acts = m.info().acts.iter().map(|(a, _)| *a);
    acts.filter(|a| selector(*a) == 1)
}
/// Lo que enseñan los selectores en un módulo de un rol. Los importes que aún no se conceden salen
/// con el alcance más corto: ampliarlos lo elige quien administra.
pub(super) fn reaches(c: &Cells, m: M) -> [Reach; 3] {
    let levels: Vec<u8> = (acting(m).map(|a| c.get(m, a)))
        .filter(|n| *n > NONE)
        .collect();
    let v = match c.get(m, A::Ver) {
        NONE => levels.iter().copied().max().unwrap_or(ALL),
        n => n,
    };
    let money = c.get(m, A::Importes);
    // Si no hay más acción que los importes, la que se añada llega hasta donde ellos.
    let w = if money > NONE { money } else { v };
    [
        Reach::Level(v),
        Reach::common(&levels).unwrap_or(Reach::Level(w)),
        Reach::Level(money.max(OWN)),
    ]
}
/// Lee la matriz de un formulario de rol. `was` es la que tenía: de ahí salen los alcances que
/// el formulario deja «según la acción».
pub fn read(f: &Fields, was: &Cells) -> Cells {
    // «Activar todo» y «Quitar todo» de un grupo, sin JavaScript: marcan o desmarcan sus casillas.
    let group = f.get("grupo").split_once(':').and_then(|(i, on)| {
        let name = GROUPS.get(i.parse::<usize>().ok()?)?;
        Some((*name, on == "1"))
    });
    let mut c = Cells::default();
    for m in MODULES {
        let key = m.key();
        let reach = |field: &str| Reach::parse(f.get(&format!("{field}.{key}")));
        let v = match reach("v") {
            Reach::Role => ALL,
            r => r.level().unwrap_or(OWN),
        };
        let w = match reach("w") {
            Reach::Role => Reach::Level(v),
            r => r,
        };
        // Un formulario sin «Ve importes de» los lleva con las demás acciones.
        let i = match reach("i") {
            Reach::Role => w,
            r => r,
        };
        // Lo que se añade a unas acciones con alcances distintos toma el más corto.
        let least = acting(*m).map(|a| was.get(*m, a)).filter(|n| *n > NONE);
        let least = least.min().unwrap_or(OWN);
        for (a, _) in m.info().acts {
            let ticked = match group {
                Some((name, on)) if name == m.info().group => on,
                _ => f.has(&format!("a.{key}.{}", a.key())),
            };
            if !ticked {
                continue;
            }
            let reach = match a {
                A::Ver => Reach::Level(v),
                A::Importes => i,
                _ => w,
            };
            let level = reach.level().unwrap_or(match was.get(*m, *a) {
                NONE => least,
                n => n,
            });
            c.set(*m, *a, if m.info().scoped { level.min(v) } else { ALL })
        }
    }
    c
}
/// Añade lo que las casillas marcadas necesitan (`Cells::completed`). Los importes que se añaden
/// llegan hasta donde diga «Ve importes de».
pub fn complete(f: &Fields, asked: &Cells) -> (Cells, Vec<(M, A)>) {
    let (mut c, added) = asked.completed();
    for (m, _) in added.iter().filter(|(_, a)| *a == A::Importes) {
        if let Reach::Level(n) = Reach::parse(f.get(&format!("i.{}", m.key()))) {
            c.set(*m, A::Importes, n.min(c.get(*m, A::Ver)))
        }
    }
    (c, added)
}
/// Lo que se elige para una empresa de fuera: en cada módulo nada, ver o trabajar, y si ve los
/// importes. Devuelve también los módulos que se han añadido porque otros los necesitan.
pub fn lend(f: &Fields) -> (Cells, Vec<&'static str>) {
    let reach = match f.get("alcance") {
        "todas" => ALL,
        _ => OWN,
    };
    let (mut c, money) = (Cells::default(), f.has("importes"));
    for m in MODULES.iter().filter(|m| org::lendable(**m)) {
        let work = match f.get(&format!("m.{}", m.key())) {
            "ver" => false,
            "trabajar" => true,
            _ => continue,
        };
        for (a, _) in m.info().acts {
            let given = match a {
                A::Ver | A::Descargar => true,
                A::Importes => money,
                // Decidir por la empresa, borrar o repartir el trabajo se queda en casa.
                A::Configurar
                | A::Eliminar
                | A::Archivar
                | A::Restaurar
                | A::Asignar
                | A::Importar
                | A::Aprobar => false,
                _ => work,
            };
            if given {
                c.set(*m, *a, reach)
            }
        }
    }
    let (mut whole, added) = c.completed();
    if !money {
        for m in MODULES {
            whole.set(*m, A::Importes, NONE)
        }
    }
    let given = org::lent(&whole);
    let added = added
        .iter()
        .filter(|(m, a)| *a == A::Ver && c.get(*m, A::Ver) == NONE);
    let added = added.filter(|(m, _)| given.get(*m, A::Ver) > NONE);
    let added = added.map(|(m, _)| m.label()).collect();
    (given, added)
}
/// Convierte una matriz en campos `p.<módulo>.<acción>` para `org::apply`.
pub fn fields(c: &Cells) -> Vec<(String, String)> {
    let mut out = vec![];
    for (mk, row) in c.to_map() {
        for (ak, scope) in row {
            out.push((format!("p.{mk}.{ak}"), scope.to_string()))
        }
    }
    out
}
choices! {
    /// Ajuste personal de una acción (`o.<módulo>.<acción>`). Sin valor, se hereda del rol.
    pub(super) enum Tweak {
        Allow = "si",
        Deny = "no",
    }
}
/// Lo que enseña, o lo que manda, el formulario de ajustes personales en un módulo.
pub(super) struct Shown {
    /// Los de `SELECTORS`.
    pub reach: [Reach; 3],
    tweaks: Vec<(A, Tweak)>,
}
impl Shown {
    /// Lo que corresponde a unos ajustes guardados.
    pub fn stored(custom: &org::Custom, role: &Cells, m: M) -> Self {
        let own = |a: A| custom.get(m.key())?.get(a.key()).copied();
        let given = |a: A| own(a).filter(|n| *n > NONE);
        let mut reach = [Reach::Role; 3];
        if m.info().scoped {
            let level = |a: A| given(a).map_or(Reach::Role, Reach::Level);
            // Con algún permiso personal, el alcance que comparten con los que da el rol.
            let levels: Vec<u8> = (acting(m).map(|a| own(a).unwrap_or(role.get(m, a))))
                .filter(|n| *n > NONE)
                .collect();
            let personal = acting(m).any(|a| given(a).is_some());
            let all = Reach::common(&levels).filter(|_| personal);
            reach = [
                level(A::Ver),
                all.unwrap_or(Reach::Role),
                level(A::Importes),
            ];
        }
        let tweak = |a: A| match own(a) {
            Some(NONE) => Tweak::Deny,
            // Lo que ya da el rol solo se distingue cuando el selector no dice el alcance.
            Some(_) if role.get(m, a) == NONE => Tweak::Allow,
            Some(_) if reach[1] == Reach::Each && acting(m).any(|x| x == a) => Tweak::Allow,
            _ => Tweak::Unknown,
        };
        Shown {
            reach,
            tweaks: m.info().acts.iter().map(|(a, _)| (*a, tweak(*a))).collect(),
        }
    }
    /// Lo que viene en un formulario. Sin «Ve importes de», los lleva «Actúa sobre».
    pub fn sent(f: &Fields, m: M) -> Self {
        let key = m.key();
        let reach = |field: &str| match f.get(&format!("{field}.{key}")) {
            text if m.info().scoped => Reach::parse(text),
            _ => Reach::Role,
        };
        let money = if chooses_money(f, m) { "oi" } else { "ow" };
        let tweak = |a: A| Tweak::parse(f.get(&format!("o.{key}.{}", a.key())));
        Shown {
            reach: [reach("ov"), reach("ow"), reach(money)],
            tweaks: m.info().acts.iter().map(|(a, _)| (*a, tweak(*a))).collect(),
        }
    }
    pub fn tweak(&self, a: A) -> Tweak {
        let found = self.tweaks.iter().find(|(x, _)| *x == a);
        found.map_or(Tweak::Unknown, |(_, t)| *t)
    }
    /// Lo que dice el selector del que depende una acción.
    fn over(&self, a: A) -> Reach {
        self.reach[selector(a)]
    }
}
fn chooses_money(f: &Fields, m: M) -> bool {
    f.has(&format!("oi.{}", m.key()))
}
/// Lee los ajustes personales de un formulario y los devuelve como campos para `org::apply`, con lo
/// que hay que añadir al aviso: los alcances elegidos que no se guardan, o se rebajan.
/// `was` son los que había al abrirlo: lo que sigue como se enseñó se queda como estaba, y un
/// selector solo se aplica si se cambia o a las acciones que se cambian.
pub fn read_custom(f: &Fields, role: &Cells, was: &org::Custom) -> (Vec<(String, String)>, String) {
    let (mut out, mut lost, mut idle) = (vec![], String::new(), vec![]);
    for m in MODULES {
        let info = m.info();
        let key = m.key();
        let own = |a: A| was.get(key)?.get(a.key()).copied();
        let (had, sent) = (Shown::stored(was, role, *m), Shown::sent(f, *m));
        // Lo que se añade sin decir su alcance toma el más corto de los que quedan en el módulo:
        // con «Como el rol», de los que da el rol.
        let kept = |a: A| own(a).filter(|_| sent.reach[1] == Reach::Each);
        let least = acting(*m).map(|a| kept(a).unwrap_or(role.get(*m, a)));
        let least = least.filter(|n| *n > NONE).min().unwrap_or(OWN);
        // Alcance con el que quedará «Ver», la primera acción: sirve de tope a las demás.
        let mut ver = NONE;
        // El mayor con el que queda lo que lleva cada selector.
        let mut left = [NONE; 3];
        for (a, _) in info.acts {
            let from_role = role.get(*m, *a);
            let (state, reach) = (sent.tweak(*a), sent.over(*a));
            let same = state == had.tweak(*a) && (reach == had.over(*a) || reach == Reach::Each);
            let money = *a == A::Importes && chooses_money(f, *m);
            // «Ve importes de» no llega más lejos que «Ve».
            let top = if money && ver > NONE { ver } else { ALL };
            let level = reach.level().map(|n| n.min(top));
            let wanted = match state {
                _ if same => own(*a),
                Tweak::Deny => Some(NONE),
                Tweak::Unknown => level.filter(|_| from_role > NONE),
                Tweak::Allow if from_role > NONE => level,
                Tweak::Allow if !info.scoped => Some(ALL),
                Tweak::Allow if *a == A::Ver || money => level.or(Some(OWN)),
                Tweak::Allow => level.or(Some(least.min(ver.max(OWN)))),
            };
            // Dar lo mismo que ya da el rol no es un ajuste.
            let wanted = wanted.filter(|n| same || *n == NONE || *n != from_role);
            let scope = wanted.unwrap_or(from_role);
            if *a == A::Ver {
                ver = scope
            }
            left[selector(*a)] = scope.max(left[selector(*a)]);
            if wanted.is_some() {
                out.push((format!("p.{key}.{}", a.key()), scope.to_string()))
            }
        }
        for (i, name) in SELECTORS.iter().enumerate() {
            let Some(asked) = sent.reach[i].level() else {
                continue;
            };
            if sent.reach[i] == had.reach[i] || (i == 2 && !chooses_money(f, *m)) {
                continue;
            }
            // Lo de «Actúa sobre» se guarda como se elige: si no llega, ya lo dice `org::apply`.
            if left[i] == NONE {
                idle.push(format!("{} · {name}", info.label))
            } else if i == 2 && left[i] < asked {
                lost += &format!(
                    " Solo llega a «{}», como «{1} · Ver»: {1} · Importes.",
                    perms::scope_label(left[i]).to_lowercase(),
                    info.label
                )
            }
        }
    }
    if !idle.is_empty() {
        lost += &format!(
            " Sin efecto, porque falta la acción a la que se aplica: {}.",
            idle.join(", ")
        )
    }
    for field in perms::FIELDS {
        out.push((
            format!("c.{}", field.key()),
            f.get(&format!("c.{}", field.key())).to_owned(),
        ))
    }
    (out, lost)
}
/// Resumen en lenguaje llano de lo que permite una matriz.
pub fn summary(cells: &Cells, hidden: u8) -> Vec<String> {
    let mut lines = vec![];
    for group in GROUPS {
        let mut parts = vec![];
        for m in modules(group) {
            let ver = cells.get(*m, A::Ver);
            if ver == NONE {
                continue;
            }
            let extra = m
                .info()
                .acts
                .iter()
                .filter(|(a, _)| *a != A::Ver && cells.get(*m, *a) > NONE)
                .count();
            let mut text = m.label().to_owned();
            if m.info().scoped && ver < ALL {
                text += &format!(" ({})", perms::scope_label(ver).to_lowercase())
            }
            if extra == 0 {
                text += " · solo lectura"
            }
            parts.push(text)
        }
        if !parts.is_empty() {
            lines.push(format!("{group}: {}.", parts.join(", ")))
        }
    }
    if lines.is_empty() {
        lines.push("Sin acceso a ningún módulo.".into())
    }
    // Si los importes llegan a menos fichas que «Ver», se dice hasta dónde.
    let money: Vec<String> = MODULES
        .iter()
        .filter(|m| cells.get(**m, A::Importes) > NONE)
        .map(|m| match cells.get(*m, A::Importes) {
            level if level < cells.get(*m, A::Ver) => format!(
                "{} ({})",
                m.label(),
                perms::scope_label(level).to_lowercase()
            ),
            _ => m.label().to_owned(),
        })
        .collect();
    lines.push(if money.is_empty() {
        "No ve importes económicos.".into()
    } else {
        format!("Ve importes en: {}.", money.join(", "))
    });
    let secret: Vec<String> = perms::FIELDS
        .iter()
        .filter(|f| hidden & f.bit() != 0)
        .map(|f| f.label().to_lowercase())
        .collect();
    if !secret.is_empty() {
        lines.push(format!("Tiene ocultos: {}.", secret.join(", ")))
    }
    lines
}
/// Matriz en texto Markdown, para la documentación.
#[cfg(test)]
pub fn markdown() -> String {
    let org = org::fresh();
    let mut s = String::new();
    for r in &org.roles {
        let cells = org.role_cells(&r.id);
        s += &format!(
            "\n### {}\n\n{}\n\n| Módulo | Alcance | Acciones |\n|---|---|---|\n",
            r.name, r.description
        );
        for m in MODULES {
            let ver = cells.get(*m, A::Ver);
            if ver == NONE {
                continue;
            }
            let acts: Vec<&str> = m
                .info()
                .acts
                .iter()
                .filter(|(a, _)| cells.get(*m, *a) > NONE)
                .map(|(a, _)| a.short())
                .collect();
            s += &format!(
                "| {} | {} | {} |\n",
                m.label(),
                if m.info().scoped {
                    perms::scope_label(ver)
                } else {
                    "Toda la empresa"
                },
                acts.join(", ")
            );
        }
        let hidden = org.role_hidden(&r.id);
        let secret: Vec<&str> = perms::FIELDS
            .iter()
            .filter(|f| hidden & f.bit() != 0)
            .map(|f| f.label())
            .collect();
        if !secret.is_empty() {
            s += &format!("\nCampos ocultos: {}.\n", secret.join(", "))
        }
    }
    s
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn el_resumen_dice_hasta_donde_llegan_los_importes() {
        let mut c = Cells::default();
        for (m, ver, importes) in [
            (M::Presupuestos, ALL, OWN),
            (M::Oportunidades, OWN, OWN),
            (M::Cobros, ALL, ALL),
            (M::Facturacion, ALL, NONE),
        ] {
            c.set(m, A::Ver, ver);
            c.set(m, A::Importes, importes);
        }
        let dice = summary(&c, 0);
        let esperado = "Ve importes en: Oportunidades, Presupuestos (solo los suyos), Cobros.";
        assert!(dice.iter().any(|l| l == esperado), "{dice:?}");
    }
    /// La matriz de docs/perfiles.md se genera de las plantillas: si cambia un rol
    /// predefinido, esta prueba obliga a actualizar el documento.
    ///     MATRIZ_MD=/ruta/salida.md cargo test matriz   → escribe la matriz vigente
    #[test]
    fn la_documentacion_recoge_la_matriz_vigente() {
        let now = super::markdown();
        assert!(now.contains("### Propietario") && now.contains("### Solo lectura"));
        if let Ok(path) = std::env::var("MATRIZ_MD") {
            std::fs::write(path, &now).unwrap();
            return;
        }
        let doc = include_str!("../../docs/perfiles.md");
        assert!(
            doc.contains(now.trim()),
            "docs/perfiles.md no recoge la matriz vigente de roles"
        );
    }
}
