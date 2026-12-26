//! La matriz de permisos en pantalla: la de un rol, los ajustes personales, los permisos
//! efectivos con su origen y todos los roles a la vez.
use super::*;
use matrix::{Reach, SELECTORS, Shown, Tweak, modules};
use perms::{ACTIONS, ALL, GROUPS, NONE, OWN, SCOPES};

/// Los selectores de alcance de un módulo; «Ve importes de», solo donde los hay. En una persona,
/// `role` es hasta dónde llega «Ve» si se deja «Como el rol»: el tope de los otros dos.
fn scope_selects(m: M, names: [&str; 3], now: [Reach; 3], role: Option<u8>, off: &str) -> String {
    let mut s = String::new();
    for ((name, label), now) in names
        .iter()
        .zip(SELECTORS)
        .zip(now)
        .take(if m.has(A::Importes) { 3 } else { 2 })
    {
        let top = role.filter(|_| label == SELECTORS[0]);
        s += &format!(
            "<label class=mxscope><span>{label}</span><select name='{name}.{}'{}{off}>",
            m.key(),
            top.map_or(String::new(), |n| format!(" data-top={}", n.max(OWN)))
        );
        if role.is_some() {
            s += &option("", "Como el rol", now == Reach::Role)
        }
        if now == Reach::Each {
            s += &option(NONE, "Según la acción", true)
        }
        for (v, l, _) in SCOPES.iter().filter(|(v, _, _)| *v > NONE) {
            s += &option(v, l, now == Reach::Level(*v))
        }
        s += "</select>";
        if now == Reach::Each {
            s += "<small class=mxa>Cada una, el suyo. Lo que añadas toma el más corto.</small>"
        }
        s += "</label>"
    }
    s
}
/// El alcance de una acción, junto a ella cuando el selector dice «Según la acción».
fn own_scope(now: [Reach; 3], a: A, scope: u8) -> String {
    if now[1] != Reach::Each || scope == NONE || matches!(a, A::Ver | A::Importes) {
        return String::new();
    }
    format!("<small class=mxa>{}</small>", perms::scope_label(scope))
}
/// Lo que las reglas de hoy dejan sin efecto, o rebajan, de lo que ya está guardado.
pub fn trimmed_note(lost: &str) -> String {
    if lost.is_empty() {
        return String::new();
    }
    format!(
        "<div class='note warn' role=status>{}<div><p>No todo lo guardado se aplica.{}</p></div></div>",
        ui::icon("triangle-alert"),
        esc(lost)
    )
}
fn field_boxes(hidden: u8) -> String {
    let mut s = String::from(
        "<fieldset class=mxfields><legend>Información sensible</legend><p class=muted>Aunque el perfil vea un registro, puedes ocultarle estos datos. Los importes se controlan en cada módulo, con «Importes» y «Ve importes de».</p>",
    );
    for f in perms::FIELDS {
        s += &format!(
            "<label><input type=checkbox name='c.{}' value={}{}> <span><b>Ocultar {}</b><small>{}</small></span></label>",
            f.key(),
            Mask::Hide,
            if hidden & f.bit() != 0 {
                " checked"
            } else {
                ""
            },
            f.label().to_lowercase(),
            f.hint()
        )
    }
    s + "</fieldset>"
}
/// Hasta dónde llega un módulo sin alcance propio: el de aquel del que depende, si lo tiene.
fn span(m: M) -> String {
    match m.info().needs.iter().find(|n| n.info().scoped) {
        Some(n) => format!("<small>Como en {}</small>", n.label()),
        None => "<small>Toda la empresa</small>".into(),
    }
}
/// Matriz editable de un rol.
pub fn editor(cells: &Cells, hidden: u8) -> String {
    let mut s = String::from(
        "<p class=muted>Marca lo que el perfil puede hacer en cada módulo. Sin «Ver» no se aplica ninguna otra acción: al guardar se añade donde haga falta. En los módulos con alcance eliges además sobre qué registros. «Ve importes de» se elige aparte: nunca llega más lejos que «Ve» ni se amplía con él.</p>",
    );
    for (gi, group) in GROUPS.iter().enumerate() {
        let list: Vec<&M> = modules(group).collect();
        let total: usize = list.iter().map(|m| m.info().acts.len()).sum();
        let on: usize = list
            .iter()
            .map(|m| {
                m.info()
                    .acts
                    .iter()
                    .filter(|(a, _)| cells.get(**m, *a) > NONE)
                    .count()
            })
            .sum();
        s += &format!(
            "<details class=mxg{}><summary>{group}<small>{on} de {total} permisos</small></summary>",
            if on > 0 { " open" } else { "" }
        );
        s += &format!(
            "<div class=mxbar><button class=sm name=grupo value='{gi}:1' data-group=1>Activar todo el grupo</button><button class=sm name=grupo value='{gi}:0' data-group=0>Quitar todo el grupo</button></div>"
        );
        s += "<div class=tblwrap><table class=mx><thead><tr><th>Módulo<th>Alcance<th>Qué puede hacer</thead><tbody>";
        for m in &list {
            let info = m.info();
            s += &format!(
                "<tr><th scope=row><b>{}</b><small>{}</small><td class=mxs>",
                info.label, info.hint
            );
            let now = matrix::reaches(cells, **m);
            s += &if info.scoped {
                scope_selects(**m, ["v", "w", "i"], now, None, "")
            } else {
                span(**m)
            };
            s += "<td data-l='Acciones'><div class=mxc>";
            for a in ACTIONS {
                if !m.has(*a) {
                    continue;
                }
                s += &format!(
                    "<label title='{}'><input type=checkbox name='a.{}.{}'{}{}><span>{}{}</span></label>",
                    esc(m.explain(*a)),
                    m.key(),
                    a.key(),
                    if cells.get(**m, *a) > NONE {
                        " checked"
                    } else {
                        ""
                    },
                    if *a == A::Ver { " data-ver" } else { "" },
                    a.short(),
                    own_scope(now, *a, cells.get(**m, *a))
                )
            }
            s += "</div>";
        }
        s += "</tbody></table></div><details class=mxhelp><summary>Qué permite cada casilla</summary><dl class=kv>";
        for m in &list {
            for (a, text) in m.info().acts {
                s += &format!("<dt>{} · {}<dd>{text}", m.label(), a.short())
            }
        }
        s += "</dl></details></details>";
    }
    s + &field_boxes(hidden)
}
/// Editor de ajustes personales: cada acción hereda del rol, se permite o se deniega. En el alta
/// aún no hay nada guardado, y `sent` trae lo que se eligió al pasar antes por aquí.
pub fn custom_editor(org: &Org, u: &User, sent: Option<&Fields>) -> String {
    let role = org.role_cells(&u.role);
    let role_hidden = org.role_hidden(&u.role);
    let mut s = String::from(
        "<p class=muted>Por defecto cada permiso es el del rol. Aquí puedes dar o quitar permisos solo a esta persona. Una denegación siempre gana al rol. Lo que permitas sin elegir hasta dónde llega toma el alcance más corto que el rol dé en ese módulo o, si no da ninguno, «Solo los suyos». «Ve importes de» se elige aparte: nunca llega más lejos que «Ve» ni se amplía con él.</p>",
    );
    s += &trimmed_note(&org.user_trimmed(u));
    for group in GROUPS {
        let list: Vec<&M> = modules(group).collect();
        let changed = list
            .iter()
            .filter(|m| u.custom.get(m.key()).is_some_and(|r| !r.is_empty()))
            .count();
        s += &format!(
            "<details class=mxg{}><summary>{group}<small>{}</small></summary><div class=tblwrap><table class='mx mxo'><thead><tr><th>Módulo<th>Alcance<th>Acciones</thead><tbody>",
            if changed > 0 { " open" } else { "" },
            if changed > 0 {
                import::wizard::plural(changed, "módulo ajustado", "módulos ajustados")
            } else {
                "Como el rol".to_owned()
            }
        );
        for m in &list {
            let info = m.info();
            let shown = match sent {
                Some(f) => Shown::sent(f, **m),
                None => Shown::stored(&u.custom, &role, **m),
            };
            let own = |a: A| u.custom.get(m.key())?.get(a.key()).copied();
            s += &format!(
                "<tr><th scope=row><b>{}</b><small>{}</small><td class=mxs>",
                info.label, info.hint
            );
            s += &if info.scoped {
                let ver = role.get(**m, A::Ver);
                scope_selects(**m, ["ov", "ow", "oi"], shown.reach, Some(ver), "")
            } else {
                span(**m)
            };
            s += "<td data-l='Acciones'><div class=mxl>";
            for (a, text) in info.acts {
                let from_role = role.get(**m, *a);
                let state = shown.tweak(*a);
                s += &format!(
                    "<label title='{}'><span>{}</span><select name='o.{}.{}'>{}{}{}</select>{}</label>",
                    esc(text),
                    a.short(),
                    m.key(),
                    a.key(),
                    option(
                        "",
                        if from_role > NONE {
                            "Rol: sí"
                        } else {
                            "Rol: no"
                        },
                        state == Tweak::Unknown
                    ),
                    option(Tweak::Allow, "Permitir", state == Tweak::Allow),
                    option(Tweak::Deny, "Denegar", state == Tweak::Deny),
                    own_scope(shown.reach, *a, own(*a).unwrap_or(from_role))
                )
            }
            s += "</div>";
        }
        s += "</tbody></table></div></details>";
    }
    s += "<fieldset class=mxfields><legend>Información sensible</legend>";
    for f in perms::FIELDS {
        let own = u.fields.get(f.key()).copied();
        s += &format!(
            "<label class=mxscope><span>{}</span><select name='c.{}'>{}{}{}</select><small>{}</small></label>",
            f.label(),
            f.key(),
            option(
                "",
                if role_hidden & f.bit() != 0 {
                    "Como el rol: oculto"
                } else {
                    "Como el rol: visible"
                },
                own.is_none()
            ),
            option(Mask::Show, "Mostrar", own == Some(false)),
            option(Mask::Hide, "Ocultar", own == Some(true)),
            f.hint()
        )
    }
    s + "</fieldset>"
}
/// Permisos efectivos de una persona, con el origen de cada uno.
pub fn effective(org: &Org, u: &User) -> String {
    let (cells, hidden) = org.effective(u);
    let mut s = String::new();
    for group in GROUPS {
        let list: Vec<&M> = modules(group).collect();
        let mut rows = String::new();
        let mut without = vec![];
        for m in &list {
            if cells.get(**m, A::Ver) == NONE {
                without.push(m.label());
                continue;
            }
            let mut badges = String::new();
            let mut origin = String::new();
            for (a, text) in m.info().acts {
                let (scope, why) = org.explain(u, **m, *a);
                if scope > NONE {
                    badges += &ui::badge(
                        "ok",
                        &if m.info().scoped {
                            format!("{} · {}", a.short(), perms::scope_label(scope))
                        } else {
                            a.short().to_owned()
                        },
                    );
                }
                origin += &format!(
                    "<dt>{} {}<dd>{}<small>{text}</small>",
                    if scope > NONE { "✓" } else { "✗" },
                    a.label(),
                    esc(&why)
                );
            }
            rows += &format!(
                "<details class=eff><summary><span><b>{}</b><small>{}</small></span><span class=badges>{badges}</span></summary><dl class=kv>{origin}</dl></details>",
                m.label(),
                m.info().hint
            );
        }
        s += &format!("<article><h2>{group}</h2>{rows}");
        if !without.is_empty() {
            s += &format!(
                "<p class=muted>Sin acceso: {}. Estos módulos no aparecen en su menú.</p>",
                without.join(", ")
            )
        }
        s += "</article>";
    }
    s += "<article><h2>Información sensible</h2><dl class=kv>";
    for f in perms::FIELDS {
        s += &format!(
            "<dt>{}<dd>{}<small>{}</small>",
            f.label(),
            if hidden & f.bit() != 0 {
                ui::badge("danger", "Oculto")
            } else {
                ui::badge("ok", "Visible")
            },
            f.hint()
        )
    }
    s + "</dl></article>"
}
/// Hasta dónde llega un perfil en un módulo y qué puede hacer en él.
fn cell(cells: &Cells, m: M) -> String {
    let ver = cells.get(m, A::Ver);
    if ver == NONE {
        return "<td class=na>—".into();
    }
    let acts: Vec<&str> = (m.info().acts.iter())
        .filter(|(a, _)| cells.get(m, *a) > NONE)
        .map(|(a, _)| a.short())
        .collect();
    format!(
        "<td>{}<small>{}</small>",
        if m.info().scoped {
            ui::badge(
                if ver == ALL { "ok" } else { "info" },
                perms::scope_label(ver),
            )
        } else {
            ui::badge("ok", "Sí")
        },
        acts.join(" · ")
    )
}
/// Los permisos de un rol para quien no los cambia: lo que permite, sin casillas.
pub fn plain(cells: &Cells, hidden: u8) -> String {
    let mut s = String::from(
        "<p class=muted>Lo que puede hacer en cada módulo. En los que no aparecen no entra.</p><div class=tblwrap><table class=mx><tbody>",
    );
    for group in GROUPS {
        let rows: String = modules(group)
            .filter(|m| cells.get(**m, A::Ver) > NONE)
            .map(|m| {
                let info = m.info();
                format!(
                    "<tr><th scope=row><b>{}</b><small>{}</small>{}",
                    info.label,
                    info.hint,
                    cell(cells, *m)
                )
            })
            .collect();
        if !rows.is_empty() {
            s += &format!("<tr class=mxgroup><th colspan=2>{group}{rows}")
        }
    }
    s += "</tbody></table></div>";
    let unseen: Vec<&str> = (perms::FIELDS.iter())
        .filter(|f| hidden & f.bit() != 0)
        .map(|f| f.label())
        .collect();
    if !unseen.is_empty() {
        s += &format!(
            "<p>No ve estos datos: {}.</p>",
            unseen.join(", ").to_lowercase()
        )
    }
    s
}
/// Todos los roles frente a todos los módulos.
pub fn overview(org: &Org) -> String {
    let roles: Vec<&org::Role> = org.roles.iter().filter(|r| !r.archived).collect();
    let mut s = String::from(
        "<div class=tblwrap tabindex=0 role=region aria-label='Permisos de cada rol'><table class='mx mxall'><thead><tr><th>Módulo",
    );
    for r in &roles {
        s += &format!(
            "<th><a href='{BASE}/roles/{}'>{}</a>",
            esc(&r.id),
            esc(&r.name)
        )
    }
    s += "</thead><tbody>";
    for group in GROUPS {
        s += &format!("<tr class=mxgroup><th colspan={}>{group}", roles.len() + 1);
        for m in modules(group) {
            s += &format!("<tr><th scope=row><b>{}</b>", m.label());
            for r in &roles {
                let cells = org.role_cells(&r.id);
                s += &cell(&cells, *m)
            }
        }
    }
    s + "</tbody></table></div>"
}
