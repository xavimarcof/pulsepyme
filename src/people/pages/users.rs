//! Lista de usuarios: cambios por aprobar, cifras, filtros, tabla y últimas conexiones.
use super::*;
use org::BulkChange;
use std::collections::BTreeSet;

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Filter {
    q: String,
    estado: String,
    rol: String,
    dep: String,
}
pub async fn users(
    Extension(access): Extension<Arc<auth::Access>>,
    Query(f): Query<Filter>,
) -> Result<Response, StatusCode> {
    let Some(g) = team::grant() else {
        return Err(StatusCode::FORBIDDEN);
    };
    if !g.can(M::Usuarios, A::Ver) {
        return first_tab().map(IntoResponse::into_response);
    }
    let live = org::live();
    let org = &live.org;
    let enrolled = access.enrolled();
    let rows = matching(org, &f);
    let mut body = requests(org, &g) + &figures(org, &enrolled) + &filters(org, &f);
    body += &if rows.is_empty() {
        nobody()
    } else {
        let table = Table {
            org,
            g: &g,
            enrolled: &enrolled,
            bulk: g.can(M::Usuarios, A::Archivar) || g.can(M::Usuarios, A::Asignar),
        };
        table.render(&rows)
    };
    body += &recent(org);
    let action = if g.can(M::Usuarios, A::Crear) {
        format!(
            "<a class='btn primary' href='{BASE}/usuarios/nuevo'>{}Nuevo usuario</a>",
            ui::icon("user-plus")
        )
    } else {
        String::new()
    };
    Ok(page(
        "",
        "Usuarios",
        "Quién entra al CRM, con qué perfil y en qué estado está su acceso. No hay límite de usuarios.",
        &action,
        &body,
    )
    .into_response())
}
/// Primera sección a la que llega quien no puede ver la de usuarios.
fn first_tab() -> Result<Redirect, StatusCode> {
    for (path, m) in [
        ("/roles", M::Roles),
        ("/grupos", M::Equipos),
        ("/seguridad", M::Seguridad),
        ("/registro", M::Auditoria),
    ] {
        if team::can(m, A::Ver) {
            return Ok(Redirect::to(&format!("{BASE}{path}")));
        }
    }
    Err(StatusCode::FORBIDDEN)
}
/// Cambios preparados por el asistente, un conector o una automatización, a la espera de permiso.
fn requests(org: &Org, g: &Grant) -> String {
    let now = org::now();
    let mut s = String::new();
    for r in org.requests.iter().filter(|r| r.open(now)) {
        if !r.own(&g.login) && !g.can(M::Usuarios, A::Aprobar) {
            continue;
        }
        let detail: String = r
            .detail
            .iter()
            .map(|d| format!("<li>{}</li>", esc(d)))
            .collect();
        s += &format!(
            "<div class='note warn'>{}<div><p><b>Cambio preparado por {} · {}</b></p><p>{}</p><ul>{detail}</ul><small>Preparado por {} · {}. No tiene efecto hasta que lo apruebes. Caduca a las 24 horas.</small><div class=acts>{}{}{}{}{}{}</form></div></div></div>",
            ui::icon("shield-alert"),
            match r.origin {
                Origin::Ai => "el asistente",
                Origin::Mcp => "una aplicación conectada (MCP)",
                Origin::Interface | Origin::Automation | Origin::System | Origin::Other(_) => {
                    "una automatización"
                }
            },
            esc(&r.title),
            "Revisa qué cambia antes de aprobar:",
            esc(&org::name_of(&r.by)),
            when(r.at),
            post("/usuarios"),
            hidden("id", r.id),
            hidden("volver", BASE),
            auth::proof("Código de tu autenticador", RECENT),
            button(Op::Approve, "primary", "Aprobar y aplicar"),
            button(Op::Reject, "", "Rechazar"),
        );
    }
    s
}
/// Cuántas personas hay en cada estado.
fn figures(org: &Org, enrolled: &BTreeSet<String>) -> String {
    let count = |s: Status| org.users.iter().filter(|u| u.status == s).count();
    let active = count(Status::Active);
    let with_2fa = org
        .users
        .iter()
        .filter(|u| u.status == Status::Active && enrolled.contains(&u.login))
        .count();
    format!(
        "<div class=stats><a href='{BASE}?estado=activo'>Usuarios activos<strong>{active}</strong></a><a href='{BASE}?estado=pendiente'>Invitaciones pendientes<strong>{}</strong></a><a href='{BASE}?estado=suspendido'>Suspendidos<strong>{}</strong></a><div>Con doble factor<strong>{with_2fa} de {active}</strong></div></div><p class=fine>Doble factor: además de su correo y su contraseña, cada persona entra con un código de una aplicación de su móvil que cambia cada 30 segundos.</p>",
        count(Status::Pending),
        count(Status::Suspended)
    )
}
/// Búsqueda y filtros.
fn filters(org: &Org, f: &Filter) -> String {
    format!(
        "<div class='toolbar multi'><form action='{BASE}' role=search><input type=search name=q value='{}' placeholder='Nombre, correo o cargo' aria-label='Buscar usuarios' maxlength=80><select name=estado aria-label='Estado'>{}</select><select name=rol aria-label='Rol'>{}{}</select><select name=dep aria-label='Departamento'>{}</select><button>Filtrar</button></form></div>",
        esc(&f.q),
        [
            ("", "Sin archivar"),
            (Status::Active.key(), "Activos"),
            (Status::Pending.key(), "Pendientes"),
            (Status::Suspended.key(), "Suspendidos"),
            (Status::Archived.key(), "Archivados"),
            ("todos", "Todos"),
        ]
        .iter()
        .map(|(k, l)| option(k, l, f.estado == *k))
        .collect::<String>(),
        option("", "Todos los roles", f.rol.is_empty()),
        org.roles
            .iter()
            .filter(|r| !r.archived)
            .map(|r| option(&r.id, &r.name, f.rol == r.id))
            .collect::<String>(),
        group_options(
            org,
            Kind::Dept,
            f.dep.parse().unwrap_or(0),
            0,
            "Todos los departamentos"
        ),
    )
}
/// Personas que cumplen los filtros.
fn matching<'a>(org: &'a Org, f: &Filter) -> Vec<&'a User> {
    let q = search::Query::new(&f.q);
    let dep: u64 = f.dep.parse().unwrap_or(0);
    org.users
        .iter()
        .filter(|u| match f.estado.as_str() {
            "" => matches!(
                u.status,
                Status::Active | Status::Pending | Status::Suspended
            ),
            "todos" => true,
            key => u.status.key() == key,
        })
        .filter(|u| f.rol.is_empty() || u.role == f.rol)
        .filter(|u| dep == 0 || org.dept(u.id).is_some_and(|d| d.id == dep))
        .filter(|u| q.finds(&[&u.full(), &u.login, &u.email, &u.title]))
        .collect()
}
fn nobody() -> String {
    format!(
        "<article>{}</article>",
        ui::empty(
            "users",
            "Nadie coincide con estos filtros",
            "Prueba con otro nombre o quita los filtros.",
            &format!("<a class=btn href='{BASE}'>Quitar filtros</a>")
        )
    )
}

