//! Equipos, departamentos y jerarquía. Lo que ve cada persona puede depender de ellos: por
//! eso nadie cambia los suyos si con eso ampliaría su alcance.
use super::rules::*;
use super::*;

/// Deja a una persona en ese departamento y esos equipos. Devuelve si ha cambiado algo.
pub(super) fn membership(
    org: &mut Org,
    cx: &Ctx,
    user: u64,
    dept: u64,
    teams: &[u64],
) -> Out<bool> {
    let before: Vec<u64> = org
        .groups
        .iter()
        .filter(|g| g.members.contains(&user))
        .map(|g| g.id)
        .collect();
    let mut after: Vec<u64> = teams.to_vec();
    if dept != 0 {
        after.push(dept)
    }
    after.sort_unstable();
    after.dedup();
    if before == after {
        return Ok(false);
    }
    need(cx, M::Equipos, A::Asignar)?;
    if user == cx.g.id && !gains_nothing(cx.g) {
        return deny("No puedes cambiar tus propios equipos: ampliaría lo que ves.");
    }
    if dept != 0 && org.group(dept).is_none_or(|g| g.kind != Kind::Dept) {
        return bad("Departamento no válido.");
    }
    if teams
        .iter()
        .any(|t| org.group(*t).is_none_or(|g| g.kind != Kind::Team))
    {
        return bad("Equipo no válido.");
    }
    for g in &mut org.groups {
        let wanted = after.contains(&g.id);
        let has = g.members.contains(&user);
        if wanted && !has {
            g.members.push(user)
        } else if !wanted && has {
            g.members.retain(|m| *m != user)
        }
    }
    Ok(true)
}
/// Cambia de quién depende una persona. Devuelve si ha cambiado.
pub(super) fn set_manager(org: &mut Org, cx: &Ctx, user: u64, manager: u64) -> Out<bool> {
    if org.user(user).is_none_or(|u| u.manager == manager) {
        return Ok(false);
    }
    need(cx, M::Equipos, A::Asignar)?;
    if manager != 0 {
        if org
            .user(manager)
            .is_none_or(|m| m.status == Status::Archived)
        {
            return bad("Responsable no válido.");
        }
        if manager == user || org.reports(user).contains(&manager) {
            return bad(
                "Ese responsable depende de esta persona: la jerarquía no puede formar un ciclo.",
            );
        }
        if manager == cx.g.id && !gains_nothing(cx.g) {
            return deny("No puedes nombrarte responsable de otra persona: ampliaría lo que ves.");
        }
    }
    if let Some(u) = org.users.iter_mut().find(|u| u.id == user) {
        u.manager = manager
    }
    Ok(true)
}
/// El grupo tal como lo deja el formulario, comprobado contra el resto del directorio.
fn from_form(org: &Org, cx: &Ctx, f: &Fields, id: u64, old: Option<&Group>) -> Out<Group> {
    let name = clean(f.get("nombre"), 60);
    let kind = match old {
        Some(g) => g.kind,
        None if f.get("tipo") == Kind::Dept.key() => Kind::Dept,
        None => Kind::Team,
    };
    if org
        .groups
        .iter()
        .any(|g| g.id != id && g.kind == kind && g.name.eq_ignore_ascii_case(&name))
    {
        return bad("Ya existe uno con ese nombre.");
    }
    let lead = f.id("responsable");
    if lead != 0 && org.user(lead).is_none_or(|u| u.status == Status::Archived) {
        return bad("Responsable no válido.");
    }
    let parent = f.id("padre");
    if parent != 0 {
        if org.group(parent).is_none_or(|p| p.kind != kind) {
            return bad("El grupo superior tiene que ser del mismo tipo.");
        }
        if parent == id || org.subgroups(id).contains(&parent) {
            return bad("Un grupo no puede depender de sí mismo ni de uno que depende de él.");
        }
    }
    // Quien no ve el objetivo no lo cambia. Tampoco se le dice si ha acertado con el que había.
    let sees = sees_goals(cx.g);
    let goal = match f.get("objetivo") {
        "" if !sees || !f.has("objetivo") => old.map_or(0, |g| g.goal),
        _ if !sees => return deny("El objetivo solo lo cambia quien puede ver los importes."),
        "" => 0,
        text => cents(text).map_err(Fail::Invalid)?,
    };
    // Un formulario sin la lista de personas no la vacía: conserva la que había.
    let members = match old {
        Some(g) if !f.has("miembros") => g.members.clone(),
        _ => f
            .ids("miembro")
            .into_iter()
            .filter(|m| org.user(*m).is_some_and(|u| u.status != Status::Archived))
            .collect(),
    };
    let color = f.get("color");
    Ok(Group {
        id,
        kind,
        name,
        description: clean(f.get("descripcion"), 300),
        lead,
        members,
        color: if COLORS.contains(&color) {
            color.into()
        } else {
            "azul".into()
        },
        parent,
        goal,
    })
}
/// Cambiar quién forma un grupo o quién lo dirige exige su propio permiso.
fn may_compose(cx: &Ctx, was: &[u64], was_lead: u64, new: &Group) -> Out<()> {
    let sorted = |ids: &[u64]| {
        let mut ids = ids.to_vec();
        ids.sort_unstable();
        ids
    };
    if sorted(was) == sorted(&new.members) && new.lead == was_lead {
        return Ok(());
    }
    need(cx, M::Equipos, A::Asignar)?;
    let me = cx.g.id;
    let joins = new.members.contains(&me) && !was.contains(&me);
    let leads = new.lead == me && was_lead != me;
    if (joins || leads) && !gains_nothing(cx.g) {
        return deny(
            "No puedes añadirte a un equipo ni nombrarte responsable: ampliaría lo que ves.",
        );
    }
    Ok(())
}
pub(super) fn save(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change, create: bool) -> Out<()> {
    need(cx, M::Equipos, if create { A::Crear } else { A::Editar })?;
    if clean(f.get("nombre"), 60).is_empty() {
        return bad("Escribe el nombre.");
    }
    let id = if create { org.fresh_id() } else { f.id("id") };
    let old = org.group(id).cloned();
    if !create && old.is_none() {
        return bad("Equipo no encontrado.");
    }
    let new = from_form(org, cx, f, id, old.as_ref())?;
    let (was, was_lead) = old.map(|g| (g.members, g.lead)).unwrap_or_default();
    may_compose(cx, &was, was_lead, &new)?;
    if new.kind == Kind::Dept {
        // Una persona pertenece a un único departamento.
        for g in org
            .groups
            .iter_mut()
            .filter(|g| g.kind == Kind::Dept && g.id != id)
        {
            g.members.retain(|m| !new.members.contains(m))
        }
    }
    let kind = if new.kind == Kind::Dept {
        "Departamento"
    } else {
        "Equipo"
    };
    out.note(
        if create {
            Action::GroupCreate
        } else {
            Action::GroupEdit
        },
        new.name.clone(),
        people(was.len()),
        format!("{kind} · {}", people(new.members.len())),
    );
    match org.groups.iter_mut().find(|g| g.id == id) {
        Some(slot) => *slot = new,
        None => org.groups.push(new),
    }
    out.outcome.group = id;
    out.outcome.message = "Guardado.".into();
    Ok(())
}
fn people(n: usize) -> String {
    crate::import::wizard::plural(n, "miembro", "miembros")
}
pub(super) fn delete(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Equipos, A::Eliminar)?;
    let id = f.id("id");
    let Some(g) = org.group(id).cloned() else {
        return bad("Equipo no encontrado.");
    };
    if org.groups.iter().any(|x| x.parent == id) {
        return bad("Tiene grupos que dependen de él. Muévelos antes.");
    }
    org.groups.retain(|x| x.id != id);
    out.note(
        Action::GroupDelete,
        g.name,
        people(g.members.len()),
        "Eliminado",
    );
    out.outcome.message = "Eliminado. Las personas y sus registros no cambian.".into();
    Ok(())
}
