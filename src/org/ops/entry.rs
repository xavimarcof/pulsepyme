//! Quién puede entrar: los dominios que se admiten y las empresas de fuera.
use super::super::entry::{parse, public_domain};
use super::access::stop;
use super::roles::taken;
use super::rules::*;
use super::*;

/// ¿Se queda sin entrar esta persona con las listas tal como están?
pub(super) fn outside(org: &Org, login: &str) -> bool {
    org.place(login) == Place::Outside
}
/// Lo que se contesta al dar de alta, invitar o reactivar a alguien de un dominio no admitido.
pub(super) fn admitted(org: &Org, login: &str) -> Out<()> {
    if !outside(org, login) {
        return Ok(());
    }
    bad(format!(
        "Solo pueden entrar correos de {}. Si es alguien de fuera, añade antes su empresa en «Quién puede entrar»",
        org.entry.domains.join(", ")
    ))
}
fn names(people: &[User]) -> String {
    let mut s: Vec<String> = people.iter().take(6).map(User::full).collect();
    if people.len() > 6 {
        s.push(format!("y {} más", people.len() - 6))
    }
    s.join(", ")
}
fn shown(domains: &[String]) -> String {
    if domains.is_empty() {
        "Cualquier dominio".into()
    } else {
        domains.join(", ")
    }
}
/// Los dominios de la empresa. Vacío, cualquiera.
pub(super) fn domains(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Seguridad, A::Configurar)?;
    let list = parse(f.get("dominios"), false)?;
    for p in &org.entry.partners {
        if let Some(d) = list.iter().find(|d| p.addresses.contains(d)) {
            return bad(format!(
                "{d} es de «{}», una empresa de fuera. Quítalo antes de ella",
                p.name
            ));
        }
    }
    let was = std::mem::replace(&mut org.entry.domains, list);
    if was == org.entry.domains {
        out.outcome.message = "Los dominios ya estaban así.".into();
        return Ok(());
    }
    if outside(org, &cx.g.login) {
        let own = cx.g.login.rsplit('@').next().unwrap_or_default();
        return deny(format!(
            "Te quedarías fuera: añade a la lista el dominio de tu correo, {own}."
        ));
    }
    let before = Org {
        entry: Entry {
            domains: was.clone(),
            ..org.entry.clone()
        },
        ..Default::default()
    };
    let lost: Vec<User> = org
        .users
        .iter()
        .filter(|u| matches!(u.status, Status::Active | Status::Pending))
        .filter(|u| outside(org, &u.login) && !outside(&before, &u.login))
        .cloned()
        .collect();
    for u in &lost {
        may_touch(cx, org, u)?
    }
    if !lost.is_empty() && f.get("confirmar") != "si" {
        return bad(format!(
            "Dejarían de entrar: {}. Añade su dominio, da de alta su empresa como externa o marca la casilla para confirmarlo",
            names(&lost)
        ));
    }
    keep_an_owner(org)?;
    for u in &lost {
        out.effects.kill.insert(u.login.clone());
    }
    let mut after = shown(&org.entry.domains);
    if !lost.is_empty() {
        after += &format!(" · dejan de entrar: {}", names(&lost))
    }
    out.note(
        Action::Domains,
        "Dominios que pueden entrar",
        shown(&was),
        after,
    );
    let mut message = if org.entry.domains.is_empty() {
        "Guardado. Puedes dar de alta a personas de cualquier dominio.".to_owned()
    } else {
        format!(
            "Guardado. Solo entran correos de {} y las empresas de fuera que añadas.",
            org.entry.domains.join(", ")
        )
    };
    if !lost.is_empty() {
        message += &format!(" Ya no pueden entrar: {}.", names(&lost))
    }
    if let Some(d) = org.entry.domains.iter().find(|d| public_domain(d)) {
        message += &format!(
            " Ojo: {d} es un correo gratuito que puede tener cualquiera. Aun así, solo entra quien des de alta."
        )
    }
    out.outcome.message = message;
    Ok(())
}