// ── Tabla ──

struct Table<'a> {
    org: &'a Org,
    g: &'a Grant,
    /// Quién ha vinculado su aplicación autenticadora.
    enrolled: &'a BTreeSet<String>,
    /// ¿Puede la persona aplicar cambios a varias a la vez?
    bulk: bool,
}
impl Table<'_> {
    fn render(&self, rows: &[&User]) -> String {
        let mut s = format!(
            "<form class=bulk method=post action='{BASE}/usuarios'>{}{}<div class=tblwrap><table class=cards><thead><tr>{}<th>Persona<th class=c-post>Cargo<th class=c-dept>Departamento<th>Rol<th>Estado<th class=c-2fa>Doble factor<th class=c-seen>Último acceso<th><span class=sr>Acciones</span></thead><tbody>",
            hidden("op", Op::Bulk),
            hidden("volver", BASE),
            if self.bulk {
                "<th><label class=sr for=todos>Seleccionar todos</label><input type=checkbox id=todos data-all>"
            } else {
                ""
            }
        );
        for u in rows {
            s += &self.row(u)
        }
        s += "</tbody></table></div>";
        if self.bulk {
            s += &self.bulk_bar()
        }
        s + "</form><form id=pv method=post action='/crm/vista-previa'></form>"
    }
    fn row(&self, u: &User) -> String {
        let (org, g) = (self.org, self.g);
        let dept = org.dept(u.id).map(|d| esc(&d.name));
        let enrolled = self.enrolled.contains(&u.login);
        format!(
            "<tr>{}<td>{}{}<td class=c-post data-l='Cargo'>{}{}<td class=c-dept data-l='Departamento'>{}<td data-l='Rol'>{}<td data-l='Estado'>{}{}<td class=c-2fa data-l='Doble factor'>{}<td class=c-seen data-l='Último acceso'>{}<td class=n><a class='btn sm open' href='{BASE}/usuarios/{}'>Abrir</a>{}",
            if self.bulk {
                format!(
                    "<td class=pick><input type=checkbox name=ids value={} aria-label='Seleccionar a {}'{}>",
                    u.id,
                    esc(&u.full()),
                    if u.id == g.id { " disabled" } else { "" }
                )
            } else {
                String::new()
            },
            person_link(u, &u.login),
            // Con poco ancho, el cargo y el departamento pasan debajo del nombre.
            [Some(esc(&u.title)).filter(|t| !t.is_empty()), dept.clone()]
                .into_iter()
                .flatten()
                .reduce(|a, b| format!("{a} · {b}"))
                .map(|t| format!("<small class=post>{t}</small>"))
                .unwrap_or_default(),
            esc(if u.title.is_empty() { "—" } else { &u.title }),
            // En pantallas medianas la columna de departamento se pliega bajo el cargo.
            dept.as_ref()
                .map(|d| format!("<small class=dept>{d}</small>"))
                .unwrap_or_default(),
            dept.as_deref().unwrap_or("—"),
            ui::badge(
                if u.role == perms::OWNER { "info" } else { "" },
                &esc(&org.role_name(&u.role))
            ),
            status_badge(u.status) + &entry::origin_badge(org, u),
            // Y el aviso de doble factor pendiente, junto al estado.
            if enrolled || u.status != Status::Active {
                ""
            } else {
                "<span class='badge warn no2fa'>Sin doble factor</span>"
            },
            if enrolled {
                ui::badge("ok", "Activo")
            } else {
                ui::badge("warn", "Sin vincular")
            },
            when(u.last_seen),
            u.id,
            if u.id != g.id && u.status == Status::Active {
                format!(
                    "<button class=sm form=pv name=ver value='u{}' title='Ver el CRM como lo ve esta persona, sin poder cambiar nada'>Ver como</button>",
                    u.id
                )
            } else {
                String::new()
            }
        )
    }
    /// Qué hacer con las personas marcadas.
    fn bulk_bar(&self) -> String {
        let (org, g) = (self.org, self.g);
        // Los cambios que permite cada permiso.
        let offer = |need: A, changes: &[(BulkChange, &str)]| -> String {
            changes
                .iter()
                .filter(|_| g.can(M::Usuarios, need))
                .map(|(change, label)| format!("<option value={change}>{label}</option>"))
                .collect()
        };
        format!(
            "<fieldset class=bulkbar><legend>Con las personas seleccionadas</legend><label>Acción<select name=accion required><option value=''>Elige…</option>{}{}{}</select></label><label>Rol nuevo<select name=rol>{}</select></label><label>Equipo<select name=equipo>{}</select></label><label><input type=checkbox name=confirmar value=si required> Confirmo la operación sobre todas las personas marcadas</label><button class=primary>Aplicar</button></fieldset>",
            offer(
                A::Archivar,
                &[
                    (BulkChange::Suspend, "Suspender"),
                    (BulkChange::Archive, "Archivar"),
                ],
            ),
            offer(A::Restaurar, &[(BulkChange::Reactivate, "Reactivar")]),
            offer(
                A::Asignar,
                &[
                    (BulkChange::Role, "Cambiar el rol"),
                    (BulkChange::Team, "Añadir a un equipo"),
                ],
            ),
            role_options(org, "", g),
            group_options(org, Kind::Team, 0, 0, "—"),
        )
    }
}
/// Últimas conexiones.
fn recent(org: &Org) -> String {
    let mut recent: Vec<&User> = org.users.iter().filter(|u| u.last_seen > 0).collect();
    recent.sort_by_key(|u| std::cmp::Reverse(u.last_seen));
    let mut s = String::from("<article><h2>Últimas conexiones</h2>");
    if recent.is_empty() {
        s += "<p class=muted>Todavía no ha entrado nadie desde que se activó este registro.</p>"
    }
    for u in recent.iter().take(5) {
        let seen = format!("<span>{}</span>", when(u.last_seen));
        s += &person_row(u, &org.role_name(&u.role), &seen)
    }
    s + "</article>"
}
