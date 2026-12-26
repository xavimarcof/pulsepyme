//! Entrar y dejar de entrar: invitaciones, suspensión, reactivación y sesiones.
use super::entry::admitted;
use super::rules::*;
use super::users::{find, set_status};
use super::*;

fn token() -> Out<(String, String)> {
    let mut raw = [0u8; 32];
    getrandom::getrandom(&mut raw)
        .map_err(|_| Fail::Invalid("No se ha podido generar el enlace.".into()))?;
    let text: String = raw.iter().map(|b| format!("{b:02x}")).collect();
    let hash = digest(&text);
    Ok((text, hash))
}
fn cancel_invites(org: &mut Org, cx: &Ctx, user: u64) {
    for i in org.invites.iter_mut().filter(|i| i.user == user) {
        if i.open(cx.now) {
            i.revoked = cx.now
        }
    }
}
/// Crea un enlace de un solo uso y anula los anteriores de esa persona.
pub(super) fn invite(
    org: &mut Org,
    cx: &Ctx,
    user: u64,
    kind: InviteKind,
    out: &mut Change,
) -> Out<()> {
    let (text, hash) = token()?;
    cancel_invites(org, cx, user);
    let id = org.fresh_id();
    org.invites.push(Invite {
        id,
        user,
        hash,
        created: cx.now,
        expires: cx.now + INVITE_DAYS * 86400,
        by: cx.g.login.clone(),
        kind,
        ..Default::default()
    });
    // De los que ya no sirven se guardan los últimos. Nunca se olvida uno del servidor: si se
    // olvidara, el mismo se volvería a admitir.
    let mut spare = org.invites.len().saturating_sub(400);
    org.invites.retain(|i| {
        let drop =
            spare > 0 && !i.open(cx.now) && !matches!(i.kind, InviteKind::Root | InviteKind::Found);
        spare -= drop as usize;
        !drop
    });
    let name = org.user(user).map(User::full).unwrap_or_default();
    out.outcome
        .links
        .push((name, format!("/crm/unirse/{text}")));
    Ok(())
}
/// Corta todo lo que permite entrar: enlaces, sesiones, contraseña, segundo factor y conectores.
pub(super) fn stop(org: &mut Org, cx: &Ctx, user: &User, out: &mut Change) {
    cancel_invites(org, cx, user.id);
    out.effects.kill.insert(user.login.clone());
    out.effects.wipe.insert(user.login.clone());
    out.effects.revoke.insert(user.login.clone());
}
/// Suspender o archivar a una persona.
pub(super) fn close(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change, to: Status) -> Out<()> {
    need(cx, M::Usuarios, A::Archivar)?;
    let old = find(org, f.id("id"))?;
    may_touch(cx, org, &old)?;
    guard_root(org, &old)?;
    if old.status == to {
        return bad(format!("Ya está {}.", to.label().to_lowercase()));
    }
    set_status(org, old.id, to);
    keep_an_owner(org)?;
    stop(org, cx, &old, out);
    let (action, now) = if to == Status::Suspended {
        (Action::UserSuspend, "queda en suspenso")
    } else {
        (Action::UserArchive, "queda archivado")
    };
    out.note(
        action,
        old.tag(),
        old.status.label(),
        format!(
            "{} · contraseña, doble factor, sesiones, conectores y dispositivos invalidados",
            to.label()
        ),
    );
    out.user(
        old.id,
        format!(
            "{} {now}. Sus sesiones y accesos han quedado invalidados; sus registros y su historial se conservan.",
            old.full()
        ),
    )
}
/// Por internet, el enlace basta para entrar como esa persona: volver a dárselo a quien ya ha
/// entrado antes es lo mismo que restablecerle el acceso, y pide el mismo permiso. En la red
/// privada solo le sirve a ella.
pub fn relinks(g: &Grant, u: &User, private: bool) -> bool {
    private || u.last_seen == 0 || g.can(M::Seguridad, A::Configurar)
}
fn may_relink(cx: &Ctx, u: &User) -> Out<()> {
    if relinks(cx.g, u, cx.private) {
        return Ok(());
    }
    need(cx, M::Seguridad, A::Configurar)
}
pub(super) fn reopen(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Usuarios, A::Restaurar)?;
    let old = find(org, f.id("id"))?;
    may_touch(cx, org, &old)?;
    may_relink(cx, &old)?;
    if !matches!(old.status, Status::Suspended | Status::Archived) {
        return bad("Esta persona no está suspendida ni archivada.");
    }
    admitted(org, &old.login)?;
    if org.role(&old.role).is_none_or(|r| r.archived) {
        return bad("Su rol está archivado. Asígnale otro antes de reactivarla.");
    }
    let (cells, hidden) = org.effective(&old);
    may_grant(cx, &cells, hidden)?;
    set_status(org, old.id, Status::Pending);
    invite(org, cx, old.id, InviteKind::Reset, out)?;
    out.note(
        Action::UserReactivate,
        old.tag(),
        old.status.label(),
        "Pendiente: debe abrir el enlace nuevo, elegir contraseña y vincular su aplicación autenticadora",
    );
    out.user(
        old.id,
        "Reactivado. Envíale el enlace: tendrá que elegir otra contraseña y vincular de nuevo su aplicación.",
    )
}
pub(super) fn invite_again(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Usuarios, A::Crear)?;
    let u = find(org, f.id("id"))?;
    may_touch(cx, org, &u)?;
    if u.status != Status::Pending {
        return bad("Solo se invita a personas pendientes de entrar.");
    }
    may_relink(cx, &u)?;
    admitted(org, &u.login)?;
    invite(org, cx, u.id, InviteKind::Join, out)?;
    out.note(
        Action::InviteCreate,
        u.tag(),
        "Enlace anterior revocado",
        "Enlace nuevo, válido 7 días",
    );
    out.user(u.id, "Enlace nuevo creado. El anterior ya no sirve.")
}
pub(super) fn revoke_invite(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Seguridad, A::Configurar)?;
    let id = f.id("id");
    // Revocar el enlace de alguien es tocar su cuenta: valen las mismas reglas.
    let holder = org.invites.iter().find(|i| i.id == id).map(|i| i.user);
    if let Some(u) = holder.and_then(|user| org.user(user)) {
        may_touch(cx, org, u)?;
    }
    let Some(i) = org.invites.iter_mut().find(|i| i.id == id) else {
        return bad("Invitación no encontrada.");
    };
    if !i.open(cx.now) {
        return bad("Esa invitación ya no estaba vigente.");
    }
    i.revoked = cx.now;
    let user = i.user;
    let tag = org.user(user).map(User::tag).unwrap_or_default();
    out.note(Action::InviteRevoke, tag, "Vigente", "Revocada");
    out.user(user, "Invitación revocada.")
}
/// Restablecer el acceso: se olvidan la contraseña y la aplicación y se entrega un enlace nuevo.
pub(super) fn reset(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Seguridad, A::Configurar)?;
    let u = find(org, f.id("id"))?;
    may_touch(cx, org, &u)?;
    guard_root(org, &u)?;
    if matches!(u.status, Status::Suspended | Status::Archived) {
        return bad("Reactiva primero a la persona.");
    }
    admitted(org, &u.login)?;
    set_status(org, u.id, Status::Pending);
    stop(org, cx, &u, out);
    invite(org, cx, u.id, InviteKind::Reset, out)?;
    out.note(
        Action::AccessReset,
        u.tag(),
        "Contraseña y aplicación autenticadora en vigor",
        "Olvidadas, sesiones cerradas y enlace nuevo de un solo uso",
    );
    out.user(
        u.id,
        "Acceso restablecido. Envíale el enlace: con él elegirá su contraseña y vinculará su aplicación.",
    )
}
/// Un enlace para quien ha olvidado la contraseña. No corta nada: hasta que lo use sigue todo igual,
/// y para usarlo hace falta un código de su aplicación, que no tiene quien lo crea.
pub(super) fn password(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    need(cx, M::Seguridad, A::Configurar)?;
    let u = find(org, f.id("id"))?;
    may_touch(cx, org, &u)?;
    if u.status != Status::Active {
        return bad("Solo para quien ya entra en el CRM. Si no, genera su enlace de invitación.");
    }
    admitted(org, &u.login)?;
    invite(org, cx, u.id, InviteKind::Password, out)?;
    out.note(
        Action::Password,
        u.tag(),
        "",
        "Enlace para cambiarla, de un solo uso y válido 7 días",
    );
    out.user(
        u.id,
        "Enlace creado. Al abrirlo elegirá otra contraseña con un código de su aplicación.",
    )
}
/// Ceder la propiedad de la instalación. Solo quien la tiene, y solo a quien ya entra en el CRM: así
/// nunca queda en manos de nadie que no pueda abrirlo. Quien la cede sigue siendo propietario, como
/// los demás propietarios, y otro ya puede cambiarle el rol.
pub(super) fn hand_over(org: &mut Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    not_preview(cx)?;
    if cx.g.login.is_empty() || cx.g.login != org.root {
        return deny("Solo puede cederla quien tiene la propiedad de la instalación.");
    }
    if f.get("confirmar") != "si" {
        return bad("Confirma la operación para continuar.");
    }
    let to = find(org, f.id("id"))?;
    if to.id == cx.g.id {
        return bad("La propiedad de la instalación ya es tuya.");
    }
    if to.status != Status::Active || to.last_seen == 0 {
        return bad("Tiene que ser alguien que ya entra en el CRM.");
    }
    if org.place(&to.login) != Place::House {
        return bad("Tiene que ser de la empresa, no de una de fuera.");
    }
    let (from, before) = (cx.g.login.clone(), org.role_name(&to.role));
    org.root = to.login.clone();
    // Quien la tenía entraba siempre, dijeran lo que dijeran las listas: ahora le afectan.
    if org.place(&from) != Place::House {
        return bad(
            "Tu correo no es de los dominios que se admiten y te quedarías fuera. Añádelo antes en «Quién puede entrar».",
        );
    }
    for u in org.users.iter_mut().filter(|u| u.id == to.id) {
        u.role = OWNER.into();
        u.custom.clear();
        u.fields.clear();
    }
    out.note(
        Action::Owner,
        to.tag(),
        format!("La tenía {from} · Rol {before}"),
        "Se queda con la propiedad de la instalación",
    );
    out.user(
        to.id,
        format!(
            "{} tiene ahora la propiedad de la instalación. Tú sigues siendo propietario.",
            to.full()
        ),
    )
}
/// Cerrar todas las sesiones de una persona o una sola. Las propias, sin permiso alguno.
pub(super) fn end_sessions(org: &Org, cx: &Ctx, f: &Fields, out: &mut Change) -> Out<()> {
    let u = find(org, f.id("id"))?;
    if u.id != cx.g.id {
        need(cx, M::Seguridad, A::Configurar)?;
        may_touch(cx, org, &u)?;
    } else {
        not_preview(cx)?;
    }
    let what = if f.op() == Op::Sessions {
        out.effects.kill.insert(u.login.clone());
        "Todas sus sesiones"
    } else {
        let sid = f.get("sesion");
        if sid.is_empty() || sid.len() > 64 {
            return bad("Sesión no válida.");
        }
        out.effects.sessions.push(format!("{}\n{sid}", u.login));
        "Una sesión"
    };
    out.note(Action::SessionsClose, u.tag(), "", what);
    out.user(u.id, "Sesión cerrada.")
}
