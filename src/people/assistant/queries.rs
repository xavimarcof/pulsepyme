//! Preguntas sobre el equipo. Cada una comprueba el permiso de quien pregunta y queda anotada
//! en el registro como consulta del asistente.
use super::words::*;
use super::*;

fn people_lines(list: &[&User], org: &Org, extra: impl Fn(&User) -> String) -> String {
    let mut s = String::new();
    for u in list.iter().take(25) {
        s += &format!("\n· {} — {}{}", u.full(), org.role_name(&u.role), extra(u))
    }
    if list.len() > 25 {
        s += &format!(
            "\n… y {} más. La lista completa está en Equipo y permisos.",
            list.len() - 25
        )
    }
    s
}
const NO_USERS: &str = "Tu perfil no permite consultar la lista de usuarios.";
const NO_OTHERS: &str = "Tu perfil no permite consultar los permisos de otras personas.";

pub(super) fn idle(ask: &Ask) -> Reply {
    if !ask.sees_users() {
        return say(NO_USERS);
    }
    let days = number(&ask.w).unwrap_or(30);
    ask.lookup(&format!("Usuarios sin entrar en {days} días"));
    let list = inactive(ask.org, days);
    if list.is_empty() {
        return say(format!(
            "Todas las personas activas han entrado en los últimos {days} días."
        ));
    }
    say(format!(
        "{} más de {days} días sin entrar:{}",
        import::wizard::plural(
            list.len(),
            "persona activa lleva",
            "personas activas llevan"
        ),
        people_lines(&list, ask.org, |u| format!(
            " · último acceso: {}",
            when(u.last_seen)
        ))
    ))
}
pub(super) fn second_factor(ask: &Ask) -> Reply {
    if !ask.g.can(M::Seguridad, A::Ver) && !ask.sees_users() {
        return say("Tu perfil no permite consultar el estado del doble factor.");
    }
    ask.lookup("Estado del doble factor");
    let enrolled = auth::handle().map(|a| a.enrolled()).unwrap_or_default();
    let without: Vec<&User> = ask
        .org
        .users
        .iter()
        .filter(|u| u.status == Status::Active && !enrolled.contains(&u.login))
        .collect();
    if without.is_empty() {
        return say(
            "Todas las personas activas tienen vinculada su aplicación autenticadora. El doble factor es obligatorio para entrar.",
        );
    }
    say(format!(
        "{} su aplicación autenticadora, y hasta entonces no se puede entrar:{}",
        import::wizard::plural(
            without.len(),
            "persona activa aún no ha vinculado",
            "personas activas aún no han vinculado"
        ),
        people_lines(&without, ask.org, |_| String::new())
    ))
}
pub(super) fn sessions(ask: &Ask) -> Reply {
    if !ask.g.can(M::Seguridad, A::Ver) {
        return say("Tu perfil no permite consultar las sesiones abiertas.");
    }
    ask.lookup("Sesiones abiertas");
    let open = auth::handle().map(|a| a.list(None)).unwrap_or_default();
    let mut text = format!(
        "Hay {}:",
        import::wizard::plural(open.len(), "sesión abierta", "sesiones abiertas")
    );
    for s in open.iter().take(25) {
        text += &format!(
            "\n· {} — {} · iniciada {} · inactiva {} min",
            org::name_of(&s.user),
            s.device,
            when(s.started),
            s.idle / 60
        )
    }
    say(text)
}
pub(super) fn who_can(ask: &Ask, m: M) -> Reply {
    if !ask.sees_users() {
        return say(NO_OTHERS);
    }
    let a = ask.action(m);
    let what = format!("{} · {}", m.label(), a.label());
    ask.lookup(&format!("Quién puede: {what}"));
    let list = ask.org.who_can(m, a);
    if list.is_empty() {
        return say(format!("Nadie tiene el permiso «{what}»."));
    }
    let users: Vec<&User> = list.iter().map(|(u, _)| *u).collect();
    let scope = |u: &User| {
        if !m.info().scoped {
            return String::new();
        }
        let scope = list.iter().find(|(x, _)| x.id == u.id).map_or(0, |x| x.1);
        format!(" · {}", perms::scope_label(scope).to_lowercase())
    };
    say(format!(
        "{} el permiso «{what}»:{}",
        import::wizard::plural(users.len(), "persona tiene", "personas tienen"),
        people_lines(&users, ask.org, scope)
    ))
}
pub(super) fn person(ask: &Ask, u: &User) -> Reply {
    if !ask.sees_users() && u.id != ask.g.id {
        return say(NO_OTHERS);
    }
    ask.lookup(&format!("Permisos de {}", u.full()));
    let (cells, hidden) = ask.org.effective(u);
    let mut text = format!(
        "{} — {} · {}.",
        u.full(),
        ask.org.role_name(&u.role),
        u.status.label().to_lowercase()
    );
    let custom: usize = u.custom.values().map(BTreeMap::len).sum();
    if custom > 0 {
        text += &format!(
            " Tiene {} sobre su rol.",
            import::wizard::plural(custom, "ajuste personal", "ajustes personales")
        )
    }
    for line in summary(&cells, hidden) {
        text += &format!("\n· {line}")
    }
    text += "\nEl detalle, con el origen de cada permiso, está en su ficha → Permisos efectivos.";
    say(text)
}
pub(super) fn role(ask: &Ask, r: &org::Role) -> Reply {
    if !ask.g.can(M::Roles, A::Ver) {
        return say("Tu perfil no permite consultar los roles.");
    }
    ask.lookup(&format!("Rol {}", r.name));
    let users = ask
        .org
        .users
        .iter()
        .filter(|u| u.role == r.id && u.status != Status::Archived)
        .count();
    let mut text = format!(
        "Rol {} — {} · {}.",
        r.name,
        r.description,
        import::wizard::plural(users, "persona", "personas")
    );
    for line in summary(&ask.org.role_cells(&r.id), ask.org.role_hidden(&r.id)) {
        text += &format!("\n· {line}")
    }
    say(text)
}
pub(super) fn overview(ask: &Ask) -> Reply {
    if !ask.sees_users() {
        return say(NO_USERS);
    }
    ask.lookup("Resumen de usuarios");
    let with =
        |s: Status| -> Vec<&User> { ask.org.users.iter().filter(|u| u.status == s).collect() };
    let mut text = format!(
        "Hay {}, {} con invitación pendiente, {} y {}.",
        import::wizard::plural(
            with(Status::Active).len(),
            "usuario activo",
            "usuarios activos"
        ),
        with(Status::Pending).len(),
        import::wizard::plural(with(Status::Suspended).len(), "suspendido", "suspendidos"),
        import::wizard::plural(with(Status::Archived).len(), "archivado", "archivados")
    );
    for (status, title) in [
        (Status::Pending, "Pendientes de aceptar su invitación"),
        (Status::Suspended, "Suspendidos"),
    ] {
        let list = with(status);
        if !list.is_empty() {
            text += &format!(
                "\n{title}:{}",
                people_lines(&list, ask.org, |_| String::new())
            )
        }
    }
    say(text)
}
