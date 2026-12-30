//! Quién puede hacer qué a quién. Son las reglas que impiden la escalada de privilegios:
//! nadie concede lo que no tiene, ni gestiona su cuenta o la de alguien con más permisos.
use super::*;

pub(super) fn need(cx: &Ctx, m: M, a: A) -> Out<()> {
    if cx.g.preview.is_some() {
        return deny("La vista previa es de solo lectura.");
    }
    if cx.g.can(m, a) {
        Ok(())
    } else {
        deny(format!(
            "No tienes el permiso «{} · {}».",
            m.label(),
            a.label()
        ))
    }
}
/// Para lo que cada persona puede hacer con su propia cuenta sin ningún permiso.
pub(super) fn not_preview(cx: &Ctx) -> Out<()> {
    if cx.g.preview.is_some() {
        return deny("La vista previa es de solo lectura.");
    }
    Ok(())
}
/// Lo que las dependencias quitan o rebajan de una matriz, con el motivo, para el aviso que sale al
/// guardarla y al volver a abrirla. Vacío si queda como se pidió.
pub(in crate::org) fn trimmed(asked: &Cells) -> String {
    let mut groups: BTreeMap<((M, A), u8), Vec<(M, A)>> = BTreeMap::new();
    for (m, a, left, why) in asked.trimmed() {
        groups.entry((why, left)).or_default().push((m, a));
    }
    groups
        .iter()
        .map(|(((m, a), left), cells)| {
            let (what, why) = (list(cells), format!("«{} · {}»", m.label(), a.short()));
            if *left == NONE {
                format!(" Sin efecto, porque falta {why}: {what}.")
            } else {
                let left = perms::scope_label(*left).to_lowercase();
                format!(" Solo llega a «{left}», como {why}: {what}.")
            }
        })
        .collect()
}
fn list(items: &[(M, A)]) -> String {
    let mut names: Vec<String> = items
        .iter()
        .take(4)
        .map(|(m, a)| format!("{} · {}", m.label(), a.short()))
        .collect();
    if items.len() > 4 {
        names.push(format!("y {} más", items.len() - 4))
    }
    names.join(", ")
}
/// Nadie concede más de lo que tiene.
pub(super) fn may_grant(cx: &Ctx, cells: &Cells, hidden: u8) -> Out<()> {
    if cx.g.owner {
        return Ok(());
    }
    let missing = cx.g.cells.missing(cells);
    if !missing.is_empty() {
        return deny(format!(
            "No puedes conceder permisos que tú no tienes: {}.",
            list(&missing)
        ));
    }
    if cx.g.hidden & !hidden != 0 {
        return deny("No puedes mostrar a otra persona campos que tú tienes ocultos.");
    }
    Ok(())
}
/// Los datos de un propietario solo los cambia otro propietario.
pub(super) fn guard_owner(cx: &Ctx, target: &User) -> Out<()> {
    if target.role == OWNER && !cx.g.owner {
        return deny("Solo un propietario puede cambiar la cuenta de otro propietario.");
    }
    Ok(())
}
/// Nadie gestiona su propia cuenta, la de un propietario ni la de alguien con más permisos.
pub(super) fn may_touch(cx: &Ctx, org: &Org, target: &User) -> Out<()> {
    if target.id == cx.g.id {
        return deny("No puedes hacer este cambio sobre tu propia cuenta.");
    }
    guard_owner(cx, target)?;
    if !cx.g.owner && !cx.g.cells.covers(&org.effective(target).0) {
        return deny("No puedes gestionar a una persona con más permisos que tú.");
    }
    Ok(())
}
pub(super) fn guard_root(org: &Org, target: &User) -> Out<()> {
    if target.login == org.root {
        return deny("Es el propietario de la instalación: su rol y su estado están protegidos.");
    }
    Ok(())
}
pub(super) fn keep_an_owner(org: &Org) -> Out<()> {
    if org.owners() == 0 {
        return deny("Tiene que quedar al menos un propietario activo.");
    }
    Ok(())
}
/// ¿Es indiferente en qué equipo esté? Lo es si todo lo que ve no depende de los equipos.
pub(super) fn gains_nothing(g: &Grant) -> bool {
    g.owner
        || perms::MODULES.iter().all(|m| {
            !m.info().scoped
                || perms::ACTIONS
                    .iter()
                    .all(|a| matches!(g.cells.get(*m, *a), NONE | perms::ALL))
        })
}
/// Nadie amplía lo que ve cambiando equipos, departamentos o jerarquía, tampoco dando un rodeo: metiendo a
/// alguien en el suyo o colgando otro debajo. A quien se acaba de dar de alta sí puede ponerlo con él.
pub(super) fn same_reach(before: &Org, after: &Org, cx: &Ctx) -> Out<()> {
    let own = |org: &Org| org.user(cx.g.id).map(|u| org.grant(u));
    let (Some(was), Some(now)) = (own(before), own(after)) else {
        return Ok(());
    };
    let uses = |scope: u8| {
        perms::MODULES.iter().any(|m| {
            m.info().scoped
                && perms::ACTIONS
                    .iter()
                    .any(|a| now.cells.get(*m, *a) == scope)
        })
    };
    let more = |was: &BTreeSet<String>, now: &BTreeSet<String>| {
        (now.difference(was)).any(|l| before.users.iter().any(|u| u.login == *l))
    };
    let team = uses(perms::TEAM) && more(&was.team, &now.team);
    // Con el alcance del departamento se ve también a los equipos.
    let both = |g: &Grant| g.team.union(&g.dept).cloned().collect();
    let dept = uses(perms::DEPT) && more(&both(&was), &both(&now));
    if !cx.g.owner && (team || dept) {
        return deny("No puedes hacer este cambio: ampliaría lo que ves.");
    }
    Ok(())
}
