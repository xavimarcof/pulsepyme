//! Altas, datos, permisos personales y registros de las personas.
use super::access::invite;
use super::entry::admitted;
use super::groups::{membership, set_manager};
use super::rules::*;
use super::*;

pub(super) fn find(org: &Org, id: u64) -> Out<User> {
    match org.user(id) {
        Some(u) => Ok(u.clone()),
        None => bad("Usuario no encontrado."),
    }
}
fn store(org: &mut Org, user: User) {
    if let Some(slot) = org.users.iter_mut().find(|u| u.id == user.id) {
        *slot = user
    }
}
pub(super) fn set_status(org: &mut Org, id: u64, to: Status) {
    if let Some(u) = org.users.iter_mut().find(|u| u.id == id) {
        u.status = to;
        // Quien deja de poder entrar pierde la dirección de su calendario: si vuelve, crea otra.
        if to != Status::Active {
            u.calendar = None
        }
    }
}
fn summary(org: &Org, u: &User) -> String {
    let custom: usize = u.custom.values().map(BTreeMap::len).sum();
    let mut s = format!("Rol {}", org.role_name(&u.role));
    if custom > 0 {
        s += &format!(
            " con {}",
            crate::import::wizard::plural(custom, "ajuste personal", "ajustes personales")
        )
    }
    s
}
/// Campos sensibles que el formulario oculta o muestra a una persona, al margen de su rol.
fn sensitive(f: &Fields) -> BTreeMap<String, bool> {
    perms::FIELDS
        .iter()
        .filter_map(|x| match f.mask(*x) {
            Mask::Hide => Some((x.key().to_owned(), true)),
            Mask::Show => Some((x.key().to_owned(), false)),
            Mask::Unknown => None,
        })
        .collect()
}
/// Un propietario no lleva ajustes: si algún día cambia de rol, no deben reaparecer.
fn plain_owner(u: &mut User) {
    if u.role == OWNER {
        u.custom.clear();
        u.fields.clear();
    }
}
/// Ficha de una persona nueva, con sus datos ya comprobados. No la añade al directorio.
fn from_form(org: &mut Org, cx: &Ctx, f: &Fields) -> Out<User> {
    let login = f.get("login").to_owned();
    if !valid_login(&login) {
        return bad("Indica el correo con el que va a entrar, completo.");
    }
    if org
        .users
        .iter()
        .any(|u| u.login.eq_ignore_ascii_case(&login))
    {
        return bad("Ya existe una persona con esa identidad. Si está archivada, reactívala.");
    }
    let name = clean(f.get("nombre"), 80);
    if name.is_empty() {
        return bad("Escribe el nombre.");
    }
    admitted(org, &login)?;
    // A quien viene de una empresa de fuera, el rol se lo marca su empresa.
    let role = match org.place(&login) {
        Place::Partner(p) => p.role.clone(),
        _ => f.get("rol").to_owned(),
    };
    if org.role(&role).is_none_or(|r| r.archived) {
        return bad("Elige un rol.");
    }
    let custom = f.cells(true);
    if (role == OWNER || role == ADMIN || !custom.is_empty()) && !cx.elevated {
        return Err(Fail::Verify);
    }
    if role == OWNER && !cx.g.owner {
        return deny("Solo un propietario puede nombrar a otro propietario.");
    }
    if !valid_date(f.get("inicio")) {
        return bad("La fecha de inicio no es válida.");
    }
    let email = clean(f.get("correo"), 254);
    let mut user = User {
        id: org.fresh_id(),
        login: login.clone(),
        name,
        surname: clean(f.get("apellidos"), 120),
        email: if email.is_empty() { login } else { email },
        phone: clean(f.get("telefono"), 40),
        title: clean(f.get("cargo"), 80),
        role,
        custom,
        fields: sensitive(f),
        status: if f.get("modo") == "activar" && cx.private {
            Status::Active
        } else {
            Status::Pending
        },
        start: f.get("inicio").to_owned(),
        created: cx.now,
        created_by: cx.g.login.clone(),
        ..Default::default()
    };
    plain_owner(&mut user);
    Ok(user)
}
pub(super) fn create(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Usuarios, A::Crear)?;
    let user = from_form(org, cx, f)?;
    let (cells, hidden) = org.effective(&user);
    may_grant(cx, &cells, hidden)?;
    let (id, tag, what) = (user.id, user.tag(), summary(org, &user));
    let lost = trimmed(&org.asked(&user));
    let pending = user.status == Status::Pending;
    org.users.push(user);
    set_manager(org, cx, id, f.id("responsable"))?;
    membership(org, cx, id, f.id("departamento"), &f.ids("equipo"))?;
    let state = if pending {
        "pendiente de invitación"
    } else {
        "activo"
    };
    out.note(
        Action::UserCreate,
        tag.clone(),
        "",
        format!("{what} · {state}"),
    );
    if pending {
        invite(org, cx, id, InviteKind::Join, out)?;
        out.note(
            Action::InviteCreate,
            tag,
            "",
            "Enlace de un solo uso, válido 7 días",
        );
    }
    out.user(id, format!("Usuario creado.{lost}"))
}
/// Datos de una persona. Cada cual cambia los suyos, salvo el cargo y la fecha de inicio.
pub(super) fn edit(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    let old = find(org, f.id("id"))?;
    let own = old.id == cx.g.id;
    if own {
        not_preview(cx)?;
    } else {
        need(cx, M::Usuarios, A::Editar)?;
        guard_owner(cx, &old)?;
    }
    let name = clean(f.get("nombre"), 80);
    if name.is_empty() {
        return bad("Escribe el nombre.");
    }
    if !valid_date(f.get("inicio")) {
        return bad("La fecha de inicio no es válida.");
    }
    let mut u = old.clone();
    u.name = name;
    u.surname = clean(f.get("apellidos"), 120);
    u.email = clean(f.get("correo"), 254);
    u.phone = clean(f.get("telefono"), 40);
    if !own || cx.g.can(M::Usuarios, A::Editar) {
        u.title = clean(f.get("cargo"), 80);
        u.start = f.get("inicio").to_owned();
    }
    store(org, u.clone());
    let mut moved = false;
    if f.has("responsable") {
        moved |= set_manager(org, cx, u.id, f.id("responsable"))?;
    }
    if f.has("organizacion") {
        moved |= membership(org, cx, u.id, f.id("departamento"), &f.ids("equipo"))?;
    }
    if u != old || moved {
        let parts: Vec<&str> = [
            (u.full() != old.full(), "nombre"),
            (u.email != old.email || u.phone != old.phone, "contacto"),
            (u.title != old.title || u.start != old.start, "cargo"),
            (moved, "equipo y responsable"),
        ]
        .iter()
        .filter(|(changed, _)| *changed)
        .map(|(_, part)| *part)
        .collect();
        out.note(
            Action::UserEdit,
            u.tag(),
            "",
            format!("Cambios en: {}", parts.join(", ")),
        );
    }
    out.user(u.id, "Datos guardados.")
}
/// Cambiar el rol de una persona, ajustar sus permisos o copiar los de otra.
pub(super) fn permissions(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Usuarios, A::Asignar)?;
    let old = find(org, f.id("id"))?;
    may_touch(cx, org, &old)?;
    if let Place::Partner(p) = org.place(&old.login)
        && f.op() != Op::Permissions
    {
        return bad(format!(
            "Es de «{}», una empresa de fuera: lo que puede hacer lo marca el rol de esa empresa",
            p.name
        ));
    }
    let mut u = old.clone();
    let mut action = Action::UserPermissions;
    match f.op() {
        Op::Role => {
            action = Action::UserRole;
            u.role = f.get("rol").to_owned()
        }
        Op::Permissions => {
            u.custom = f.cells(true);
            u.fields = sensitive(f)
        }
        _ => {
            let Some(src) = org.user(f.id("origen")) else {
                return bad("Elige de quién copiar los permisos.");
            };
            if src.id == old.id {
                return bad("Elige a otra persona.");
            }
            u.role = src.role.clone();
            u.custom = src.custom.clone();
            u.fields = src.fields.clone();
        }
    }
    if org.role(&u.role).is_none_or(|r| r.archived) {
        return bad("Elige un rol.");
    }
    if (u.role == OWNER || old.role == OWNER) && u.role != old.role {
        if !cx.g.owner {
            return deny("Solo un propietario puede nombrar o retirar propietarios.");
        }
        guard_root(org, &old)?;
    }
    plain_owner(&mut u);
    let (cells, hidden) = org.effective(&u);
    may_grant(cx, &cells, hidden)?;
    let (before, after) = Cells::diff(&org.effective(&old).0, &cells);
    let before = joined(&summary(org, &old), &before);
    let after = joined(&summary(org, &u), &after);
    let lost = trimmed(&org.asked(&u));
    let tag = u.tag();
    store(org, u);
    keep_an_owner(org)?;
    out.note(action, tag, before, after);
    out.user(
        old.id,
        format!("Permisos actualizados. El cambio ya tiene efecto.{lost}"),
    )
}
/// Pasar los registros de una persona a otra o dejarlos sin asignar.
pub(super) fn reassign(org: &Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Usuarios, A::Asignar)?;
    let from = find(org, f.id("id"))?;
    let to = org.user(f.id("destino"));
    if let Some(t) = to {
        if t.id == from.id {
            return bad("Elige a otra persona como destino.");
        }
        if !matches!(t.status, Status::Active | Status::Pending) {
            return bad("El destino tiene que ser una persona activa.");
        }
    } else if f.id("destino") != 0 {
        return bad("Destino no válido.");
    }
    let mut kinds = vec![];
    for text in f.list("tipo") {
        let kind = Records::parse(text);
        let (m, a) = match kind {
            Records::Clients => (M::Contactos, A::Asignar),
            Records::Leads => (M::Leads, A::Asignar),
            Records::Deals => (M::Oportunidades, A::Editar),
            Records::Projects => (M::Proyectos, A::Asignar),
            Records::Unknown => return bad("Tipo de registro no válido."),
        };
        if cx.g.scope(m, a) != perms::ALL {
            return deny(format!(
                "Para reasignar {kind} necesitas «{} · {}» sobre toda la empresa.",
                m.label(),
                a.label()
            ));
        }
        kinds.push(kind)
    }
    if kinds.is_empty() {
        return bad("Marca qué registros quieres reasignar.");
    }
    let dest = to.map_or("Sin asignar".to_owned(), User::tag);
    out.note(
        Action::RecordsMove,
        from.tag(),
        Records::list(&kinds),
        format!("Pasan a {dest}"),
    );
    out.effects.reassign.push((
        from.login.clone(),
        to.map(|t| t.login.clone()).unwrap_or_default(),
        kinds,
    ));
    out.user(from.id, format!("Reasignación a {dest}."))
}
/// Una de las personas de un cambio en bloque.
fn one_of_many(
    org: &mut Org,
    cx: &Ctx,
    f: &Fields,
    change: BulkChange,
    id: u64,
    out: &mut Change,
) -> Out<()> {
    if let Some(op) = change.op() {
        let one = Fields(vec![
            op.field(),
            ("id".into(), id.to_string()),
            ("rol".into(), f.get("rol").into()),
        ]);
        return step(org, cx, &one, out);
    }
    let name = org.user(id).map(User::full).unwrap_or_default();
    let mut teams: Vec<u64> = org.teams(id).iter().map(|g| g.id).collect();
    teams.push(f.id("equipo"));
    let dept = org.dept(id).map_or(0, |g| g.id);
    if membership(org, cx, id, dept, &teams)? {
        out.note(Action::UserEdit, name, "", "Añadido a un equipo");
    }
    Ok(())
}
/// El mismo cambio sobre varias personas: se salta a quien no se puede y se dice por qué.
pub(super) fn many(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    if f.get("confirmar") != "si" {
        return bad("Confirma la operación para continuar.");
    }
    let ids = f.ids("ids");
    if ids.is_empty() {
        return bad("Selecciona al menos una persona.");
    }
    let change = BulkChange::parse(f.get("accion"));
    if change == BulkChange::Unknown {
        return bad("Elige qué hacer con las personas seleccionadas.");
    }
    let (mut done, mut skipped) = (0, vec![]);
    for id in ids {
        let name = org.user(id).map(User::full).unwrap_or_default();
        let mut trial = org.clone();
        let mut part = Change::default();
        match one_of_many(&mut trial, cx, f, change, id, &mut part) {
            Ok(()) => {
                *org = trial;
                done += 1;
                out.drafts.append(&mut part.drafts);
                out.outcome.links.append(&mut part.outcome.links);
                out.effects.kill.append(&mut part.effects.kill);
                out.effects.wipe.append(&mut part.effects.wipe);
                out.effects.revoke.append(&mut part.effects.revoke);
            }
            Err(Fail::Verify) => return Err(Fail::Verify),
            Err(e) => skipped.push(format!("{name}: {}", e.text())),
        }
    }
    let skipped = skipped.join(" ");
    if done == 0 {
        return deny(format!("No se ha cambiado a nadie. {skipped}"));
    }
    out.outcome.message =
        crate::import::wizard::plural(done, "persona actualizada.", "personas actualizadas.");
    if !skipped.is_empty() {
        out.outcome.message += &format!(" Omitidas: {skipped}")
    }
    Ok(())
}
