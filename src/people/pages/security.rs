//! Sesiones y seguridad: quién está dentro, quién tiene el doble factor y qué invitaciones
//! siguen en vigor.
use super::*;
use org::InviteKind;

pub async fn security(Extension(access): Extension<Arc<auth::Access>>, headers: HeaderMap) -> Page {
    team::need(M::Seguridad, A::Ver)?;
    let g = team::grant().ok_or(StatusCode::FORBIDDEN)?;
    let live = org::live();
    let org = &live.org;
    let sessions = access.sessions(&headers);
    let enrolled = access.enrolled();
    let now = org::now();
    let active = org.users.iter().filter(|u| u.status == Status::Active);
    let without: Vec<&User> = active
        .clone()
        .filter(|u| !enrolled.contains(&u.login))
        .collect();
    let active = active.count();
    let invites: Vec<_> = org.invites.iter().filter(|i| i.open(now)).collect();
    let idle = inactive(org, 30);
    let may = g.can(M::Seguridad, A::Configurar);
    let mut body = format!(
        "<div class=stats><div>Sesiones abiertas<strong>{}</strong></div><div>Con contraseña y doble factor<strong>{} de {active}</strong></div><div>Invitaciones vigentes<strong>{}</strong></div><div>Sin entrar en 30 días<strong>{}</strong></div></div>",
        sessions.len(),
        active - without.len(),
        invites.len(),
        idle.len()
    );
    body += &open_sessions(org, &g, &sessions);
    body += "<div class=cols>";
    body += &second_factor(&without);
    body += &invitations(org, &invites, may);
    body += "</div>";
    body += &absent(org, &idle);
    body += &policy();
    Ok(page(
        "/seguridad",
        "Sesiones y seguridad",
        "Quién está dentro ahora, quién tiene el doble factor y qué invitaciones siguen en vigor.",
        "",
        &body,
    ))
}
fn policy() -> String {
    let net = if org::private() {
        "Red privada: además de lo anterior, solo se llega con la cuenta de Tailscale de esa persona"
    } else {
        "Internet, con conexión cifrada"
    };
    format!(
        "<article><h2>Política de acceso</h2><dl class=kv><dt>Para entrar<dd>Correo, contraseña y código de la aplicación autenticadora. Siempre los tres<dt>Desde dónde<dd>{net}<dt>Quién<dd>Solo las personas dadas de alta, con un correo de los que se admiten en <a href='{BASE}/dominios'>Quién puede entrar</a><dt>Duración de la sesión<dd>8 horas como máximo y 30 minutos de inactividad<dt>Intentos<dd>Cinco fallos bloquean el acceso cinco minutos<dt>Operaciones críticas<dd>Piden un código si la última verificación tiene más de 10 minutos<dt>Suspensión<dd>Efecto inmediato: sesiones, contraseña, doble factor, conectores y dispositivos</dl></article>"
    )
}
fn open_sessions(org: &Org, g: &Grant, sessions: &[auth::Open]) -> String {
    let mut s = String::from("<article><h2>Sesiones abiertas</h2>");
    if sessions.is_empty() {
        return s + "<p class=muted>No hay sesiones abiertas.</p></article>";
    }
    let may = g.can(M::Seguridad, A::Configurar);
    s += "<div class=tblwrap><table class=cards><thead><tr><th>Persona<th>Dispositivo<th>Inicio<th>Inactividad<th><span class=sr>Acciones</span></thead><tbody>";
    for open in sessions {
        let user = org.by_login(&open.user);
        s += &format!(
            "<tr><td>{}<td data-l='Dispositivo'>{}{}<td data-l='Inicio'>{}<td data-l='Inactividad'>{} min<td class=n>{}",
            user.map_or(esc(&open.user), |u| person_link(u, &org.role_name(&u.role))),
            esc(&open.device),
            if open.current { " · esta sesión" } else { "" },
            when(open.started),
            open.idle / 60,
            match user {
                Some(u) if may || u.id == g.id => format!(
                    "{}{}{}{}</form>",
                    post("/seguridad"),
                    hidden("id", u.id),
                    hidden("sesion", &open.id),
                    button(Op::Session, "sm", "Cerrar")
                ),
                _ => String::new(),
            }
        );
    }
    s + "</tbody></table></div></article>"
}
/// Quién no tiene todavía su contraseña ni su aplicación autenticadora: van juntas.
fn second_factor(without: &[&User]) -> String {
    let mut s = String::from("<article><h2>Contraseña y doble factor</h2>");
    if without.is_empty() {
        s += "<p>Todas las personas activas tienen contraseña y su aplicación autenticadora vinculada.</p>"
    }
    for u in without {
        s += &person_row(
            u,
            "Aún no ha entrado ni vinculado su aplicación",
            &ui::badge("warn", "Sin vincular"),
        )
    }
    s + "<small>Las dos cosas son obligatorias: nadie entra al CRM sin ellas.</small></article>"
}
fn invitations(org: &Org, invites: &[&org::Invite], may: bool) -> String {
    let mut s = String::from("<article><h2>Invitaciones vigentes</h2>");
    if invites.is_empty() {
        s += "<p class=muted>No hay enlaces de invitación en vigor.</p>"
    }
    for i in invites {
        let name = org.user(i.user).map(User::full).unwrap_or_default();
        s += &format!(
            "<div class=row><div><b>{}</b><small>{} · creada por {} · caduca {}</small></div>{}</div>",
            esc(&name),
            match i.kind {
                InviteKind::Reset => "Restablecimiento de acceso",
                InviteKind::Password => "Contraseña nueva",
                InviteKind::Root => "Acceso de quien tiene la propiedad",
                InviteKind::Join | InviteKind::Found | InviteKind::Other(_) => "Invitación",
            },
            esc(&org::name_of(&i.by)),
            when(i.expires),
            if may {
                format!(
                    "{}{}{}</form>",
                    post("/seguridad"),
                    hidden("id", i.id),
                    button(Op::Revoke, "sm", "Revocar")
                )
            } else {
                String::new()
            }
        );
    }
    s + "<small>Los enlaces son de un solo uso, caducan a los 7 días y solo se guarda su huella: nadie puede recuperarlos.</small></article>"
}
fn absent(org: &Org, idle: &[&User]) -> String {
    if idle.is_empty() {
        return String::new();
    }
    let mut s = String::from("<article><h2>Sin entrar en los últimos 30 días</h2>");
    for u in idle.iter().take(20) {
        let seen = format!("<span>{}</span>", when(u.last_seen));
        s += &person_row(u, &org.role_name(&u.role), &seen)
    }
    s + "</article>"
}