// ── Empresas de fuera ──

fn name(org: &Org, f: &Fields, except: u64) -> Out<String> {
    let name = clean(f.get("nombre"), 40);
    if name.is_empty() {
        return bad("Escribe el nombre de la empresa.");
    }
    let mut others = org.entry.partners.iter().filter(|p| p.id != except);
    if others.any(|p| p.name.eq_ignore_ascii_case(&name)) {
        return bad("Ya hay una empresa de fuera con ese nombre.");
    }
    Ok(name)
}
fn addresses(org: &Org, cx: &Ctx, f: &Fields, except: u64) -> Out<Vec<String>> {
    let list = parse(f.get("direcciones"), true)?;
    if list.is_empty() {
        return bad("Escribe al menos un dominio o un correo de esa empresa.");
    }
    let of = |login: &str| login.rsplit('@').next().unwrap_or_default().to_lowercase();
    for a in &list {
        if !a.contains('@') && public_domain(a) {
            return bad(format!(
                "Cualquiera puede tener un correo de {a}. Escribe el correo completo de cada persona"
            ));
        }
        if org.entry.domains.contains(a) || *a == of(&org.root) || *a == of(&cx.g.login) {
            return bad(format!("{a} es un dominio de tu empresa"));
        }
        let mut others = org.entry.partners.iter().filter(|p| p.id != except);
        if let Some(p) = others.find(|p| p.addresses.contains(a)) {
            return bad(format!("{a} ya está en «{}»", p.name));
        }
    }
    Ok(list)
}
/// Quien ya tenía cuenta con un correo de esa empresa pasa a entrar con su tope.
fn adopt(org: &mut Org, cx: &Ctx, id: u64, out: &mut Change) -> Out<Vec<User>> {
    let Some(partner) = org.partner(id).cloned() else {
        return Ok(vec![]);
    };
    let people: Vec<User> = org
        .people_of(id)
        .into_iter()
        .filter(|u| u.role != partner.role)
        .cloned()
        .collect();
    for u in &people {
        if u.login == org.root || u.role == OWNER || u.role == ADMIN {
            return deny(format!(
                "{} tiene el rol {}: cámbiaselo antes de tratar su correo como de fuera.",
                u.full(),
                org.role_name(&u.role)
            ));
        }
        may_touch(cx, org, u)?;
        out.note(
            Action::UserRole,
            u.tag(),
            format!("Rol {}", org.role_name(&u.role)),
            format!("Empresa de fuera: {}", partner.name),
        );
    }
    for u in org.users.iter_mut() {
        if people.iter().any(|p| p.id == u.id) {
            u.role = partner.role.clone();
            u.custom.clear();
            u.fields.clear();
        }
    }
    Ok(people)
}
/// Abre unos módulos a una empresa de fuera. Se le crea un rol, que es a la vez su tope y se
/// afina después en «Roles y permisos».
pub(super) fn create(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Seguridad, A::Configurar)?;
    need(cx, M::Roles, A::Crear)?;
    let name = name(org, f, 0)?;
    let addresses = addresses(org, cx, f, 0)?;
    let cells = lent(&Cells::from_map(&f.cells(false)));
    if cells == Cells::default() {
        return bad("Elige al menos un módulo de los que puede usar.");
    }
    may_grant(cx, &cells, cx.g.hidden)?;
    let title = format!("Externo · {name}");
    if taken(org, &title, "") {
        return bad(format!("Ya hay un rol que se llama «{title}»"));
    }
    let role = format!("r{}", org.fresh_id());
    let id = org.fresh_id();
    org.roles.push(Role {
        id: role.clone(),
        name: title,
        description: format!("Lo que puede usar la gente de {name}, una empresa de fuera."),
        base: perms::CUSTOM.into(),
        cells: cells.to_map(),
        hidden: perms::FIELDS
            .iter()
            .filter(|x| cx.g.hidden & x.bit() != 0)
            .map(|x| x.key().to_owned())
            .collect(),
        home: "Solo lo que se le ha abierto".into(),
        ..Default::default()
    });
    org.entry.partners.push(Partner {
        id,
        name: name.clone(),
        addresses: addresses.clone(),
        role,
    });
    let people = adopt(org, cx, id, out)?;
    let (_, given) = Cells::diff(&Cells::default(), &cells);
    out.note(
        Action::Partner,
        name.clone(),
        "",
        joined(&format!("Entran {}", addresses.join(", ")), &given),
    );
    out.outcome.message = format!(
        "«{name}» añadida. Ahora da de alta a cada persona que vaya a entrar.{}",
        switched(&people)
    );
    Ok(())
}
fn switched(people: &[User]) -> String {
    if people.is_empty() {
        return String::new();
    }
    format!(
        " Ya tenían cuenta y pasan a entrar solo a eso: {}.",
        names(people)
    )
}
/// Nombre y direcciones. Lo que puede usar se cambia en su rol.
pub(super) fn save(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Seguridad, A::Configurar)?;
    let id = f.id("id");
    let Some(old) = org.partner(id).cloned() else {
        return bad("Esa empresa ya no está.");
    };
    let name = name(org, f, id)?;
    let addresses = addresses(org, cx, f, id)?;
    let had: Vec<User> = org.people_of(id).into_iter().cloned().collect();
    if let Some(p) = org.entry.partners.iter_mut().find(|p| p.id == id) {
        p.name = name.clone();
        p.addresses = addresses.clone();
    }
    let title = format!("Externo · {name}");
    if name != old.name && !taken(org, &title, &old.role) {
        for r in org.roles.iter_mut().filter(|r| r.id == old.role) {
            r.name = title.clone()
        }
    }
    // Quien dejara de estar cubierto pasaría por alguien de la empresa, sin el tope.
    let loose: Vec<User> = had
        .into_iter()
        .filter(|u| !org.people_of(id).iter().any(|p| p.id == u.id))
        .collect();
    if !loose.is_empty() {
        return bad(format!(
            "Archiva antes a quien entra con esas direcciones: {}",
            names(&loose)
        ));
    }
    let people = adopt(org, cx, id, out)?;
    if name != old.name || addresses != old.addresses {
        out.note(
            Action::Partner,
            name.clone(),
            format!("{}: {}", old.name, old.addresses.join(", ")),
            format!("Entran {}", addresses.join(", ")),
        );
    }
    out.outcome.message = format!("«{name}» guardada.{}", switched(&people));
    Ok(())
}
/// Deja de abrirle nada: su gente queda suspendida y su rol, archivado.
pub(super) fn delete(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Seguridad, A::Configurar)?;
    let id = f.id("id");
    let Some(old) = org.partner(id).cloned() else {
        return bad("Esa empresa ya no está.");
    };
    let people: Vec<User> = org.people_of(id).into_iter().cloned().collect();
    for u in people.iter().filter(|u| u.status != Status::Suspended) {
        may_touch(cx, org, u)?;
        super::users::set_status(org, u.id, Status::Suspended);
        stop(org, cx, u, out);
        out.note(
            Action::UserSuspend,
            u.tag(),
            u.status.label(),
            format!("Suspendido: se ha quitado la empresa «{}»", old.name),
        );
    }
    org.entry.partners.retain(|p| p.id != id);
    // El rol se queda si se le ha dado también a alguien de la empresa.
    let shared = org.users.iter().any(|u| {
        u.role == old.role && u.status != Status::Archived && people.iter().all(|p| p.id != u.id)
    });
    if !shared {
        for r in org.roles.iter_mut().filter(|r| r.id == old.role) {
            r.archived = true
        }
    }
    out.note(
        Action::Partner,
        old.name.clone(),
        format!("Entraban {}", old.addresses.join(", ")),
        "Quitada",
    );
    out.outcome.message = format!(
        "«{}» ya no tiene acceso.{}",
        old.name,
        if people.is_empty() {
            String::new()
        } else {
            format!(" Quedan en suspenso: {}.", names(&people))
        }
    );
    Ok(())
}
