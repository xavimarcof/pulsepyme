//! Perfiles de permisos. Propietario y Administrador no se modifican ni se archivan.
use super::rules::*;
use super::*;

fn protected(id: &str) -> bool {
    id == OWNER || id == ADMIN
}
pub(super) fn taken(org: &Org, name: &str, except: &str) -> bool {
    org.roles
        .iter()
        .any(|r| r.id != except && r.name.eq_ignore_ascii_case(name))
}
/// Rol nuevo a partir de otro, que puede ser una plantilla.
pub(super) fn create(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change, base: &str) -> Out<()> {
    need(cx, M::Roles, A::Crear)?;
    let Some(src) = org.role(base).cloned() else {
        return bad("Elige una plantilla de partida.");
    };
    let mut name = clean(f.get("nombre"), 60);
    if name.is_empty() {
        name = format!("Copia de {}", src.name)
    }
    if taken(org, &name, "") {
        return bad("Ya hay un rol con ese nombre.");
    }
    // Una copia de propietario o administrador parte de lo que puede delegar quien la crea.
    let cells = org.role_cells(&src.id).meet(&cx.g.cells);
    let hidden = org.role_hidden(&src.id) | cx.g.hidden;
    let id = format!("r{}", org.fresh_id());
    org.roles.push(Role {
        id: id.clone(),
        name: name.clone(),
        description: clean(f.get("descripcion"), 300),
        base: src.base,
        system: false,
        archived: false,
        cells: cells.normalized().to_map(),
        hidden: perms::FIELDS
            .iter()
            .filter(|x| hidden & x.bit() != 0)
            .map(|x| x.key().to_owned())
            .collect(),
        home: src.home,
    });
    out.note(
        Action::RoleCreate,
        name,
        "",
        format!("Copia de {}", src.name),
    );
    out.outcome.role = id;
    out.outcome.message = "Rol creado. Revisa su matriz de permisos.".into();
    Ok(())
}
/// El rol tal como lo deja el formulario, con los permisos marcados en él (`asked`).
fn from_form(org: &Org, f: &Fields, old: &Role, asked: &Cells) -> Out<Role> {
    let name = clean(f.get("nombre"), 60);
    if name.is_empty() {
        return bad("Escribe el nombre del rol.");
    }
    if taken(org, &name, &old.id) {
        return bad("Ya hay un rol con ese nombre.");
    }
    Ok(Role {
        name,
        description: clean(f.get("descripcion"), 300),
        cells: asked.normalized().to_map(),
        hidden: perms::FIELDS
            .iter()
            .filter(|x| f.mask(**x) == Mask::Hide)
            .map(|x| x.key().to_owned())
            .collect(),
        ..old.clone()
    })
}
/// El rol con los permisos con los que viene de serie.
fn from_factory(old: &Role) -> Out<Role> {
    let Some(t) = Template::find(&old.id).filter(|_| old.system) else {
        return bad("Solo los roles predefinidos tienen valores de fábrica.");
    };
    Ok(Role {
        archived: old.archived,
        ..seed(t)
    })
}
/// Guardar la matriz de un rol o devolverla a sus valores de fábrica.
pub(super) fn save(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Roles, A::Editar)?;
    let Some(old) = org.role(f.get("id")).cloned() else {
        return bad("Rol no encontrado.");
    };
    if protected(&old.id) {
        return deny(
            "Los roles Propietario y Administrador están protegidos y no se pueden modificar.",
        );
    }
    if old.id == cx.g.role && !cx.g.owner {
        return deny("No puedes cambiar los permisos de tu propio rol.");
    }
    let was = org.role_cells(&old.id);
    let was_hidden = org.role_hidden(&old.id);
    if !cx.g.owner && !cx.g.cells.covers(&was) {
        return deny("No puedes modificar un rol con más permisos que tú.");
    }
    let asked = Cells::from_map(&f.cells(false));
    let new = if f.op() == Op::RoleFactory {
        from_factory(&old)?
    } else {
        from_form(org, f, &old, &asked)?
    };
    let name = new.name.clone();
    if let Some(slot) = org.roles.iter_mut().find(|r| r.id == old.id) {
        *slot = new
    }
    let cells = org.role_cells(&old.id);
    let hidden = org.role_hidden(&old.id);
    may_grant(cx, &cells, hidden)?;
    let (before, after) = Cells::diff(&was, &cells);
    let fields = if hidden == was_hidden {
        ""
    } else {
        " Campos sensibles cambiados."
    };
    let affected = org.users.iter().filter(|u| u.role == old.id).count();
    let affected = crate::import::wizard::plural(affected, "persona", "personas");
    out.note(
        Action::RoleEdit,
        name,
        before,
        format!("{after}{fields} Afecta a {affected}."),
    );
    out.outcome.role = old.id;
    out.outcome.message = format!(
        "Rol guardado. El cambio ya tiene efecto para {affected}.{}",
        trimmed(&asked)
    );
    Ok(())
}
/// Archivar un rol que ya no usa nadie, o recuperarlo.
pub(super) fn shelve(
    org: &mut Org,
    cx: &Ctx,
    f: &Fields,
    out: &mut Change,
    archive: bool,
) -> Out<()> {
    let (need_to, action, state, message) = if archive {
        (
            A::Archivar,
            Action::RoleArchive,
            "Archivado",
            "Rol archivado.",
        )
    } else {
        (
            A::Restaurar,
            Action::RoleRestore,
            "Recuperado",
            "Rol recuperado.",
        )
    };
    need(cx, M::Roles, need_to)?;
    let id = f.get("id");
    if protected(id) {
        return deny("Los roles Propietario y Administrador están protegidos.");
    }
    let used = org
        .users
        .iter()
        .filter(|u| u.role == id && u.status != Status::Archived)
        .count();
    if let Some(p) = org.entry.partners.iter().find(|p| archive && p.role == id) {
        return bad(format!(
            "Es lo que puede usar «{}». Quita antes esa empresa en «Quién puede entrar»",
            p.name
        ));
    }
    let Some(r) = org.roles.iter_mut().find(|r| r.id == id) else {
        return bad("Rol no encontrado.");
    };
    if archive && used > 0 {
        return bad(format!(
            "Hay {} con este rol. Asigna otro antes de archivarlo.",
            crate::import::wizard::plural(used, "persona", "personas")
        ));
    }
    r.archived = archive;
    out.note(action, r.name.clone(), "", state);
    out.outcome.role = id.to_owned();
    out.outcome.message = message.into();
    Ok(())
}
